use std::sync::Arc;

use egui::epaint::PaintCallback;
use egui::mutex::Mutex;
use egui::{Align2, EventFilter, FontId, Id, PointerButton, Pos2, Rect, Response, Sense, Ui};
use pmesh_core::camera::{Camera, View};
use pmesh_core::measure::Bounds;
use pmesh_core::{DVec2, DVec3};

use crate::display::{Display, Line, line};
use crate::render::{Renderer, Scene};
use crate::theme::Palette;

const DEGREES_PER_POINT: f64 = 0.4;
const EDGE_WIDTH: f32 = 1.5;
const POINT_SIZE: f32 = 7.0;

pub struct Viewport {
    pub camera: Camera,
    /// Bounds to bring into view at the next frame.
    pub fit: Option<Bounds>,
    /// Where the view was in the last frame.
    pub rect: Rect,
    pub renderer: Arc<Mutex<Renderer>>,
}

impl Default for Viewport {
    fn default() -> Self {
        Self { camera: Camera::default(), fit: None, rect: Rect::ZERO, renderer: Arc::default() }
    }
}

fn double(p: Pos2) -> DVec2 {
    DVec2::new(p.x.into(), p.y.into())
}

impl Viewport {
    /// The view holds the keyboard focus whenever nothing else does, which keeps Tab for the app.
    pub fn id() -> Id {
        Id::unique("viewport")
    }

    pub fn view(&self) -> View<'_> {
        View { camera: &self.camera, size: double(self.rect.size().to_pos2()) }
    }

    /// From a place in the window to pixels of the view.
    pub fn inside(&self, p: Pos2) -> DVec2 {
        double((p - self.rect.min).to_pos2())
    }

    /// Draws the view and turns it. Gives the place of a click that is not for the camera.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        display: &Arc<Display>,
        colours: &Palette,
        busy: bool,
    ) -> Option<Pos2> {
        let rect = ui.available_rect_before_wrap();
        self.rect = rect;
        let response = ui.interact(rect, Self::id(), Sense::click_and_drag());
        ui.memory_mut(|m| {
            // With Shift+Tab the focus goes on to the buttons; see the shortcuts.
            let filter =
                EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
            m.set_focus_lock_filter(Self::id(), filter);
        });
        if rect.width() < 1.0 || rect.height() < 1.0 {
            return None;
        }
        let aspect = f64::from(rect.aspect_ratio());
        self.navigate(ui, &response, display, aspect, busy);
        if let Some(bounds) = self.fit.take() {
            self.camera.fit(&bounds, aspect);
        }

        ui.painter().rect_filled(rect, 0.0, colours.background);
        let scene = self.scene(display, aspect, colours, ui.pixels_per_point());
        let renderer = self.renderer.clone();
        ui.painter().add(PaintCallback {
            rect,
            callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
                renderer.lock().draw(painter.gl(), &scene, &info.viewport_in_pixels());
            })),
        });
        self.triad(ui, colours);

        let for_camera = ui.input(|i| i.modifiers.alt);
        response.clicked().then(|| response.interact_pointer_pos()).flatten().filter(|_| !busy && !for_camera)
    }

    /// While a tool is active the plain left button belongs to it.
    fn navigate(&mut self, ui: &Ui, response: &Response, display: &Display, aspect: f64, busy: bool) {
        let rect = self.rect;
        let height = f64::from(rect.height());
        let pivot = display.origin;
        let camera = &mut self.camera;
        let to_view = |p: Pos2| {
            let v = (p - rect.center()) / (rect.size() / 2.0);
            (f64::from(v.x), -f64::from(v.y))
        };

        let touch = ui.input(|i| i.multi_touch()).filter(|t| rect.contains(t.center_pos));
        if let Some(touch) = touch.as_ref().filter(|_| !busy) {
            let (x, y) = to_view(touch.center_pos);
            camera.zoom(1.0 / f64::from(touch.zoom_delta), x, y, aspect);
            let d = touch.translation_delta;
            camera.pan(f64::from(d.x) / height, -f64::from(d.y) / height);
        } else if response.dragged() {
            let d = response.drag_delta();
            let (dx, dy) = (f64::from(d.x), f64::from(d.y));
            let modifiers = ui.input(|i| i.modifiers);
            if response.dragged_by(PointerButton::Primary) && busy && !modifiers.alt {
                // The tool follows the pointer itself.
            } else if modifiers.shift || response.dragged_by(PointerButton::Secondary) {
                camera.pan(dx / height, -dy / height);
            } else if modifiers.command {
                camera.zoom((dy / 200.0).exp(), 0.0, 0.0, aspect);
            } else {
                camera.orbit(-dx * DEGREES_PER_POINT, dy * DEGREES_PER_POINT, pivot);
            }
        }
        if touch.is_none()
            && response.contains_pointer()
            && let Some(pointer) = ui.input(|i| i.pointer.hover_pos())
        {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let factor = (-f64::from(scroll) / 300.0).exp() / f64::from(pinch);
            if factor != 1.0 {
                let (x, y) = to_view(pointer);
                camera.zoom(factor, x, y, aspect);
            }
        }
    }

    fn scene(&self, display: &Arc<Display>, aspect: f64, colours: &Palette, pixels_per_point: f32) -> Scene {
        let camera = &self.camera;
        let grid = Grid::new(camera, aspect);
        let size = display.bounds.map_or(0.0, |b| b.size().length());
        let radius = (display.origin.distance(camera.target) + size)
            .max(grid.origin.distance(camera.target) + grid.radius());
        let [right, up, back] = camera.axes();
        let light = right * 0.35 + up * 0.45 + back * 0.82;

        // The depth of two pixels at the target.
        let matrix = camera.matrix(camera.target, radius, aspect);
        let depth = |p: DVec3| {
            let row = |r: usize| (0..3).map(|k| f64::from(matrix[4 * k + r]) * p[k]).sum::<f64>();
            (row(2) + f64::from(matrix[14])) / (row(3) + f64::from(matrix[15]))
        };
        let two_pixels = 2.0 * camera.height / f64::from(self.rect.height());
        let lift = depth(DVec3::ZERO) - depth(back * two_pixels);
        Scene {
            display: display.clone(),
            matrix: camera.matrix(display.origin, radius, aspect),
            grid: grid.lines(colours),
            grid_matrix: camera.matrix(grid.origin, radius, aspect),
            light: light.as_vec3().to_array(),
            edge_width: EDGE_WIDTH * pixels_per_point,
            point_size: POINT_SIZE * pixels_per_point,
            lift: lift as f32,
        }
    }

    /// The small axis cross in the corner.
    fn triad(&self, ui: &Ui, colours: &Palette) {
        let centre = self.rect.left_bottom() + egui::vec2(38.0, -38.0);
        let [right, up, back] = self.camera.axes();
        let mut arms = [(0, "X"), (1, "Y"), (2, "Z")];
        // Arms that point away from the viewer are drawn first.
        arms.sort_by(|a, b| back[a.0].total_cmp(&back[b.0]));
        for (k, name) in arms {
            let colour = colours.axes[k];
            let arm = egui::vec2(right[k] as f32, -up[k] as f32) * 22.0;
            ui.painter().line_segment([centre, centre + arm], (2.0, colour));
            let font = FontId::proportional(11.0);
            ui.painter().text(centre + arm * 1.35, Align2::CENTER_CENTER, name, font, colour);
        }
    }
}

