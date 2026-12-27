use std::sync::Arc;

use glam::DVec3;

use crate::MeshData;

/// A box of six quads around the origin.
pub fn cuboid(size: DVec3) -> MeshData {
    let h = size / 2.0;
    let corner = |x: f64, y: f64, z: f64| DVec3::new(x, y, z) * h;
    MeshData {
        positions: Arc::new(vec![
            corner(-1.0, -1.0, -1.0),
            corner(1.0, -1.0, -1.0),
            corner(1.0, 1.0, -1.0),
            corner(-1.0, 1.0, -1.0),
            corner(-1.0, -1.0, 1.0),
            corner(1.0, -1.0, 1.0),
            corner(1.0, 1.0, 1.0),
            corner(-1.0, 1.0, 1.0),
        ]),
        face_sizes: Arc::new(vec![4; 6]),
        corners: Arc::new(vec![0, 3, 2, 1, 4, 5, 6, 7, 0, 1, 5, 4, 1, 2, 6, 5, 2, 3, 7, 6, 3, 0, 4, 7]),
        ..MeshData::default()
    }
}
