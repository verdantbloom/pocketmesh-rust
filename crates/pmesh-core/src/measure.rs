use glam::DVec3;

use crate::triangulate::triangulate;
use crate::{MeshData, Topology};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: DVec3,
    pub max: DVec3,
}

impl Bounds {
    pub fn of(points: impl IntoIterator<Item = DVec3>) -> Option<Self> {
        points.into_iter().fold(None, |b: Option<Self>, p| {
            Some(b.map_or(Self { min: p, max: p }, |b| Self { min: b.min.min(p), max: b.max.max(p) }))
        })
    }

    pub fn centre(&self) -> DVec3 {
        (self.min + self.max) / 2.0
    }

    pub fn size(&self) -> DVec3 {
        self.max - self.min
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Measures {
    pub vertices: usize,
    pub edges: usize,
    pub faces: usize,
    /// Edges with exactly one face.
    pub boundary_edges: usize,
    /// Every edge of a face is matched by exactly one in the opposite direction.
    pub closed: bool,
    /// Only meaningful for a closed mesh.
    pub volume: f64,
    pub area: f64,
    pub bounds: Option<Bounds>,
}

pub fn measure(mesh: &MeshData) -> Measures {
    let t = Topology::new(mesh);
    let matched = |e: usize| {
        let [a, b] = t.users[e];
        t.uses[e] == 2 && mesh.corners[a as usize] != mesh.corners[b as usize]
    };
    let bounds = Bounds::of(mesh.positions.iter().copied());
    // Measured from a point on the mesh, so that a mesh far from the origin loses no accuracy.
    let origin = bounds.map_or(DVec3::ZERO, |b| b.min);
    let (mut volume, mut area) = (0.0, 0.0);
    for t in triangulate(mesh) {
        let [a, b, c] = t.corners.map(|c| mesh.positions[mesh.corners[c as usize] as usize] - origin);
        area += (b - a).cross(c - a).length() / 2.0;
        volume += a.dot(b.cross(c));
    }
    Measures {
        vertices: mesh.positions.len(),
        edges: t.edges.len(),
        faces: mesh.face_sizes.len(),
        boundary_edges: t.uses.iter().filter(|&&n| n == 1).count(),
        closed: t.face_edges > 0 && (0..t.face_edges).all(matched),
        volume: volume / 6.0,
        area,
        bounds,
    }
}
