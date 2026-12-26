//! Visual language after macOS 27: sidebar and toolbar reach the window edges, coloured sidebar icons, one
//! corner radius, and glass with a dark edge and a bright rim. Each section keeps its own gradient and accent.

use crate::motion::{self, Stage};
use crate::scene::Object;
use sapu_core::lang::t;
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Layout, Margin, Mesh, Painter, Pos2,
    Rect, Response, RichText, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2,
};
use std::f32::consts::TAU;

pub const PANEL: Color32 = Color32::from_rgb(38, 32, 62);
pub const GOOD: Color32 = Color32::from_rgb(158, 240, 196);
pub const WARN: Color32 = Color32::from_rgb(255, 214, 130);
pub const BAD: Color32 = Color32::from_rgb(255, 178, 172);
const SOFT: Color32 = Color32::from_rgb(218, 216, 234);
const RADIUS: u8 = 12;

/// Bubbles in the disk map: deep enough for white text.
pub const MAP: [Color32; 6] = [
    Color32::from_rgb(134, 88, 240), Color32::from_rgb(44, 124, 236), Color32::from_rgb(220, 70, 156),
    Color32::from_rgb(12, 152, 160), Color32::from_rgb(232, 116, 44), Color32::from_rgb(40, 160, 96),
];

/// Tells the parts of a whole apart, in bars and beside their names.
pub const HUES: [Color32; 6] = [
    Color32::from_rgb(116, 200, 255), Color32::from_rgb(255, 176, 122), Color32::from_rgb(142, 232, 176),
    Color32::from_rgb(246, 152, 214), Color32::from_rgb(255, 220, 122), Color32::from_rgb(186, 166, 255),
];

