//! Visual language: one gradient, accent and icon per section, glass cards, and a round main button.

use crate::motion::{self, Stage};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Layout, Margin, Mesh, Painter, Pos2,
    Rect, Response, RichText, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2,
};
use std::f32::consts::TAU;

pub const PANEL: Color32 = Color32::from_rgb(38, 32, 62);
pub const GOOD: Color32 = Color32::from_rgb(158, 240, 196);
pub const WARN: Color32 = Color32::from_rgb(255, 214, 130);
pub const BAD: Color32 = Color32::from_rgb(255, 178, 172);
const SOFT: Color32 = Color32::from_rgb(214, 212, 232);

pub fn glass(alpha: u8) -> Color32 {
    Color32::from_white_alpha(alpha)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View { Care, Cleanup, Protection, Performance, Apps, Clutter, Lens, Cloud, Status }

pub struct Skin {
    pub top: Color32,
    pub bottom: Color32,
    /// Dark enough for white text.
    pub accent: Color32,
}

impl View {
    pub fn skin(self) -> Skin {
        let (t, b, a) = match self {
            View::Care => ([112, 44, 150], [30, 20, 78], [190, 48, 148]),
            View::Cleanup => ([22, 104, 84], [12, 36, 58], [16, 128, 92]),
            View::Protection => ([150, 42, 88], [44, 16, 62], [204, 46, 88]),
            View::Performance => ([156, 66, 34], [58, 18, 52], [186, 80, 20]),
            View::Apps => ([36, 84, 178], [22, 20, 78], [44, 102, 222]),
            View::Clutter => ([14, 106, 124], [16, 34, 78], [10, 122, 142]),
            View::Lens => ([88, 58, 182], [28, 18, 80], [122, 78, 226]),
            View::Cloud => ([36, 102, 162], [18, 38, 82], [24, 114, 184]),
            View::Status => ([62, 84, 118], [20, 26, 50], [70, 100, 150]),
        };
        let c = |v: [u8; 3]| Color32::from_rgb(v[0], v[1], v[2]);
        Skin { top: c(t), bottom: c(b), accent: c(a) }
    }
}

pub trait Bold {
    fn bold(self) -> RichText;
}
impl Bold for RichText {
    fn bold(self) -> RichText {
        self.family(bold_family())
    }
}

pub fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn theme(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (name, data) in [
        ("inter", &include_bytes!("../assets/Inter-Regular.ttf")[..]),
        ("inter-bold", &include_bytes!("../assets/Inter-SemiBold.ttf")[..]),
    ] {
        fonts.font_data.insert(name.into(), FontData::from_static(data).into());
    }
    let with = |first: &str| [vec![first.to_owned()], fallback.clone()].concat();
    fonts.families.insert(FontFamily::Proportional, with("inter"));
    fonts.families.insert(bold_family(), with("inter-bold"));
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles = [(Small, 12.0), (Body, 14.0), (Button, 13.5), (Heading, 25.0), (Monospace, 13.0)]
            .map(|(t, size)| (t, FontId::proportional(size))).into();
        s.spacing.item_spacing = vec2(8.0, 7.0);
        s.spacing.button_padding = vec2(13.0, 6.0);
        s.spacing.interact_size.y = 26.0;
        s.spacing.icon_width = 18.0;
        let v = &mut s.visuals;
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, glass(40));
        v.extreme_bg_color = Color32::from_black_alpha(70);
        v.override_text_color = Some(Color32::WHITE);
        v.selection.bg_fill = Color32::from_rgb(120, 90, 210);
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.hyperlink_color = Color32::WHITE;
        v.disabled_alpha = 0.6;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(8);
            w.fg_stroke = Stroke::new(1.8, Color32::WHITE);
        }
        v.widgets.inactive.weak_bg_fill = glass(30);
        v.widgets.inactive.bg_fill = glass(34);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, glass(70));
        v.widgets.hovered.weak_bg_fill = glass(58);
        v.widgets.hovered.bg_fill = glass(64);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, glass(170));
        v.widgets.active.weak_bg_fill = glass(80);
        v.widgets.active.bg_fill = glass(90);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, glass(36));
    });
}

