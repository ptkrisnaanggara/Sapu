//! Runs `scene.frag` inside an egui page.

use crate::look::View;
use eframe::egui::{self, Rect};
use eframe::egui_glow::CallbackFn;
use eframe::glow::{self, HasContext as _};
use std::sync::Arc;

pub struct Scene {
    program: glow::Program,
    vertices: glow::VertexArray,
}

#[derive(Clone, Copy)]
pub struct Pose {
    pub view: View,
    pub time: f32,
    pub work: f32,
    pub turn: [f32; 2],
    pub grow: f32,
}

const VERTEX: &str = "out vec2 uv;
void main() {
    uv = vec2(gl_VertexID % 2, gl_VertexID / 2) * 2. - 1.;
    gl_Position = vec4(uv, 0., 1.);
}";

impl Scene {
    /// Fails on drivers without GLSL 3.30; callers then use the flat artwork.
    pub fn new(gl: &glow::Context) -> Result<Scene, String> {
        // SAFETY: plain OpenGL calls on the context that eframe made current for us.
        unsafe {
            let program = gl.create_program()?;
            let mut ok = Ok(());
            let shaders = [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, include_str!("scene.frag"))].map(|(kind, source)| {
                let s = gl.create_shader(kind);
                if let Ok(s) = s {
                    gl.shader_source(s, &format!("#version 330\n{source}"));
                    gl.compile_shader(s);
                    if !gl.get_shader_compile_status(s) {
                        ok = Err(gl.get_shader_info_log(s));
                    }
                    gl.attach_shader(program, s);
                }
                s
            });
            if ok.is_ok() {
                gl.link_program(program);
                if !gl.get_program_link_status(program) {
                    ok = Err(gl.get_program_info_log(program));
                }
            }
            shaders.into_iter().flatten().for_each(|s| gl.delete_shader(s));
            if let Err(e) = ok {
                gl.delete_program(program);
                return Err(e);
            }
            Ok(Scene { program, vertices: gl.create_vertex_array()? })
        }
    }

    fn draw(&self, gl: &glow::Context, pose: Pose, pixels: f32) {
        let a = pose.view.skin().accent;
        // SAFETY: as above; egui restores its own state after a callback.
        unsafe {
            gl.use_program(Some(self.program));
            let at = |name| gl.get_uniform_location(self.program, name);
            gl.uniform_1_i32(at("kind").as_ref(), pose.view as i32);
            gl.uniform_1_f32(at("time").as_ref(), pose.time);
            gl.uniform_1_f32(at("work").as_ref(), pose.work);
            gl.uniform_2_f32(at("turn").as_ref(), pose.turn[0], pose.turn[1]);
            gl.uniform_1_f32(at("grow").as_ref(), pose.grow.max(0.01));
            gl.uniform_1_f32(at("pixel").as_ref(), 2.0 / pixels.max(1.0));
            let c = |v: u8| v as f32 / 255.0;
            gl.uniform_3_f32(at("accent").as_ref(), c(a.r()), c(a.g()), c(a.b()));
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.bind_vertex_array(Some(self.vertices));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        }
    }

    pub fn shape(self: Arc<Self>, rect: Rect, pose: Pose) -> egui::PaintCallback {
        egui::PaintCallback {
            rect,
            callback: Arc::new(CallbackFn::new(move |info, painter| {
                self.draw(painter.gl(), pose, info.viewport_in_pixels().width_px as f32);
            })),
        }
    }
}