pub fn glass(alpha: u8) -> Color32 {
    Color32::from_white_alpha(alpha)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View { Care, Cleanup, Protection, Performance, Apps, Clutter, Lens, Cloud, Status, Settings, About }

pub struct Skin {
    pub top: Color32,
    pub bottom: Color32,
    /// Dark enough for white text.
    pub accent: Color32,
}

impl View {
    pub fn skin(self) -> Skin {
        let (top, bottom, a) = match self {
            View::Care => ([112, 44, 150], [30, 20, 78], [190, 48, 148]),
            View::Cleanup => ([22, 104, 84], [12, 36, 58], [16, 128, 92]),
            View::Protection => ([150, 42, 88], [44, 16, 62], [204, 46, 88]),
            View::Performance => ([156, 66, 34], [58, 18, 52], [186, 80, 20]),
            View::Apps => ([36, 84, 178], [22, 20, 78], [44, 102, 222]),
            View::Clutter => ([14, 106, 124], [16, 34, 78], [10, 122, 142]),
            View::Lens => ([88, 58, 182], [28, 18, 80], [122, 78, 226]),
            View::Cloud => ([36, 102, 162], [18, 38, 82], [24, 114, 184]),
            View::Status => ([62, 84, 118], [20, 26, 50], [70, 100, 150]),
            View::Settings => ([52, 70, 126], [20, 22, 58], [84, 96, 184]),
            View::About => ([84, 50, 146], [26, 18, 74], [176, 62, 166]),
        };
        let c = |v: [u8; 3]| Color32::from_rgb(v[0], v[1], v[2]);
        Skin { top: c(top), bottom: c(bottom), accent: c(a) }
    }

    pub fn name(self) -> &'static str {
        match self {
            View::Care => t("Perawatan Cerdas", "Smart Care"),
            View::Cleanup => t("Pembersihan", "Cleanup"),
            View::Protection => t("Perlindungan", "Protection"),
            View::Performance => t("Performa", "Performance"),
            View::Apps => t("Aplikasi", "Applications"),
            View::Clutter => t("Berkas Saya", "My Files"),
            View::Lens => t("Peta Disk", "Disk Map"),
            View::Cloud => "Cloud",
            View::Status => t("Kondisi Mac", "Mac Status"),
            View::Settings => t("Pengaturan", "Settings"),
            View::About => t("Tentang Sapu", "About Sapu"),
        }
    }

    pub fn object(self) -> Object {
        match self {
            View::Care | View::About => Object::Broom,
            View::Cleanup => Object::Bin,
            View::Protection => Object::Shield,
            View::Performance => Object::Bolt,
            View::Apps => Object::Tiles,
            View::Clutter => Object::Folder,
            View::Lens => Object::Bubbles,
            View::Cloud => Object::Cloud,
            View::Status => Object::Gauge,
            View::Settings => Object::Chip,
        }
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
        s.spacing.interact_size.y = 28.0;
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

/// Glass slab: shadow below, dark outer edge, bright rim, and light caught by the top edge.
fn slab(rect: Rect, light: u8) -> Shape {
    let corner = CornerRadius::same(RADIUS);
    let (l, r) = (rect.left() + RADIUS as f32, rect.right() - RADIUS as f32);
    let mut shine = Mesh::default();
    for (x, a) in [(l, 0), (l + (r - l) * 0.3, 170), (r, 0)] {
        shine.colored_vertex(pos2(x, rect.top() + 0.5), glass(a));
        shine.colored_vertex(pos2(x, rect.top() + 2.0), glass(a / 4));
    }
    for k in [0, 2] {
        shine.add_triangle(k, k + 1, k + 2);
        shine.add_triangle(k + 1, k + 2, k + 3);
    }
    // Lighter towards the top, as if lit from above.
    let upper = rect.with_max_y(rect.top() + (rect.height() * 0.5).min(70.0));
    let mut sheen = Mesh::default();
    let soft = 60.0f32.min((r - l) / 2.0);
    for (x, a) in [(l, 0), (l + soft, 18), (r - soft, 18), (r, 0)] {
        sheen.colored_vertex(pos2(x, upper.top() + 1.0), glass(a));
        sheen.colored_vertex(pos2(x, upper.bottom()), Color32::TRANSPARENT);
    }
    for k in [0, 2, 4] {
        sheen.add_triangle(k, k + 1, k + 2);
        sheen.add_triangle(k + 1, k + 2, k + 3);
    }
    Shape::Vec(vec![
        egui::Shadow { offset: [0, 7], blur: 20, spread: 0, color: Color32::from_black_alpha(62) }.as_shape(rect, corner).into(),
        Shape::rect_filled(rect, corner, glass(light)),
        Shape::mesh(sheen),
        Shape::rect_stroke(rect, corner, Stroke::new(1.0, Color32::from_black_alpha(70)), egui::StrokeKind::Outside),
        Shape::rect_stroke(rect, corner, Stroke::new(1.0, glass(42)), egui::StrokeKind::Inside),
        Shape::mesh(shine),
    ])
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_of(ui, Margin::symmetric(16, 12), add).0
}

/// A card whose whole surface reacts to the pointer; returns its area too.
pub fn card_of<R>(ui: &mut Ui, margin: Margin, add: impl FnOnce(&mut Ui) -> R) -> (R, Rect) {
    let below = ui.painter().add(Shape::Noop);
    let out = Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    let rect = out.response.rect;
    let hot = ui.ctx().animate_bool(out.response.id.with("kartu"), ui.rect_contains_pointer(rect));
    ui.painter().set(below, slab(rect, 30 + (14.0 * hot) as u8));
    (out.inner, rect)
}

/// Text cut off with an ellipsis so it never leaves `width`.
pub fn fitted(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    ui.painter().layout_job(job)
}

pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    Frame::new().fill(color.gamma_multiply(0.18)).corner_radius(7).inner_margin(Margin::symmetric(8, 2)).show(ui, |ui| {
        ui.label(RichText::new(text).color(color).size(11.5));
    });
}

/// Coloured square with a white section icon, as in the sidebar.
pub fn chip(p: &Painter, view: View, c: Pos2, side: f32) {
    let a = view.skin().accent;
    let rect = Rect::from_center_size(c, Vec2::splat(side));
    let round = side * 0.27;
    p.rect_filled(rect.translate(vec2(0.0, 1.5)), round, Color32::from_black_alpha(60));
    p.rect_filled(rect, round, a);
    p.rect_filled(rect.with_max_y(rect.center().y), CornerRadius { sw: 0, se: 0, ..CornerRadius::same(round as u8) }, glass(26));
    p.rect_stroke(rect, round, Stroke::new(1.0, glass(70)), egui::StrokeKind::Inside);
    icon(p, view, c, side * 0.27, Color32::WHITE, side * 0.058);
}

/// Rounded tile with the first letter, for apps without a readable icon.
pub fn letter(p: &Painter, name: &str, c: Pos2, side: f32) {
    let hue = MAP[name.bytes().map(usize::from).sum::<usize>() % MAP.len()];
    let rect = Rect::from_center_size(c, Vec2::splat(side));
    p.rect_filled(rect.translate(vec2(0.0, 1.5)), side * 0.24, Color32::from_black_alpha(60));
    p.rect_filled(rect, side * 0.24, blend(hue, Color32::BLACK, 0.12));
    p.rect_stroke(rect, side * 0.24, Stroke::new(1.0, glass(80)), egui::StrokeKind::Inside);
    let first = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    p.text(c, egui::Align2::CENTER_CENTER, first, FontId::new(side * 0.46, bold_family()), Color32::WHITE);
}

/// Small document or folder.
pub fn file_glyph(ui: &mut Ui, folder: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(18.0, 20.0), Sense::hover());
    let (p, c) = (ui.painter(), r.center());
    if folder {
        let body = Rect::from_center_size(c + vec2(0.0, 1.0), vec2(17.0, 12.0));
        p.rect_filled(Rect::from_min_size(body.min - vec2(0.0, 2.5), vec2(8.0, 6.0)), 2.0, HUES[0].gamma_multiply(0.75));
        p.rect_filled(body, 2.5, HUES[0]);
    } else {
        let body = Rect::from_center_size(c, vec2(13.0, 16.0));
        p.rect_filled(body, 2.5, Color32::from_rgb(236, 234, 246));
        for y in [-3.0, 0.5, 4.0] {
            p.hline(body.left() + 3.0..=body.right() - 3.0, c.y + y, Stroke::new(1.2, Color32::from_rgb(150, 144, 178)));
        }
    }
}

