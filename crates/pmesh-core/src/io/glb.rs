//! Binary glTF 2.0: modifiers applied, triangulated, one node per object, one primitive per material slot in
//! use, in metres with Y up. The same document always gives the same bytes.

use std::collections::{BTreeMap, HashMap};

use glam::{DQuat, DVec3, Vec3};
use serde_json::{Map, Value, json};

use crate::doc::{Document, Material, Object, sin_cos};
use crate::normals::{corner_normals, normal_groups};
use crate::triangulate::triangulate;
use crate::{MeshData, Topology};

const FLOAT: u32 = 5126;
const UNSIGNED_SHORT: u32 = 5123;
const UNSIGNED_INT: u32 = 5125;
const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;

/// Z up to Y up. Subtracting from 0 avoids negative zeros.
fn turn(v: DVec3) -> DVec3 {
    DVec3::new(v.x, v.z, 0.0 - v.y)
}

#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Buffer {
    fn add(&mut self, bytes: Vec<u8>, target: u32, mut accessor: Value) -> usize {
        self.views.push(json!({
            "buffer": 0, "byteOffset": self.bytes.len(), "byteLength": bytes.len(), "target": target,
        }));
        self.bytes.extend(bytes);
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        accessor["bufferView"] = json!(self.views.len() - 1);
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn floats<const N: usize>(&mut self, kind: &str, list: &[[f32; N]]) -> usize {
        let bytes = list.as_flattened().iter().flat_map(|x| x.to_le_bytes()).collect();
        self.add(bytes, ARRAY_BUFFER, json!({ "componentType": FLOAT, "count": list.len(), "type": kind }))
    }

    fn indices(&mut self, list: &[u32], vertices: usize) -> usize {
        // 65535 itself is reserved.
        let (component, bytes) = if vertices <= 65535 {
            (UNSIGNED_SHORT, list.iter().flat_map(|&i| (i as u16).to_le_bytes()).collect())
        } else {
            (UNSIGNED_INT, list.iter().flat_map(|i| i.to_le_bytes()).collect())
        };
        let accessor = json!({ "componentType": component, "count": list.len(), "type": "SCALAR" });
        self.add(bytes, ELEMENT_ARRAY_BUFFER, accessor)
    }
}

pub struct Glb {
    pub bytes: Vec<u8>,
    /// Modifiers that were left out, one line each.
    pub issues: Vec<String>,
}

pub fn write(doc: &Document) -> Result<Glb, String> {
    let mut buffer = Buffer::default();
    let mut issues = vec![];
    let (mut nodes, mut meshes, mut materials) = (vec![], vec![], vec![]);
    let mut known_materials: HashMap<Option<usize>, usize> = HashMap::new();
    for (i, object) in doc.objects().iter().enumerate() {
        let mut node = transform(object);
        if !object.name.is_empty() {
            node.insert("name".into(), json!(object.name));
        }
        let is_child = |o: &Object| o.parent == Some(i);
        let children: Vec<usize> =
            doc.objects().iter().enumerate().filter(|(_, o)| is_child(o)).map(|(k, _)| k).collect();
        if !children.is_empty() {
            node.insert("children".into(), json!(children));
        }
        if let Some(result) = doc.evaluate(i).filter(|_| object.visible) {
            issues.extend(result.issues.iter().map(|issue| format!("\"{}\": {issue}", object.label())));
            let mut primitives = vec![];
            for (slot, part) in parts(&result.mesh) {
                let mut primitive = part
                    .write(&result.mesh, &mut buffer)
                    .ok_or_else(|| format!("\"{}\" is too large for a GLB file.", object.label()))?;
                let id = object.slots.get(slot as usize).copied();
                let material = *known_materials.entry(id).or_insert_with(|| {
                    materials.push(material(id.map(|m| &doc.materials()[m])));
                    materials.len() - 1
                });
                primitive["material"] = json!(material);
                primitives.push(primitive);
            }
            if !primitives.is_empty() {
                let mut mesh = json!({ "primitives": primitives });
                if !object.name.is_empty() {
                    mesh["name"] = json!(object.name);
                }
                node.insert("mesh".into(), json!(meshes.len()));
                meshes.push(mesh);
            }
        }
        nodes.push(Value::Object(node));
    }
    if meshes.is_empty() {
        return Err("There are no faces to export.".into());
    }

    let objects = doc.objects().iter().enumerate();
    let roots: Vec<usize> = objects.filter(|(_, o)| o.parent.is_none()).map(|(i, _)| i).collect();
    let mut scene = json!({ "nodes": roots });
    if !doc.name().is_empty() {
        scene["name"] = json!(doc.name());
    }
    let gltf = json!({
        "asset": { "version": "2.0", "generator": "pocketmesh-rust" },
        "scene": 0,
        "scenes": [scene],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "accessors": buffer.accessors,
        "bufferViews": buffer.views,
        "buffers": [{ "byteLength": buffer.bytes.len() }],
    });
    Ok(Glb { bytes: pack(&gltf, &buffer.bytes)?, issues })
}

fn pack(gltf: &Value, binary: &[u8]) -> Result<Vec<u8>, String> {
    let mut text = gltf.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let total = 12 + 8 + text.len() + 8 + binary.len();
    let total = u32::try_from(total).map_err(|_| "The model is too large for a GLB file.")?;
    let mut out = Vec::with_capacity(total as usize);
    for word in [0x4654_6c67, 2, total, text.len() as u32, 0x4e4f_534a] {
        out.extend(u32::to_le_bytes(word));
    }
    out.extend(text);
    for word in [binary.len() as u32, 0x004e_4942] {
        out.extend(word.to_le_bytes());
    }
    out.extend(binary);
    Ok(out)
}

