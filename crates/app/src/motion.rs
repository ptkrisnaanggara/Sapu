//! Timing for everything that moves. Movement stops when the user is away, the window is in the
//! background, or macOS is set to reduce motion, so an idle Sapu costs next to nothing.

use crate::look::View;
use crate::scene::{Object, Pose, Scene};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2, vec2};
use std::sync::Arc;
use std::time::Duration;

/// While something is being used or entering, and otherwise.
const SMOOTH: Duration = Duration::from_millis(16);
const FRAME: Duration = Duration::from_millis(33);
const AWAY: f64 = 10.0;
const PARTY: f32 = 2.2;

/// What drawing code needs to know this frame; kept in egui's memory.
#[derive(Clone, Default)]
pub struct Stage {
    pub scene: Option<Arc<Scene>>,
    /// Seconds of animation. Runs faster during jobs and stands still while idle.
    pub clock: f32,
    /// Seconds since the section, respectively the page inside it, appeared.
    pub section: f32,
    pub page: f32,
    pub work: f32,
    pub still: bool,
    /// Some 3D object is still missing from the picture.
    pub incomplete: bool,
}

impl Stage {
    pub fn get(ctx: &egui::Context) -> Stage {
        ctx.data(|d| d.get_temp(egui::Id::unique("panggung"))).unwrap_or_default()
    }

    /// 0 to 1, `delay` seconds after the page appeared.
    pub fn enter(&self, delay: f32) -> f32 {
        if self.still { 1.0 } else { ease((self.page - delay) / 0.38) }
    }

    /// Whether 3D objects can be drawn.
    pub fn solid(&self) -> bool {
        self.scene.as_ref().is_some_and(|s| s.works())
    }

    fn pose(&self, ui: &egui::Ui, view: View, object: Object, at: Pos2) -> Pose {
        let ctx = ui.ctx();
        // Neighbouring objects should not sway in step.
        let clock = self.clock + object as u8 as f32 * 1.7;
        let sway = if self.still { Vec2::ZERO } else { vec2((clock * 0.55).sin() * 0.28, (clock * 0.8).cos() * 0.06) };
        let pointer = ctx.input(|i| i.pointer.hover_pos()).filter(|_| !self.still).map_or(Vec2::ZERO, |p| (p - at) / 420.0);
        let follow = |slot: &str, v: f32| ctx.animate_value_with_time(egui::Id::unique(("ikut", slot, object as u8)), v.clamp(-1.0, 1.0), 0.35);
        // Some objects read best from slightly above or from the side.
        let (side, above) = match object {
            Object::Folder | Object::Bin => (0.0, 0.26),
            Object::Tiles | Object::Bubbles => (0.0, 0.2),
            Object::Copies | Object::Photos => (0.35, 0.16),
            Object::Envelope => (0.3, 0.18),
            _ => (0.0, 0.08),
        };
        let grow = if self.still { 1.0 } else { 1.0 - (-6.5 * self.section).exp() * (8.0 * self.section).cos() };
        Pose {
            object,
            accent: view.skin().accent,
            time: clock,
            work: self.work,
            turn: [side + follow("x", pointer.x) * 0.55 + sway.x, above + follow("y", pointer.y) * 0.3 + sway.y],
            grow,
            fade: ui.opacity(),
        }
    }
}

/// Repeatable pseudo-random number in 0..1; neighbouring seeds give unrelated values.
fn scatter(seed: u32) -> f32 {
    let mut x = seed.wrapping_add(0x9e37_79b9);
    x = (x ^ (x >> 16)).wrapping_mul(0x85eb_ca6b);
    x = (x ^ (x >> 13)).wrapping_mul(0xc2b2_ae35);
    (x ^ (x >> 16)) as f32 / u32::MAX as f32
}

fn ease(t: f32) -> f32 {
    let t = 1.0 - t.clamp(0.0, 1.0);
    1.0 - t * t * t
}

pub struct Motion {
    stage: Stage,
    section: (Option<View>, f64),
    page: (u64, f64),
    active: f64,
    party: Option<f64>,
}

impl Motion {
    pub fn new(scene: Option<Arc<Scene>>) -> Motion {
        let still = cfg!(target_os = "macos")
            && std::process::Command::new("/usr/bin/defaults").args(["read", "com.apple.universalaccess", "reduceMotion"])
                .output().is_ok_and(|o| o.stdout.starts_with(b"1"));
        Motion { stage: Stage { scene, still, ..Default::default() }, section: (None, 0.0), page: (0, 0.0), active: 0.0, party: None }
    }

    pub fn celebrate(&mut self, ctx: &egui::Context) {
        if !self.stage.still {
            self.party = Some(ctx.input(|i| i.time));
        }
    }