pub fn muted(s: impl Into<String>) -> RichText {
    RichText::new(s).color(SOFT).size(12.5)
}

/// Emphasised rectangular button for choices inside cards and dialogs.
pub fn primary(ui: &mut Ui, enabled: bool, text: &str) -> bool {
    let text = RichText::new(text).color(Color32::from_rgb(40, 28, 74)).bold();
    ui.add_enabled(enabled, egui::Button::new(text).fill(Color32::from_rgb(244, 241, 255))).clicked()
}

pub fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::new().fill(glass(20)).stroke(Stroke::new(1.0, glass(26))).corner_radius(13).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

/// A row with flexible content on the left and fixed content on the right.
pub fn row(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            right(ui);
            ui.with_layout(Layout::left_to_right(Align::Center).with_main_wrap(false), |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                left(ui);
            });
        });
    });
}

pub fn header(ui: &mut Ui, title: &str, detail: &str) {
    ui.label(RichText::new(title).size(25.0).bold());
    ui.label(muted(detail));
    ui.add_space(8.0);
}

/// Header with the section's object, for pages that show content straight away.
pub fn header_with_object(ui: &mut Ui, view: View, title: &str, detail: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(96.0), Sense::hover());
        motion::object(ui, view, r.expand(12.0));
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.add_space(22.0);
            header(ui, title, detail);
        });
    });
}

/// Segmented control.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, all: &[(T, &str)]) {
    Frame::new().fill(Color32::from_black_alpha(50)).corner_radius(11).inner_margin(4).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (t, name) in all {
                let on = *current == *t;
                let text = RichText::new(*name).color(if on { Color32::WHITE } else { SOFT });
                let b = egui::Button::new(text).fill(if on { glass(52) } else { Color32::TRANSPARENT }).stroke(Stroke::NONE);
                if ui.add(b).clicked() {
                    *current = *t;
                }
            }
        });
    });
    ui.add_space(8.0);
}

pub fn meter(ui: &mut Ui, title: &str, value: String, detail: String, fraction: f32) {
    card(ui, |ui| {
        row(ui, |ui| { ui.label(title); }, |ui| { ui.label(RichText::new(value).size(17.0).bold()); });
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
        ui.painter().rect_filled(r, 3.5, glass(36));
        let mut f = r;
        f.set_width(r.width() * fraction.clamp(0.0, 1.0));
        ui.painter().rect_filled(f, 3.5, if fraction > 0.9 { BAD } else { GOOD });
        ui.label(muted(detail));
    });
}

fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t)
}

