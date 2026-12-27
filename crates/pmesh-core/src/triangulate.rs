use glam::DVec3;

use crate::MeshData;
use crate::normals::newell;

/// Three corners of the mesh, and the face they came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Triangle {
    pub corners: [u32; 3],
    pub face: u32,
}

/// Splits every face into triangles, two fewer than it has corners, that use all of its corners.
pub fn triangulate(mesh: &MeshData) -> Vec<Triangle> {
    let mut out = Vec::with_capacity(mesh.corners.len());
    let mut start = 0;
    for (f, face) in mesh.faces().enumerate() {
        let points: Vec<DVec3> = face.iter().map(|&v| mesh.positions[v as usize]).collect();
        for t in split(&points) {
            out.push(Triangle { corners: t.map(|i| start + i as u32), face: f as u32 });
        }
        start += face.len() as u32;
    }
    out
}

fn split(p: &[DVec3]) -> Vec<[usize; 3]> {
    match p.len() {
        3 => vec![[0, 1, 2]],
        // The shorter diagonal, the one from the first corner on a tie.
        4 if p[0].distance_squared(p[2]) <= p[1].distance_squared(p[3]) => vec![[0, 1, 2], [0, 2, 3]],
        4 => vec![[0, 1, 3], [1, 2, 3]],
        _ => clip_ears(p),
    }
}

/// Clips ears on the Newell plane. An ear turns left and its triangle holds no other corner, not even on
/// its border. That keeps corners in the middle of a straight side, so the triangles still meet those of
/// the next face. Bent or crossing faces may run out of ears; then the widest left turn is taken.
fn clip_ears(points: &[DVec3]) -> Vec<[usize; 3]> {
    let normal = newell(points.iter().copied());
    // Dropping the axis the face is thinnest along changes neither turns nor what is inside.
    let drop = normal.abs().max_position();
    let sign = if normal[drop] < 0.0 { -1.0 } else { 1.0 };
    let flat: Vec<[f64; 2]> = points
        .iter()
        .map(|&p| {
            let d = p - points[0];
            [d[(drop + 1) % 3], sign * d[(drop + 2) % 3]]
        })
        .collect();
    let size = flat.iter().flatten().fold(0.0_f64, |m, x| m.max(x.abs()));
    let tiny = 1e-12 * size * size;
    let turn = |a: usize, b: usize, c: usize| {
        let ([ax, ay], [bx, by], [cx, cy]) = (flat[a], flat[b], flat[c]);
        (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
    };

    let mut left: Vec<usize> = (0..points.len()).collect();
    let mut out = Vec::with_capacity(points.len() - 2);
    let mut at = 0;
    while left.len() > 3 {
        let n = left.len();
        let around = |i: usize| [left[(i + n - 1) % n], left[i % n], left[(i + 1) % n]];
        let width = |i: usize| {
            let [a, b, c] = around(i);
            turn(a, b, c)
        };
        let is_ear = |i: usize| {
            let [a, b, c] = around(i);
            turn(a, b, c) > tiny
                && left.iter().all(|&p| {
                    [a, b, c].iter().any(|&q| flat[p] == flat[q])
                        || turn(a, b, p) < -tiny
                        || turn(b, c, p) < -tiny
                        || turn(c, a, p) < -tiny
                })
        };
        let widest = || (0..n).max_by(|&i, &j| width(i).total_cmp(&width(j))).unwrap_or(0);
        let ear = (at..at + n).find(|&i| is_ear(i)).unwrap_or_else(widest) % n;
        out.push(around(ear));
        left.remove(ear);
        // Going on after the next corner gives better shapes than a fan around one corner.
        at = (ear + 1) % left.len();
    }
    out.push([left[0], left[1], left[2]]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(p: &[DVec3], t: &[[usize; 3]]) -> f64 {
        t.iter().map(|t| (p[t[1]] - p[t[0]]).cross(p[t[2]] - p[t[0]]).z / 2.0).sum()
    }

    #[test]
    fn a_quad_uses_its_shorter_diagonal() {
        let quad = |x: f64| [DVec3::ZERO, DVec3::X, DVec3::new(x, x, 0.0), DVec3::Y];
        assert_eq!(split(&quad(1.0)), [[0, 1, 2], [0, 2, 3]]);
        assert_eq!(split(&quad(3.0)), [[0, 1, 3], [1, 2, 3]]);
    }

    #[test]
    fn hollow_and_straight_sided_faces_are_covered_once() {
        // A C shape, and a square with a corner in the middle of a side.
        let c = [(0, 0), (4, 0), (4, 1), (1, 1), (1, 3), (4, 3), (4, 4), (0, 4)];
        let side = [(0, 0), (1, 0), (2, 0), (2, 2), (0, 2)];
        for (outline, want) in [(&c[..], 10.0), (&side[..], 4.0)] {
            let p: Vec<DVec3> = outline.iter().map(|&(x, y)| DVec3::new(x.into(), y.into(), 0.0)).collect();
            let t = split(&p);
            assert_eq!(t.len(), p.len() - 2);
            assert!((area(&p, &t) - want).abs() < 1e-12);
            assert!(t.iter().all(|&t| area(&p, &[t]) > 0.0), "{t:?}");
        }
    }
}
