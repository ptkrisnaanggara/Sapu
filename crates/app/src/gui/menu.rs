//! The panel under the menu bar icon, with a second one beside it for details. Both are windows of their
//! own, so they work while the main window is hidden; what they share with it sits behind a lock.

use super::*;
use crate::look::{Glyph, blend, fitted, glyph};
use sapu_core::monitor::Consumer;
use sapu_core::vitals::{self, Speed, Vitals};
use std::sync::Mutex;
use std::time::{Instant, SystemTime};

pub const WIDTH: f32 = 430.0;
const EDGE: f32 = 10.0;
const HALF: f32 = 200.0;
const LINK: Color32 = Color32::from_rgb(140, 206, 255);
const DIM: Color32 = Color32::from_rgb(200, 192, 226);
const MINT: Color32 = Color32::from_rgb(150, 245, 214);
/// Its presence puts the CPU load beside the menu bar icon.
const PERCENT_FILE: &str = "Application Support/Sapu/persen";
const HISTORY: usize = 60;

pub fn main_id() -> egui::ViewportId { egui::ViewportId::from_hash_of("menu") }
pub fn side_id() -> egui::ViewportId { egui::ViewportId::from_hash_of("menu-rincian") }
fn screen_id() -> egui::ViewportId { egui::ViewportId::from_hash_of("bersih-layar") }
/// Also how the windows are found again among those of macOS.
pub const TITLES: [&str; 2] = ["Menu Sapu", "Menu Sapu: rincian"];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Tab { Protection, Disk, Memory, Battery, Cpu, Network, Devices, Settings }

/// What the panel asks the main window to do.
#[derive(Clone, PartialEq, Debug)]
pub enum Go { Show(View), Care, Scan(Module), Access, FreeRam, Speed, Eject(PathBuf), QuitApp(u32), English(bool), Muted(bool), Percent(bool), Login(bool), CleanScreen, Close, Quit }

/// Where both panels go, in points from the top left of the main screen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub main: egui::Pos2,
    pub side: egui::Pos2,
    /// Whether the screen is tall enough for the recommendation as well.
    pub tall: bool,
}

impl Place {
    /// Under the icon, kept on its screen; details go to the left unless there is no room.
    pub fn new(icon: Rect, screen: Rect) -> Place {
        let x = (icon.center().x - WIDTH / 2.0).min(screen.right() - WIDTH - 8.0).max(screen.left() + 8.0);
        let left = x - WIDTH - 4.0;
        let side = if left >= screen.left() { left } else { (x + WIDTH + 4.0).min(screen.right() - WIDTH) };
        let y = icon.bottom() + 5.0;
        Place { main: pos2(x.round(), y.round()), side: pos2(side.round(), y.round()), tall: screen.bottom() - y > 705.0 }
    }
}

pub struct Menu {
    env: Env,
    pub place: Option<Place>,
    pub tab: Option<Tab>,
    pub stat: Option<Snapshot>,
    vitals: Option<Vitals>,
    cpu: Vec<f32>,
    down: Vec<f32>,
    up: Vec<f32>,
    pub access: Access,
    pub muted: bool,
    pub percent: bool,
    pub login: login::State,
    pub testing: bool,
    pub speed: Option<Result<Speed, String>>,
    pub freeing: Option<Freeing>,
    /// How the last time went, until the panel closes.
    pub freed: Option<Result<u64, String>>,
    pub note: Option<Result<String, String>>,
    pub acts: Vec<Go>,
    icons: HashMap<PathBuf, Option<egui::TextureHandle>>,
    heights: [f32; 2],
    /// Which panels have the keyboard; the menu closes once neither has it any more.
    focus: [bool; 2],
    seen: bool,
    pub closed: Option<Instant>,
    cleaning: Option<Cleaning>,
}

#[derive(Default)]
struct Cleaning { held: Option<Instant>, seen: bool }

pub type Shared = Arc<Mutex<Menu>>;

/// Tells the main window, which may be hidden, that there is something to do.
fn wake(ctx: &egui::Context) {
    ctx.request_repaint_of(egui::ViewportId::ROOT);
}

impl Menu {
    pub fn new(env: Env, access: Access, muted: bool) -> Menu {
        let percent = env.lib(PERCENT_FILE).exists();
        Menu {
            login: login::state(&env), env, place: None, tab: None, stat: None, vitals: None, cpu: vec![], down: vec![], up: vec![], access, muted, percent, testing: false, speed: None, freeing: None, freed: None,
            note: None, acts: vec![], icons: HashMap::new(), heights: [690.0, 560.0], focus: [false; 2], seen: false, closed: None, cleaning: None,
        }
    }

    pub fn push(&mut self, s: &Snapshot) {
        let mut s = s.clone();
        vitals::pretend_snapshot(&self.env, &mut s);
        for (v, x) in [(&mut self.cpu, s.cpu), (&mut self.down, s.rx_per_s as f32), (&mut self.up, s.tx_per_s as f32)] {
            v.push(x);
            if v.len() > HISTORY {
                v.remove(0);
            }
        }
        self.stat = Some(s);
    }

    pub fn set_percent(&mut self, on: bool) {
        self.percent = on;
        let file = self.env.lib(PERCENT_FILE);
        // Forgetting the choice at the next start is the worst that can happen here.
        let _ = if on { std::fs::create_dir_all(file.parent().unwrap()).and_then(|_| std::fs::write(file, b"")) } else { std::fs::remove_file(file) };
    }

    pub fn open(&mut self, place: Place) {
        (self.place, self.tab, self.seen, self.focus) = (Some(place), None, false, [false; 2]);
        self.note = None;
    }

    pub fn close(&mut self) {
        (self.place, self.tab, self.closed) = (None, None, Some(Instant::now()));
        self.freed = None;
    }

    /// Takes an ejected drive off the list before the next reading does.
    pub fn forget(&mut self, drive: &std::path::Path) {
        if let Some(v) = &mut self.vitals {
            v.drives.retain(|d| d.path != drive);
        }
    }

    /// Both panels inside the main window, for the pictures of the tour.
    pub fn preview(&mut self, ui: &mut Ui, tab: Option<Tab>) {
        if self.vitals.is_none() {
            self.vitals = Some(vitals::Reader::default().read(&self.env));
        }
        (self.tab, self.login) = (tab, login::State::On);
        let r = ui.max_rect();
        ui.painter().rect_filled(r, 0.0, Color32::from_rgb(96, 128, 196));
        look::glow(ui.painter(), r.left_top(), 900.0, Color32::from_rgb(70, 60, 190));
        let mut place = |x: f32| ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(x, 8.0), vec2(WIDTH, 700.0))).id_salt(x as i32));
        let (mut side, mut main) = (place(98.0), place(532.0));
        self.heights = [self.panel(&mut main), if tab.is_some() { self.details(&mut side) } else { self.heights[1] }];
        ui.ctx().request_repaint();
    }

    pub fn clean_screen(&mut self) {
        self.cleaning = Some(Cleaning::default());
    }

    pub fn active(&self) -> bool {
        self.place.is_some() || self.cleaning.is_some()
    }
}

/// Reads what the panel shows until it closes.
pub fn collect(menu: &Shared, ctx: &egui::Context) {
    let (menu, ctx) = (menu.clone(), ctx.clone());
    std::thread::spawn(move || {
        let (env, session) = { let m = menu.lock().unwrap(); (m.env.clone(), m.place) };
        let mut reader = vitals::Reader::default();
        loop {
            let v = reader.read(&env);
            {
                let mut m = menu.lock().unwrap();
                m.vitals = Some(v);
                if m.place.is_none() || m.place != session {
                    return;
                }
            }
            ctx.request_repaint_of(main_id());
            ctx.request_repaint_of(side_id());
            for _ in 0..10 {
                std::thread::sleep(Duration::from_millis(500));
                if menu.lock().unwrap().place.is_none() {
                    return;
                }
            }
        }
    });
}

/// Keeps the windows on screen. Call in every pass of the main window.
pub fn windows(menu: &Shared, ctx: &egui::Context) {
    let (place, tab, heights, cleaning) = { let m = menu.lock().unwrap(); (m.place, m.tab, m.heights, m.cleaning.is_some()) };
    let window = |n: usize, at: egui::Pos2| egui::ViewportBuilder::default().with_title(TITLES[n]).with_position(at).with_inner_size([WIDTH, heights[n]])
        .with_decorations(false).with_resizable(false).with_transparent(true).with_always_on_top().with_taskbar(false);
    if let Some(place) = place {
        for (n, id, at) in [(0, main_id(), place.main), (1, side_id(), place.side)] {
            if n == 1 && tab.is_none() {
                continue;
            }
            let menu = menu.clone();
            ctx.show_viewport_deferred(id, window(n, at).with_active(n == 0), move |ui, _| menu.lock().unwrap().window(ui, n));
        }
    }
    if cleaning {
        let menu = menu.clone();
        let full = egui::ViewportBuilder::default().with_title("Sapu").with_decorations(false).with_fullscreen(true).with_always_on_top();
        ctx.show_viewport_deferred(screen_id(), full, move |ui, _| menu.lock().unwrap().black(ui));
    }
}