/// Diagonal gradient with a soft light in the upper middle. Colours glide when the section changes.
pub fn background(ctx: &egui::Context, p: &Painter, rect: Rect, skin: &Skin) {
    let ease = |slot: usize, c: Color32| {
        let ch = |i: usize| ctx.animate_value_with_time(egui::Id::unique(("latar", slot, i)), c[i] as f32, 0.35) as u8;
        Color32::from_rgb(ch(0), ch(1), ch(2))
    };
    let (top, bottom) = (ease(0, skin.top), ease(1, skin.bottom));
    let mut m = Mesh::default();
    for (pos, t) in [(rect.left_top(), 0.0), (rect.right_top(), 0.45), (rect.left_bottom(), 0.7), (rect.right_bottom(), 1.0)] {
        m.colored_vertex(pos, blend(top, bottom, t));
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    p.add(m);
    glow(p, pos2(rect.left() + rect.width() * 0.6, rect.top() + rect.height() * 0.32), rect.width() * 0.42, blend(top, Color32::WHITE, 0.35).gamma_multiply(0.32));
}

/// Light that fades to nothing at `radius`.
fn glow(p: &Painter, c: Pos2, radius: f32, color: Color32) {
    disc(p, c, c, radius, color, Color32::TRANSPARENT);
}

/// Circle shaded from `inner` at `focus` to `outer` at the rim.
fn disc(p: &Painter, c: Pos2, focus: Pos2, radius: f32, inner: Color32, outer: Color32) {
    const N: u32 = 72;
    const RINGS: u32 = 6;
    let mut m = Mesh::default();
    m.colored_vertex(focus, inner);
    for ring in 1..=RINGS {
        let t = ring as f32 / RINGS as f32;
        let mid = focus + (c - focus) * t;
        // Smoothstep, or the falloff shows as visible bands.
        let color = blend(inner, outer, t * t * (3.0 - 2.0 * t));
        for i in 0..N {
            m.colored_vertex(mid + Vec2::angled(TAU * i as f32 / N as f32) * radius * t, color);
        }
    }
    for i in 0..N {
        let j = (i + 1) % N;
        m.add_triangle(0, 1 + i, 1 + j);
        for ring in 1..RINGS {
            let (a, b) = (1 + (ring - 1) * N, 1 + ring * N);
            m.add_triangle(a + i, b + i, b + j);
            m.add_triangle(a + i, b + j, a + j);
        }
    }
    p.add(m);
}

fn arc(c: Pos2, r: f32, from: f32, to: f32) -> Vec<Pos2> {
    (0..=48).map(|i| c + Vec2::angled(from + (to - from) * i as f32 / 48.0) * r).collect()
}

/// The section's 3D object on a pool of light, or the flat emblem where 3D is unavailable.
fn emblem(ui: &Ui, view: View, c: Pos2, r: f32, spin: Option<f32>) {
    if Stage::get(ui.ctx()).scene.is_none() {
        return orb(ui, view, c, r, spin);
    }
    let (p, a) = (ui.painter(), view.skin().accent);
    glow(p, c, r * 2.5, blend(a, Color32::WHITE, 0.15).gamma_multiply(0.7));
    if let Some(t) = spin {
        for (k, from, len, alpha) in [(1.78, t * 1.9, 1.3, 170), (1.78, t * 1.9 + 3.1, 0.6, 90), (1.96, -t * 1.2, 0.8, 80)] {
            p.add(Shape::line(arc(c, r * k, from, from + len), Stroke::new(2.5, glass(alpha))));
        }
    }
    motion::object(ui, view, Rect::from_center_size(c, Vec2::splat(r * 4.3)));
}

/// Glossy sphere carrying the section's icon. `spin` turns the rings while working.
fn orb(ui: &Ui, view: View, c: Pos2, r: f32, spin: Option<f32>) {
    let (p, a) = (ui.painter(), view.skin().accent);
    glow(p, c, r * 2.3, a.gamma_multiply(0.75));
    for (k, alpha) in [(1.32, 46), (1.62, 24)] {
        p.circle_stroke(c, r * k, Stroke::new(1.0, glass(alpha)));
    }
    let t = spin.unwrap_or(0.6);
    p.add(Shape::line(arc(c, r * 1.32, t * 2.2, t * 2.2 + 1.5), Stroke::new(3.0, glass(if spin.is_some() { 230 } else { 90 }))));
    p.add(Shape::line(arc(c, r * 1.62, -t * 1.3, -t * 1.3 + 0.7), Stroke::new(2.0, glass(if spin.is_some() { 150 } else { 60 }))));
    p.circle_filled(c + Vec2::angled(-t * 1.3 + 0.7) * r * 1.62, 4.0, glass(200));

    glow(p, c + vec2(0.0, r * 0.95), r * 0.9, Color32::from_black_alpha(90));
    disc(p, c, c - vec2(r * 0.34, r * 0.42), r, blend(a, Color32::WHITE, 0.55), blend(a, Color32::BLACK, 0.28));
    p.circle_stroke(c, r, Stroke::new(2.0, blend(a, Color32::WHITE, 0.4)));
    icon(p, view, c + vec2(0.0, r * 0.03), r * 0.5, Color32::from_black_alpha(50), r * 0.085);
    icon(p, view, c, r * 0.5, Color32::WHITE, r * 0.075);
}

/// Full-page introduction or progress display.
pub fn hero(ui: &mut Ui, view: View, title: &str, detail: &str, spin: Option<f32>) {
    let space = ui.available_height();
    let r = (space * 0.19).clamp(44.0, 96.0);
    ui.vertical_centered(|ui| {
        ui.add_space((space * 0.5 - r * 2.2 - 20.0).max(4.0));
        let (area, _) = ui.allocate_exact_size(vec2(r * 3.4, r * 3.4), Sense::hover());
        emblem(ui, view, area.center(), r, spin);
        ui.add_space(8.0);
        ui.label(RichText::new(title).size(30.0).bold());
        ui.scope(|ui| {
            ui.set_max_width(480.0);
            ui.label(RichText::new(detail).size(14.5).color(SOFT));
        });
    });
}

/// The one main action of a page.
pub fn round_button(ui: &mut Ui, c: Pos2, view: View, label: &str, sub: &str, enabled: bool, spin: Option<f32>) -> Response {
    const R: f32 = 45.0;
    let rect = Rect::from_center_size(c, Vec2::splat(R * 2.0));
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, ui.scope_id().with("utama"), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let hot = ui.ctx().animate_bool(resp.id, enabled && (resp.hovered() || resp.has_focus()));
    let (p, a) = (ui.painter(), view.skin().accent);
    let fade = if enabled { 1.0 } else { 0.55 };
    glow(p, c, R * (1.75 + 0.25 * hot), blend(a, Color32::WHITE, 0.25).gamma_multiply((0.65 + 0.3 * hot) * fade));
    let r = R - if resp.is_pointer_button_down_on() { 3.0 } else { 0.0 };
    disc(p, c, c - vec2(0.0, r * 0.5), r, blend(a, Color32::WHITE, 0.12 * fade).gamma_multiply(fade), a.gamma_multiply(fade));
    p.circle_stroke(c, r, Stroke::new(1.5 + hot, glass((130.0 + 110.0 * hot) as u8)));
    let stage = Stage::get(ui.ctx());
    if enabled && spin.is_none() && !stage.still {
        for k in 0..2 {
            let t = (stage.clock * 0.4 + k as f32 * 0.5).fract();
            p.circle_stroke(c, r + 22.0 * t, Stroke::new(1.5, glass((70.0 * (1.0 - t)) as u8)));
        }
    }
    if let Some(t) = spin {
        p.circle_stroke(c, r + 7.0, Stroke::new(3.0, glass(40)));
        p.add(Shape::line(arc(c, r + 7.0, t * 4.0, t * 4.0 + 1.9), Stroke::new(3.0, Color32::WHITE)));
    }
    let color = if enabled { Color32::WHITE } else { SOFT };
    let up = if sub.is_empty() { 0.0 } else { 7.0 };
    p.text(c - vec2(0.0, up), egui::Align2::CENTER_CENTER, label, FontId::new(14.5, bold_family()), color);
    if !sub.is_empty() {
        p.text(c + vec2(0.0, 11.0), egui::Align2::CENTER_CENTER, sub, FontId::proportional(11.5), color);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Sidebar entry with icon.
pub fn nav_item(ui: &mut Ui, view: View, name: &str, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
    let hot = resp.hovered() || resp.has_focus();
    if on || hot {
        ui.painter().rect_filled(rect, 9.0, glass(if on { 44 } else { 20 }));
    }
    let color = if on || hot { Color32::WHITE } else { SOFT };
    icon(ui.painter(), view, pos2(rect.left() + 22.0, rect.center().y), 8.0, color, 1.5);
    let family = if on { bold_family() } else { FontFamily::Proportional };
    ui.painter().text(pos2(rect.left() + 42.0, rect.center().y), egui::Align2::LEFT_CENTER, name, FontId::new(13.5, family), color);
    resp.clicked()
}

/// Line icons on a -1..1 grid, original to Sapu.
pub fn icon(p: &Painter, view: View, c: Pos2, half: f32, color: Color32, width: f32) {
    let at = |x: f32, y: f32| c + vec2(x, y) * half;
    let stroke = Stroke::new(width, color);
    let open = |pts: &[(f32, f32)]| { p.add(Shape::line(pts.iter().map(|q| at(q.0, q.1)).collect(), stroke)); };
    let closed = |pts: &[(f32, f32)]| { p.add(Shape::closed_line(pts.iter().map(|q| at(q.0, q.1)).collect(), stroke)); };
    let boxed = |x0: f32, y0: f32, x1: f32, y1: f32| { p.rect_stroke(Rect::from_min_max(at(x0, y0), at(x1, y1)), half * 0.16, stroke, egui::StrokeKind::Middle); };
    match view {
        View::Care => {
            open(&[(0.95, -0.95), (0.2, -0.2)]);
            closed(&[(-0.08, -0.42), (0.42, 0.08), (0.12, 0.92), (-0.92, -0.12)]);
            open(&[(-0.42, 0.38), (-0.08, 0.02)]);
            open(&[(-0.85, 0.62), (-0.85, 0.98)]);
            open(&[(-1.03, 0.8), (-0.67, 0.8)]);
        }
        View::Cleanup => {
            open(&[(-0.85, -0.58), (0.85, -0.58)]);
            open(&[(-0.32, -0.62), (-0.32, -0.92), (0.32, -0.92), (0.32, -0.62)]);
            open(&[(-0.66, -0.55), (-0.54, 0.92), (0.54, 0.92), (0.66, -0.55)]);
            open(&[(-0.2, -0.18), (-0.16, 0.52)]);
            open(&[(0.2, -0.18), (0.16, 0.52)]);
        }
        View::Protection => {
            closed(&[(0.0, -1.0), (0.8, -0.68), (0.76, 0.1), (0.46, 0.62), (0.0, 0.98), (-0.46, 0.62), (-0.76, 0.1), (-0.8, -0.68)]);
            open(&[(-0.34, 0.0), (-0.08, 0.28), (0.38, -0.28)]);
        }
        View::Performance => closed(&[(0.18, -1.0), (-0.66, 0.16), (-0.06, 0.16), (-0.18, 1.0), (0.66, -0.2), (0.06, -0.2)]),
        View::Apps => {
            for (x, y) in [(-0.85, -0.85), (0.13, -0.85), (-0.85, 0.13), (0.13, 0.13)] {
                boxed(x, y, x + 0.72, y + 0.72);
            }
        }
        View::Clutter => {
            closed(&[(-0.95, -0.68), (-0.28, -0.68), (-0.06, -0.42), (0.95, -0.42), (0.95, 0.76), (-0.95, 0.76)]);
            open(&[(-0.95, -0.1), (0.95, -0.1)]);
        }
        View::Lens => {
            boxed(-0.9, -0.9, 0.9, 0.9);
            open(&[(0.1, -0.9), (0.1, 0.9)]);
            open(&[(0.1, 0.05), (0.9, 0.05)]);
            open(&[(0.5, 0.05), (0.5, 0.9)]);
        }
        View::Cloud => {
            let mut pts = arc(at(-0.52, 0.22), half * 0.42, TAU * 0.25, TAU * 0.68);
            pts.extend(arc(at(-0.04, -0.14), half * 0.52, TAU * 0.56, TAU * 0.93));
            pts.extend(arc(at(0.56, 0.24), half * 0.4, TAU * 0.76, TAU * 1.25));
            p.add(Shape::closed_line(pts, stroke));
        }
        View::Status => open(&[(-1.0, 0.1), (-0.5, 0.1), (-0.22, -0.72), (0.2, 0.78), (0.46, 0.1), (1.0, 0.1)]),
    }
}