/// Proportions of a whole in one bar.
pub fn share_bar(ui: &mut Ui, parts: &[u64], height: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let total = parts.iter().sum::<u64>().max(1) as f32;
    let grown = Stage::get(ui.ctx()).enter(0.1);
    ui.painter().rect_filled(r, height / 2.0, Color32::from_black_alpha(60));
    let mut x = r.left();
    for (i, s) in parts.iter().enumerate() {
        let w = (*s as f32 / total * r.width() * grown).max(0.0);
        let part = Rect::from_min_size(pos2(x, r.top()), vec2((w - 2.0).max(0.0), height));
        if part.width() > 0.5 {
            ui.painter().rect_filled(part, (height / 2.0).min(part.width() / 2.0), HUES[i % HUES.len()]);
        }
        x += w;
    }
}

pub fn bar(ui: &mut Ui, fraction: f32, color: Color32, height: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let f = fraction.clamp(0.0, 1.0) * Stage::get(ui.ctx()).enter(0.1);
    ui.painter().rect_filled(r, height / 2.0, Color32::from_black_alpha(60));
    ui.painter().rect_filled(r.with_max_x(r.left() + (r.width() * f).max(height)), height / 2.0, color);
}

/// Ring gauge with its value in the middle.
pub fn ring(p: &Painter, c: Pos2, r: f32, width: f32, fraction: f32, color: Color32, text: &str) {
    p.circle_stroke(c, r, Stroke::new(width, Color32::from_black_alpha(80)));
    p.circle_stroke(c, r, Stroke::new(width, glass(26)));
    let f = fraction.clamp(0.0, 1.0);
    let color = if f > 0.9 { BAD } else { color };
    if f > 0.005 {
        let (from, to) = (-TAU / 4.0, -TAU / 4.0 + TAU * f);
        p.add(Shape::line(arc(c, r, from, to), Stroke::new(width, color)));
        for a in [from, to] {
            p.circle_filled(c + Vec2::angled(a) * r, width / 2.0, color);
        }
    }
    p.text(c, egui::Align2::CENTER_CENTER, text, FontId::new(r * 0.52, bold_family()), Color32::WHITE);
}

