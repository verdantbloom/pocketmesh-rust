//! What the view draws and what can be clicked, worked out from the state whenever that changes.

use std::sync::Arc;

use egui::Color32;
use pmesh_core::camera::View;
use pmesh_core::measure::{Bounds, Measures, measure};
use pmesh_core::modifiers::{Evaluation, Modifier};
use pmesh_core::normals::{corner_normals, normal_groups};
use pmesh_core::pick::{Target, pick_edge, pick_face, pick_vertex};
use pmesh_core::triangulate::triangulate;
use pmesh_core::{DVec2, DVec3, Element, MeshData, SelectMode, Topology, pair};

use crate::app::State;
use crate::theme::Palette;

/// Position, normal, colour.
pub type Corner = [f32; 9];
/// Both ends, then the colour of each.
pub type Line = [f32; 12];
/// Position, colour.
pub type Point = [f32; 6];

fn rgb(c: Color32) -> [f32; 3] {
    let [r, g, b, _] = c.to_normalized_gamma_f32();
    [r, g, b]
}

pub fn line(a: [f32; 3], b: [f32; 3], colours: [Color32; 2]) -> Line {
    let mut out = [0.0; 12];
    for (part, from) in out.as_chunks_mut::<3>().0.iter_mut().zip([a, b, rgb(colours[0]), rgb(colours[1])]) {
        *part = from;
    }
    out
}

/// Positions for drawing are relative to `origin`, to stay exact in 32 bits. All others are in world space.
#[derive(Default)]
pub struct Display {
    pub origin: DVec3,
    pub bounds: Option<Bounds>,
    pub corners: Vec<Corner>,
    pub lines: Vec<Line>,
    pub points: Vec<Point>,
    targets: Vec<Target>,
    /// Vertices and edges of the mesh being edited.
    vertices: Vec<DVec3>,
    edges: Vec<[u32; 2]>,
    /// Of the active object as shown: before its modifiers in Edit Mode, after them in Object Mode.
    pub measures: Option<Measures>,
    /// Modifiers that were skipped.
    pub issues: Vec<String>,
}

/// Results of the modifiers of each object, kept while the mesh and the modifiers stay the same.
#[derive(Default)]
pub struct Cache(Vec<Option<Cached>>);

type Cached = (MeshData, Arc<Vec<Modifier>>, Arc<Evaluation>);

impl Cache {
    fn evaluate(&mut self, state: &State, object: usize) -> Option<Arc<Evaluation>> {
        let mesh = state.doc.mesh_of(object)?;
        let modifiers = &state.doc.objects()[object].modifiers;
        if self.0.len() <= object {
            self.0.resize(object + 1, None);
        }
        if let Some((m, list, result)) = &self.0[object]
            && m.is_same(mesh)
            && Arc::ptr_eq(list, modifiers)
        {
            return Some(result.clone());
        }
        let result = Arc::new(state.doc.evaluate(object)?);
        self.0[object] = Some((mesh.clone(), modifiers.clone(), result.clone()));
        Some(result)
    }
}

/// From linear light to what a screen expects.
fn screen_colour(linear: [f64; 4]) -> [f32; 3] {
    let gamma = |x: f64| {
        let x = x.clamp(0.0, 1.0);
        if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
    };
    [0, 1, 2].map(|k| gamma(linear[k]) as f32)
}

impl Display {
    pub fn new(state: &State, cache: &mut Cache, colours: &Palette) -> Self {
        let doc = &state.doc;
        let mut out = Self::default();
        let mut shown = vec![];
        for (i, matrix) in doc.world_matrices().into_iter().enumerate() {
            let object = &doc.objects()[i];
            let editing = state.editing && state.active == Some(i);
            if !(object.visible || editing) {
                continue;
            }
            let Some(result) = cache.evaluate(state, i) else { continue };
            out.issues.extend(result.issues.iter().map(|e| format!("\"{}\": {e}", object.label())));
            let mesh =
                if editing { doc.mesh_of(i).cloned().unwrap_or_default() } else { result.mesh.clone() };
            let points: Vec<DVec3> = mesh.positions.iter().map(|&p| matrix.transform_point3(p)).collect();
            shown.push((i, editing, matrix, mesh, points));
        }
        out.bounds = Bounds::of(shown.iter().flat_map(|(.., points)| points.iter().copied()));
        out.origin = out.bounds.map_or(DVec3::ZERO, |b| b.centre());
        for (i, editing, matrix, mesh, points) in shown {
            let topology = Topology::new(&mesh);
            out.add_faces(
                state,
                i,
                editing,
                &mesh,
                &topology,
                &points,
                colours,
                matrix.inverse().transpose(),
            );
            out.add_edges(state, i, editing, &mesh, &topology, &points, colours);
            if state.active == Some(i) {
                out.measures = Some(measure(&mesh));
            }
            if editing {
                out.add_points(state, &points, colours);
                out.edges = topology.edges.iter().map(|&[a, b]| pair(a, b)).collect();
                out.vertices = points;
            }
        }
        out
    }

