use glam::{DVec2, DVec3};

use crate::measure::Bounds;

/// Tangent of half the vertical field of view in perspective.
const HALF_TAN: f64 = 0.315;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StandardView {
    Iso,
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
}

impl StandardView {
    pub const ALL: [Self; 7] =
        [Self::Iso, Self::Front, Self::Back, Self::Left, Self::Right, Self::Top, Self::Bottom];

    pub fn name(self) -> &'static str {
        match self {
            Self::Iso => "Isometric",
            Self::Front => "Front",
            Self::Back => "Back",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Top => "Top",
            Self::Bottom => "Bottom",
        }
    }

    fn yaw_pitch(self) -> (f64, f64) {
        match self {
            Self::Iso => (-60.0, 30.0),
            Self::Front => (-90.0, 0.0),
            Self::Back => (90.0, 0.0),
            Self::Left => (180.0, 0.0),
            Self::Right => (0.0, 0.0),
            Self::Top => (-90.0, 90.0),
            Self::Bottom => (-90.0, -90.0),
        }
    }
}

/// Turntable camera: a point to look at, two angles with Z always up, and how many millimetres fit in the
/// height of the view.
#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    pub target: DVec3,
    /// Direction from the target to the eye, in degrees.
    pub yaw: f64,
    pub pitch: f64,
    pub height: f64,
    pub perspective: bool,
}

impl Default for Camera {
    fn default() -> Self {
        let (yaw, pitch) = StandardView::Iso.yaw_pitch();
        Self { target: DVec3::ZERO, yaw, pitch, height: 60.0, perspective: false }
    }
}

impl Camera {
    /// Unit vectors to the right, up and toward the eye.
    pub fn axes(&self) -> [DVec3; 3] {
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        let (sp, cp) = self.pitch.to_radians().sin_cos();
        [DVec3::new(-sy, cy, 0.0), DVec3::new(-sp * cy, -sp * sy, cp), DVec3::new(cp * cy, cp * sy, sp)]
    }

    pub fn set_view(&mut self, view: StandardView) {
        (self.yaw, self.pitch) = view.yaw_pitch();
    }

    /// Turns by the given degrees while `pivot` stays where it is on the screen.
    pub fn orbit(&mut self, yaw: f64, pitch: f64, pivot: DVec3) {
        let offset = self.target - pivot;
        let seen = self.axes().map(|axis| axis.dot(offset));
        self.yaw = (self.yaw + yaw) % 360.0;
        self.pitch = (self.pitch + pitch).clamp(-90.0, 90.0);
        let [right, up, back] = self.axes();
        self.target = pivot + right * seen[0] + up * seen[1] + back * seen[2];
    }

    /// Moves the picture by fractions of the view height, right and up.
    pub fn pan(&mut self, right: f64, up: f64) {
        let axes = self.axes();
        self.target -= (axes[0] * right + axes[1] * up) * self.height;
    }

    /// Scales the visible height while the point under (x, y) stays put, both -1..1, right and up.
    pub fn zoom(&mut self, factor: f64, x: f64, y: f64, aspect: f64) {
        let height = (self.height * factor).clamp(1e-3, 1e7);
        let shift = (self.height - height) / 2.0;
        let axes = self.axes();
        self.target += axes[0] * (x * aspect * shift) + axes[1] * (y * shift);
        self.height = height;
    }

    pub fn fit(&mut self, bounds: &Bounds, aspect: f64) {
        self.target = bounds.centre();
        let size = bounds.size().length();
        let size = if size > 0.0 { size } else { 10.0 };
        self.height = (size * 1.3 / aspect.min(1.0)).clamp(1e-3, 1e7);
    }

    /// Distance from the eye to the target in perspective.
    fn distance(&self) -> f64 {
        self.height / 2.0 / HALF_TAN
    }

    /// Column-major matrix from millimetres relative to `origin` to clip space. Everything within `radius`
    /// of the target is between the near and far planes (in perspective, if in front of the eye).
    pub fn matrix(&self, origin: DVec3, radius: f64, aspect: f64) -> [f32; 16] {
        let offset = origin - self.target;
        // x, y and z along the eye axes, with the target at zero.
        let [x, y, z] = self.axes().map(|a| [a.x, a.y, a.z, a.dot(offset)]);
        let scale = 2.0 / self.height;
        let clip: [[f64; 4]; 4] = if self.perspective {
            let distance = self.distance();
            let near = (distance - radius).max(distance / 100.0);
            let far = distance + radius;
            let a = (far + near) / (far - near);
            let b = 2.0 * far * near / (far - near);
            [
                x.map(|v| v * scale / aspect * distance),
                y.map(|v| v * scale * distance),
                [-a * z[0], -a * z[1], -a * z[2], -a * z[3] + a * distance - b],
                [-z[0], -z[1], -z[2], distance - z[3]],
            ]
        } else {
            [
                x.map(|v| v * scale / aspect),
                y.map(|v| v * scale),
                z.map(|v| -v / radius),
                [0.0, 0.0, 0.0, 1.0],
            ]
        };
        std::array::from_fn(|i| clip[i % 4][i / 4] as f32)
    }
}

/// A line of sight.
#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub origin: DVec3,
    /// Of length 1, away from the viewer.
    pub direction: DVec3,
    /// Nothing nearer than this is visible.
    pub nearest: f64,
}

/// A camera together with the size of the picture, to go between pixels and space. Pixels count from the
/// top left.
#[derive(Clone, Copy, Debug)]
pub struct View<'a> {
    pub camera: &'a Camera,
    pub size: DVec2,
}