/// CPU, RAM and disk at the foot of the sidebar.
pub fn gauges(ui: &mut Ui, values: [(&str, f32, Color32); 3], caption: &str) -> bool {
    let ((), rect) = card_of(ui, Margin { left: 6, right: 6, top: 12, bottom: 10 }, |ui| {
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
        for (i, (name, f, color)) in values.into_iter().enumerate() {
            let c = pos2(area.left() + area.width() * (i as f32 + 0.5) / 3.0, area.top() + 23.0);
            let f = ui.ctx().animate_value_with_time(ui.scope_id().with(("cincin", i)), f, 0.6);
            ring(ui.painter(), c, 20.0, 5.0, f, color, &format!("{:.0}%", f * 100.0));
            ui.painter().text(pos2(c.x, area.bottom()), egui::Align2::CENTER_BOTTOM, name, FontId::proportional(11.5), SOFT);
        }
        ui.vertical_centered(|ui| ui.label(muted(caption)));
    });
    let resp = ui.interact(rect, ui.scope_id().with("ukuran"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, View::Status.name()));
    resp.clicked()
}

/// Speaker, crossed out while muted.
pub fn speaker(ui: &mut Ui, on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(32.0, 28.0), Sense::click());
    let name = t("Efek suara", "Sound effects");
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, name));
    let (p, c) = (ui.painter(), r.center() - vec2(3.0, 0.0));
    if resp.hovered() || resp.has_focus() {
        p.rect_filled(r, 8.0, glass(34));
    }
    let color = if on { Color32::WHITE } else { SOFT };
    p.add(Shape::convex_polygon(vec![c + vec2(-7.0, -2.6), c + vec2(-3.5, -2.6), c + vec2(1.0, -6.5), c + vec2(1.0, 6.5), c + vec2(-3.5, 2.6), c + vec2(-7.0, 2.6)], color, Stroke::NONE));
    let s = Stroke::new(1.6, color);
    if on {
        p.add(Shape::line(arc(c, 5.0, -0.8, 0.8), s));
        p.add(Shape::line(arc(c, 9.0, -0.8, 0.8), s));
    } else {
        p.line_segment([c + vec2(4.5, -3.5), c + vec2(11.0, 3.5)], s);
        p.line_segment([c + vec2(4.5, 3.5), c + vec2(11.0, -3.5)], s);
    }
    resp.on_hover_text(name).clicked()
}

/// Small borderless button that shows a file in Finder.
pub fn reveal_button(ui: &mut Ui) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(26.0, 22.0), Sense::click());
    let name = t("Tampilkan di Finder", "Show in Finder");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let hot = resp.hovered() || resp.has_focus();
    if hot {
        ui.painter().rect_filled(r, 7.0, glass(44));
    }
    let (c, s) = (r.center() - vec2(1.0, 1.0), Stroke::new(1.6, if hot { Color32::WHITE } else { SOFT }));
    ui.painter().circle_stroke(c, 4.8, s);
    ui.painter().line_segment([c + vec2(3.5, 3.5), c + vec2(7.0, 7.0)], s);
    resp.on_hover_text(name).clicked()
}

/// Stop sign that keeps a file out of every clean from now on.
pub fn except_button(ui: &mut Ui) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(26.0, 22.0), Sense::click());
    let name = t("Jangan pernah sentuh ini", "Never touch this");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let hot = resp.hovered() || resp.has_focus();
    if hot {
        ui.painter().rect_filled(r, 7.0, glass(44));
    }
    let (c, s) = (r.center(), Stroke::new(1.6, if hot { Color32::WHITE } else { SOFT }));
    ui.painter().circle_stroke(c, 6.2, s);
    ui.painter().line_segment([c - vec2(4.3, 4.3), c + vec2(4.3, 4.3)], s);
    resp.on_hover_text(name).clicked()
}

/// Arrow that turns down when open.
pub fn chevron(ui: &mut Ui, open: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(14.0, 18.0), Sense::hover());
    let turn = egui::emath::Rot2::from_angle(open * TAU / 4.0);
    let pts = [vec2(-2.2, -4.5), vec2(2.4, 0.0), vec2(-2.2, 4.5)].map(|v| r.center() + turn * v);
    ui.painter().add(Shape::line(pts.to_vec(), Stroke::new(1.8, SOFT)));
}

