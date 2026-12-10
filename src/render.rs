//! Draws the 3D view with OpenGL (WebGL 2 in the browser), inside the
//! egui window. Plain flat shading: each face is lit by its angle to the
//! camera, so edges and flat faces read clearly. Nothing fancy.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use glow::HasContext;

use crate::mesh::Mesh;

/// One mesh to draw this frame.
pub struct Item {
    /// Names this exact mesh: a changed mesh gets a new id, so the GPU
    /// copy is uploaded again.
    pub id: u64,
    pub mesh: Arc<Mesh>,
    /// RGBA, 0..1. Alpha below 1 draws it see-through.
    pub color: [f32; 4],
    /// Where it's drawn: identity, or a move in progress.
    pub model: Mat4,
}

/// A straight line, for the grid, the bed and measurements.
#[derive(Clone, Copy)]
pub struct Line {
    pub a: Vec3,
    pub b: Vec3,
    pub color: [f32; 4],
    /// Drawn over everything, not hidden behind objects.
    pub on_top: bool,
}

/// Everything to draw in one frame.
pub struct Frame {
    pub view: Mat4,
    pub projection: Mat4,
    pub background: [f32; 3],
    pub items: Vec<Item>,
    pub lines: Vec<Line>,
}

struct GpuMesh {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    count: i32,
}

pub struct Renderer {
    program: glow::Program,
    u_mvp: Option<glow::UniformLocation>,
    u_view: Option<glow::UniformLocation>,
    u_color: Option<glow::UniformLocation>,
    u_lit: Option<glow::UniformLocation>,
    meshes: HashMap<u64, GpuMesh>,
    view: Mat4,
    projection: Mat4,
    line_vao: glow::VertexArray,
    line_vbo: glow::Buffer,
}