/// The ground grid around what is in view, with lines 1, 10, 100... mm apart.
struct Grid {
    step: f64,
    /// Number of lines on each side of the middle one.
    half: i32,
    /// On a grid crossing near the target; the lines are relative to it to stay exact in 32 bits.
    origin: DVec3,
}

impl Grid {
    fn new(camera: &Camera, aspect: f64) -> Self {
        let span = camera.height * aspect.max(1.0);
        let step = 10_f64.powf((span / 15.0).log10().ceil());
        let near = |x: f64| (x / step).round() * step;
        let half = (span / step).ceil() as i32;
        Self { step, half, origin: DVec3::new(near(camera.target.x), near(camera.target.y), 0.0) }
    }

    fn radius(&self) -> f64 {
        1.5 * self.step * f64::from(self.half)
    }

    fn lines(&self, colours: &Palette) -> Vec<Line> {
        let end = (f64::from(self.half) * self.step) as f32;
        let mut out = Vec::new();
        for i in -self.half..=self.half {
            let at = f64::from(i) * self.step;
            let colour = |origin: f64, axis: usize| {
                [if (origin + at).abs() < self.step / 2.0 { colours.axes[axis] } else { colours.grid }; 2]
            };
            let (along_y, along_x) = (colour(self.origin.x, 1), colour(self.origin.y, 0));
            let at = at as f32;
            out.push(line([at, -end, 0.0], [at, end, 0.0], along_y));
            out.push(line([-end, at, 0.0], [end, at, 0.0], along_x));
        }
        out
    }
}