/// Glass bubble for the disk map.
pub fn sphere(ui: &Ui, c: Pos2, r: f32, color: Color32, hot: f32) {
    if motion::orb(ui, Object::Orb, c, r, color, hot, 1.0) {
        return;
    }
    let p = ui.painter();
    glow(p, c + vec2(0.0, r * 0.16), r * 1.16, Color32::from_black_alpha(110));
    disc(p, c, c - vec2(r * 0.34, r * 0.42), r, blend(color, Color32::WHITE, 0.42 + 0.14 * hot), blend(color, Color32::BLACK, 0.42 - 0.16 * hot));
    p.circle_stroke(c, r, Stroke::new(1.0 + 1.5 * hot, blend(color, Color32::WHITE, 0.45).gamma_multiply(0.8)));
}

/// A row with flexible content on the left and fixed content on the right.
pub fn row(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let height = ui.spacing().interact_size.y;
    row_of(ui, height, left, right);
}

/// A row whose content is centred on the given height.
pub fn row_of(ui: &mut Ui, height: f32, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), height), Layout::right_to_left(Align::Center), |ui| {
        right(ui);
        ui.with_layout(Layout::left_to_right(Align::Center).with_main_wrap(false), |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            left(ui);
        });
    });
}

/// Two centred lines beside a picture. A plain vertical layout would start at the top of the row.
pub fn two_lines(ui: &mut Ui, first: impl FnOnce(&mut Ui), second: RichText) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 38.0), Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.spacing_mut().interact_size.y = 20.0;
        first(ui);
        ui.add(egui::Label::new(second).truncate());
    });
}

/// Opens a page of results: 3D object, one large figure, and whatever `more` adds below it.
pub fn summary(ui: &mut Ui, view: View, object: Object, figure: &str, detail: &str, more: impl FnOnce(&mut Ui)) {
    let (at, rect) = card_of(ui, Margin { left: 22, right: 22, top: 20, bottom: 20 }, |ui| {
        let mut area = ui.available_rect_before_wrap();
        area.min.x += 150.0;
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.set_min_height(92.0);
            ui.label(RichText::new(figure).size(32.0).bold());
            ui.label(RichText::new(detail).size(13.5).color(SOFT));
            ui.add_space(6.0);
            more(ui);
        }).response.rect
    });
    let c = pos2(rect.left() + 88.0, at.center().y);
    glow(ui.painter(), c, 92.0, blend(view.skin().accent, Color32::WHITE, 0.2).gamma_multiply(0.75));
    motion::object(ui, view, object, Rect::from_center_size(c, Vec2::splat(168.0)));
    ui.add_space(4.0);
}

/// Segmented control.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, all: &[(T, &str)]) {
    Frame::new().fill(Color32::from_black_alpha(64)).corner_radius(10).inner_margin(3).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (item, name) in all {
                let on = *current == *item;
                let text = RichText::new(*name).color(if on { Color32::WHITE } else { SOFT });
                let b = egui::Button::new(text).fill(if on { glass(52) } else { Color32::TRANSPARENT }).stroke(Stroke::NONE);
                if ui.add(b).clicked() {
                    *current = *item;
                }
            }
        });
    });
}

