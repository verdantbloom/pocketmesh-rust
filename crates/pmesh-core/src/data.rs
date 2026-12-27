use std::collections::HashMap;
use std::sync::Arc;

use glam::DVec3;

/// Attributes of some edges, each named by its two vertices, the smaller index first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EdgeAttrs {
    pub edges: Vec<[u32; 2]>,
    pub crease: Option<Vec<f64>>,
    pub sharp: Option<Vec<bool>>,
    pub seam: Option<Vec<bool>>,
}

/// A mesh as plain lists, the way files store it. Cloning is cheap: the lists are shared until changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    pub positions: Arc<Vec<DVec3>>,
    pub face_sizes: Arc<Vec<u32>>,
    /// Vertex per corner, faces one after another.
    pub corners: Arc<Vec<u32>>,
    pub face_material: Option<Arc<Vec<u32>>>,
    pub face_smooth: Option<Arc<Vec<bool>>>,
    pub loose_edges: Option<Arc<Vec<[u32; 2]>>>,
    pub edge_attrs: Option<Arc<EdgeAttrs>>,
    /// Per corner, like `color0`.
    pub uv0: Option<Arc<Vec<[f64; 2]>>>,
    pub color0: Option<Arc<Vec<[f64; 4]>>>,
}

/// An edge by its vertices, the smaller index first.
pub fn pair(a: u32, b: u32) -> [u32; 2] {
    if a < b { [a, b] } else { [b, a] }
}

fn same<T>(a: Option<&Arc<T>>, b: Option<&Arc<T>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

impl MeshData {
    /// Vertices of each face.
    pub fn faces(&self) -> impl Iterator<Item = &[u32]> {
        let mut start = 0;
        self.face_sizes.iter().map(move |&n| {
            let face = &self.corners[start..start + n as usize];
            start += n as usize;
            face
        })
    }

    pub fn material_of(&self, face: usize) -> u32 {
        self.face_material.as_ref().map_or(0, |m| m[face])
    }

    /// Memory of the lists that `other` does not share, in bytes.
    pub fn bytes_beyond(&self, other: Option<&Self>) -> usize {
        fn list<T>(mine: Option<&Arc<Vec<T>>>, other: Option<&Arc<Vec<T>>>) -> usize {
            if same(mine, other) { 0 } else { mine.map_or(0, |v| v.len() * size_of::<T>()) }
        }
        let attrs = if same(self.edge_attrs.as_ref(), other.and_then(|o| o.edge_attrs.as_ref())) {
            0
        } else {
            self.edge_attrs.as_ref().map_or(0, |a| a.edges.len() * 18)
        };
        attrs
            + list(Some(&self.positions), other.map(|o| &o.positions))
            + list(Some(&self.face_sizes), other.map(|o| &o.face_sizes))
            + list(Some(&self.corners), other.map(|o| &o.corners))
            + list(self.face_material.as_ref(), other.and_then(|o| o.face_material.as_ref()))
            + list(self.face_smooth.as_ref(), other.and_then(|o| o.face_smooth.as_ref()))
            + list(self.loose_edges.as_ref(), other.and_then(|o| o.loose_edges.as_ref()))
            + list(self.uv0.as_ref(), other.and_then(|o| o.uv0.as_ref()))
            + list(self.color0.as_ref(), other.and_then(|o| o.color0.as_ref()))
    }

    /// Whether both are the same lists in memory. Quick, and never wrongly true.
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.positions, &other.positions)
            && Arc::ptr_eq(&self.face_sizes, &other.face_sizes)
            && Arc::ptr_eq(&self.corners, &other.corners)
            && same(self.face_material.as_ref(), other.face_material.as_ref())
            && same(self.face_smooth.as_ref(), other.face_smooth.as_ref())
            && same(self.loose_edges.as_ref(), other.loose_edges.as_ref())
            && same(self.edge_attrs.as_ref(), other.edge_attrs.as_ref())
            && same(self.uv0.as_ref(), other.uv0.as_ref())
            && same(self.color0.as_ref(), other.color0.as_ref())
    }
}

