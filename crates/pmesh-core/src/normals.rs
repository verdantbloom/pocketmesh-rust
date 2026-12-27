use std::collections::HashSet;

use glam::DVec3;

use crate::{MeshData, Topology, pair};

/// Newell normal of a polygon. Its length is twice the area.
pub fn newell(points: impl Iterator<Item = DVec3> + Clone) -> DVec3 {
    let Some(origin) = points.clone().next() else { return DVec3::ZERO };
    let moved = points.map(|p| p - origin);
    // The sides at the first point add nothing, because it is the origin.
    moved.clone().zip(moved.skip(1)).map(|(a, b)| a.cross(b)).sum()
}

pub fn face_normal(mesh: &MeshData, face: &[u32]) -> DVec3 {
    newell(face.iter().map(|&v| mesh.positions[v as usize]))
}

/// One corner for each group that shares a normal. Corners of flat faces stand alone.
pub fn normal_groups(mesh: &MeshData, t: &Topology) -> Vec<u32> {
    let Some(smooth) = mesh.face_smooth.as_ref().filter(|s| s.contains(&true)) else {
        return (0..mesh.corners.len() as u32).collect();
    };
    let mut sharp = HashSet::new();
    if let Some(attrs) = &mesh.edge_attrs
        && let Some(flags) = &attrs.sharp
    {
        sharp.extend(attrs.edges.iter().zip(flags).filter(|(_, on)| **on).map(|(&[a, b], _)| pair(a, b)));
    }
    t.fans(mesh, |e| {
        let [a, b] = t.edges[e];
        t.users[e].iter().all(|&c| smooth[t.corner_face[c as usize] as usize]) && !sharp.contains(&pair(a, b))
    })
}

/// Unit normal of each corner: that of the face for flat faces, the area-weighted average for smooth ones,
/// split at sharp edges and next to flat faces. A face without area gets straight up.
pub fn corner_normals(mesh: &MeshData, t: &Topology, groups: &[u32]) -> Vec<DVec3> {
    let mut sums = vec![DVec3::ZERO; mesh.corners.len()];
    for (f, face) in mesh.faces().enumerate() {
        let n = face_normal(mesh, face);
        for c in t.starts[f]..t.starts[f + 1] {
            sums[groups[c] as usize] += n;
        }
    }
    groups.iter().map(|&g| sums[g as usize].normalize_or(DVec3::Z)).collect()
}