/// Text at a place, cut off at `width`. Returns where it ends.
#[expect(clippy::too_many_arguments)]
fn put(ui: &Ui, at: egui::Pos2, align: egui::Align2, text: &str, size: f32, bold: bool, color: Color32, width: f32) -> Rect {
    let family = if bold { look::bold_family() } else { egui::FontFamily::Proportional };
    let g = fitted(ui, text, FontId::new(size, family), color, width);
    let r = align.anchor_size(at, g.size());
    ui.painter().galley(r.min, g, color);
    r
}

#[expect(clippy::too_many_arguments)]
fn left(ui: &Ui, x: f32, y: f32, text: &str, size: f32, bold: bool, color: Color32, width: f32) -> Rect {
    put(ui, pos2(x, y), egui::Align2::LEFT_CENTER, text, size, bold, color, width)
}

fn right(ui: &Ui, x: f32, y: f32, text: &str, size: f32, bold: bool, color: Color32) -> Rect {
    put(ui, pos2(x, y), egui::Align2::RIGHT_CENTER, text, size, bold, color, WIDTH)
}

/// Wrapped text from the top left. Returns its height.
fn words(ui: &Ui, x: f32, y: f32, text: &str, size: f32, color: Color32, width: f32) -> f32 {
    let g = ui.painter().layout(text.to_owned(), FontId::proportional(size), color, width);
    let h = g.size().y;
    ui.painter().galley(pos2(x, y), g, color);
    h
}

/// Blue text button that ends at `x`.
fn link(ui: &mut Ui, x: f32, y: f32, text: &str) -> bool {
    let size = fitted(ui, text, FontId::new(13.0, look::bold_family()), LINK, HALF * 1.6).size();
    let r = Rect::from_min_max(pos2(x - size.x, y - size.y / 2.0), pos2(x, y + size.y / 2.0));
    let resp = ui.interact(r.expand2(vec2(7.0, 4.0)), ui.scope_id().with(("tautan", x as i32, y as i32)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(resp.rect, 6.0, glass(26));
    }
    right(ui, x, y, text, 13.0, true, LINK);
    resp.clicked()
}

fn slab(ui: &Ui, r: Rect, light: u8) {
    ui.painter().rect_filled(r, 10.0, glass(light));
    ui.painter().rect_stroke(r, 10.0, Stroke::new(1.0, glass(22)), egui::StrokeKind::Inside);
}

fn rate(bytes: u64) -> String {
    tf!("{}/dtk", "{}/s", human(bytes))
}

fn duration(minutes: u32) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    if h > 0 { tf!("{h} j {m} mnt", "{h}h {m}m") } else { tf!("{m} mnt", "{m}m") }
}

fn uptime(seconds: u64) -> String {
    let (d, h) = (seconds / 86_400, seconds / 3600 % 24);
    if d > 0 { tf!("{d} hr {h} j", "{d}d {h}h") } else { duration((seconds / 60) as u32) }
}

fn battery_color(percent: u8) -> Color32 {
    if percent <= 20 { BAD } else { MINT }
}

/// Dark violet with its corners rounded off; the window behind it is transparent.
fn backdrop(ui: &Ui, r: Rect) {
    const N: usize = 14;
    const RINGS: u32 = 10;
    let round = 13.0;
    let mut rim = vec![];
    for (c, from) in [(pos2(r.right() - round, r.bottom() - round), 0.0), (pos2(r.left() + round, r.bottom() - round), 1.0), (pos2(r.left() + round, r.top() + round), 2.0), (pos2(r.right() - round, r.top() + round), 3.0)] {
        for i in 0..=N {
            rim.push(c + Vec2::angled((from + i as f32 / N as f32) * std::f32::consts::FRAC_PI_2) * round);
        }
        // Points along the straight sides, or the shading would show long triangles.
        let next = match from as u32 { 0 => pos2(r.left() + round, r.bottom()), 1 => pos2(r.left(), r.top() + round), 2 => pos2(r.right() - round, r.top()), _ => pos2(r.right(), r.bottom() - round) };
        let last = *rim.last().unwrap();
        rim.extend((1..12).map(|i| last.lerp(next, i as f32 / 12.0)));
    }
    let shade = |p: egui::Pos2| {
        let (u, v) = ((p.x - r.left()) / r.width(), (p.y - r.top()) / r.height());
        let base = blend(Color32::from_rgb(62, 26, 116), Color32::from_rgb(14, 6, 46), (v * 1.25 - u * 0.12).clamp(0.0, 1.0));
        let light = (1.0 - vec2((u - 1.02) * 1.5, (v - 0.44) * 2.1).length()).clamp(0.0, 1.0);
        let light = blend(base, Color32::from_rgb(64, 34, 176), light * light * (3.0 - 2.0 * light) * 0.85);
        let top = (1.0 - vec2((u - 0.45) * 1.6, v * 3.2).length()).clamp(0.0, 1.0);
        blend(light, Color32::from_rgb(70, 32, 150), top * 0.6)
    };
    let (mut m, c, n) = (egui::Mesh::default(), r.center(), rim.len() as u32);
    m.colored_vertex(c, shade(c));
    for ring in 1..=RINGS {
        for p in &rim {
            let q = c.lerp(*p, ring as f32 / RINGS as f32);
            m.colored_vertex(q, shade(q));
        }
    }
    for i in 0..n {
        let j = (i + 1) % n;
        m.add_triangle(0, 1 + i, 1 + j);
        for ring in 1..RINGS {
            let (a, b) = (1 + (ring - 1) * n, 1 + ring * n);
            m.add_triangle(a + i, b + i, b + j);
            m.add_triangle(a + i, b + j, a + j);
        }
    }
    ui.painter().add(m);
    ui.painter().rect_stroke(r, round, Stroke::new(1.0, glass(58)), egui::StrokeKind::Inside);
}

/// A laptop whose screen takes the colour of the Mac's condition.
fn laptop(ui: &Ui, c: egui::Pos2, color: Color32) {
    look::glow(ui.painter(), c, 56.0, color.gamma_multiply(0.22));
    let p = ui.painter();
    let mut screen = egui::Mesh::default();
    let (top, bottom) = (blend(color, Color32::WHITE, 0.55), blend(color, Color32::from_rgb(60, 150, 220), 0.35));
    p.rect_filled(Rect::from_min_max(c + vec2(-20.5, -17.5), c + vec2(20.5, 11.0)), 3.0, Color32::from_rgb(34, 40, 78));
    for (x, y, k) in [(-18.5, -15.5, top), (18.5, -15.5, blend(top, bottom, 0.3)), (-18.5, 9.5, blend(top, bottom, 0.7)), (18.5, 9.5, bottom)] {
        screen.colored_vertex(c + vec2(x, y), k);
    }
    screen.add_triangle(0, 1, 2);
    screen.add_triangle(1, 2, 3);
    p.add(screen);
    p.add(egui::Shape::convex_polygon(vec![c + vec2(-21.0, 11.0), c + vec2(21.0, 11.0), c + vec2(26.0, 15.0), c + vec2(-26.0, 15.0)], Color32::from_rgb(112, 146, 214), Stroke::NONE));
    p.rect_filled(Rect::from_min_max(c + vec2(-26.0, 15.0), c + vec2(26.0, 17.0)), 1.0, Color32::from_rgb(70, 92, 160));
}

/// Part of a ring, `from` and `to` in turns from the top.
fn sector(p: &egui::Painter, c: egui::Pos2, r: f32, width: f32, from: f32, to: f32, color: Color32) {
    let n = (((to - from) * 90.0).ceil() as usize).max(1);
    let at = |t: f32, r: f32| c + Vec2::angled((t - 0.25) * std::f32::consts::TAU) * r;
    let pts = (0..=n).map(|i| at(from + (to - from) * i as f32 / n as f32, r)).collect();
    p.add(egui::Shape::line(pts, Stroke::new(width, color)));
}

