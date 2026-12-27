use std::sync::Arc;

use crate::MeshData;
use crate::modifiers::map_edge_attrs;

/// Appends a copy reflected in the plane where coordinate `axis` is 0, with reversed winding. With a merge
/// distance, vertices that near to the plane are moved onto it and shared by both halves.
pub fn mirror(mesh: &MeshData, axis: usize, merge: Option<f64>) -> MeshData {
    fn grow<T: Copy>(values: Option<&Arc<Vec<T>>>, from: &[usize]) -> Option<Arc<Vec<T>>> {
        values.map(|v| Arc::new(v.iter().copied().chain(from.iter().map(|&i| v[i])).collect()))
    }
    let mut positions = Vec::clone(&mesh.positions);
    // The mirror image of each vertex. A shared vertex is its own image.
    let mut image: Vec<u32> = Vec::with_capacity(positions.len());
    for v in 0..mesh.positions.len() {
        if merge.is_some_and(|d| positions[v][axis].abs() <= d) {
            positions[v][axis] = 0.0;
            image.push(v as u32);
        } else {
            let mut p = positions[v];
            p[axis] = 0.0 - p[axis];
            image.push(positions.len() as u32);
            positions.push(p);
        }
    }
    let on_plane = |v: &u32| image[*v as usize] == *v;

    let mut face_sizes = Vec::clone(&mesh.face_sizes);
    // The old face behind each new one, and the old corner behind each new one.
    let (mut faces, mut from) = (vec![], vec![]);
    let mut start = 0;
    for (f, face) in mesh.faces().enumerate() {
        let n = face.len();
        if !face.iter().all(on_plane) {
            face_sizes.push(n as u32);
            faces.push(f);
            from.extend((0..n).map(|i| start + (n - i) % n));
        }
        start += n;
    }
    let mut corners = Vec::clone(&mesh.corners);
    corners.extend(from.iter().map(|&c| image[mesh.corners[c] as usize]));
    let reflect = |e: [u32; 2]| e.map(|v| image[v as usize]);
    MeshData {
        positions: Arc::new(positions),
        face_sizes: Arc::new(face_sizes),
        corners: Arc::new(corners),
        face_material: grow(mesh.face_material.as_ref(), &faces),
        face_smooth: grow(mesh.face_smooth.as_ref(), &faces),
        loose_edges: mesh.loose_edges.as_ref().map(|list| {
            let new = list.iter().filter(|e| !e.iter().all(on_plane)).map(|&e| reflect(e));
            Arc::new(list.iter().copied().chain(new).collect())
        }),
        edge_attrs: mesh.edge_attrs.as_ref().map(|a| Arc::new(map_edge_attrs(a, |e| [e, reflect(e)]))),
        uv0: grow(mesh.uv0.as_ref(), &from),
        color0: grow(mesh.color0.as_ref(), &from),
    }
}
