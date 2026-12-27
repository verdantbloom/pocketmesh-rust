//! The level 1 modifiers of the shared format.

mod mirror;
mod subdivide;

use std::collections::BTreeMap;
use std::sync::Arc;

use glam::DVec3;
use serde_json::{Map, Value};

pub use mirror::mirror;
pub use subdivide::{Scheme, subdivide};

use crate::triangulate::triangulate;
use crate::{EdgeAttrs, MeshData, pair};

/// Largest result a modifier may give, in corners or vertices. Protects the page from hostile files.
pub const MAX_SIZE: usize = 4_000_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Modifier {
    pub id: String,
    /// The type as the file names it, which may be one that this app does not know.
    pub kind: String,
    pub enabled: bool,
    pub params: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Evaluation {
    pub mesh: MeshData,
    /// One line for each enabled modifier that was skipped, with the reason.
    pub issues: Vec<String>,
}

/// Applies the enabled modifiers in order. One that is unknown or cannot run is skipped and reported.
pub fn evaluate(mesh: &MeshData, modifiers: &[Modifier]) -> Evaluation {
    let mut out = Evaluation { mesh: mesh.clone(), issues: vec![] };
    for m in modifiers.iter().filter(|m| m.enabled) {
        match apply(&out.mesh, m) {
            Ok(mesh) => out.mesh = mesh,
            Err(why) => out.issues.push(format!("Modifier \"{}\" ({}) was skipped: {why}.", m.id, m.kind)),
        }
    }
    out
}

fn apply(mesh: &MeshData, modifier: &Modifier) -> Result<MeshData, String> {
    let get = |key: &str| modifier.params.get(key).unwrap_or(&Value::Null);
    let whole = |key: &str, min: usize, max: usize| {
        let n = get(key).as_f64().filter(|n| n.fract() == 0.0 && *n >= min as f64 && *n <= max as f64);
        n.map(|n| n as usize)
    };
    let list = |key: &str| get(key).as_array().filter(|list| list.len() == 3);
    let check_size = |factor: usize| {
        let size = mesh.corners.len().max(mesh.positions.len());
        let fits = size.checked_mul(factor).is_some_and(|n| n <= MAX_SIZE);
        if fits { Ok(()) } else { Err("the result would be too large".to_owned()) }
    };
    match modifier.kind.as_str() {
        "mirror" => {
            let axes: Option<Vec<bool>> =
                list("axes").and_then(|l| l.iter().map(Value::as_bool).collect::<Option<_>>());
            let axes = axes.ok_or("\"axes\" must be three true or false values")?;
            let merge = match get("merge") {
                Value::Null | Value::Bool(false) => None,
                Value::Bool(true) => {
                    let distance = get("mergeDistance").as_f64().filter(|d| *d >= 0.0);
                    Some(distance.ok_or("\"mergeDistance\" must be 0 or more")?)
                }
                _ => return Err("\"merge\" must be true or false".into()),
            };
            check_size(1 << axes.iter().filter(|on| **on).count())?;
            let mut out = mesh.clone();
            for axis in (0..3).filter(|&k| axes[k]) {
                out = mirror(&out, axis, merge);
            }
            Ok(out)
        }
        "array" => {
            let count =
                whole("count", 1, u32::MAX as usize).ok_or("\"count\" must be a whole number from 1")?;
            let offset: Option<Vec<f64>> =
                list("offset").and_then(|l| l.iter().map(Value::as_f64).collect::<Option<_>>());
            let offset = offset.ok_or("\"offset\" must be three numbers")?;
            check_size(count)?;
            Ok(array(mesh, count, DVec3::from_slice(&offset)))
        }
        "triangulate" => Ok(triangulate_mesh(mesh)),
        "subdivide" => {
            let levels = whole("levels", 0, 6).ok_or("\"levels\" must be a whole number from 0 to 6")?;
            let scheme = match get("scheme").as_str() {
                Some("catmull-clark") => Scheme::CatmullClark,
                Some("simple") => Scheme::Simple,
                _ => return Err("\"scheme\" must be \"catmull-clark\" or \"simple\"".into()),
            };
            check_size(1 << (2 * levels))?;
            Ok((0..levels).fold(mesh.clone(), |m, _| subdivide(&m, scheme)))
        }
        "solidify" | "boolean" => Err("this app does not have it yet".into()),
        _ => Err("this app does not know this type".into()),
    }
}

/// `count` copies, each moved by `offset` from the one before.
pub fn array(mesh: &MeshData, count: usize, offset: DVec3) -> MeshData {
    let n = mesh.positions.len() as u32;
    let copies = || 0..count as u32;
    let shifted = |list: &[[u32; 2]]| -> Vec<[u32; 2]> {
        copies().flat_map(|k| list.iter().map(move |e| e.map(|v| v + k * n))).collect()
    };
    MeshData {
        positions: Arc::new(
            copies().flat_map(|k| mesh.positions.iter().map(move |&p| p + offset * f64::from(k))).collect(),
        ),
        face_sizes: Arc::new(mesh.face_sizes.repeat(count)),
        corners: Arc::new(copies().flat_map(|k| mesh.corners.iter().map(move |v| v + k * n)).collect()),
        face_material: mesh.face_material.as_ref().map(|v| Arc::new(v.repeat(count))),
        face_smooth: mesh.face_smooth.as_ref().map(|v| Arc::new(v.repeat(count))),
        loose_edges: mesh.loose_edges.as_ref().map(|v| Arc::new(shifted(v))),
        edge_attrs: mesh.edge_attrs.as_ref().map(|a| {
            Arc::new(EdgeAttrs {
                edges: shifted(&a.edges),
                crease: a.crease.as_ref().map(|v| v.repeat(count)),
                sharp: a.sharp.as_ref().map(|v| v.repeat(count)),
                seam: a.seam.as_ref().map(|v| v.repeat(count)),
            })
        }),
        uv0: mesh.uv0.as_ref().map(|v| Arc::new(v.repeat(count))),
        color0: mesh.color0.as_ref().map(|v| Arc::new(v.repeat(count))),
    }
}

pub fn triangulate_mesh(mesh: &MeshData) -> MeshData {
    fn pick<T: Copy>(values: Option<&Arc<Vec<T>>>, at: &[u32]) -> Option<Arc<Vec<T>>> {
        values.map(|v| Arc::new(at.iter().map(|&i| v[i as usize]).collect()))
    }
    let triangles = triangulate(mesh);
    let corners: Vec<u32> = triangles.iter().flat_map(|t| t.corners).collect();
    let faces: Vec<u32> = triangles.iter().map(|t| t.face).collect();
    MeshData {
        positions: mesh.positions.clone(),
        face_sizes: Arc::new(vec![3; triangles.len()]),
        corners: Arc::new(corners.iter().map(|&c| mesh.corners[c as usize]).collect()),
        face_material: pick(mesh.face_material.as_ref(), &faces),
        face_smooth: pick(mesh.face_smooth.as_ref(), &faces),
        loose_edges: mesh.loose_edges.clone(),
        edge_attrs: mesh.edge_attrs.clone(),
        uv0: pick(mesh.uv0.as_ref(), &corners),
        color0: pick(mesh.color0.as_ref(), &corners),
    }
}

/// Carries edge attributes over to the edges that `expand` names for each old one.
fn map_edge_attrs(attrs: &EdgeAttrs, expand: impl Fn([u32; 2]) -> [[u32; 2]; 2]) -> EdgeAttrs {
    let mut from: BTreeMap<[u32; 2], usize> = BTreeMap::new();
    for (i, &edge) in attrs.edges.iter().enumerate() {
        for [a, b] in expand(edge) {
            from.entry(pair(a, b)).or_insert(i);
        }
    }
    EdgeAttrs {
        crease: attrs.crease.as_ref().map(|v| from.values().map(|&i| v[i]).collect()),
        sharp: attrs.sharp.as_ref().map(|v| from.values().map(|&i| v[i]).collect()),
        seam: attrs.seam.as_ref().map(|v| from.values().map(|&i| v[i]).collect()),
        edges: from.into_keys().collect(),
    }
}