fn curve(p: &egui::Painter, r: Rect, values: &[f32], top: f32, color: Color32) {
    let step = r.width() / (HISTORY - 1) as f32;
    let pts: Vec<_> = values.iter().rev().enumerate().map(|(i, v)| pos2(r.right() - i as f32 * step, r.bottom() - (v / top.max(1.0)).clamp(0.0, 1.0) * r.height())).collect();
    let mut under = egui::Mesh::default();
    for (i, q) in pts.iter().enumerate() {
        under.colored_vertex(*q, color.gamma_multiply(0.4));
        under.colored_vertex(pos2(q.x, r.bottom()), color.gamma_multiply(0.04));
        if i > 0 {
            let k = i as u32 * 2;
            under.add_triangle(k - 2, k - 1, k);
            under.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(under);
    if let Some(q) = pts.first() {
        p.circle_filled(*q, 2.4, color);
    }
    p.line(pts, Stroke::new(1.6, color));
}

/// Card with a heading strip and an explanation.
fn note(ui: &Ui, r: Rect, icon: Option<Glyph>, title: &str, value: &str, color: Color32, body: &str) {
    slab(ui, r, 15);
    let head = r.with_max_y(r.top() + 40.0);
    ui.painter().rect_filled(head.shrink(1.0), egui::CornerRadius { nw: 9, ne: 9, sw: 0, se: 0 }, glass(9));
    let mut x = r.left() + 12.0;
    if let Some(g) = icon {
        glyph(ui.painter(), g, pos2(x + 9.0, head.center().y), 9.0, Color32::WHITE);
        x += 28.0;
    }
    let end = right(ui, r.right() - 12.0, head.center().y, value, 13.0, false, color);
    left(ui, x, head.center().y, title, 13.0, true, Color32::WHITE, end.left() - x - 6.0);
    words(ui, r.left() + 12.0, head.bottom() + 9.0, body, 11.5, DIM, r.width() - 24.0);
}

fn halves(x: f32, y: f32, height: f32) -> [Rect; 2] {
    [0.0, HALF + EDGE].map(|dx| Rect::from_min_size(pos2(x + EDGE + dx, y), vec2(HALF, height)))
}

/// A suggestion for the card at the foot of the panel.
struct Advice { icon: View, title: String, body: String, button: &'static str, go: Go }

impl Menu {
    fn window(&mut self, ui: &mut Ui, n: usize) {
        let ctx = ui.ctx().clone();
        // The main window decides that the panel goes; until then there may be one more frame.
        if self.place.is_none() {
            return;
        }
        let (focused, escape) = ctx.input(|i| (i.viewport().focused, i.key_pressed(egui::Key::Escape)));
        self.focus[n] = focused == Some(true);
        if n == 0 && !self.seen && focused != Some(true) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        self.seen |= self.focus[n];
        if escape {
            if self.tab.take().is_none() {
                self.acts.push(Go::Close);
            }
            wake(&ctx);
        }
        let height = if n == 0 { self.panel(ui) } else { self.details(ui) };
        if (height - self.heights[n]).abs() > 0.5 {
            self.heights[n] = height;
            wake(&ctx);
        }
        #[cfg(target_os = "macos")]
        if let Some(p) = self.place {
            tray::dress(TITLES[n], Rect::from_min_size(if n == 0 { p.main } else { p.side }, vec2(WIDTH, self.heights[n].round())));
        }
        if self.seen && self.focus == [false; 2] {
            // The keyboard passes from one panel to the other with a moment in between.
            let since = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(egui::Id::unique("menu-lepas"), Instant::now));
            if since.elapsed() > Duration::from_millis(180) {
                self.acts.push(Go::Close);
                wake(&ctx);
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        } else {
            ctx.data_mut(|d| d.remove::<Instant>(egui::Id::unique("menu-lepas")));
        }
        if !self.acts.is_empty() {
            wake(&ctx);
        }
    }

    /// One tile. The whole surface opens its details; links drawn on top later take precedence.
    fn tile(&mut self, ui: &mut Ui, r: Rect, tab: Tab, name: &str) {
        let on = self.tab == Some(tab);
        let resp = ui.interact(r, egui::Id::unique(("ubin", tab)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
        if resp.clicked() {
            self.tab = if on { None } else { Some(tab) };
            wake(ui.ctx());
        }
        // While one tile is open the others step back.
        ui.set_opacity(if on || self.tab.is_none() || resp.hovered() { 1.0 } else { 0.5 });
        if on {
            ui.painter().rect_filled(r, 10.0, Color32::from_rgb(52, 32, 158));
            ui.painter().rect_stroke(r, 10.0, Stroke::new(1.6, Color32::from_rgb(98, 112, 255)), egui::StrokeKind::Inside);
        } else {
            slab(ui, r, if resp.hovered() || resp.has_focus() { 32 } else { 18 });
        }
    }

    /// Heading, value and second line of the smaller tiles.
    #[expect(clippy::too_many_arguments)]
    fn facts(ui: &Ui, r: Rect, icon: Glyph, title: &str, value: &str, value_color: Color32, line: &str, line_color: Color32) {
        glyph(ui.painter(), icon, pos2(r.left() + 22.0, r.top() + 26.0), 9.5, Color32::from_rgb(214, 208, 234));
        let end = if value.is_empty() { r.right() - 12.0 } else { right(ui, r.right() - 12.0, r.top() + 20.0, value, 12.0, false, value_color).left() };
        left(ui, r.left() + 42.0, r.top() + 20.0, title, 13.5, true, Color32::WHITE, end - r.left() - 48.0);
        left(ui, r.left() + 42.0, r.top() + 37.0, line, 11.5, false, line_color, r.width() - 52.0);
    }

    /// Everything in the main panel, from the top left of `ui`. Returns the height it needs.
    pub fn panel(&mut self, ui: &mut Ui) -> f32 {
        ui.spacing_mut().interact_size = Vec2::ZERO;
        let o = ui.max_rect().min;
        backdrop(ui, Rect::from_min_size(o, vec2(WIDTH, self.heights[0])));
        let stat = self.stat.clone().unwrap_or_default();
        let known = self.stat.is_some();
        let vit = self.vitals.clone().unwrap_or_default();

        let issues = monitor::health(&stat);
        let found = vit.startup.suspicious.len();
        let serious = found > 0 || issues.iter().any(|i| i.0 != monitor::Problem::Uptime);
        let (state, color) = if !known { ("…", DIM) } else if serious { (t("Perlu perhatian", "Needs attention"), WARN) } else if issues.is_empty() { (t("Baik", "Good"), MINT) } else { (t("Cukup", "Fair"), WARN) };
        let head = left(ui, o.x + 22.0, o.y + 31.0, t("Kesehatan Mac:", "Mac Health:"), 17.0, true, Color32::WHITE, 300.0);
        left(ui, head.right() + 6.0, o.y + 31.0, state, 17.0, true, color, 200.0);
        let under = issues.first().map_or(vit.model.as_str(), |i| i.1.as_str());
        left(ui, o.x + 22.0, o.y + 51.0, under, 11.5, false, DIM, 300.0);
        laptop(ui, o + vec2(382.0, 39.0), color);

        // Protection
        let mut y = o.y + 78.0;
        let r = Rect::from_min_size(pos2(o.x + EDGE, y), vec2(WIDTH - 2.0 * EDGE, 92.0));
        self.tile(ui, r, Tab::Protection, View::Protection.name());
        glyph(ui.painter(), Glyph::Shield(found == 0), r.min + vec2(22.0, 23.0), 11.0, if found > 0 { WARN } else { Color32::from_rgb(92, 196, 74) });
        let verdict = if self.vitals.is_none() { t("Memeriksa…", "Checking…").to_owned() } else if found > 0 { tf!("{found} perlu ditinjau", "{found} to review") } else { t("Tidak ada temuan", "Nothing found").to_owned() };
        let v = right(ui, r.right() - 14.0, r.top() + 22.0, &verdict, 12.0, false, if found > 0 { WARN } else { Color32::WHITE });
        if found == 0 && self.vitals.is_some() {
            glyph(ui.painter(), Glyph::Check, pos2(v.left() - 14.0, v.center().y), 5.5, Color32::WHITE);
        }
        left(ui, r.left() + 42.0, r.top() + 22.0, View::Protection.name(), 13.5, true, Color32::WHITE, v.left() - r.left() - 70.0);
        left(ui, r.left() + 12.0, r.top() + 53.0, &tf!("{} item yang berjalan otomatis diperiksa", "{} items that start automatically checked", vit.startup.checked), 13.0, false, Color32::WHITE, r.width() - 24.0);
        let last = vit.startup.suspicious.first().map_or(t("Bukan pengganti antivirus.", "Not a replacement for an antivirus.").to_owned(), |x| format!("{}: {}", x.0, x.1));
        left(ui, r.left() + 12.0, r.top() + 75.0, &last, 11.5, false, DIM, r.width() - 24.0);

        // Disk and memory
        y += 92.0 + EDGE;
        let [a, b] = halves(o.x, y, 76.0);
        self.tile(ui, a, Tab::Disk, "Disk");
        let low = known && stat.disk_free * 5 < stat.disk_total;
        Self::facts(ui, a, Glyph::Drive, t("Disk Mac", "Mac Disk"), "", DIM, &tf!("Tersedia: {}", "Available: {}", human(stat.disk_free)), if low { WARN } else { DIM });
        if link(ui, a.right() - 12.0, a.top() + 58.0, t("Bebaskan", "Free Up")) {
            self.acts.push(Go::Scan(Module::Junk));
        }
        self.tile(ui, b, Tab::Memory, t("Memori", "Memory"));
        let pressure = vit.pressure.unwrap_or((percent(stat.mem_used, stat.mem_total) * 100.0) as u8);
        Self::facts(ui, b, Glyph::Memory, t("Memori", "Memory"), "", DIM, &tf!("Tekanan: {pressure}%", "Pressure: {pressure}%"), if pressure > 80 { WARN } else { DIM });
        if let Some(now) = self.freeing {
            let text = match now {
                Freeing::Password => t("Kata sandi…", "Password…").to_owned(),
                Freeing::Running { seconds, .. } => tf!("Berjalan {seconds} dtk", "Running {seconds}s"),
            };
            right(ui, b.right() - 12.0, b.top() + 58.0, &text, 12.0, false, DIM);
        } else if link(ui, b.right() - 12.0, b.top() + 58.0, t("Bebaskan", "Free Up")) {
            self.acts.push(Go::FreeRam);
        }

        // Battery and processor
        y += 76.0 + EDGE;
        let [a, b] = halves(o.x, y, 57.0);
        if let Some(p) = &vit.power {
            self.tile(ui, a, Tab::Battery, t("Baterai", "Battery"));
            let charge = p.battery.percent;
            Self::facts(ui, a, Glyph::Battery(charge, p.battery.charging), t("Baterai", "Battery"), &format!("{charge}%"), if charge <= 20 { BAD } else { Color32::WHITE }, &remaining(p), DIM);
        } else {
            self.tile(ui, a, Tab::Cpu, t("Waktu menyala", "Uptime"));
            Self::facts(ui, a, Glyph::Clock, t("Waktu menyala", "Uptime"), "", DIM, &uptime(stat.uptime), DIM);
        }
        self.tile(ui, b, Tab::Cpu, "CPU");
        let heat = vit.temperature.map(|c| format!("{c:.0}°C")).unwrap_or_default();
        Self::facts(ui, b, Glyph::Chip, "CPU", &heat, if vit.temperature > Some(60.0) { WARN } else { Color32::WHITE }, &tf!("Beban: {:.0}%", "Load: {:.0}%", stat.cpu), DIM);

        // Network and devices
        y += 57.0 + EDGE;
        let [a, b] = halves(o.x, y, 122.0);
        self.tile(ui, a, Tab::Network, t("Jaringan", "Network"));
        glyph(ui.painter(), Glyph::Wifi, a.min + vec2(22.0, 21.0), 9.5, Color32::WHITE);
        let name = vit.link.clone().unwrap_or_else(|| if self.vitals.is_some() { t("Tidak terhubung", "Offline") } else { "…" }.into());
        left(ui, a.left() + 40.0, a.top() + 21.0, &name, 13.5, true, Color32::WHITE, HALF - 52.0);
        for (dy, up, value) in [(52.0, true, stat.tx_per_s), (75.0, false, stat.rx_per_s)] {
            glyph(ui.painter(), if up { Glyph::Up } else { Glyph::Down }, a.min + vec2(22.5, dy), 6.0, Color32::WHITE);
            left(ui, a.left() + 34.0, a.top() + dy, &rate(value), 12.0, false, Color32::WHITE, HALF - 46.0);
        }
        if self.testing {
            right(ui, a.right() - 12.0, a.top() + 104.0, t("Menguji…", "Testing…"), 12.0, false, DIM);
        } else if link(ui, a.right() - 12.0, a.top() + 104.0, t("Uji Kecepatan", "Test Speed")) {
            self.tab = Some(Tab::Network);
            self.acts.push(Go::Speed);
        }
        let count = vit.devices.len() + vit.drives.len();
        let rows = count.clamp(1, 3);
        let b = b.with_max_y(b.top() + 48.0 + 22.0 * rows as f32);
        self.tile(ui, b, Tab::Devices, t("Perangkat Terhubung", "Connected Devices"));
        left(ui, b.left() + 12.0, b.top() + 21.0, t("Perangkat Terhubung", "Connected Devices"), 13.5, true, Color32::WHITE, HALF - 24.0);
        let row = |i: usize| b.top() + 48.0 + 22.0 * i as f32;
        if count == 0 {
            left(ui, b.left() + 12.0, row(0), t("Tidak ada", "None"), 12.0, false, DIM, HALF - 24.0);
        }
        let named = vit.devices.iter().map(|d| (Glyph::Bluetooth, &d.name, d.battery)).chain(vit.drives.iter().map(|d| (Glyph::Drive, &d.name, None)));
        for (i, (icon, name, charge)) in named.enumerate().take(if count > 3 { 2 } else { 3 }) {
            glyph(ui.painter(), icon, pos2(b.left() + 20.0, row(i)), 7.5, Color32::from_rgb(224, 220, 240));
            let end = charge.map_or(b.right() - 12.0, |c| right(ui, b.right() - 12.0, row(i), &format!("{c}%"), 12.0, false, if c <= 20 { BAD } else { DIM }).left() - 6.0);
            left(ui, b.left() + 36.0, row(i), name, 12.5, false, Color32::from_rgb(226, 222, 242), end - b.left() - 36.0);
        }
        if count > 3 {
            left(ui, b.left() + 36.0, row(2), &tf!("{} lainnya…", "{} more…", count - 2), 12.5, false, DIM, HALF - 48.0);
        }

        // Today's suggestion, unless it would push the foot off a small screen
        y += 122.0;
        if self.place.is_none_or(|p| p.tall) {
            y = self.suggestion(ui, o, y + 34.0, &stat, &vit);
        }

        // Foot
        y += 17.0;
        ui.set_opacity(1.0);
        ui.painter().hline(o.x + 16.0..=o.x + WIDTH - 16.0, y, Stroke::new(1.0, glass(16)));
        let c = y + 21.0;
        let square = |ui: &mut Ui, x: f32, icon: Glyph, name: &'static str, on: bool| {
            let r = Rect::from_center_size(pos2(o.x + x, c), Vec2::splat(26.0));
            let resp = ui.interact(r, egui::Id::unique(("kaki", x as i32)), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            ui.painter().rect_filled(r, 6.0, glass(if on { 80 } else if resp.hovered() || resp.has_focus() { 62 } else { 38 }));
            glyph(ui.painter(), icon, r.center(), 8.0, Color32::WHITE);
            resp.on_hover_text(name).clicked()
        };
        if square(ui, 23.0, Glyph::Pulse, View::Status.name(), false) {
            self.acts.push(Go::Show(View::Status));
        }
        if square(ui, 377.0, Glyph::Brush, t("Bersihkan layar", "Clean the screen"), false) {
            self.acts.push(Go::CleanScreen);
        }
        if square(ui, 407.0, Glyph::Gear, t("Pengaturan", "Settings"), self.tab == Some(Tab::Settings)) {
            self.tab = if self.tab == Some(Tab::Settings) { None } else { Some(Tab::Settings) };
            wake(ui.ctx());
        }
        let label = t("Buka Sapu", "Open Sapu");
        let area = Rect::from_center_size(pos2(o.x + WIDTH / 2.0, c), vec2(150.0, 26.0));
        let resp = ui.interact(area, egui::Id::unique("buka"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        if resp.hovered() || resp.has_focus() {
            ui.painter().rect_filled(area, 6.0, glass(24));
        }
        put(ui, area.center(), egui::Align2::CENTER_CENTER, label, 13.0, false, Color32::WHITE, 150.0);
        if resp.clicked() {
            self.acts.push(Go::Show(View::Care));
        }
        c + 23.0 - o.y
    }

    fn suggestion(&mut self, ui: &mut Ui, o: egui::Pos2, y: f32, stat: &Snapshot, vit: &Vitals) -> f32 {
        ui.set_opacity(if self.tab.is_some() { 0.5 } else { 1.0 });
        let advice = self.advice(stat, vit);
        left(ui, o.x + 18.0, y, t("Rekomendasi Hari Ini", "Today's Recommendation"), 14.5, true, DIM, 390.0);
        let y = y + 21.0;
        let r = Rect::from_min_size(pos2(o.x + EDGE, y), vec2(WIDTH - 2.0 * EDGE, 0.0));
        let below = ui.painter().add(egui::Shape::Noop);
        left(ui, r.left() + 66.0, y + 25.0, &advice.title, 13.0, true, Color32::WHITE, r.width() - 80.0);
        let h = words(ui, r.left() + 66.0, y + 38.0, &advice.body, 12.0, DIM, r.width() - 84.0);
        let r = r.with_max_y(y + 38.0 + h + 50.0);
        ui.painter().set(below, egui::Shape::Vec(vec![
            egui::Shape::rect_filled(r, 10.0, glass(18)),
            egui::Shape::rect_stroke(r, 10.0, Stroke::new(1.0, glass(22)), egui::StrokeKind::Inside),
        ]));
        look::chip(ui.painter(), advice.icon, r.min + vec2(32.0, 32.0), 30.0);
        let text = RichText::new(advice.button).size(13.0).bold();
        let mut foot = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(r.left(), r.bottom() - 41.0), r.max - vec2(14.0, 13.0))).layout(Layout::right_to_left(Align::Center)));
        if foot.add(egui::Button::new(text).fill(glass(38)).stroke(Stroke::new(1.0, glass(70))).min_size(vec2(0.0, 28.0))).clicked() {
            self.acts.push(advice.go);
        }
        r.bottom()
    }

    /// The most useful next step. Problems come first; otherwise a different idea each day.
    fn advice(&self, s: &Snapshot, v: &Vitals) -> Advice {
        let make = |icon, title: &str, body: String, button, go| Advice { icon, title: title.into(), body, button, go };
        if s.disk_total > 0 && s.disk_free * 10 < s.disk_total {
            return make(View::Cleanup, t("Ruang disk hampir habis", "Disk space is running out"), tf!("Tinggal {}. Buang cache dan log yang tidak terpakai lagi.", "Only {} left. Remove caches and logs you no longer need.", human(s.disk_free)), t("Cari sampah sistem", "Find System Junk"), Go::Scan(Module::Junk));
        }
        if let Some((name, _)) = v.startup.suspicious.first() {
            return make(View::Protection, t("Periksa item mencurigakan", "Review suspicious items"), tf!("{name} berjalan otomatis dan cocok dengan pola malware.", "{name} starts automatically and matches a malware pattern."), t("Pindai", "Scan"), Go::Scan(Module::Threats));
        }
        if self.access == Access::Missing {
            return make(View::Protection, t("Beri Sapu akses penuh", "Give Sapu full access"), t("Tanpa Full Disk Access, Mail, Safari, dan Tempat Sampah tidak ikut diperiksa.", "Without Full Disk Access, Mail, Safari and the Trash are left out.").into(), t("Buka System Settings", "Open System Settings"), Go::Access);
        }
        if let Some(n) = v.trash.filter(|n| *n > 1_000_000_000) {
            return make(View::Cleanup, t("Tempat Sampah menumpuk", "The Trash is piling up"), tf!("Isinya {}. Lihat dulu sebelum mengosongkannya.", "It holds {}. Have a look before you empty it.", human(n)), t("Lihat Tempat Sampah", "Review Trash"), Go::Scan(Module::Trash));
        }
        let days = v.cleaned.and_then(|c| SystemTime::now().duration_since(c).ok()).map(|d| d.as_secs() / 86_400);
        if days.is_none_or(|d| d >= 14) {
            let body = match days {
                Some(d) => tf!("Terakhir dibersihkan {d} hari lalu. Jalankan Perawatan Cerdas agar Mac tetap lega.", "Last cleaned {d} days ago. Run Smart Care to keep your Mac in shape."),
                None => t("Perawatan Cerdas memeriksa sampah, ancaman, dan duplikat sekaligus.", "Smart Care checks for junk, threats and duplicates in one go.").into(),
            };
            return make(View::Care, t("Saatnya merawat Mac Anda", "It's time to care for your Mac"), body, t("Jalankan Perawatan Cerdas", "Run Smart Care"), Go::Care);
        }
        let today = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400);
        match today % 3 {
            0 => make(View::Lens, t("Lihat apa yang memakan ruang", "See what takes up space"), t("Peta Disk menggambar tiap folder sesuai ukurannya.", "The Disk Map draws every folder by its size.").into(), t("Buka Peta Disk", "Open Disk Map"), Go::Show(View::Lens)),
            1 => make(View::Clutter, t("Cari berkas kembar", "Look for duplicates"), t("Salinan yang sama persis sering tersisa di Downloads dan Documents.", "Exact copies often linger in Downloads and Documents.").into(), t("Cari duplikat", "Find Duplicates"), Go::Scan(Module::Duplicates)),
            _ => make(View::Care, t("Bersihkan layar sebentar", "Give your screen a quick clean"), t("Layar digelapkan dan tombol diabaikan, jadi Anda bisa mengelapnya dengan tenang.", "The screen goes dark and keys are ignored, so you can wipe it in peace.").into(), t("Bersihkan layar", "Clean the Screen"), Go::CleanScreen),
        }
    }

    /// The panel beside, for the chosen tile. Returns the height it needs.
    pub fn details(&mut self, ui: &mut Ui) -> f32 {
        ui.spacing_mut().interact_size = Vec2::ZERO;
        let Some(tab) = self.tab else { return self.heights[1] };
        let o = ui.max_rect().min;
        backdrop(ui, Rect::from_min_size(o, vec2(WIDTH, self.heights[1])));
        let s = self.stat.clone().unwrap_or_default();
        let v = self.vitals.clone().unwrap_or_default();
        let title = match tab {
            Tab::Protection => View::Protection.name(),
            Tab::Disk => t("Disk Mac", "Mac Disk"),
            Tab::Memory => t("Memori", "Memory"),
            Tab::Battery => t("Baterai", "Battery"),
            Tab::Cpu if !v.chip.is_empty() => &v.chip,
            Tab::Cpu => "CPU",
            Tab::Network => t("Jaringan", "Network"),
            Tab::Devices => t("Perangkat Terhubung", "Connected Devices"),
            Tab::Settings => t("Pengaturan", "Settings"),
        };
        left(ui, o.x + 18.0, o.y + 27.0, title, 15.0, true, Color32::WHITE, WIDTH - 36.0);
        let y = o.y + 56.0;
        let end = match tab {
            Tab::Protection => self.protection_details(ui, o.x, y, &v),
            Tab::Disk => self.disk_details(ui, o.x, y, &s, &v),
            Tab::Memory => self.memory_details(ui, o.x, y, &s, &v),
            Tab::Battery => self.battery_details(ui, o.x, y, &v),
            Tab::Cpu => self.cpu_details(ui, o.x, y, &s, &v),
            Tab::Network => self.network_details(ui, o.x, y, &s, &v),
            Tab::Devices => self.device_details(ui, o.x, y, &v),
            Tab::Settings => self.settings(ui, o.x, y),
        };
        end + 14.0 - o.y
    }

    fn protection_details(&mut self, ui: &mut Ui, x: f32, y: f32, v: &Vitals) -> f32 {
        let n = v.startup.suspicious.len();
        let color = if n > 0 { WARN } else { Color32::from_rgb(92, 196, 74) };
        let c = pos2(x + WIDTH / 2.0, y + 62.0);
        look::glow(ui.painter(), c, 100.0, color.gamma_multiply(0.3));
        glyph(ui.painter(), Glyph::Shield(n == 0), c, 46.0, color);
        let verdict = if n > 0 { tf!("{n} item perlu ditinjau", "{n} items to review") } else { t("Tidak ada item mencurigakan", "No suspicious items").to_owned() };
        put(ui, pos2(c.x, y + 134.0), egui::Align2::CENTER_CENTER, &verdict, 15.0, true, Color32::WHITE, WIDTH - 40.0);
        let mut y = y + 160.0;
        for (name, why) in v.startup.suspicious.iter().take(3) {
            let r = Rect::from_min_size(pos2(x + EDGE, y), vec2(WIDTH - 2.0 * EDGE, 52.0));
            slab(ui, r, 15);
            left(ui, r.left() + 12.0, y + 18.0, name, 13.0, true, WARN, r.width() - 24.0);
            left(ui, r.left() + 12.0, y + 36.0, why, 11.5, false, DIM, r.width() - 24.0);
            y += 52.0 + EDGE;
        }
        let [a, b] = halves(x, y, 122.0);
        note(ui, a, None, t("Item otomatis", "Startup items"), &v.startup.checked.to_string(), Color32::WHITE, t("Program yang berjalan sendiri, dicocokkan dengan pola malware.", "Programs that start by themselves, compared with malware patterns."));
        if link(ui, a.right() - 12.0, a.bottom() - 18.0, t("Pindai Lengkap", "Full Scan")) {
            self.acts.push(Go::Scan(Module::Threats));
        }
        let (state, color) = match self.access { Access::Granted => (t("Aktif", "On"), MINT), Access::Missing => (t("Belum", "Off"), WARN), Access::Unknown => ("–", DIM) };
        note(ui, b, None, t("Akses penuh", "Full access"), state, color, t("Dipakai untuk memeriksa folder yang dilindungi macOS.", "Lets Sapu check folders that macOS protects."));
        if self.access != Access::Granted && link(ui, b.right() - 12.0, b.bottom() - 18.0, t("Atur", "Set Up")) {
            self.acts.push(Go::Access);
        }
        y += 122.0 + 12.0;
        y + words(ui, x + 18.0, y, t("Pemeriksaan ini berjalan saat panel dibuka, bukan terus-menerus, dan bukan pengganti antivirus.", "This check runs when the panel opens, not all the time, and does not replace an antivirus."), 11.5, DIM, WIDTH - 36.0)
    }

    /// Large ring on the left with a value in its middle.
    fn dial(ui: &Ui, x: f32, y: f32, figure: &str, under: &str) -> egui::Pos2 {
        let c = pos2(x + 134.0, y + 100.0);
        ui.painter().circle_filled(c, 97.0, glass(10));
        put(ui, c - vec2(0.0, 7.0), egui::Align2::CENTER_CENTER, figure, 24.0, true, Color32::WHITE, 130.0);
        put(ui, c + vec2(0.0, 16.0), egui::Align2::CENTER_CENTER, under, 11.5, false, DIM, 130.0);
        c
    }

    fn legend(ui: &Ui, x: f32, y: f32, rows: &[(String, String, Color32)]) {
        let top = y + 100.0 - rows.len() as f32 * 20.0;
        for (i, (name, value, color)) in rows.iter().enumerate() {
            let y = top + 40.0 * i as f32;
            ui.painter().circle_filled(pos2(x + 268.0, y + 10.0), 4.5, *color);
            left(ui, x + 282.0, y + 10.0, name, 12.0, false, DIM, 136.0);
            left(ui, x + 282.0, y + 26.0, value, 12.0, true, Color32::WHITE, 136.0);
        }
    }

    fn disk_details(&mut self, ui: &mut Ui, x: f32, y: f32, s: &Snapshot, v: &Vitals) -> f32 {
        let used = s.disk_total - s.disk_free.min(s.disk_total);
        let c = Self::dial(ui, x, y, &human(s.disk_free), &tf!("dari {} tersedia", "of {} available", human(s.disk_total)));
        let f = percent(used, s.disk_total);
        sector(ui.painter(), c, 84.0, 24.0, 0.0, f, if f > 0.9 { BAD } else { HUES[0] });
        Self::legend(ui, x, y, &[(t("Terpakai", "Used").into(), human(used), HUES[0]), (t("Tersedia", "Available").into(), human(s.disk_free), glass(90))]);
        let y = y + 220.0;
        let [a, b] = halves(x, y, 122.0);
        note(ui, a, Some(Glyph::Trash), t("Sampah", "Trash"), &v.trash.map_or("–".into(), human), Color32::WHITE,
            if v.trash.is_some() { t("Tetap memakan ruang sampai dikosongkan.", "Still takes up space until you empty it.") } else { t("Perlu Full Disk Access untuk melihat isinya.", "Needs Full Disk Access to look inside.") });
        let (label, go) = if v.trash.is_some() { (t("Lihat", "Review"), Go::Scan(Module::Trash)) } else { (t("Atur", "Set Up"), Go::Access) };
        if link(ui, a.right() - 12.0, a.bottom() - 18.0, label) {
            self.acts.push(go);
        }
        note(ui, b, Some(Glyph::Drive), View::Lens.name(), "", Color32::WHITE, t("Lihat folder mana yang paling besar.", "See which folders are the largest."));
        if link(ui, b.right() - 12.0, b.bottom() - 18.0, t("Buka", "Open")) {
            self.acts.push(Go::Show(View::Lens));
        }
        b.bottom()
    }

    fn memory_details(&mut self, ui: &mut Ui, x: f32, y: f32, s: &Snapshot, v: &Vitals) -> f32 {
        let free = s.mem_total - s.mem_used.min(s.mem_total);
        let c = Self::dial(ui, x, y, &human(free), &tf!("dari {} tersedia", "of {} available", human(s.mem_total)));
        let parts = v.memory.map_or(vec![(t("Terpakai", "Used"), s.mem_used, HUES[0])], |m| vec![
            (t("Aktif", "Active"), m.active, Color32::from_rgb(92, 172, 255)),
            (t("Tetap", "Wired"), m.wired, Color32::from_rgb(74, 122, 255)),
            (t("Terkompresi", "Compressed"), m.compressed, Color32::from_rgb(104, 72, 246)),
        ]);
        let mut from = 0.0;
        for (_, n, color) in &parts {
            let to = from + percent(*n, s.mem_total);
            sector(ui.painter(), c, 84.0, 24.0, from, (to - 0.004).max(from), *color);
            from = to;
        }
        Self::legend(ui, x, y, &parts.iter().map(|(n, b, c)| (n.to_string(), human(*b), *c)).collect::<Vec<_>>());
        let y = self.freeing_card(ui, x, y + 220.0);
        let [a, b] = halves(x, y, 104.0);
        let pressure = v.pressure.unwrap_or((percent(s.mem_used, s.mem_total) * 100.0) as u8);
        note(ui, a, None, t("Tekanan", "Pressure"), &format!("{pressure}%"), if pressure > 80 { WARN } else { Color32::WHITE },
            if pressure > 80 { t("Memori hampir penuh. Tutup aplikasi yang tidak dipakai.", "Memory is almost full. Quit apps you do not use.") } else { t("Mac Anda siap menjalankan lebih banyak tugas.", "Your Mac is ready to take on more tasks.") });
        note(ui, b, None, "Swap", &human(s.swap_used), Color32::WHITE, t("Ruang disk yang dipakai saat memori penuh.", "Disk space used when memory is full."));
        self.consumers(ui, x, a.bottom() + 24.0, &s.by_memory, |c| human(c.mem))
    }

    /// How freeing memory goes, or went. Returns where the next card starts.
    fn freeing_card(&self, ui: &Ui, x: f32, y: f32) -> f32 {
        let (title, detail, color) = match (&self.freeing, &self.freed) {
            (Some(now), _) => (now.title(), now.detail(), Color32::WHITE),
            (None, Some(Ok(n))) => (t("Selesai", "Done"), performance::freed_text(*n), GOOD),
            (None, Some(Err(e))) => (t("RAM tidak dibebaskan", "RAM was not freed"), e.clone(), BAD),
            (None, None) => return y,
        };
        let r = Rect::from_min_size(pos2(x + EDGE, y), vec2(WIDTH - 2.0 * EDGE, 74.0));
        slab(ui, r, 24);
        left(ui, r.left() + 14.0, r.top() + 19.0, title, 13.5, true, color, r.width() - 28.0);
        left(ui, r.left() + 14.0, r.top() + 38.0, &detail, 12.0, false, DIM, r.width() - 28.0);
        let track = Rect::from_min_size(pos2(r.left() + 14.0, r.bottom() - 18.0), vec2(r.width() - 28.0, 6.0));
        ui.painter().rect_filled(track, 3.0, glass(26));
        if self.freeing.is_some() {
            // How long it takes is not known, so the bar moves without claiming a share.
            let at = (ui.input(|i| i.time) as f32 * 0.7).fract() * 1.35 - 0.35;
            let part = Rect::from_x_y_ranges(track.left() + track.width() * at..=track.left() + track.width() * (at + 0.35), track.y_range());
            ui.painter().rect_filled(part.intersect(track), 3.0, HUES[0]);
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        } else {
            ui.painter().rect_filled(track, 3.0, color);
        }
        r.bottom() + EDGE
    }

    fn battery_details(&mut self, ui: &mut Ui, x: f32, y: f32, v: &Vitals) -> f32 {
        let Some(p) = &v.power else { return y };
        let c = Self::dial(ui, x, y, &format!("{}%", p.battery.percent), "");
        const TICKS: usize = 40;
        for i in 0..TICKS {
            let on = i * 100 < p.battery.percent as usize * TICKS;
            let from = i as f32 / TICKS as f32;
            sector(ui.painter(), c, 84.0, 22.0, from, from + 0.019, if on { battery_color(p.battery.percent) } else { glass(18) });
        }
        let state = if p.battery.charging { t("Terhubung ke daya", "Plugged in") } else { t("Memakai baterai", "On battery") };
        left(ui, x + 262.0, y + 58.0, state, 14.0, true, Color32::WHITE, 156.0);
        words(ui, x + 262.0, y + 72.0, &remaining(p), 11.5, DIM, 150.0);
        if let Some(n) = p.cycles {
            left(ui, x + 262.0, y + 124.0, &n.to_string(), 14.0, true, Color32::WHITE, 150.0);
            left(ui, x + 262.0, y + 142.0, t("siklus pengisian", "charge cycles"), 11.5, false, DIM, 150.0);
        }
        let y = y + 220.0;
        let [a, b] = halves(x, y, 104.0);
        let worn = p.health.is_some_and(|h| h < 80);
        note(ui, a, Some(Glyph::Heart), t("Kesehatan", "Health"), &p.health.map_or("–".into(), |h| format!("{h}%")), if worn { WARN } else { Color32::WHITE },
            match p.health {
                None => t("Mac ini tidak melaporkannya.", "This Mac does not report it."),
                Some(_) if worn => t("Kapasitasnya jauh berkurang. Pertimbangkan servis.", "It has lost much capacity. Consider a service."),
                Some(_) => t("Kapasitas dibandingkan saat baru. Masih baik.", "Capacity compared with new. Still good."),
            });
        let hot = p.temperature.is_some_and(|c| c > 40.0);
        note(ui, b, Some(Glyph::Heat), t("Suhu", "Temperature"), &p.temperature.map_or("–".into(), |c| format!("{c:.0}°C")), if hot { WARN } else { Color32::WHITE },
            if p.temperature.is_none() { t("Mac ini tidak melaporkannya.", "This Mac does not report it.") } else if hot { t("Lebih panas dari biasanya. Jauhkan dari panas.", "Warmer than usual. Keep it away from heat.") } else { t("Dalam rentang yang wajar.", "Within the normal range.") });
        a.bottom()
    }

    fn cpu_details(&mut self, ui: &mut Ui, x: f32, y: f32, s: &Snapshot, v: &Vitals) -> f32 {
        let r = Rect::from_min_size(pos2(x + 16.0, y), vec2(270.0, 140.0));
        let p = ui.painter();
        for i in 0..=18 {
            p.vline(r.left() + i as f32 * 15.0, r.y_range(), Stroke::new(1.0, glass(8)));
        }
        for i in 0..=10 {
            p.hline(r.x_range(), r.top() + i as f32 * 14.0, Stroke::new(1.0, glass(8)));
        }
        curve(p, r, &self.cpu, 100.0, HUES[0]);
        for (i, (value, name, color)) in [(format!("{:.0}%", 100.0 - s.cpu), t("Tersedia", "Available"), glass(60)), (format!("{:.0}%", s.cpu), t("Terpakai", "In use"), HUES[0]), (s.cores.to_string(), t("Core", "Cores"), HUES[5])].iter().enumerate() {
            let y = y + 48.0 * i as f32;
            ui.painter().rect_filled(Rect::from_min_size(pos2(x + 304.0, y + 2.0), vec2(4.0, 36.0)), 2.0, *color);
            left(ui, x + 318.0, y + 11.0, value, 14.0, true, Color32::WHITE, 100.0);
            left(ui, x + 318.0, y + 29.0, name, 12.0, false, DIM, 100.0);
        }
        let y = y + 162.0;
        let [a, b] = halves(x, y, 104.0);
        let long = s.uptime > 7 * 86_400;
        note(ui, a, Some(Glyph::Clock), t("Menyala", "Uptime"), &uptime(s.uptime), if long { WARN } else { Color32::WHITE },
            if long { t("Sudah lebih dari seminggu. Mulai ulang Mac sesekali.", "Over a week now. Restart your Mac once in a while.") } else { t("Sejak Mac terakhir dimulai ulang.", "Since your Mac last restarted.") });
        let hot = v.temperature.is_some_and(|c| c > 85.0);
        note(ui, b, Some(Glyph::Heat), t("Suhu", "Temperature"), &v.temperature.map_or("–".into(), |c| format!("{c:.0}°C")), if hot { WARN } else { Color32::WHITE },
            if v.temperature.is_none() { t("Mac ini tidak melaporkannya.", "This Mac does not report it.") } else if hot { t("Sedang bekerja keras. Kipas atau macOS akan mendinginkannya.", "Working hard. The fans or macOS will cool it down.") } else { t("Dalam rentang yang wajar.", "Within the normal range.") });
        self.consumers(ui, x, a.bottom() + 24.0, &s.by_cpu, |c| format!("{:.1}%", c.cpu))
    }

    fn consumers(&mut self, ui: &mut Ui, x: f32, y: f32, list: &[Consumer], value: impl Fn(&Consumer) -> String) -> f32 {
        left(ui, x + 18.0, y + 6.0, t("Pemakai Terbesar", "Top Consumers"), 14.5, true, DIM, 300.0);
        let mut y = y + 38.0;
        for c in list {
            let icon = Rect::from_center_size(pos2(x + 28.0, y), Vec2::splat(22.0));
            let picture = c.app.as_ref().and_then(|path| {
                if !self.icons.contains_key(path) {
                    let tex = apps::read_app(path).and_then(|a| apps::icon(&a)).map(|(w, h, px)| ui.ctx().load_texture(c.name.as_str(), egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px), egui::TextureOptions::LINEAR));
                    self.icons.insert(path.clone(), tex);
                }
                self.icons[path].as_ref()
            });
            match picture {
                Some(tex) => { ui.painter().image(tex.id(), icon, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }
                None => look::letter(ui.painter(), &c.name, icon.center(), 19.0),
            }
            left(ui, x + 50.0, y, &c.name, 12.5, false, Color32::WHITE, 210.0);
            right(ui, x + 342.0, y, &value(c), 12.5, false, Color32::WHITE);
            // Only real apps can be asked to quit in the usual way, with a chance to save.
            if c.pid != 0 && c.app.as_ref().is_some_and(|a| !a.ends_with("Finder.app") && !a.ends_with("Sapu.app")) && link(ui, x + 408.0, y, t("Keluar", "Quit")) {
                self.acts.push(Go::QuitApp(c.pid));
            }
            y += 33.0;
        }
        y - 14.0
    }

    fn network_details(&mut self, ui: &mut Ui, x: f32, y: f32, s: &Snapshot, v: &Vitals) -> f32 {
        let r = Rect::from_min_size(pos2(x + EDGE, y), vec2(WIDTH - 2.0 * EDGE, 54.0));
        slab(ui, r, 18);
        glyph(ui.painter(), Glyph::Wifi, pos2(r.left() + 25.0, r.center().y), 11.0, Color32::WHITE);
        let on = v.link.is_some();
        left(ui, r.left() + 50.0, y + 19.0, v.link.as_deref().unwrap_or(t("Tidak terhubung", "Offline")), 13.5, true, Color32::WHITE, 320.0);
        left(ui, r.left() + 50.0, y + 37.0, if on { t("Sambungan yang sedang dipakai", "The connection in use") } else { t("Periksa Wi-Fi atau kabel jaringan", "Check Wi-Fi or the network cable") }, 11.5, false, DIM, 320.0);
        let y = r.bottom() + EDGE;
        let [a, b] = halves(x, y, 112.0);
        for (r, name, now, history, color) in [(a, t("Unduh", "Download"), s.rx_per_s, &self.down, HUES[0]), (b, t("Unggah", "Upload"), s.tx_per_s, &self.up, HUES[3])] {
            slab(ui, r, 18);
            left(ui, r.left() + 12.0, r.top() + 20.0, name, 13.0, true, Color32::WHITE, 90.0);
            right(ui, r.right() - 12.0, r.top() + 20.0, &rate(now), 12.0, false, Color32::WHITE);
            let top = history.iter().copied().fold(20_000.0, f32::max);
            curve(ui.painter(), Rect::from_min_max(pos2(r.left() + 6.0, r.top() + 42.0), r.max - vec2(8.0, 8.0)), history, top, color);
        }
        let y = a.bottom() + 28.0;
        left(ui, x + 18.0, y, t("Uji Sambungan Anda", "Test Your Connection"), 14.5, true, DIM, 380.0);
        let c = pos2(x + 104.0, y + 92.0);
        ui.painter().circle_filled(c, 74.0, glass(8));
        let hit = Rect::from_center_size(c, Vec2::splat(120.0));
        let resp = ui.interact(hit, egui::Id::unique("uji"), if self.testing { Sense::hover() } else { Sense::click() });
        let label = if self.testing { t("Menguji…", "Testing…") } else { t("Uji kecepatan", "Test speed") };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !self.testing, label));
        ui.painter().circle_filled(c, 60.0, glass(if resp.hovered() && !self.testing { 56 } else { 38 }));
        ui.painter().circle_stroke(c, 60.0, Stroke::new(1.0, glass(70)));
        if self.testing {
            let turn = ui.input(|i| i.time) as f32 * 0.7;
            sector(ui.painter(), c, 67.0, 3.0, turn, turn + 0.28, Color32::WHITE);
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
        put(ui, c, egui::Align2::CENTER_CENTER, label, 13.0, true, Color32::WHITE, 108.0);
        if resp.clicked() {
            self.acts.push(Go::Speed);
        }
        let (tx, ty) = (x + 206.0, y + 40.0);
        let mbps = |v: f64| format!("{:.0} Mbps", v / 1e6);
        match &self.speed {
            Some(Ok(speed)) if !self.testing => for (i, (name, value)) in [(t("Unduh", "Download"), speed.down), (t("Unggah", "Upload"), speed.up)].into_iter().enumerate() {
                left(ui, tx, ty + 20.0 + 50.0 * i as f32, &mbps(value), 20.0, true, Color32::WHITE, 200.0);
                left(ui, tx, ty + 40.0 + 50.0 * i as f32, name, 11.5, false, DIM, 200.0);
            },
            Some(Err(e)) if !self.testing => { words(ui, tx, ty + 24.0, e, 12.0, BAD, 206.0); }
            _ => {
                left(ui, tx, ty + 22.0, t("Cara kerjanya", "How it works"), 13.0, true, Color32::WHITE, 200.0);
                words(ui, tx, ty + 34.0, t("Memakai alat bawaan macOS yang bertukar data dengan server Apple, sekitar 20 detik. Di paket data, kuotanya ikut terpakai.", "Uses a tool built into macOS that exchanges data with Apple's servers for about 20 seconds. It counts towards a data plan."), 11.5, DIM, 206.0);
            }
        }
        c.y + 80.0
    }

    fn device_details(&mut self, ui: &mut Ui, x: f32, y: f32, v: &Vitals) -> f32 {
        let mut y = y;
        if v.devices.is_empty() && v.drives.is_empty() {
            return y + words(ui, x + 18.0, y, t("Tidak ada perangkat Bluetooth atau drive eksternal yang terhubung.", "No Bluetooth devices or external drives are connected."), 12.5, DIM, WIDTH - 36.0);
        }
        for pair in v.devices.chunks(2) {
            for (d, r) in pair.iter().zip(halves(x, y, 118.0)) {
                slab(ui, r, 18);
                let c = r.min + vec2(30.0, 30.0);
                ui.painter().circle_stroke(c, 17.0, Stroke::new(3.0, Color32::from_black_alpha(80)));
                glyph(ui.painter(), Glyph::Bluetooth, c, 7.5, Color32::WHITE);
                match d.battery {
                    Some(b) => {
                        sector(ui.painter(), c, 17.0, 3.0, 0.0, b as f32 / 100.0, battery_color(b));
                        right(ui, r.right() - 14.0, c.y, &format!("{b}%"), 17.0, true, if b <= 20 { BAD } else { Color32::WHITE });
                    }
                    None => { right(ui, r.right() - 14.0, c.y, t("Tanpa data baterai", "No battery data"), 11.0, false, DIM); }
                }
                left(ui, r.left() + 13.0, r.bottom() - 36.0, &d.name, 13.0, true, Color32::WHITE, HALF - 26.0);
                left(ui, r.left() + 13.0, r.bottom() - 18.0, "Bluetooth", 11.5, false, DIM, HALF - 26.0);
            }
            y += 118.0 + EDGE;
        }
        if !v.drives.is_empty() {
            left(ui, x + 18.0, y + 14.0, t("Drive Eksternal", "External Drives"), 14.0, true, DIM, 300.0);
            y += 34.0;
        }
        for d in &v.drives {
            let r = Rect::from_min_size(pos2(x + EDGE, y), vec2(WIDTH - 2.0 * EDGE, 72.0));
            slab(ui, r, 18);
            glyph(ui.painter(), Glyph::Drive, pos2(r.left() + 30.0, r.center().y), 13.0, Color32::from_rgb(214, 208, 234));
            left(ui, r.left() + 58.0, y + 18.0, &d.name, 13.0, true, Color32::WHITE, 230.0);
            if link(ui, r.right() - 14.0, y + 18.0, t("Keluarkan", "Eject")) {
                self.acts.push(Go::Eject(d.path.clone()));
            }
            let bar = Rect::from_min_max(pos2(r.left() + 58.0, y + 34.0), pos2(r.right() - 14.0, y + 38.0));
            ui.painter().rect_filled(bar, 2.0, glass(26));
            let used = percent(d.total - d.free.min(d.total), d.total);
            ui.painter().rect_filled(bar.with_max_x(bar.left() + bar.width() * used), 2.0, if used > 0.9 { WARN } else { Color32::WHITE });
            left(ui, r.left() + 58.0, y + 55.0, &tf!("Tersedia: {} dari {}", "Available: {} of {}", human(d.free), human(d.total)), 11.5, false, DIM, 320.0);
            y += 72.0 + EDGE;
        }
        if let Some(Err(e)) = &self.note {
            y += words(ui, x + 18.0, y, e, 11.5, BAD, WIDTH - 36.0) + 6.0;
        }
        y - 6.0
    }

    fn settings(&mut self, ui: &mut Ui, x: f32, y: f32) -> f32 {
        let mut y = y;
        let mut row = |ui: &mut Ui, title: &str, sub: &str, add: &mut dyn FnMut(&mut Ui)| {
            let r = Rect::from_min_size(pos2(x + EDGE, y), vec2(WIDTH - 2.0 * EDGE, 54.0));
            slab(ui, r, 18);
            left(ui, r.left() + 14.0, y + 19.0, title, 13.0, true, Color32::WHITE, 220.0);
            left(ui, r.left() + 14.0, y + 37.0, sub, 11.5, false, DIM, 220.0);
            let mut side = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(12.0, 8.0))).layout(Layout::right_to_left(Align::Center)).id_salt(title));
            add(&mut side);
            y += 54.0 + EDGE;
        };
        let (mut english, mut sound, mut percent, mut at_login) = (lang::english(), !self.muted, self.percent, self.login == login::State::On);
        let hint = if self.login == login::State::Blocked { t("Diblokir di System Settings", "Blocked in System Settings") } else { t("Hanya ikon di menu bar", "Only the menu bar icon") };
        row(ui, t("Buka saat login", "Open at login"), hint, &mut |ui| switch(ui, &mut at_login, t("Buka saat login", "Open at login")));
        row(ui, t("Bahasa", "Language"), t("Juga untuk jendela utama", "Also for the main window"), &mut |ui| {
            ui.allocate_ui_with_layout(vec2(172.0, 34.0), Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().interact_size.y = 28.0;
                tabs(ui, &mut english, &[(false, "Indonesia"), (true, "English")]);
            });
        });
        row(ui, t("Efek suara", "Sound effects"), t("Saat menekan tombol dan selesai", "On clicks and when a job ends"), &mut |ui| switch(ui, &mut sound, t("Efek suara", "Sound effects")));
        row(ui, t("Beban CPU di menu bar", "CPU load in the menu bar"), t("Angka di samping ikon Sapu", "The figure beside the Sapu icon"), &mut |ui| switch(ui, &mut percent, t("Beban CPU di menu bar", "CPU load in the menu bar")));
        if english != lang::english() {
            self.acts.push(Go::English(english));
        }
        if sound == self.muted {
            self.acts.push(Go::Muted(!sound));
        }
        if at_login != (self.login == login::State::On) {
            self.acts.push(Go::Login(at_login));
        }
        if percent != self.percent {
            self.acts.push(Go::Percent(percent));
        }
        y += 14.0;
        if link(ui, x + WIDTH - 24.0, y, t("Keluar dari Sapu", "Quit Sapu")) {
            self.acts.push(Go::Quit);
        }
        let about = View::About.name();
        let w = fitted(ui, about, FontId::new(13.0, look::bold_family()), LINK, 200.0).size().x;
        if link(ui, x + 24.0 + w, y, about) {
            self.acts.push(Go::Show(View::About));
        }
        y + 12.0
    }

    /// A dark screen that ignores the mouse and keys until Esc is held.
    fn black(&mut self, ui: &mut Ui) {
        const HOLD: f32 = 3.0;
        let ctx = ui.ctx().clone();
        let Some(c) = &mut self.cleaning else { return };
        let (held, focused) = ctx.input(|i| (i.key_down(egui::Key::Escape), i.viewport().focused == Some(true)));
        if !c.seen && !focused {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        let left_behind = c.seen && !focused;
        c.seen |= focused;
        c.held = if held { c.held.or(Some(Instant::now())) } else { None };
        let done = c.held.map_or(0.0, |s| s.elapsed().as_secs_f32() / HOLD);
        let r = ui.max_rect();
        ui.painter().rect_filled(r, 0.0, Color32::BLACK);
        ctx.set_cursor_icon(egui::CursorIcon::None);
        let grey = Color32::from_gray(120);
        put(ui, r.center() - vec2(0.0, 12.0), egui::Align2::CENTER_CENTER, t("Silakan bersihkan layarnya", "Go ahead and wipe the screen"), 20.0, true, grey, r.width());
        put(ui, r.center() + vec2(0.0, 16.0), egui::Align2::CENTER_CENTER, t("Tahan Esc selama 3 detik untuk selesai", "Hold Esc for 3 seconds to finish"), 14.0, false, Color32::from_gray(90), r.width());
        if done > 0.0 {
            sector(ui.painter(), r.center() + vec2(0.0, 62.0), 14.0, 3.0, 0.0, done.min(1.0), grey);
            ctx.request_repaint();
        }
        if done >= 1.0 || left_behind {
            self.cleaning = None;
            wake(&ctx);
        }
    }
}

