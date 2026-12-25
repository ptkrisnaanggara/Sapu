//! Runs `scene.frag` and `orb.frag` inside an egui page.

use eframe::egui::{self, Color32, Rect};
use eframe::egui_glow::CallbackFn;
use eframe::glow::{self, HasContext as _};
use std::collections::{HashMap, hash_map::Entry};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Numbered as in `scene.frag`; the last two are in `orb.frag`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Object { Broom, Bin, Shield, Bolt, Tiles, Folder, Bubbles, Cloud, Gauge, Chip, Copies, Envelope, Photos, Orb, Button }

#[derive(Clone, Copy)]
pub struct Pose {
    pub object: Object,
    pub accent: Color32,
    pub time: f32,
    pub work: f32,
    pub turn: [f32; 2],
    pub grow: f32,
    pub fade: f32,
}

/// Compiling takes a noticeable moment, longest without a graphics chip. So nothing is compiled before
/// the window shows, each object only when first needed, and never two in quick succession.
pub struct Scene {
    vertices: glow::VertexArray,
    programs: Mutex<(HashMap<Object, glow::Program>, Option<Instant>)>,
    broken: AtomicBool,
    /// An object was left out of the last frame because its turn to compile had not come.
    waiting: AtomicBool,
}

const VERTEX: &str = "out vec2 uv;
uniform vec4 part; // the visible part of the object, in uv units
void main() {
    vec2 corner = vec2(gl_VertexID % 2, gl_VertexID / 2);
    uv = mix(part.xy, part.zw, corner);
    gl_Position = vec4(corner * 2. - 1., 0., 1.);
}";

fn compile(gl: &glow::Context, object: Object) -> Result<glow::Program, String> {
    let source = if matches!(object, Object::Orb | Object::Button) { include_str!("orb.frag") } else { include_str!("scene.frag") };
    // SAFETY: plain OpenGL calls on the context that eframe made current for us.
    unsafe {
        let program = gl.create_program()?;
        let mut ok = Ok(());
        let shaders = [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, source)].map(|(kind, source)| {
            let s = gl.create_shader(kind);
            if let Ok(s) = s {
                gl.shader_source(s, &format!("#version 330\n#define KIND {}\n{source}", object as i32));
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
        ok.map(|_| program).inspect_err(|_| gl.delete_program(program))
    }
}

impl Scene {
    pub fn new(gl: &glow::Context) -> Option<Scene> {
        // SAFETY: as in `compile`.
        let vertices = unsafe { gl.create_vertex_array() }.ok()?;
        Some(Scene { vertices, programs: Default::default(), broken: AtomicBool::new(false), waiting: AtomicBool::new(false) })
    }

    /// False on drivers without GLSL 3.30; callers then use the flat artwork.
    pub fn works(&self) -> bool {
        !self.broken.load(Relaxed)
    }

    /// Whether another frame is needed to complete the picture. Resets the mark.
    pub fn take_waiting(&self) -> bool {
        self.waiting.swap(false, Relaxed)
    }

    fn draw(&self, gl: &glow::Context, pose: Pose, part: [f32; 4], pixels: f32) {
        let mut cache = self.programs.lock().unwrap();
        let (programs, last) = &mut *cache;
        let program = match programs.entry(pose.object) {
            Entry::Occupied(p) => *p.get(),
            Entry::Vacant(place) => {
                if !self.works() {
                    return;
                }
                if last.is_some_and(|t| t.elapsed() < Duration::from_millis(30)) {
                    self.waiting.store(true, Relaxed);
                    return;
                }
                let start = Instant::now();
                let result = compile(gl, pose.object);
                *last = Some(Instant::now());
                if std::env::var_os("SAPU_TOUR").is_some() {
                    eprintln!("3D {:?}: {} ms", pose.object, start.elapsed().as_millis());
                }
                match result {
                    Ok(p) => *place.insert(p),
                    Err(e) => {
                        eprintln!("3D: {e}");
                        self.broken.store(true, Relaxed);
                        return;
                    }
                }
            }
        };
        // SAFETY: as in `compile`; egui restores its own state after a callback.
        unsafe {
            gl.use_program(Some(program));
            let set = |name, v: f32| gl.uniform_1_f32(gl.get_uniform_location(program, name).as_ref(), v);
            set("time", pose.time);
            set("work", pose.work);
            set("grow", pose.grow.max(0.01));
            set("fade", pose.fade);
            set("pixel", 2.0 / pixels.max(1.0));
            gl.uniform_4_f32(gl.get_uniform_location(program, "part").as_ref(), part[0], part[1], part[2], part[3]);
            gl.uniform_2_f32(gl.get_uniform_location(program, "turn").as_ref(), pose.turn[0], pose.turn[1]);
            let c = |v: u8| v as f32 / 255.0;
            gl.uniform_3_f32(gl.get_uniform_location(program, "accent").as_ref(), c(pose.accent.r()), c(pose.accent.g()), c(pose.accent.b()));
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.bind_vertex_array(Some(self.vertices));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        }
    }

    /// The object filling `rect`, of which only the part inside `window` is drawn: a drawing area that
    /// reaches past the window would be cut to fit, squeezing the picture.
    pub fn shape(self: Arc<Self>, rect: Rect, window: Rect, pose: Pose) -> egui::Shape {
        let seen = rect.intersect(window);
        if !seen.is_positive() {
            return egui::Shape::Noop;
        }
        let (x, y) = (|v: f32| (v - rect.center().x) / rect.width() * 2.0, |v: f32| (rect.center().y - v) / rect.height() * 2.0);
        let part = [x(seen.left()), y(seen.bottom()), x(seen.right()), y(seen.top())];
        let whole = rect.width() / seen.width();
        egui::PaintCallback {
            rect: seen,
            callback: Arc::new(CallbackFn::new(move |info, painter| {
                self.draw(painter.gl(), pose, part, info.viewport_in_pixels().width_px as f32 * whole);
            })),
        }.into()
    }
}