    fn place(&self, p: DVec3) -> [f32; 3] {
        (p - self.origin).as_vec3().to_array()
    }

    #[expect(clippy::too_many_arguments, reason = "all of it describes one object")]
    fn add_faces(
        &mut self,
        state: &State,
        object: usize,
        editing: bool,
        mesh: &MeshData,
        topology: &Topology,
        points: &[DVec3],
        colours: &Palette,
        normal_matrix: pmesh_core::DMat4,
    ) {
        let normals = corner_normals(mesh, topology, &normal_groups(mesh, topology));
        let slots = &state.doc.objects()[object].slots;
        for t in triangulate(mesh) {
            let at = t.corners.map(|c| points[mesh.corners[c as usize] as usize]);
            self.targets.push(Target { points: at, object, face: t.face });
            let slot = slots.get(mesh.material_of(t.face as usize) as usize);
            let [r, g, b] = if editing && state.selection.faces.contains(&t.face) {
                rgb(colours.selected_face)
            } else {
                slot.map_or(rgb(colours.face), |&m| screen_colour(state.doc.materials()[m].base_color))
            };
            for (p, c) in at.into_iter().zip(t.corners) {
                let n = normal_matrix.transform_vector3(normals[c as usize]).normalize_or_zero().as_vec3();
                let [x, y, z] = self.place(p);
                self.corners.push([x, y, z, n.x, n.y, n.z, r, g, b]);
            }
        }
    }

    #[expect(clippy::too_many_arguments, reason = "all of it describes one object")]
    fn add_edges(
        &mut self,
        state: &State,
        object: usize,
        editing: bool,
        mesh: &MeshData,
        topology: &Topology,
        points: &[DVec3],
        colours: &Palette,
    ) {
        let selection = &state.selection;
        for (e, &[a, b]) in topology.edges.iter().enumerate() {
            let colour = if !editing {
                // Edges inside a smooth surface would only cover it.
                let smooth = |c: u32| {
                    let face = topology.corner_face[c as usize] as usize;
                    mesh.face_smooth.as_ref().is_some_and(|s| s[face])
                };
                if topology.uses[e] == 2 && topology.users[e].into_iter().all(smooth) {
                    continue;
                }
                [if state.active == Some(object) { colours.selected } else { colours.edge }; 2]
            } else if state.mode == SelectMode::Vertex {
                // Fades from a selected vertex to one that is not.
                [a, b].map(|v| if selection.verts.contains(&v) { colours.selected } else { colours.edge })
            } else {
                [if selection.edges.contains(&pair(a, b)) { colours.selected } else { colours.edge }; 2]
            };
            let ends = [a, b].map(|v| self.place(points[v as usize]));
            self.lines.push(line(ends[0], ends[1], colour));
        }
    }

    fn add_points(&mut self, state: &State, points: &[DVec3], colours: &Palette) {
        if state.mode != SelectMode::Vertex {
            return;
        }
        for (v, &p) in points.iter().enumerate() {
            let selected = state.selection.verts.contains(&(v as u32));
            let [r, g, b] = rgb(if selected { colours.selected } else { colours.vertex });
            let [x, y, z] = self.place(p);
            self.points.push([x, y, z, r, g, b]);
        }
    }

    /// The object under the pointer.
    pub fn pick_object(&self, view: &View, at: DVec2) -> Option<usize> {
        pick_face(&view.ray(at), &self.targets).map(|(t, _)| t.object)
    }

    /// The element of the mesh being edited that is under the pointer.
    pub fn pick(&self, view: &View, at: DVec2, state: &State) -> Option<Element> {
        match state.mode {
            SelectMode::Vertex => {
                pick_vertex(view, at, &self.vertices, &self.targets).map(|v| Element::Vertex(v as u32))
            }
            SelectMode::Edge => {
                let ends: Vec<[DVec3; 2]> =
                    self.edges.iter().map(|e| e.map(|v| self.vertices[v as usize])).collect();
                pick_edge(view, at, &ends, &self.targets).map(|e| Element::Edge(self.edges[e]))
            }
            SelectMode::Face => {
                let (hit, _) = pick_face(&view.ray(at), &self.targets)?;
                (state.active == Some(hit.object)).then_some(Element::Face(hit.face))
            }
        }
    }

    /// Bounds of the selected vertices, in world space.
    pub fn selected_bounds(&self, state: &State) -> Option<Bounds> {
        Bounds::of(state.selection.verts.iter().filter_map(|&v| self.vertices.get(v as usize)).copied())
    }

    pub fn vertices(&self) -> &[DVec3] {
        &self.vertices
    }
}