impl View<'_> {
    /// Pixels per millimetre at the depth of a point. None for points behind the eye.
    fn scale_at(&self, p: DVec3) -> Option<f64> {
        let scale = self.size.y / self.camera.height;
        if !self.camera.perspective {
            return Some(scale);
        }
        let distance = self.camera.distance();
        let depth = distance - self.camera.axes()[2].dot(p - self.camera.target);
        (depth > distance * 1e-3).then(|| scale * distance / depth)
    }

    pub fn project(&self, p: DVec3) -> Option<DVec2> {
        let scale = self.scale_at(p)?;
        let [right, up, _] = self.camera.axes();
        let offset = p - self.camera.target;
        Some(self.size / 2.0 + DVec2::new(right.dot(offset), -up.dot(offset)) * scale)
    }

    pub fn ray(&self, at: DVec2) -> Ray {
        let [right, up, back] = self.camera.axes();
        let from_middle = (at - self.size / 2.0) * (self.camera.height / self.size.y);
        let on_plane = self.camera.target + right * from_middle.x - up * from_middle.y;
        if self.camera.perspective {
            let eye = self.camera.target + back * self.camera.distance();
            Ray { origin: eye, direction: (on_plane - eye).normalize(), nearest: 0.0 }
        } else {
            Ray { origin: on_plane, direction: -back, nearest: f64::NEG_INFINITY }
        }
    }

    /// Millimetres per pixel at the depth of a point.
    pub fn pixel_at(&self, p: DVec3) -> f64 {
        1.0 / self.scale_at(p).unwrap_or(self.size.y / self.camera.height)
    }

    /// How far something at `pivot` moves when it follows the pointer by `by` pixels.
    pub fn move_in_view(&self, pivot: DVec3, by: DVec2) -> DVec3 {
        let [right, up, _] = self.camera.axes();
        (right * by.x - up * by.y) * self.pixel_at(pivot)
    }

    /// How far something at `pivot` moves along the unit vector `axis` to stay nearest to the pointer.
    pub fn move_on_axis(&self, pivot: DVec3, axis: DVec3, by: DVec2) -> f64 {
        let along_sight = |ray: &Ray| 1.0 - axis.dot(ray.direction).powi(2);
        match self.project(pivot).map(|p| self.ray(p + by)) {
            Some(ray) if along_sight(&ray) > 1e-3 => {
                let offset = pivot - ray.origin;
                let slope = axis.dot(ray.direction);
                (slope * ray.direction.dot(offset) - axis.dot(offset)) / along_sight(&ray)
            }
            // Looking along the axis: up on the screen is forward.
            _ => -by.y * self.pixel_at(pivot),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: DVec2 = DVec2::new(900.0, 600.0);

    fn cameras() -> [Camera; 2] {
        let c = Camera { target: DVec3::new(3.0, -4.0, 5.0), height: 80.0, ..Default::default() };
        [c.clone(), Camera { perspective: true, ..c }]
    }

    #[test]
    fn the_matrix_and_the_projection_agree() {
        for c in cameras() {
            let view = View { camera: &c, size: SIZE };
            let m = glam::Mat4::from_cols_array(&c.matrix(DVec3::ONE, 500.0, SIZE.x / SIZE.y));
            for p in [c.target, DVec3::new(10.0, 20.0, -5.0), DVec3::new(-15.0, 2.0, 30.0)] {
                let clip = m.project_point3((p - DVec3::ONE).as_vec3()).as_dvec3();
                let pixel = DVec2::new(1.0 + clip.x, 1.0 - clip.y) / 2.0 * SIZE;
                assert!(pixel.distance(view.project(p).expect("in front")) < 1e-2);
                assert!(clip.z.abs() < 1.0);
            }
        }
    }

    #[test]
    fn a_ray_goes_through_what_is_under_the_pixel() {
        for c in cameras() {
            let view = View { camera: &c, size: SIZE };
            let p = DVec3::new(10.0, 20.0, -5.0);
            let ray = view.ray(view.project(p).expect("in front"));
            assert!((p - ray.origin).cross(ray.direction).length() < 1e-9);
        }
    }

    #[test]
    fn moves_follow_the_pointer() {
        for c in cameras() {
            let view = View { camera: &c, size: SIZE };
            let pivot = DVec3::new(6.0, 1.0, 2.0);
            let from = view.project(pivot).expect("in front");
            let by = DVec2::new(40.0, -25.0);
            let free = view.project(pivot + view.move_in_view(pivot, by)).expect("in front");
            assert!(free.distance(from + by) < 1e-9);
            // A pointer that follows the axis exactly gives the exact distance.
            for axis in DVec3::AXES {
                let to = view.project(pivot + axis * 7.0).expect("in front");
                assert!((view.move_on_axis(pivot, axis, to - from) - 7.0).abs() < 1e-9);
            }
        }
        let mut top = Camera::default();
        top.set_view(StandardView::Top);
        let view = View { camera: &top, size: SIZE };
        assert!((view.move_on_axis(DVec3::ZERO, DVec3::Z, DVec2::new(0.0, -10.0)) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn orbit_and_zoom_keep_a_point_in_place() {
        let seen = |c: &Camera, p| View { camera: c, size: SIZE }.project(p).expect("in front");
        for mut c in cameras() {
            let pivot = DVec3::new(10.0, 2.0, -7.0);
            let before = seen(&c, pivot);
            c.orbit(33.0, 21.0, pivot);
            assert!(seen(&c, pivot).distance(before) < 1e-9);
        }
        let [mut c, _] = cameras();
        let at = DVec2::new(0.25, 0.75) * SIZE;
        let point = View { camera: &c, size: SIZE }.ray(at).origin;
        c.zoom(0.3, -0.5, -0.5, SIZE.x / SIZE.y);
        assert!(seen(&c, point).distance(at) < 1e-9);
    }
}
