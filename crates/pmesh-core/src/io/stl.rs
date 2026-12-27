use glam::Vec3;

use crate::MeshData;
use crate::triangulate::triangulate;

/// Binary STL in millimetres, Z up.
pub fn write(mesh: &MeshData) -> Result<Vec<u8>, String> {
    let triangles = triangulate(mesh);
    if triangles.is_empty() {
        return Err("There are no faces to export.".into());
    }
    let mut out = Vec::with_capacity(84 + 50 * triangles.len());
    out.extend_from_slice(b"pocketmesh");
    out.resize(80, 0);
    out.extend_from_slice(&(triangles.len() as u32).to_le_bytes());
    for t in triangles {
        let p = t.corners.map(|c| mesh.positions[mesh.corners[c as usize] as usize]);
        let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero().as_vec3();
        for v in [normal, p[0].as_vec3(), p[1].as_vec3(), p[2].as_vec3()] {
            if !Vec3::is_finite(v) {
                return Err("The model is too large for an STL file, which stores 32-bit numbers.".into());
            }
            out.extend(v.to_array().into_iter().flat_map(f32::to_le_bytes));
        }
        out.extend_from_slice(&[0, 0]);
    }
    Ok(out)
}
