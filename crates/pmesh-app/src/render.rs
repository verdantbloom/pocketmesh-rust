//! Draws faces, edges, vertices and the ground grid with WebGL2.
#![expect(unsafe_code, reason = "every OpenGL call is marked unsafe by glow")]

use std::sync::Arc;

use bytemuck::Pod;
use glow::HasContext as _;

use crate::display::{Display, Line};

pub struct Scene {
    pub display: Arc<Display>,
    /// Column-major, for positions relative to the origin of the display.
    pub matrix: [f32; 16],
    pub grid: Vec<Line>,
    pub grid_matrix: [f32; 16],
    /// Direction toward the light.
    pub light: [f32; 3],
    /// Width of the edges and size of the vertices, in pixels of the screen.
    pub edge_width: f32,
    pub point_size: f32,
    /// How far edges and vertices are drawn toward the viewer, so that the faces they lie on do not hide
    /// them. In units of depth.
    pub lift: f32,
}

const FACE_VERTEX: &str = "#version 300 es
layout(location = 0) in vec3 position;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec3 colour;
uniform mat4 matrix;
out vec3 n;
out vec3 c;
void main() {
    n = normal;
    c = colour;
    gl_Position = matrix * vec4(position, 1.0);
}";
/// Faces seen from behind are darker, which shows holes and wrong winding.
const FACE_FRAGMENT: &str = "#version 300 es
precision mediump float;
uniform vec3 light;
in vec3 n;
in vec3 c;
out vec4 result;
void main() {
    vec3 m = normalize(n);
    float l = gl_FrontFacing ? 0.42 + 0.62 * max(dot(m, light), 0.0) : 0.3 + 0.2 * max(-dot(m, light), 0.0);
    result = vec4(min(c * l, 1.0), 1.0);
}";
/// Lines wider than one pixel are not portable, so each is a strip of two triangles as wide as asked.
const LINE_VERTEX: &str = "#version 300 es
layout(location = 0) in vec3 a;
layout(location = 1) in vec3 b;
layout(location = 2) in vec3 colour_a;
layout(location = 3) in vec3 colour_b;
uniform mat4 matrix;
uniform vec2 size;
uniform float width;
uniform float lift;
out vec3 c;
void main() {
    vec4 p = matrix * vec4(a, 1.0);
    vec4 q = matrix * vec4(b, 1.0);
    // Cut at the near plane: behind the eye, directions on the screen make no sense.
    float dp = p.z + p.w;
    float dq = q.z + q.w;
    if (dp < 0.0 && dq > 0.0) p = mix(p, q, dp / (dp - dq));
    else if (dq < 0.0 && dp > 0.0) q = mix(q, p, dq / (dq - dp));
    vec2 along = (q.xy / q.w - p.xy / p.w) * size;
    along = dot(along, along) > 0.0 ? normalize(along) : vec2(1.0, 0.0);
    bool end = gl_VertexID > 1;
    vec4 o = end ? q : p;
    c = end ? colour_b : colour_a;
    float side = (gl_VertexID & 1) == 0 ? 1.0 : -1.0;
    o.xy += vec2(-along.y, along.x) * side * width / size * o.w;
    o.z -= lift * o.w;
    gl_Position = o;
}";
const POINT_VERTEX: &str = "#version 300 es
layout(location = 0) in vec3 position;
layout(location = 1) in vec3 colour;
uniform mat4 matrix;
uniform float width;
uniform float lift;
out vec3 c;
void main() {
    c = colour;
    gl_Position = matrix * vec4(position, 1.0);
    gl_Position.z -= lift * gl_Position.w;
    gl_PointSize = width;
}";
const PLAIN_FRAGMENT: &str = "#version 300 es
precision mediump float;
in vec3 c;
out vec4 result;
void main() {
    result = vec4(c, 1.0);
}";

/// A list on the graphics card, of items that consist of groups of three floats.
struct Buffer {
    attributes: glow::VertexArray,
    data: glow::Buffer,
    count: i32,
}

impl Buffer {
    /// `per_instance` hands out one item for each copy drawn instead of one for each vertex.
    unsafe fn new(gl: &glow::Context, groups: u32, per_instance: bool) -> Result<Self, String> {
        unsafe {
            let attributes = gl.create_vertex_array()?;
            let data = gl.create_buffer()?;
            gl.bind_vertex_array(Some(attributes));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(data));
            for i in 0..groups {
                gl.enable_vertex_attrib_array(i);
                gl.vertex_attrib_pointer_f32(i, 3, glow::FLOAT, false, 12 * groups as i32, 12 * i as i32);
                gl.vertex_attrib_divisor(i, per_instance.into());
            }
            Ok(Self { attributes, data, count: 0 })
        }
    }

    unsafe fn fill<T: Pod>(&mut self, gl: &glow::Context, items: &[T]) {
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.data));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytemuck::cast_slice(items), glow::STATIC_DRAW);
        }
        self.count = items.len() as i32;
    }
}

