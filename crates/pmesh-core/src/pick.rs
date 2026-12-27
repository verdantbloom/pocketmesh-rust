//! What is under the pointer. Tries everything; fast enough for the mesh sizes of this milestone.

use glam::{DVec2, DVec3};

use crate::camera::{Ray, View};

/// How near a click must be to a vertex or an edge, in pixels.
const RADIUS: f64 = 12.0;

/// A triangle in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub points: [DVec3; 3],
    pub object: usize,
    pub face: u32,
}

/// Nearest triangle along a ray, seen from either side, and its distance.
pub fn pick_face<'a>(ray: &Ray, targets: &'a [Target]) -> Option<(&'a Target, f64)> {
    let hits = targets.iter().filter_map(|t| Some((t, hit(ray, &t.points)?)));
    hits.min_by(|a, b| a.1.total_cmp(&b.1))
}

fn hit(ray: &Ray, &[a, b, c]: &[DVec3; 3]) -> Option<f64> {
    let (ab, ac, from_a) = (b - a, c - a, ray.origin - a);
    let h = ray.direction.cross(ac);
    let det = ab.dot(h);
    if det == 0.0 {
        return None;
    }
    let q = from_a.cross(ab);
    let (u, v) = (from_a.dot(h) / det, ray.direction.dot(q) / det);
    let distance = ac.dot(q) / det;
    // A little slack, so that a ray through the seam of two triangles hits at least one.
    (u >= -1e-9 && v >= -1e-9 && u + v <= 1.0 + 1e-9 && distance >= ray.nearest).then_some(distance)
}

struct Candidate {
    index: usize,
    /// Pixels from the pointer.
    gap: f64,
    point: DVec3,
}

/// The nearest candidate that no face hides.
fn first_visible(view: &View, targets: &[Target], mut candidates: Vec<Candidate>) -> Option<usize> {
    candidates.sort_by(|a, b| a.gap.total_cmp(&b.gap));
    let visible = |c: &&Candidate| {
        let Some(at) = view.project(c.point) else { return false };
        let ray = view.ray(at);
        // The faces that meet at the point are hit at about its distance; allow for half a pixel.
        let limit = (c.point - ray.origin).dot(ray.direction) - view.pixel_at(c.point) / 2.0;
        pick_face(&ray, targets).is_none_or(|(_, distance)| distance >= limit)
    };
    candidates.iter().find(visible).map(|c| c.index)
}

/// Position in `points`, which are in world space, of the one under the pointer. `targets` hide what is behind
/// them.
pub fn pick_vertex(view: &View, at: DVec2, points: &[DVec3], targets: &[Target]) -> Option<usize> {
    let near = |(index, &point): (usize, &DVec3)| {
        let gap = view.project(point)?.distance(at);
        (gap <= RADIUS).then_some(Candidate { index, gap, point })
    };
    first_visible(view, targets, points.iter().enumerate().filter_map(near).collect())
}

/// The same for edges, given by their ends.
pub fn pick_edge(view: &View, at: DVec2, edges: &[[DVec3; 2]], targets: &[Target]) -> Option<usize> {
    let near = |(index, &[a, b]): (usize, &[DVec3; 2])| {
        let (p, q) = (view.project(a)?, view.project(b)?);
        let along = q - p;
        let length = along.length_squared();
        let s = if length > 0.0 { ((at - p).dot(along) / length).clamp(0.0, 1.0) } else { 0.0 };
        let gap = (p + along * s).distance(at);
        // Halfway on the screen is not halfway in space when one end is further away.
        let (near, far) = (view.pixel_at(a), view.pixel_at(b));
        let s = s * near / (s * near + (1.0 - s) * far);
        (gap <= RADIUS).then_some(Candidate { index, gap, point: a.lerp(b, s) })
    };
    first_visible(view, targets, edges.iter().enumerate().filter_map(near).collect())
}
