use std::collections::HashMap;
use std::sync::Arc;

use glam::DVec3;

use crate::modifiers::map_edge_attrs;
use crate::{MeshData, Topology, pair};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    /// The rules of Catmull and Clark, with those of cubic B-spline curves along boundaries.
    CatmullClark,
    /// Splits only; nothing moves.
    Simple,
}

/// One level of subdivision. Vertices come out in the order old vertices, edge points, face points. Each
/// n-corner face becomes n quads: vertex, next edge point, face point, previous edge point.
///
/// Loose edges are passed on as they are and do not influence the surface.
pub fn subdivide(mesh: &MeshData, scheme: Scheme) -> MeshData {
    let t = Topology::new(mesh);
    let p = &mesh.positions;
    let vertices = p.len() as u32;
    let first_face_point = vertices + t.face_edges as u32;
    let smooth = scheme == Scheme::CatmullClark;

    let face_points: Vec<DVec3> =
        mesh.faces().map(|f| f.iter().map(|&v| p[v as usize]).sum::<DVec3>() / f.len() as f64).collect();
    let mut positions = if smooth { moved_vertices(mesh, &t, &face_points) } else { Vec::clone(p) };
    positions.extend((0..t.face_edges).map(|e| {
        let ends: DVec3 = t.edges[e].iter().map(|&v| p[v as usize]).sum();
        if smooth && t.uses[e] == 2 {
            let sides: DVec3 =
                t.users[e].iter().map(|&c| face_points[t.corner_face[c as usize] as usize]).sum();
            (ends + sides) / 4.0
        } else {
            ends / 2.0
        }
    }));
    positions.extend(&face_points);

    let count = mesh.corners.len();
    let edge_point = |c: usize| vertices + t.corner_edge[c];
    let corners = (0..count)
        .flat_map(|c| {
            let centre = first_face_point + t.corner_face[c];
            [mesh.corners[c], edge_point(c), centre, edge_point(t.previous(c))]
        })
        .collect();
    let edge_attrs = mesh.edge_attrs.as_ref().map(|attrs| {
        let points: HashMap<[u32; 2], u32> =
            (0..t.face_edges).map(|e| (pair(t.edges[e][0], t.edges[e][1]), vertices + e as u32)).collect();
        Arc::new(map_edge_attrs(attrs, |[a, b]| match points.get(&pair(a, b)) {
            Some(&m) => [[a, m], [m, b]],
            None => [[a, b]; 2],
        }))
    });
    let old_face = |c: usize| t.corner_face[c] as usize;
    MeshData {
        positions: Arc::new(positions),
        face_sizes: Arc::new(vec![4; count]),
        corners: Arc::new(corners),
        face_material: mesh
            .face_material
            .as_ref()
            .map(|v| Arc::new((0..count).map(|c| v[old_face(c)]).collect())),
        face_smooth: mesh
            .face_smooth
            .as_ref()
            .map(|v| Arc::new((0..count).map(|c| v[old_face(c)]).collect())),
        loose_edges: mesh.loose_edges.clone(),
        edge_attrs,
        uv0: mesh.uv0.as_ref().map(|v| Arc::new(split_corners(v, &t))),
        color0: mesh.color0.as_ref().map(|v| Arc::new(split_corners(v, &t))),
    }
}

/// Where the old vertices go.
fn moved_vertices(mesh: &MeshData, t: &Topology, face_points: &[DVec3]) -> Vec<DVec3> {
    #[derive(Clone, Default)]
    struct Around {
        faces: u32,
        fans: u32,
        boundary: u32,
        crowded: bool,
        face_points: DVec3,
        midpoints: DVec3,
        boundary_ends: DVec3,
    }
    let p = &mesh.positions;
    let mut around = vec![Around::default(); p.len()];
    let fans = t.fans(mesh, |_| true);
    for (c, &v) in mesh.corners.iter().enumerate() {
        let a = &mut around[v as usize];
        a.faces += 1;
        a.fans += u32::from(fans[c] as usize == c);
        a.face_points += face_points[t.corner_face[c] as usize];
    }
    for e in 0..t.face_edges {
        let [i, j] = t.edges[e].map(|v| v as usize);
        for (v, other) in [(i, p[j]), (j, p[i])] {
            let a = &mut around[v];
            a.midpoints += (p[v] + other) / 2.0;
            a.crowded |= t.uses[e] > 2;
            if t.uses[e] == 1 {
                a.boundary += 1;
                a.boundary_ends += other;
            }
        }
    }
    p.iter()
        .zip(around)
        .map(|(&p, a)| {
            let n = f64::from(a.faces);
            match a.boundary {
                // Anything but a single fan of faces is non-manifold and stays.
                _ if a.crowded || a.fans != 1 => p,
                0 => (a.face_points / n + 2.0 * a.midpoints / n + (n - 3.0) * p) / n,
                2 => a.boundary_ends / 8.0 + 0.75 * p,
                _ => p,
            }
        })
        .collect()
}

/// Values of the new corners, linear inside each face.
fn split_corners<const N: usize>(values: &[[f64; N]], t: &Topology) -> Vec<[f64; N]> {
    let mean = |a: usize, b: usize| std::array::from_fn(|k| (values[a][k] + values[b][k]) / 2.0);
    let mut out = Vec::with_capacity(4 * values.len());
    for face in t.starts.windows(2) {
        let corners = face[0]..face[1];
        let n = corners.len() as f64;
        let centre = std::array::from_fn(|k| corners.clone().map(|c| values[c][k]).sum::<f64>() / n);
        for c in corners {
            out.extend([values[c], mean(c, t.next(c)), centre, mean(c, t.previous(c))]);
        }
    }
    out
}