const VERTEX: &str = r#"
in vec3 a_pos;
uniform mat4 u_mvp;
uniform mat4 u_view;
out vec3 v_view;
void main() {
    v_view = (u_view * vec4(a_pos, 1.0)).xyz;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"#;

const FRAGMENT: &str = r#"
in vec3 v_view;
uniform vec4 u_color;
uniform int u_lit;
out vec4 o_color;
void main() {
    if (u_lit == 1) {
        // The face's direction, from how the position changes across it.
        vec3 n = normalize(cross(dFdx(v_view), dFdy(v_view)));
        if (dot(n, v_view) > 0.0) n = -n;
        vec3 light = normalize(vec3(-0.35, 0.55, 1.0));
        float d = max(dot(n, light), 0.0);
        float shade = 0.32 + 0.68 * d;
        o_color = vec4(u_color.rgb * shade, u_color.a);
    } else {
        o_color = u_color;
    }
}
"#;

impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Renderer, String> {
        let version = egui_glow::ShaderVersion::get(gl);
        if !version.is_new_shader_interface() {
            return Err(format!(
                "This computer's graphics are too old ({version:?}); tres-diez needs OpenGL 3 or WebGL 2."
            ));
        }
        let header = format!(
            "{}precision highp float;\nprecision highp int;\n",
            version.version_declaration()
        );
        unsafe {
            let program = gl.create_program()?;
            let mut shaders = Vec::new();
            for (kind, src) in [
                (glow::VERTEX_SHADER, VERTEX),
                (glow::FRAGMENT_SHADER, FRAGMENT),
            ] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, &format!("{header}{src}"));
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(format!(
                        "The 3D view's shader didn't compile: {}",
                        gl.get_shader_info_log(shader)
                    ));
                }
                gl.attach_shader(program, shader);
                shaders.push(shader);
            }
            gl.bind_attrib_location(program, 0, "a_pos");
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(format!(
                    "The 3D view's shader didn't link: {}",
                    gl.get_program_info_log(program)
                ));
            }
            for s in shaders {
                gl.detach_shader(program, s);
                gl.delete_shader(s);
            }
            let line_vao = gl.create_vertex_array()?;
            let line_vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(line_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(line_vbo));
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 12, 0);
            gl.bind_vertex_array(None);
            Ok(Renderer {
                u_mvp: gl.get_uniform_location(program, "u_mvp"),
                u_view: gl.get_uniform_location(program, "u_view"),
                u_color: gl.get_uniform_location(program, "u_color"),
                u_lit: gl.get_uniform_location(program, "u_lit"),
                program,
                meshes: HashMap::new(),
                view: Mat4::IDENTITY,
                projection: Mat4::IDENTITY,
                line_vao,
                line_vbo,
            })
        }
    }

    fn upload(gl: &glow::Context, mesh: &Mesh) -> Result<GpuMesh, String> {
        unsafe {
            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            let ebo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let floats: Vec<f32> = mesh.positions.iter().flat_map(|p| p.to_array()).collect();
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(&floats), glow::STATIC_DRAW);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 12, 0);
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            let indices: Vec<u32> = mesh.triangles.iter().flatten().copied().collect();
            gl.buffer_data_u8_slice(
                glow::ELEMENT_ARRAY_BUFFER,
                as_bytes(&indices),
                glow::STATIC_DRAW,
            );
            gl.bind_vertex_array(None);
            Ok(GpuMesh {
                vao,
                vbo,
                ebo,
                count: indices.len() as i32,
            })
        }
    }

    fn free(gl: &glow::Context, m: GpuMesh) {
        unsafe {
            gl.delete_vertex_array(m.vao);
            gl.delete_buffer(m.vbo);
            gl.delete_buffer(m.ebo);
        }
    }

    pub fn paint(&mut self, gl: &glow::Context, frame: &Frame) {
        // Keep GPU copies of what's still in the scene, upload what's new
        // or changed, and free the rest.
        let wanted: HashSet<u64> = frame.items.iter().map(|i| i.id).collect();
        let stale: Vec<u64> = self
            .meshes
            .keys()
            .filter(|id| !wanted.contains(id))
            .copied()
            .collect();
        for id in stale {
            if let Some(m) = self.meshes.remove(&id) {
                Self::free(gl, m);
            }
        }
        for item in &frame.items {
            if let std::collections::hash_map::Entry::Vacant(slot) = self.meshes.entry(item.id) {
                if let Ok(m) = Self::upload(gl, &item.mesh) {
                    slot.insert(m);
                }
            }
        }

        let mvp = frame.projection * frame.view;
        self.view = frame.view;
        self.projection = frame.projection;
        unsafe {
            let [r, g, b] = frame.background;
            gl.clear_color(r, g, b, 1.0);
            gl.clear_depth_f32(1.0);
            // egui leaves the scissor on the 3D view, so this only clears it.
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);
            gl.disable(glow::CULL_FACE);
            gl.use_program(Some(self.program));
            gl.uniform_matrix_4_f32_slice(self.u_mvp.as_ref(), false, &mvp.to_cols_array());
            gl.uniform_matrix_4_f32_slice(self.u_view.as_ref(), false, &frame.view.to_cols_array());

            // Solid things first, then the grid, then see-through ones, so
            // what's behind glass still shows.
            gl.disable(glow::BLEND);
            gl.uniform_1_i32(self.u_lit.as_ref(), 1);
            // Push faces back a hair, so lines on them stay visible.
            gl.enable(glow::POLYGON_OFFSET_FILL);
            gl.polygon_offset(1.0, 1.0);
            for item in frame.items.iter().filter(|i| i.color[3] >= 1.0) {
                self.draw_mesh(gl, item);
            }
            gl.disable(glow::POLYGON_OFFSET_FILL);

            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            gl.uniform_1_i32(self.u_lit.as_ref(), 0);
            self.draw_lines(gl, frame.lines.iter().filter(|l| !l.on_top));

            gl.uniform_1_i32(self.u_lit.as_ref(), 1);
            gl.depth_mask(false);
            for item in frame.items.iter().filter(|i| i.color[3] < 1.0) {
                self.draw_mesh(gl, item);
            }
            gl.depth_mask(true);

            gl.disable(glow::DEPTH_TEST);
            gl.uniform_1_i32(self.u_lit.as_ref(), 0);
            self.draw_lines(gl, frame.lines.iter().filter(|l| l.on_top));

            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }

    unsafe fn draw_mesh(&self, gl: &glow::Context, item: &Item) {
        let Some(m) = self.meshes.get(&item.id) else {
            return;
        };
        let view = self.view * item.model;
        let mvp = self.projection * view;
        unsafe {
            gl.uniform_matrix_4_f32_slice(self.u_mvp.as_ref(), false, &mvp.to_cols_array());
            gl.uniform_matrix_4_f32_slice(self.u_view.as_ref(), false, &view.to_cols_array());
            gl.uniform_4_f32_slice(self.u_color.as_ref(), &item.color);
            gl.bind_vertex_array(Some(m.vao));
            gl.draw_elements(glow::TRIANGLES, m.count, glow::UNSIGNED_INT, 0);
        }
    }

    unsafe fn draw_lines<'a>(&self, gl: &glow::Context, lines: impl Iterator<Item = &'a Line>) {
        // One draw per colour.
        let mut by_color: Vec<([f32; 4], Vec<f32>)> = Vec::new();
        for l in lines {
            let slot = match by_color.iter().position(|(c, _)| *c == l.color) {
                Some(i) => i,
                None => {
                    by_color.push((l.color, Vec::new()));
                    by_color.len() - 1
                }
            };
            by_color[slot].1.extend(l.a.to_array());
            by_color[slot].1.extend(l.b.to_array());
        }
        let mvp = self.projection * self.view;
        unsafe {
            gl.uniform_matrix_4_f32_slice(self.u_mvp.as_ref(), false, &mvp.to_cols_array());
            gl.bind_vertex_array(Some(self.line_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.line_vbo));
            for (color, points) in by_color {
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(&points), glow::STREAM_DRAW);
                gl.uniform_4_f32_slice(self.u_color.as_ref(), &color);
                gl.draw_arrays(glow::LINES, 0, points.len() as i32 / 3);
            }
        }
    }

    pub fn destroy(&mut self, gl: &glow::Context) {
        for (_, m) in self.meshes.drain() {
            Self::free(gl, m);
        }
        unsafe {
            gl.delete_program(self.program);
            gl.delete_vertex_array(self.line_vao);
            gl.delete_buffer(self.line_vbo);
        }
    }
}

fn as_bytes<T: Copy>(data: &[T]) -> &[u8] {
    // f32 and u32 have no padding, so their bytes are just the values.
    unsafe { std::slice::from_raw_parts(data.as_ptr().cast(), std::mem::size_of_val(data)) }
}
