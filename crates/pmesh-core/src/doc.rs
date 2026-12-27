use std::sync::Arc;

use glam::{DMat3, DMat4, DVec3};
use serde_json::{Map, Value};

use crate::MeshData;
use crate::io::pmesh;
use crate::modifiers::{self, Evaluation, Modifier};
use crate::undo::Snapshot;

pub(crate) type Fields = Map<String, Value>;

/// Edge length of the cube in a new document.
const CUBE: f64 = 20.0;

/// A valid version 1 document. Each part also keeps the fields it was read from, without the large lists, so
/// that whatever this app does not know survives a save.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub(crate) fields: Arc<Fields>,
    name: String,
    pub(crate) materials: Arc<Vec<Material>>,
    pub(crate) meshes: Vec<Mesh>,
    pub(crate) objects: Vec<Object>,
}

/// With the defaults of glTF. Colours are linear.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub name: String,
    pub base_color: [f64; 4],
    pub metallic: f64,
    pub roughness: f64,
    pub emissive: [f64; 3],
    pub alpha_mode: String,
    pub alpha_cutoff: f64,
    pub double_sided: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    pub id: String,
    pub data: MeshData,
    pub(crate) fields: Arc<Fields>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub id: String,
    pub name: String,
    /// Position of an earlier object.
    pub parent: Option<usize>,
    pub mesh: Option<usize>,
    pub translate: DVec3,
    /// Degrees, about X first, then Y, then Z.
    pub rotate: DVec3,
    pub scale: DVec3,
    pub visible: bool,
    /// Positions of materials.
    pub slots: Vec<usize>,
    pub modifiers: Arc<Vec<Modifier>>,
    pub(crate) fields: Arc<Fields>,
}

impl Object {
    /// The name, or the id when there is none.
    pub fn label(&self) -> &str {
        if self.name.is_empty() { &self.id } else { &self.name }
    }

    pub fn matrix(&self) -> DMat4 {
        let [(sx, cx), (sy, cy), (sz, cz)] = self.rotate.to_array().map(sin_cos);
        let x = DMat3::from_cols(DVec3::X, DVec3::new(0.0, cx, sx), DVec3::new(0.0, -sx, cx));
        let y = DMat3::from_cols(DVec3::new(cy, 0.0, -sy), DVec3::Y, DVec3::new(sy, 0.0, cy));
        let z = DMat3::from_cols(DVec3::new(cz, sz, 0.0), DVec3::new(-sz, cz, 0.0), DVec3::Z);
        let mut m = DMat4::from_mat3(z * y * x * DMat3::from_diagonal(self.scale));
        m.w_axis = self.translate.extend(1.0);
        m
    }
}

/// Sine and cosine of an angle in degrees, exact at right angles.
pub(crate) fn sin_cos(degrees: f64) -> (f64, f64) {
    match degrees.rem_euclid(360.0) {
        0.0 => (0.0, 1.0),
        90.0 => (1.0, 0.0),
        180.0 => (0.0, -1.0),
        270.0 => (-1.0, 0.0),
        d => d.to_radians().sin_cos(),
    }
}

impl Default for Document {
    /// One cube.
    fn default() -> Self {
        let mut doc = Self::parse(
            r#"{
                "format": "pocketmesh", "version": 1, "name": "Untitled", "displayUnit": "mm", "materials": [],
                "meshes": [{ "id": "mesh1", "positions": [], "faceSizes": [], "corners": [] }],
                "objects": [{
                    "id": "object1", "name": "Cube", "parent": null, "mesh": "mesh1",
                    "translate": [0, 0, 0], "rotate": [0, 0, 0], "scale": [1, 1, 1],
                    "visible": true, "materialSlots": [], "modifiers": []
                }],
                "extras": {}
            }"#,
        )
        .expect("the starting document is valid");
        doc.set_mesh(0, crate::primitives::cuboid(DVec3::splat(CUBE)));
        doc
    }
}

impl Document {
    /// Reads a `.pmesh` file. An error is a list of sentences for the user.
    pub fn parse(text: &str) -> Result<Self, Vec<String>> {
        pmesh::read(text)
    }

    pub fn to_text(&self) -> String {
        pmesh::write(self)
    }

