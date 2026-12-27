//! Editing operators. Each takes a mesh and gives a new one, or says why it cannot.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use glam::DVec3;

use crate::MeshData;
use crate::edit::{EdgeKey, EditMesh, FaceKey, LoopKey, VertKey};
use crate::normals::face_normal;

/// Moves vertices. Everything but the positions stays shared with `mesh`.
pub fn translate(mesh: &MeshData, verts: &BTreeSet<u32>, by: DVec3) -> Result<MeshData, String> {
    let mut positions = Vec::clone(&mesh.positions);
    for &v in verts {
        let p = positions.get_mut(v as usize).ok_or_else(|| format!("There is no vertex {v}."))?;
        *p += by;
        if !p.is_finite() {
            return Err("The distance is too large.".into());
        }
    }
    Ok(MeshData { positions: Arc::new(positions), ..mesh.clone() })
}

fn pick_faces(m: &EditMesh, faces: &BTreeSet<u32>) -> Vec<FaceKey> {
    m.faces().enumerate().filter(|(i, _)| faces.contains(&(*i as u32))).map(|(_, f)| f).collect()
}

/// Back to lists. Debug builds check the structure after every operator.
fn finish(m: &EditMesh, faces: &[FaceKey]) -> (MeshData, Vec<u32>) {
    if cfg!(debug_assertions)
        && let Err(e) = m.validate()
    {
        panic!("{e}");
    }
    m.to_data_with(faces)
}

/// Removes those of the given edges that have no face left, and those of the vertices without an edge.
fn sweep(m: &mut EditMesh, edges: &HashSet<EdgeKey>, verts: &HashSet<VertKey>) {
    for &e in edges {
        if m.loops_along(e).is_empty() {
            m.edge_kill(e);
        }
    }
    for &v in verts {
        if m.edges_at(v).is_empty() {
            m.vert_kill(v);
        }
    }
}

/// Removes faces, and the edges and vertices that only they used.
pub fn delete_faces(mesh: &MeshData, faces: &BTreeSet<u32>) -> Result<MeshData, String> {
    let mut m = EditMesh::from_data(mesh)?;
    let doomed = pick_faces(&m, faces);
    if doomed.is_empty() {
        return Err("Select something that belongs to a face first.".into());
    }
    let (mut edges, mut verts) = (HashSet::new(), HashSet::new());
    for f in doomed {
        for l in m.loops_of(f) {
            edges.insert(m.loop_at(l).edge);
            verts.insert(m.loop_at(l).vert);
        }
        m.face_kill(f);
    }
    sweep(&mut m, &edges, &verts);
    Ok(finish(&m, &[]).0)
}

pub struct Extruded {
    pub mesh: MeshData,
    /// The faces to move.
    pub faces: BTreeSet<u32>,
    /// Average normal of the faces, of length 1.
    pub normal: DVec3,
}

/// What is needed to know about an old face once its neighbours change.
struct OldFace {
    face: FaceKey,
    loops: Vec<LoopKey>,
    verts: Vec<VertKey>,
    edges: Vec<EdgeKey>,
}

/// Extrudes faces, in place: moving the result is up to the caller. Faces joined by edges stay together as a
/// region. Each region gets new vertices and a quad along every edge of its outline.
///
/// A region that touches no other face, such as a single quad, also keeps its old faces turned over, so
/// that moving the new ones gives a closed solid.
pub fn extrude(mesh: &MeshData, faces: &BTreeSet<u32>) -> Result<Extruded, String> {
    let mut m = EditMesh::from_data(mesh)?;
    let chosen = pick_faces(&m, faces);
    if chosen.is_empty() {
        return Err("Select at least one face to extrude.".into());
    }
    let is_chosen = |(i, _): &(usize, &[u32])| faces.contains(&(*i as u32));
    let sum: DVec3 = mesh.faces().enumerate().filter(is_chosen).map(|(_, f)| face_normal(mesh, f)).sum();
    // Opposite faces cancel out. Then any fixed direction will do.
    let normal = sum.normalize_or(DVec3::Z);

    let selected: HashSet<FaceKey> = chosen.iter().copied().collect();
    let mut tops = Vec::new();
    let (mut old_edges, mut old_verts) = (HashSet::new(), HashSet::new());
    for region in regions(&m, &chosen, &selected) {
        // Everything is looked up before anything changes, because new faces would alter the answers.
        let old: Vec<OldFace> = region
            .into_iter()
            .map(|face| {
                let loops = m.loops_of(face);
                let verts = loops.iter().map(|&l| m.loop_at(l).vert).collect();
                let edges = loops.iter().map(|&l| m.loop_at(l).edge).collect();
                OldFace { face, loops, verts, edges }
            })
            .collect();
        let mut outline: Vec<(FaceKey, LoopKey, LoopKey)> = Vec::new();
        let mut attached = false;
        for o in &old {
            for &l in &o.loops {
                let mut others = m.loops_along(m.loop_at(l).edge);
                others.retain(|&other| other != l);
                if !others.iter().any(|&other| selected.contains(&m.loop_at(other).face)) {
                    attached |= !others.is_empty();
                    outline.push((o.face, l, m.loop_at(l).next));
                }
            }
        }
        let keep_old = !outline.is_empty() && !attached;

        let mut copies: HashMap<VertKey, VertKey> = HashMap::new();
        for &v in old.iter().flat_map(|o| &o.verts) {
            copies.entry(v).or_insert_with(|| m.vert_create(m.position(v)));
        }
        for o in &old {
            let verts: Vec<VertKey> = o.verts.iter().map(|v| copies[v]).collect();
            let top = m.face_create(&verts)?;
            m.copy_face_attributes(o.face, top, &o.loops);
            for (l, &from) in m.loops_of(top).into_iter().zip(&o.edges) {
                m.copy_edge_attributes(from, m.loop_at(l).edge);
            }
            tops.push(top);
        }
        for (face, l, next) in outline {
            let (a, b) = (m.loop_at(l).vert, m.loop_at(next).vert);
            let wall = m.face_create(&[a, b, copies[&b], copies[&a]])?;
            m.copy_face_attributes(face, wall, &[l, next, next, l]);
        }
        for mut o in old {
            if keep_old {
                o.verts.reverse();
                o.loops.reverse();
                let under = m.face_create(&o.verts)?;
                m.copy_face_attributes(o.face, under, &o.loops);
            }
            m.face_kill(o.face);
            old_edges.extend(o.edges);
            old_verts.extend(o.verts);
        }
    }
    sweep(&mut m, &old_edges, &old_verts);
    let (mesh, places) = finish(&m, &tops);
    Ok(Extruded { mesh, faces: places.into_iter().collect(), normal })
}

/// Groups faces that are joined by an edge.
fn regions(m: &EditMesh, faces: &[FaceKey], selected: &HashSet<FaceKey>) -> Vec<Vec<FaceKey>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &first in faces {
        if !seen.insert(first) {
            continue;
        }
        let mut region = vec![first];
        let mut i = 0;
        while i < region.len() {
            for l in m.loops_of(region[i]) {
                for other in m.loops_along(m.loop_at(l).edge) {
                    let f = m.loop_at(other).face;
                    if selected.contains(&f) && seen.insert(f) {
                        region.push(f);
                    }
                }
            }
            i += 1;
        }
        out.push(region);
    }
    out
}