    /// Call at the start of each frame. `page` identifies the content on screen.
    pub fn frame(&mut self, ctx: &egui::Context, view: View, page: u64, working: bool) {
        let (now, dt, busy_hands, focused) = ctx.input(|i| (i.time, i.stable_dt.min(0.05), !i.events.is_empty(), i.viewport().focused != Some(false)));
        if self.section.0 != Some(view) {
            self.section = (Some(view), now);
        }
        if self.page.0 != page {
            self.page = (page, now);
        }
        if busy_hands || working || self.active == 0.0 {
            self.active = now;
        }
        let s = &mut self.stage;
        // Painting happens after this function, so the mark tells about the previous frame. Without a
        // repaint here, an object could stay missing once the animation rests.
        s.incomplete = s.scene.as_ref().is_some_and(|s| s.take_waiting());
        if s.incomplete || self.page.1 == now {
            ctx.request_repaint_after(FRAME);
        }
        (s.section, s.page) = ((now - self.section.1) as f32, (now - self.page.1) as f32);
        s.work = ctx.animate_bool_with_time(egui::Id::unique("bekerja"), working, 0.5);
        let entering = !s.still && (s.section < 1.2 || s.page < 1.2);
        let moving = !s.still && focused && now - self.active < AWAY;
        if moving || entering || working {
            s.clock += dt * if s.still { 0.0 } else { 1.0 + 2.2 * s.work };
            ctx.request_repaint_after(if entering || now - self.active < 1.5 && !working { SMOOTH } else { FRAME });
        }
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("panggung"), s.clone()));
    }

    /// Confetti thrown up from the main button.
    pub fn confetti(&mut self, ctx: &egui::Context, from: Pos2) {
        let Some(start) = self.party else { return };
        let t = (ctx.input(|i| i.time) - start) as f32;
        if t > PARTY {
            self.party = None;
            return;
        }
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("konfeti")));
        const COLORS: [Color32; 5] = [
            Color32::from_rgb(255, 214, 130), Color32::from_rgb(158, 240, 196), Color32::from_rgb(244, 150, 220),
            Color32::from_rgb(150, 190, 255), Color32::WHITE,
        ];
        for i in 0..90u32 {
            let r = |k: u32| scatter(i * 8 + k);
            let speed = vec2((r(1) - 0.5) * 760.0, -420.0 - 460.0 * r(2));
            let drag = (1.0 - (-1.5 * t).exp()) / 1.5;
            let at = from + speed * drag + vec2(0.0, 300.0 * t * t);
            let fade = (1.0 - t / PARTY).clamp(0.0, 1.0);
            let half = vec2(4.5 * (t * (5.0 + 6.0 * r(3)) + i as f32).cos(), 3.0 + 2.0 * r(4));
            let spin = egui::emath::Rot2::from_angle(t * 4.0 * (r(5) - 0.5) + i as f32);
            let corners = [vec2(-half.x, -half.y), vec2(half.x, -half.y), half, vec2(-half.x, half.y)].map(|c| at + spin * c);
            p.add(egui::Shape::convex_polygon(corners.to_vec(), COLORS[i as usize % 5].gamma_multiply(fade), egui::Stroke::NONE));
        }
        ctx.request_repaint();
    }
}

/// Draws an object in a section's colours; does nothing when 3D is unavailable.
pub fn object(ui: &egui::Ui, view: View, object: Object, rect: Rect) {
    let s = Stage::get(ui.ctx());
    let Some(scene) = s.scene.clone().filter(|s| s.works()) else { return };
    let bob = if s.still { 0.0 } else { (s.clock * 1.1 + object as u8 as f32).sin() * rect.height() * 0.012 };
    let rect = rect.translate(vec2(0.0, bob));
    ui.painter().add(scene.shape(rect, ui.ctx().content_rect(), s.pose(ui, view, object, rect.center())));
}

/// Glass bubble or domed button of radius `r`. `size` below 1 presses it in. False when 3D is unavailable.
pub fn orb(ui: &egui::Ui, object: Object, c: Pos2, r: f32, accent: Color32, hot: f32, size: f32) -> bool {
    let s = Stage::get(ui.ctx());
    let Some(scene) = s.scene.clone().filter(|s| s.works()) else { return false };
    // The light follows the pointer a little, and otherwise wanders slowly.
    let ctx = ui.ctx();
    let pointer = ctx.input(|i| i.pointer.hover_pos()).filter(|_| !s.still).map_or(Vec2::ZERO, |p| (p - c) / 500.0);
    let follow = |slot: &str, v: f32| ctx.animate_value_with_time(egui::Id::unique(("cahaya", slot)), v.clamp(-1.0, 1.0), 0.3);
    let light = vec2(follow("x", pointer.x), follow("y", pointer.y));
    let wander = if s.still { Vec2::ZERO } else { vec2((s.clock * 0.5 + c.x).sin(), (s.clock * 0.37 + c.y).cos()) * 0.16 };
    let pose = Pose { object, accent, time: s.clock, work: hot, turn: [wander.x - light.x * 0.5, wander.y + light.y * 0.5], grow: size, fade: ui.opacity() };
    ui.painter().add(scene.shape(Rect::from_center_size(c, Vec2::splat(r * 3.0)), ctx.content_rect(), pose));
    true
}

#[cfg(test)]
mod tests {
    use super::scatter;

    #[test]
    fn confetti_directions_and_speeds_are_unrelated() {
        let (x, y): (Vec<f32>, Vec<f32>) = (0..90).map(|i| (scatter(i * 8 + 1) - 0.5, scatter(i * 8 + 2) - 0.5)).unzip();
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
        let correlation = dot(&x, &y) / (dot(&x, &x) * dot(&y, &y)).sqrt();
        assert!(correlation.abs() < 0.3, "{correlation}");
    }
}