pub fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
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
pub fn glow(p: &Painter, c: Pos2, radius: f32, color: Color32) {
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
fn emblem(ui: &Ui, view: View, object: Object, c: Pos2, r: f32, spin: Option<f32>) {
    if !Stage::get(ui.ctx()).solid() {
        return orb(ui, view, c, r, spin);
    }
    let (p, a) = (ui.painter(), view.skin().accent);
    glow(p, c, r * 2.5, blend(a, Color32::WHITE, 0.15).gamma_multiply(0.7));
    if let Some(t) = spin {
        for (k, from, len, alpha) in [(1.78, t * 1.9, 1.3, 170), (1.78, t * 1.9 + 3.1, 0.6, 90), (1.96, -t * 1.2, 0.8, 80)] {
            p.add(Shape::line(arc(c, r * k, from, from + len), Stroke::new(2.5, glass(alpha))));
        }
    }
    motion::object(ui, view, object, Rect::from_center_size(c, Vec2::splat(r * 4.3)));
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
pub fn hero(ui: &mut Ui, view: View, object: Object, title: &str, detail: &str, spin: Option<f32>) {
    let space = ui.available_height();
    let r = (space * 0.19).clamp(44.0, 96.0);
    ui.vertical_centered(|ui| {
        ui.add_space((space * 0.5 - r * 2.2 - 20.0).max(4.0));
        let (area, _) = ui.allocate_exact_size(vec2(r * 3.4, r * 3.4), Sense::hover());
        emblem(ui, view, object, area.center(), r, spin);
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
    const R: f32 = 47.0;
    let rect = Rect::from_center_size(c, Vec2::splat(R * 2.0));
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, ui.scope_id().with("utama"), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let hot = ui.ctx().animate_bool(resp.id, enabled && (resp.hovered() || resp.has_focus()));
    let (p, a) = (ui.painter(), view.skin().accent);
    let fade = if enabled { 1.0 } else { 0.55 };
    let down = ui.ctx().animate_value_with_time(resp.id.with("tekan"), if resp.is_pointer_button_down_on() { 1.0 } else { 0.0 }, 0.09);
    let r = R * (1.0 + 0.035 * hot - 0.07 * down);
    let tint = if enabled { a } else { blend(a, Color32::from_rgb(78, 72, 104), 0.55) };
    if !motion::orb(ui, Object::Button, c, R, tint, hot * (1.0 - down), r / R) {
        glow(p, c, R * (1.75 + 0.25 * hot), blend(a, Color32::WHITE, 0.25).gamma_multiply((0.65 + 0.3 * hot) * fade));
        disc(p, c, c - vec2(0.0, r * 0.5), r, blend(a, Color32::WHITE, 0.12 * fade).gamma_multiply(fade), a.gamma_multiply(fade));
        p.circle_stroke(c, r, Stroke::new(1.5 + hot, glass((130.0 + 110.0 * hot) as u8)));
    }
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
    // A faint shadow keeps the label readable over reflections.
    for (drop, ink) in [(1.0, Color32::from_black_alpha(110)), (0.0, color)] {
        p.text(c + vec2(0.0, drop - up), egui::Align2::CENTER_CENTER, label, FontId::new(14.5, bold_family()), ink);
        if !sub.is_empty() {
            p.text(c + vec2(0.0, 11.0 + drop), egui::Align2::CENTER_CENTER, sub, FontId::proportional(11.5), ink);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Sidebar entry with its coloured icon.
pub fn nav_item(ui: &mut Ui, view: View, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, view.name()));
    let hot = resp.hovered() || resp.has_focus();
    if on || hot {
        ui.painter().rect_filled(rect, 9.0, glass(if on { 52 } else { 22 }));
    }
    chip(ui.painter(), view, pos2(rect.left() + 20.0, rect.center().y), 24.0);
    let family = if on { bold_family() } else { FontFamily::Proportional };
    let color = if on || hot { Color32::WHITE } else { SOFT };
    ui.painter().text(pos2(rect.left() + 42.0, rect.center().y), egui::Align2::LEFT_CENTER, view.name(), FontId::new(13.5, family), color);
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
            for (x, y, r) in [(-0.3, 0.12, 0.62), (0.62, -0.5, 0.36), (0.68, 0.58, 0.24)] {
                p.circle_stroke(at(x, y), r * half, stroke);
            }
        }
        View::Cloud => {
            let mut pts = arc(at(-0.52, 0.22), half * 0.42, TAU * 0.25, TAU * 0.68);
            pts.extend(arc(at(-0.04, -0.14), half * 0.52, TAU * 0.56, TAU * 0.93));
            pts.extend(arc(at(0.56, 0.24), half * 0.4, TAU * 0.76, TAU * 1.25));
            p.add(Shape::closed_line(pts, stroke));
        }
        View::Status => open(&[(-1.0, 0.1), (-0.5, 0.1), (-0.22, -0.72), (0.2, 0.78), (0.46, 0.1), (1.0, 0.1)]),
        View::Settings => for (y, knob) in [(-0.68, 0.4), (0.0, -0.4), (0.68, 0.15)] {
            open(&[(-0.95, y), (0.95, y)]);
            p.circle_filled(at(knob, y), half * 0.27, color);
        },
        View::About => {
            p.circle_stroke(c, half * 0.95, stroke);
            open(&[(0.0, -0.02), (0.0, 0.48)]);
            p.circle_filled(at(0.0, -0.42), width * 0.75, color);
        }
    }
}

/// Small solid signs for the menu bar panel, original to Sapu.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Glyph {
    /// With a tick, or else an exclamation mark.
    Shield(bool),
    Check, Drive, Memory, Chip, Battery(u8, bool), Clock, Wifi, Up, Down, Bluetooth, Trash, Heart, Heat, Pulse, Brush, Gear,
}

/// Drawn within `h` of `c` in each direction.
pub fn glyph(p: &Painter, g: Glyph, c: Pos2, h: f32, color: Color32) {
    let at = |x: f32, y: f32| c + vec2(x, y) * h;
    let line = |pts: &[(f32, f32)], w: f32| { p.add(Shape::line(pts.iter().map(|q| at(q.0, q.1)).collect(), Stroke::new(w * h, color))); };
    let block = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32, k: Color32| { p.rect_filled(Rect::from_min_max(at(x0, y0), at(x1, y1)), r * h, k); };
    let frame = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32, w: f32| { p.rect_stroke(Rect::from_min_max(at(x0, y0), at(x1, y1)), r * h, Stroke::new(w * h, color), egui::StrokeKind::Inside); };
    let hole = Color32::from_rgb(52, 30, 104);
    match g {
        Glyph::Shield(fine) => {
            // Straight top corners, sides that curve into the point.
            let mut pts = vec![at(0.0, -1.05), at(0.42, -0.86), at(0.9, -0.76)];
            pts.extend((0..=10).map(|i| { let t = i as f32 / 10.0; at(0.9 * (1.0 - t * t), -0.1 + 1.15 * t.powf(1.25)) }));
            let left: Vec<_> = pts[1..pts.len() - 1].iter().rev().map(|q| pos2(2.0 * c.x - q.x, q.y)).collect();
            pts.extend(left);
            p.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            if fine {
                p.add(Shape::line(vec![at(-0.38, 0.0), at(-0.1, 0.3), at(0.42, -0.32)], Stroke::new(0.2 * h, Color32::WHITE)));
            } else {
                block(-0.1, -0.5, 0.1, 0.18, 0.1, hole);
                p.circle_filled(at(0.0, 0.45), 0.13 * h, hole);
            }
        }
        Glyph::Check => line(&[(-0.95, 0.05), (-0.25, 0.75), (0.95, -0.7)], 0.32),
        Glyph::Drive => {
            p.add(Shape::convex_polygon(vec![at(-0.62, -0.85), at(0.62, -0.85), at(0.82, -0.66), at(0.98, 0.22), at(-0.98, 0.22), at(-0.82, -0.66)], color, Stroke::NONE));
            block(-0.98, 0.36, 0.98, 0.9, 0.2, color);
            block(0.42, 0.56, 0.74, 0.7, 0.05, hole);
        }
        Glyph::Memory => {
            block(-0.98, -0.42, 0.98, 0.42, 0.2, color);
            for i in 0..5 {
                let x = -0.72 + 0.36 * i as f32;
                line(&[(x, -0.94), (x, -0.58)], 0.14);
                line(&[(x, 0.58), (x, 0.94)], 0.14);
            }
            block(-0.24, -0.07, 0.24, 0.07, 0.05, hole);
        }
        Glyph::Chip => {
            frame(-0.98, -0.98, 0.98, 0.98, 0.36, 0.14);
            block(-0.66, -0.66, 0.66, 0.66, 0.2, color);
            p.circle_filled(at(0.32, 0.32), 0.12 * h, hole);
        }
        Glyph::Battery(percent, charging) => {
            frame(-1.0, -0.52, 0.8, 0.52, 0.24, 0.13);
            block(0.88, -0.2, 1.02, 0.2, 0.06, color);
            let full = -0.79 + 1.38 * (percent as f32 / 100.0).clamp(0.08, 1.0);
            block(-0.79, -0.31, full, 0.31, 0.08, color);
            if charging {
                let bolt = [(0.06, -0.72), (-0.42, 0.1), (-0.12, 0.1), (-0.24, 0.72), (0.24, -0.1), (-0.06, -0.1)].map(|q| at(q.0, q.1));
                // Two convex halves, since the painter fills convex shapes only.
                for half in [[bolt[0], bolt[1], bolt[2], bolt[5]], [bolt[2], bolt[3], bolt[4], bolt[5]]] {
                    p.add(Shape::convex_polygon(half.to_vec(), Color32::WHITE, Stroke::new(0.12 * h, hole)));
                }
            }
        }
        Glyph::Clock => {
            p.circle_filled(c, h * 0.95, color);
            p.add(Shape::line(vec![at(0.0, -0.55), at(0.0, 0.05), at(0.4, 0.25)], Stroke::new(0.17 * h, hole)));
        }
        Glyph::Wifi => {
            for r in [1.35, 0.88] {
                p.add(Shape::line(arc(at(0.0, 0.62), h * r, -TAU * 0.375, -TAU * 0.125), Stroke::new(0.24 * h, color)));
            }
            p.circle_filled(at(0.0, 0.5), 0.25 * h, color);
        }
        Glyph::Up | Glyph::Down => {
            let s = if g == Glyph::Up { 1.0 } else { -1.0 };
            line(&[(0.0, 0.95 * s), (0.0, -0.85 * s)], 0.27);
            line(&[(-0.68, -0.2 * s), (0.0, -0.9 * s), (0.68, -0.2 * s)], 0.27);
        }
        Glyph::Bluetooth => {
            block(-0.72, -1.0, 0.72, 1.0, 0.42, color);
            p.add(Shape::line([(-0.34, -0.32), (0.32, 0.32), (0.0, 0.62), (0.0, -0.62), (0.32, -0.32), (-0.34, 0.32)].map(|q| at(q.0, q.1)).to_vec(), Stroke::new(0.14 * h, hole)));
        }
        Glyph::Trash => {
            block(-0.85, -0.8, 0.85, -0.56, 0.1, color);
            block(-0.3, -1.0, 0.3, -0.7, 0.1, color);
            p.add(Shape::convex_polygon(vec![at(-0.7, -0.42), at(0.7, -0.42), at(0.56, 0.98), at(-0.56, 0.98)], color, Stroke::NONE));
        }
        Glyph::Heart => {
            p.circle_filled(at(-0.45, -0.3), 0.52 * h, color);
            p.circle_filled(at(0.45, -0.3), 0.52 * h, color);
            p.add(Shape::convex_polygon(vec![at(-0.86, 0.04), at(-0.45, -0.3), at(0.45, -0.3), at(0.86, 0.04), at(0.0, 0.92)], color, Stroke::NONE));
        }
        Glyph::Heat => {
            frame(-0.36, -1.0, 0.24, 0.6, 0.3, 0.14);
            p.circle_filled(at(-0.06, 0.6), 0.42 * h, color);
            line(&[(-0.06, -0.4), (-0.06, 0.6)], 0.2);
            for y in [-0.7, -0.35, 0.0] {
                line(&[(0.44, y), (0.76, y)], 0.12);
            }
        }
        Glyph::Pulse => icon(p, View::Status, c, h, color, 0.2 * h),
        Glyph::Brush => {
            block(-0.95, -0.98, 0.95, -0.66, 0.08, color);
            p.add(Shape::convex_polygon(vec![at(-0.95, -0.5), at(0.95, -0.5), at(0.26, 0.04), at(-0.26, 0.04)], color, Stroke::NONE));
            block(-0.23, -0.1, 0.23, 1.08, 0.2, color);
        }
        Glyph::Gear => {
            for i in 0..8 {
                let d = Vec2::angled(TAU * i as f32 / 8.0) * h;
                p.line_segment([c + d * 0.6, c + d * 0.98], Stroke::new(0.36 * h, color));
            }
            p.circle_filled(c, 0.74 * h, color);
            p.circle_filled(c, 0.3 * h, hole);
        }
    }
}