/// Edges and neighbours, worked out from the corners.
#[derive(Clone, Debug, Default)]
pub struct Topology {
    /// First corner of each face, and the number of corners at the end.
    pub starts: Vec<usize>,
    pub corner_face: Vec<u32>,
    /// Edge from each corner to the next one of its face.
    pub corner_edge: Vec<u32>,
    /// In the direction of the first corner that uses the edge.
    pub edges: Vec<[u32; 2]>,
    /// Edges before this one belong to a face; the rest are loose.
    pub face_edges: usize,
    /// Faces on each edge.
    pub uses: Vec<u32>,
    /// The first two corners on each edge. Only meaningful up to the number of uses.
    pub users: Vec<[u32; 2]>,
}

impl Topology {
    pub fn new(mesh: &MeshData) -> Self {
        let mut t = Self { starts: vec![0], ..Self::default() };
        let mut known: HashMap<[u32; 2], u32> = HashMap::with_capacity(mesh.corners.len() / 2);
        for (f, face) in mesh.faces().enumerate() {
            for (i, &a) in face.iter().enumerate() {
                let e = t.edge(&mut known, a, face[(i + 1) % face.len()]);
                let c = t.corner_face.len() as u32;
                let uses = t.uses[e as usize] as usize;
                if let Some(user) = t.users[e as usize].get_mut(uses) {
                    *user = c;
                }
                t.uses[e as usize] += 1;
                t.corner_face.push(f as u32);
                t.corner_edge.push(e);
            }
            t.starts.push(t.corner_face.len());
        }
        t.face_edges = t.edges.len();
        for &[a, b] in mesh.loose_edges.iter().flat_map(|l| l.iter()) {
            t.edge(&mut known, a, b);
        }
        t
    }

    fn edge(&mut self, known: &mut HashMap<[u32; 2], u32>, a: u32, b: u32) -> u32 {
        *known.entry(pair(a, b)).or_insert_with(|| {
            self.edges.push([a, b]);
            self.uses.push(0);
            self.users.push([u32::MAX; 2]);
            self.edges.len() as u32 - 1
        })
    }

    pub fn next(&self, corner: usize) -> usize {
        let f = self.corner_face[corner] as usize;
        if corner + 1 < self.starts[f + 1] { corner + 1 } else { self.starts[f] }
    }

    pub fn previous(&self, corner: usize) -> usize {
        let f = self.corner_face[corner] as usize;
        if corner > self.starts[f] { corner - 1 } else { self.starts[f + 1] - 1 }
    }

    /// Joins the corners of each vertex that can reach one another over edges with exactly two faces for
    /// which `crossable` holds. Gives one corner of the group for each corner.
    pub fn fans(&self, mesh: &MeshData, crossable: impl Fn(usize) -> bool) -> Vec<u32> {
        fn find(parent: &mut [u32], mut c: usize) -> usize {
            while parent[c] as usize != c {
                parent[c] = parent[parent[c] as usize];
                c = parent[c] as usize;
            }
            c
        }
        let mut parent: Vec<u32> = (0..self.corner_face.len() as u32).collect();
        for e in 0..self.face_edges {
            if self.uses[e] != 2 || !crossable(e) {
                continue;
            }
            let [a, b] = self.users[e].map(|c| c as usize);
            let (an, bn) = (self.next(a), self.next(b));
            let links =
                if mesh.corners[a] == mesh.corners[b] { [(a, b), (an, bn)] } else { [(a, bn), (an, b)] };
            for (x, y) in links {
                let (x, y) = (find(&mut parent, x), find(&mut parent, y));
                parent[x] = y as u32;
            }
        }
        (0..parent.len()).map(|c| find(&mut parent, c) as u32).collect()
    }
}