fn percent(part: u64, whole: u64) -> f32 {
    (part as f32 / whole.max(1) as f32).min(1.0)
}

fn remaining(p: &vitals::Power) -> String {
    match (p.minutes, p.battery.charging) {
        (Some(m), true) => tf!("Penuh dalam {}", "Full in {}", duration(m)),
        (Some(m), false) => tf!("Sisa {}", "{} remaining", duration(m)),
        (None, true) => t("Terhubung ke daya", "Plugged in").into(),
        (None, false) => t("Menghitung sisa waktu…", "Estimating time left…").into(),
    }
}

pub(super) fn switch(ui: &mut Ui, on: &mut bool, name: &str) {
    let (r, resp) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, name));
    let k = ui.ctx().animate_bool(resp.id, *on);
    ui.painter().rect_filled(r, 11.0, blend(Color32::from_rgb(74, 62, 122), Color32::from_rgb(88, 110, 255), k));
    if resp.has_focus() {
        ui.painter().rect_stroke(r, 11.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Outside);
    }
    ui.painter().circle_filled(pos2(egui::lerp(r.left() + 11.0..=r.right() - 11.0, k), r.center().y), 9.0, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_stay_on_the_screen_of_the_icon() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0));
        let icon = |x: f32| Rect::from_min_size(pos2(x, 0.0), vec2(30.0, 24.0));
        let p = Place::new(icon(1400.0), screen);
        assert_eq!((p.main.x, p.side.x, p.main.y), (1002.0, 568.0, 29.0));
        let p = Place::new(icon(300.0), screen);
        assert!(p.main.x >= 8.0 && p.side.x >= p.main.x + WIDTH, "{p:?}");
        // A second screen to the left has negative coordinates.
        let left = Rect::from_min_size(pos2(-1920.0, 0.0), vec2(1920.0, 1080.0));
        let p = Place::new(icon(-40.0), left);
        assert!(p.main.x + WIDTH <= -8.0 && p.side.x >= -1920.0, "{p:?}");
    }

    #[test]
    fn small_screens_leave_out_the_recommendation() {
        let icon = Rect::from_min_size(pos2(900.0, 0.0), vec2(30.0, 30.0));
        let tall = |h: f32| Place::new(icon, Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, h))).tall;
        assert!(tall(768.0) && !tall(665.0));
    }

    #[test]
    fn times_read_naturally() {
        sapu_core::lang::set_english(false);
        assert_eq!((duration(132).as_str(), duration(9).as_str(), uptime(190_800).as_str()), ("2 j 12 mnt", "9 mnt", "2 hr 5 j"));
    }
}
