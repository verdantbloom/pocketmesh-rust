use std::collections::BTreeSet;

use crate::{MeshData, Topology, pair};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectMode {
    #[default]
    Vertex,
    Edge,
    Face,
}

/// One element of a mesh: a vertex, an edge as in [`pair`], or a face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    Vertex(u32),
    Edge([u32; 2]),
    Face(u32),
}

/// The selected elements of all three kinds. Never saved in files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub verts: BTreeSet<u32>,
    pub edges: BTreeSet<[u32; 2]>,
    pub faces: BTreeSet<u32>,
}

fn sides(face: &[u32]) -> impl Iterator<Item = [u32; 2]> {
    face.iter().enumerate().map(|(i, &a)| pair(a, face[(i + 1) % face.len()]))
}

fn faces_where(mesh: &MeshData, mut test: impl FnMut(u32, &[u32]) -> bool) -> BTreeSet<u32> {
    (0..).zip(mesh.faces()).filter(|(f, face)| test(*f, face)).map(|(f, _)| f).collect()
}

impl Selection {
    pub fn of_faces(mesh: &MeshData, faces: BTreeSet<u32>) -> Self {
        let mut s = Self { faces, ..Self::default() };
        s.flush(mesh, SelectMode::Face);
        s
    }

    pub fn of_verts(mesh: &MeshData, verts: BTreeSet<u32>) -> Self {
        let mut s = Self { verts, ..Self::default() };
        s.flush(mesh, SelectMode::Vertex);
        s
    }

    /// Works out the other two kinds from the one that `mode` is about. Going up, from vertices to faces,
    /// an element counts when all its parts do; going down, all parts of a selected element count.
    pub fn flush(&mut self, mesh: &MeshData, mode: SelectMode) {
        match mode {
            SelectMode::Vertex => {
                let on = |e: &[u32; 2]| e.iter().all(|v| self.verts.contains(v));
                self.edges =
                    Topology::new(mesh).edges.into_iter().filter(on).map(|[a, b]| pair(a, b)).collect();
                self.faces = faces_where(mesh, |_, face| face.iter().all(|v| self.verts.contains(v)));
            }
            SelectMode::Edge => {
                self.verts = self.edges.iter().flatten().copied().collect();
                self.faces = faces_where(mesh, |_, face| sides(face).all(|e| self.edges.contains(&e)));
            }
            SelectMode::Face => {
                let on = (0..).zip(mesh.faces()).filter(|(f, _)| self.faces.contains(f));
                self.edges = on.flat_map(|(_, face)| sides(face)).collect();
                self.verts = self.edges.iter().flatten().copied().collect();
            }
        }
    }

    pub fn all(mesh: &MeshData, mode: SelectMode) -> Self {
        let mut s = Self {
            verts: (0..mesh.positions.len() as u32).collect(),
            edges: Topology::new(mesh).edges.into_iter().map(|[a, b]| pair(a, b)).collect(),
            faces: (0..mesh.face_sizes.len() as u32).collect(),
        };
        s.flush(mesh, mode);
        s
    }

    /// A click: selects only the element, or adds or removes it when `extend` is set.
    pub fn click(&mut self, mesh: &MeshData, hit: Option<Element>, extend: bool) {
        fn toggle<T: Ord>(set: &mut BTreeSet<T>, x: T, extend: bool) {
            if !(extend && set.remove(&x)) {
                set.insert(x);
            }
        }
        if !extend {
            *self = Self::default();
        }
        let mode = match hit {
            None => return,
            Some(Element::Vertex(v)) => {
                toggle(&mut self.verts, v, extend);
                SelectMode::Vertex
            }
            Some(Element::Edge(e)) => {
                toggle(&mut self.edges, e, extend);
                SelectMode::Edge
            }
            Some(Element::Face(f)) => {
                toggle(&mut self.faces, f, extend);
                SelectMode::Face
            }
        };
        self.flush(mesh, mode);
    }

    /// The faces that "delete" removes: the selected ones in face mode, otherwise all that use a selected
    /// vertex or edge.
    pub fn faces_to_delete(&self, mesh: &MeshData, mode: SelectMode) -> BTreeSet<u32> {
        faces_where(mesh, |f, face| match mode {
            SelectMode::Vertex => face.iter().any(|v| self.verts.contains(v)),
            SelectMode::Edge => sides(face).any(|e| self.edges.contains(&e)),
            SelectMode::Face => self.faces.contains(&f),
        })
    }
}