struct Resources {
    face_program: glow::Program,
    line_program: glow::Program,
    point_program: glow::Program,
    corners: Buffer,
    lines: Buffer,
    points: Buffer,
    grid: Buffer,
    /// What is now in the first three buffers.
    loaded: Option<Arc<Display>>,
}

/// Creates its resources at the first draw and uploads a display only when it changes.
#[derive(Default)]
pub struct Renderer {
    resources: Option<Resources>,
    failed: bool,
    /// Read back the pixel in the middle of the view after each draw, for the self-test.
    pub probe: bool,
    pub pixel: Option<[u8; 4]>,
}

impl Renderer {
    pub fn draw(&mut self, gl: &glow::Context, scene: &Scene, area: &egui::epaint::ViewportInPixels) {
        if self.failed {
            return;
        }
        if self.resources.is_none() {
            match unsafe { Resources::new(gl) } {
                Ok(r) => self.resources = Some(r),
                Err(e) => {
                    self.failed = true;
                    log::error!("The 3D view could not start: {e}");
                }
            }
        }
        let Some(r) = &mut self.resources else { return };
        unsafe {
            r.draw(gl, scene, [area.width_px as f32, area.height_px as f32]);
            if self.probe {
                let mut pixel = [0; 4];
                gl.read_pixels(
                    area.left_px + area.width_px / 2,
                    area.from_bottom_px + area.height_px / 2,
                    1,
                    1,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelPackData::Slice(Some(&mut pixel)),
                );
                self.pixel = Some(pixel);
            }
        }
    }
}

unsafe fn program(gl: &glow::Context, vertex: &str, fragment: &str) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program()?;
        for (kind, source) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, source);
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader);
        }
        gl.link_program(program);
        if gl.get_program_link_status(program) { Ok(program) } else { Err(gl.get_program_info_log(program)) }
    }
}

impl Resources {
    unsafe fn new(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            Ok(Self {
                face_program: program(gl, FACE_VERTEX, FACE_FRAGMENT)?,
                line_program: program(gl, LINE_VERTEX, PLAIN_FRAGMENT)?,
                point_program: program(gl, POINT_VERTEX, PLAIN_FRAGMENT)?,
                corners: Buffer::new(gl, 3, false)?,
                lines: Buffer::new(gl, 4, true)?,
                points: Buffer::new(gl, 2, false)?,
                grid: Buffer::new(gl, 4, true)?,
                loaded: None,
            })
        }
    }

    unsafe fn draw(&mut self, gl: &glow::Context, scene: &Scene, size: [f32; 2]) {
        unsafe {
            let display = &scene.display;
            if !self.loaded.as_ref().is_some_and(|l| Arc::ptr_eq(l, display)) {
                self.corners.fill(gl, &display.corners);
                self.lines.fill(gl, &display.lines);
                self.points.fill(gl, &display.points);
                self.loaded = Some(display.clone());
            }
            self.grid.fill(gl, &scene.grid);

            // egui has already limited drawing, and so this clear, to the area of the view.
            gl.depth_mask(true);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);
            gl.front_face(glow::CCW);

            let start = |program, matrix: &[f32; 16], width: f32, lift: f32| {
                gl.use_program(Some(program));
                let at = |name| gl.get_uniform_location(program, name);
                gl.uniform_matrix_4_f32_slice(at("matrix").as_ref(), false, matrix);
                gl.uniform_2_f32_slice(at("size").as_ref(), &size);
                gl.uniform_1_f32(at("width").as_ref(), width);
                gl.uniform_1_f32(at("lift").as_ref(), lift);
                gl.uniform_3_f32_slice(at("light").as_ref(), &scene.light);
            };
            let lines = |buffer: &Buffer| {
                gl.bind_vertex_array(Some(buffer.attributes));
                gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, buffer.count);
            };

            start(self.face_program, &scene.matrix, 0.0, 0.0);
            gl.enable(glow::POLYGON_OFFSET_FILL);
            gl.polygon_offset(1.0, 1.0);
            gl.bind_vertex_array(Some(self.corners.attributes));
            gl.draw_arrays(glow::TRIANGLES, 0, self.corners.count);
            gl.disable(glow::POLYGON_OFFSET_FILL);

            start(self.line_program, &scene.grid_matrix, 1.0, 0.0);
            lines(&self.grid);
            start(self.line_program, &scene.matrix, scene.edge_width, scene.lift);
            lines(&self.lines);

            // A little nearer than the edges, which they cover.
            start(self.point_program, &scene.matrix, scene.point_size, 2.0 * scene.lift);
            gl.bind_vertex_array(Some(self.points.attributes));
            gl.draw_arrays(glow::POINTS, 0, self.points.count);

            // egui restores everything it uses itself, which does not include the depth test.
            gl.disable(glow::DEPTH_TEST);
            gl.bind_vertex_array(None);
        }
    }
}