/// The faces of one material slot.
#[derive(Default)]
struct Part {
    /// Corner of the mesh behind each glTF vertex.
    corners: Vec<u32>,
    normals: Vec<DVec3>,
    indices: Vec<u32>,
}

/// Corners share a glTF vertex when they share vertex and normal and the mesh has no values per corner.
fn parts(mesh: &MeshData) -> BTreeMap<u32, Part> {
    let t = Topology::new(mesh);
    let groups = normal_groups(mesh, &t);
    let normals = corner_normals(mesh, &t, &groups);
    let alone = mesh.uv0.is_some() || mesh.color0.is_some();
    let mut known: HashMap<(u32, u32), u32> = HashMap::new();
    let mut out: BTreeMap<u32, Part> = BTreeMap::new();
    for triangle in triangulate(mesh) {
        let slot = mesh.material_of(triangle.face as usize);
        let part = out.entry(slot).or_default();
        for c in triangle.corners {
            let key = if alone { c } else { groups[c as usize] };
            let index = *known.entry((slot, key)).or_insert_with(|| {
                part.corners.push(c);
                part.normals.push(normals[c as usize]);
                part.corners.len() as u32 - 1
            });
            part.indices.push(index);
        }
    }
    out
}

impl Part {
    /// None when a position does not fit in 32-bit numbers.
    fn write(&self, mesh: &MeshData, buffer: &mut Buffer) -> Option<Value> {
        let corners = || self.corners.iter().map(|&c| c as usize);
        let position = |c: usize| (turn(mesh.positions[mesh.corners[c] as usize]) * 0.001).as_vec3();
        let positions: Vec<Vec3> = corners().map(position).collect();
        let min = positions.iter().copied().fold(Vec3::INFINITY, Vec3::min);
        let max = positions.iter().copied().fold(Vec3::NEG_INFINITY, Vec3::max);
        if !(min.is_finite() && max.is_finite()) {
            return None;
        }
        let list: Vec<[f32; 3]> = positions.iter().map(Vec3::to_array).collect();
        let at = buffer.floats("VEC3", &list);
        buffer.accessors[at]["min"] = json!(min.to_array().map(f64::from));
        buffer.accessors[at]["max"] = json!(max.to_array().map(f64::from));
        let mut attributes = json!({ "POSITION": at });
        let normals: Vec<[f32; 3]> = self.normals.iter().map(|&n| turn(n).as_vec3().to_array()).collect();
        attributes["NORMAL"] = json!(buffer.floats("VEC3", &normals));
        if let Some(uv) = &mesh.uv0 {
            let list: Vec<[f32; 2]> = corners().map(|c| [uv[c][0] as f32, (1.0 - uv[c][1]) as f32]).collect();
            attributes["TEXCOORD_0"] = json!(buffer.floats("VEC2", &list));
        }
        if let Some(color) = &mesh.color0 {
            let list: Vec<[f32; 4]> = corners().map(|c| unit(color[c]).map(|x| x as f32)).collect();
            attributes["COLOR_0"] = json!(buffer.floats("VEC4", &list));
        }
        let indices = buffer.indices(&self.indices, self.corners.len());
        Some(json!({ "attributes": attributes, "indices": indices }))
    }
}

fn unit<const N: usize>(values: [f64; N]) -> [f64; N] {
    values.map(|x| x.clamp(0.0, 1.0))
}

/// The transform of an object in glTF's axes, without the parts that do nothing.
fn transform(object: &Object) -> Map<String, Value> {
    let mut out = Map::new();
    if object.translate != DVec3::ZERO {
        out.insert("translation".into(), json!((turn(object.translate) * 0.001).to_array()));
    }
    if object.rotate != DVec3::ZERO {
        let about = |axis: DVec3, degrees: f64| {
            let (sin, cos) = sin_cos(degrees / 2.0);
            DQuat::from_vec4((axis * sin).extend(cos))
        };
        let [x, y, z] = object.rotate.to_array();
        let q = (about(DVec3::Z, z) * about(DVec3::Y, y) * about(DVec3::X, x)).normalize();
        let axis = turn(DVec3::new(q.x, q.y, q.z));
        out.insert("rotation".into(), json!([axis.x, axis.y, axis.z, q.w]));
    }
    if object.scale != DVec3::ONE {
        out.insert("scale".into(), json!([object.scale.x, object.scale.z, object.scale.y]));
    }
    out
}

/// Faces without a material get light grey; glTF's own default is fully metallic, which looks black in many
/// viewers.
fn material(material: Option<&Material>) -> Value {
    let Some(m) = material else {
        return json!({
            "name": "Default",
            "pbrMetallicRoughness": {
                "baseColorFactor": [0.8, 0.8, 0.8, 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.5,
            },
        });
    };
    let mut out = json!({
        "pbrMetallicRoughness": {
            "baseColorFactor": unit(m.base_color),
            "metallicFactor": m.metallic.clamp(0.0, 1.0),
            "roughnessFactor": m.roughness.clamp(0.0, 1.0),
        },
    });
    if !m.name.is_empty() {
        out["name"] = json!(m.name);
    }
    if m.emissive.iter().any(|&x| x > 0.0) {
        out["emissiveFactor"] = json!(unit(m.emissive));
    }
    if ["MASK", "BLEND"].contains(&m.alpha_mode.as_str()) {
        out["alphaMode"] = json!(m.alpha_mode);
    }
    // glTF allows the cutoff only together with MASK.
    if m.alpha_mode == "MASK" {
        out["alphaCutoff"] = json!(m.alpha_cutoff.max(0.0));
    }
    if m.double_sided {
        out["doubleSided"] = json!(true);
    }
    out
}