    pub(crate) fn new(
        fields: Fields,
        materials: Vec<Material>,
        meshes: Vec<Mesh>,
        objects: Vec<Object>,
    ) -> Self {
        let name = fields.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
        Self { fields: Arc::new(fields), name, materials: Arc::new(materials), meshes, objects }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The unit to show and type lengths in, and its size in millimetres.
    pub fn unit(&self) -> (&'static str, f64) {
        match self.fields.get("displayUnit").and_then(Value::as_str) {
            Some("cm") => ("cm", 10.0),
            Some("m") => ("m", 1000.0),
            Some("in") => ("in", 25.4),
            _ => ("mm", 1.0),
        }
    }

    pub fn materials(&self) -> &[Material] {
        &self.materials
    }

    pub fn meshes(&self) -> &[Mesh] {
        &self.meshes
    }

    pub fn objects(&self) -> &[Object] {
        &self.objects
    }

    /// The mesh of an object before its modifiers.
    pub fn mesh_of(&self, object: usize) -> Option<&MeshData> {
        Some(&self.meshes[self.objects.get(object)?.mesh?].data)
    }

    /// Whether both show the same. Compares meshes by address: quick, and never wrongly true.
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.fields, &other.fields)
            && Arc::ptr_eq(&self.materials, &other.materials)
            && self.objects == other.objects
            && self.meshes.len() == other.meshes.len()
            && self.meshes.iter().zip(&other.meshes).all(|(a, b)| a.data.is_same(&b.data))
    }

    pub fn set_mesh(&mut self, mesh: usize, data: MeshData) {
        self.meshes[mesh].data = data;
    }

    pub fn set_translate(&mut self, object: usize, to: DVec3) -> Result<(), String> {
        if !to.is_finite() {
            return Err("The distance is too large.".into());
        }
        self.objects[object].translate = to;
        Ok(())
    }

    /// From object space to world space, for every object.
    pub fn world_matrices(&self) -> Vec<DMat4> {
        let mut out: Vec<DMat4> = Vec::with_capacity(self.objects.len());
        for o in &self.objects {
            // Parents come first.
            let parent = o.parent.map_or(DMat4::IDENTITY, |p| out[p]);
            out.push(parent * o.matrix());
        }
        out
    }

    /// The mesh of an object after its modifiers, in object space.
    pub fn evaluate(&self, object: usize) -> Option<Evaluation> {
        Some(modifiers::evaluate(self.mesh_of(object)?, &self.objects[object].modifiers))
    }

    /// Shapes of all visible objects in world space as one mesh, without attributes, and what was skipped.
    pub fn scene(&self) -> Evaluation {
        let mut positions: Vec<DVec3> = vec![];
        let (mut sizes, mut corners, mut loose) = (vec![], vec![], vec![]);
        let mut issues = vec![];
        for (i, matrix) in self.world_matrices().into_iter().enumerate() {
            let Some(result) = self.evaluate(i).filter(|_| self.objects[i].visible) else { continue };
            let label = self.objects[i].label();
            issues.extend(result.issues.iter().map(|issue| format!("\"{label}\": {issue}")));
            let mesh = result.mesh;
            let base = positions.len() as u32;
            positions.extend(mesh.positions.iter().map(|&p| matrix.transform_point3(p)));
            sizes.extend_from_slice(&mesh.face_sizes);
            // A scale that mirrors would turn the faces inside out.
            let flip = matrix.determinant() < 0.0;
            for face in mesh.faces() {
                let start = corners.len();
                corners.extend(face.iter().map(|v| v + base));
                if flip {
                    corners[start..].reverse();
                }
            }
            loose.extend(mesh.loose_edges.iter().flat_map(|l| l.iter()).map(|e| e.map(|v| v + base)));
        }
        let mesh = MeshData {
            positions: Arc::new(positions),
            face_sizes: Arc::new(sizes),
            corners: Arc::new(corners),
            loose_edges: Some(Arc::new(loose)),
            ..MeshData::default()
        };
        Evaluation { mesh, issues }
    }
}

impl Snapshot for Document {
    fn bytes_beyond(&self, newer: &Self) -> usize {
        let meshes = self.meshes.iter().enumerate();
        let lists: usize =
            meshes.map(|(i, m)| m.data.bytes_beyond(newer.meshes.get(i).map(|n| &n.data))).sum();
        lists + size_of::<Object>() * self.objects.len() + size_of::<Mesh>() * self.meshes.len()
    }
}
