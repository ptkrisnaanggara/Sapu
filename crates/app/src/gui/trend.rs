//! Free space over time, and which folders grew.

use super::settings::ago;
use super::*;
use sapu_core::trend::{self, Growth, Sizes, Space};

const HEIGHT: f32 = 150.0;

/// Free space as a line. The scale fits the values, so its ends are written next to it.
fn chart(ui: &mut Ui, points: &[Space]) {
    let (full, resp) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    let r = Rect::from_min_max(full.min + vec2(0.0, 8.0), pos2(full.right() - 74.0, full.bottom() - 24.0));
    let (low, high) = points.iter().fold((u64::MAX, 0), |a, p| (a.0.min(p.free), a.1.max(p.free)));
    // A flat line belongs in the middle, not blown up into mountains.
    let room = ((high - low) / 8).max(500_000_000);
    let (low, high) = (low.saturating_sub(room), high + room);
    let (first, last) = (points[0].when, points[points.len() - 1].when);
    let at = |s: &Space| pos2(
        r.left() + r.width() * (s.when - first) as f32 / (last - first).max(1) as f32,
        r.bottom() - r.height() * (s.free - low) as f32 / (high - low) as f32,
    );
    let p = ui.painter();
    let small = FontId::proportional(12.0);
    for (k, value) in [(0.0, high), (0.5, low + (high - low) / 2), (1.0, low)] {
        let y = r.top() + r.height() * k;
        p.hline(r.x_range(), y, Stroke::new(1.0, glass(22)));
        p.text(pos2(r.right() + 10.0, y), egui::Align2::LEFT_CENTER, human(value), small.clone(), glass(170));
    }
    p.text(pos2(r.left(), full.bottom()), egui::Align2::LEFT_BOTTOM, ago(first), small.clone(), glass(170));
    p.text(pos2(r.right(), full.bottom()), egui::Align2::RIGHT_BOTTOM, ago(last), small, glass(170));
    let line: Vec<_> = points.iter().map(at).collect();
    let mut under = egui::Mesh::default();
    for (i, q) in line.iter().enumerate() {
        under.colored_vertex(*q, HUES[2].gamma_multiply(0.42));
        under.colored_vertex(pos2(q.x, r.bottom()), Color32::TRANSPARENT);
        if i > 0 {
            let k = i as u32 * 2;
            under.add_triangle(k - 2, k - 1, k);
            under.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(under);
    p.line(line.clone(), Stroke::new(2.4, HUES[2]));
    let near = resp.hover_pos().and_then(|m| (0..line.len()).min_by(|a, b| (line[*a].x - m.x).abs().total_cmp(&(line[*b].x - m.x).abs())));
    let dot = near.unwrap_or(line.len() - 1);
    if near.is_some() {
        p.vline(line[dot].x, r.y_range(), Stroke::new(1.0, glass(90)));
    }
    p.circle(line[dot], 5.0, HUES[2], Stroke::new(2.0, Color32::WHITE));
    if near.is_some() {
        resp.on_hover_text_at_pointer(tf!("{}\n{} kosong", "{}\n{} free", ago(points[dot].when), human(points[dot].free)));
    }
}

impl Sapu {
    pub(super) fn trend_page(&mut self, ui: &mut Ui) {
        self.offer(t("Ukur", "Measure"), t("sekarang", "now").into(), Act::Measure, !self.measuring);
        let points = self.trend.space_since(self.trend_days);
        let Some(now) = points.last() else {
            hero(ui, View::Lens, Object::Bubbles, t("Riwayat ruang", "Space history"), t("Sapu mencatat ruang kosong setiap hari dan folder mana yang membesar. Klik Ukur untuk memulai.", "Sapu notes the free space every day and which folders grew. Click Measure to begin."), None);
            return;
        };
        let was = &points[0];
        let since = ago(was.when).to_lowercase();
        let detail = match now.free as i64 - was.free as i64 {
            _ if points.len() < 2 => t("Catatan dimulai hari ini. Perbandingan muncul mulai besok.", "Records begin today. Comparisons start tomorrow.").to_owned(),
            d if d.abs() < 100_000_000 => tf!("Hampir sama dengan {since}", "About the same as {since}"),
            d if d < 0 => tf!("{} lebih sedikit dibanding {since}", "{} less than {since}", human(d.unsigned_abs())),
            d => tf!("{} lebih banyak dibanding {since}", "{} more than {since}", human(d.unsigned_abs())),
        };
        summary(ui, View::Lens, Object::Bubbles, &tf!("{} kosong", "{} free", human(now.free)), &detail, |ui| {
            ui.horizontal(|ui| tabs(ui, &mut self.trend_days, &[(7, t("Seminggu", "One week")), (30, t("Sebulan", "One month"))]));
        });
        if points.len() > 1 {
            card(ui, |ui| {
                ui.label(RichText::new(t("Ruang kosong", "Free space")).size(15.0).bold());
                chart(ui, points);
            });
        }

        let mut open = None;
        let (title, list) = match self.trend.compare(self.trend_days) {
            Some((old, new)) => (tf!("Membesar sejak {}", "Grew since {}", ago(old.when).to_lowercase()), Some(trend::growth(old, new))),
            None => (t("Folder yang membesar", "Folders that grew").to_owned(), None),
        };
        card(ui, |ui| {
            row(ui, |ui| { ui.label(RichText::new(title).size(15.0).bold()); }, |ui| if let Some(s) = self.trend.sizes.last() {
                ui.label(muted(if self.measuring { t("sedang mengukur…", "measuring…").to_owned() } else { tf!("diukur {}", "measured {}", ago(s.when).to_lowercase()) }));
            });
            match &list {
                None if self.trend.sizes.is_empty() && self.access == Access::Missing => ui.label(muted(t("Pengukuran harian perlu izin Full Disk Access. Anda juga bisa mengukur sendiri lewat tombol di bawah.", "Daily measuring needs Full Disk Access. You can also measure with the button below."))),
                None if self.trend.sizes.is_empty() => ui.label(muted(t("Belum ada pengukuran folder. Klik Ukur untuk membuat yang pertama.", "Folders were not measured yet. Click Measure to make a start."))),
                None => ui.label(muted(t("Pengukuran pertama sudah tersimpan. Perbandingan muncul setelah pengukuran di hari lain.", "The first measurement is saved. Comparisons appear after measuring on another day."))),
                Some(v) if v.is_empty() => ui.label(muted(t("Tidak ada folder yang bertambah lebih dari 100 MB.", "No folder grew by more than 100 MB."))),
                Some(v) => {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let most = v[0].grew;
                    for g in v.iter().take(12) {
                        self.grown(ui, g, most, &mut open);
                    }
                    ui.label(muted(t("Hanya folder. Snapshot Time Machine dan berkas sistem tidak ikut dihitung.", "Folders only. Time Machine snapshots and system files are not counted.")))
                }
            };
        });
        if let Some(path) = open {
            self.show_in_map(path);
        }
    }

    fn grown(&self, ui: &mut Ui, g: &Growth, most: u64, open: &mut Option<PathBuf>) {
        let path = std::path::Path::new(&g.path);
        ui.push_id(&g.path, |ui| look::row_of(ui, 40.0, |ui| {
            look::file_glyph(ui, true);
            let (name, place) = if path == self.env.home { (t("Folder home", "Home folder").to_owned(), String::new()) } else { (fsutil::name(path), path.parent().map(|p| self.env.pretty(p)).unwrap_or_default()) };
            look::two_lines(ui, |ui| { ui.label(RichText::new(name).bold()); }, muted(place));
        }, |ui| {
            if look::reveal_button(ui) {
                reveal(path);
            }
            // Other places would need a scan of the whole disk.
            if path.starts_with(&self.env.home) && ui.add_enabled(self.job.is_none(), egui::Button::new(t("Lihat isinya", "Look inside"))).clicked() {
                *open = Some(path.to_owned());
            }
            ui.allocate_ui_with_layout(vec2(84.0, 20.0), Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(format!("+{}", human(g.grew))).color(WARN).bold()).on_hover_text(tf!("sekarang {}", "now {}", human(g.size))));
            ui.allocate_ui_with_layout(vec2(120.0, 20.0), Layout::left_to_right(Align::Center), |ui| look::bar(ui, g.grew as f32 / most.max(1) as f32, WARN, 5.0));
        }));
    }

    /// Opens a folder in the disk map, scanning first if it is not there yet.
    fn show_in_map(&mut self, path: PathBuf) {
        self.lens_tab = LensTab::Map;
        self.cue(Cue::Tick);
        match &self.lens {
            Some(root) if path.starts_with(&root.path) => self.lens_path = lens::locate(root, &path),
            _ => {
                self.lens_goal = Some(path);
                self.scan_disk(self.env.home.clone());
            }
        }
    }

    pub(super) fn measured(&mut self, sizes: Option<Sizes>, asked: bool) {
        if !asked {
            self.measuring = false;
        }
        let Some(sizes) = sizes else { return };
        self.store(sapu_core::settings::Settings { last_measure: sizes.when, ..self.settings.clone() });
        self.trend.add_sizes(sizes);
        self.noted = None;
        self.note_space(sapu_core::settings::now());
        self.save_trend(asked);
    }

    /// Writes the free space down, at most once an hour.
    pub(super) fn note_space(&mut self, now: u64) {
        let Some(s) = self.stat.as_ref().filter(|s| s.disk_total > 0) else { return };
        if self.noted.is_some_and(|n| n.elapsed() < Duration::from_secs(3600)) {
            return;
        }
        self.noted = Some(std::time::Instant::now());
        self.trend.add_space(now, s.disk_free, s.disk_total);
        self.save_trend(false);
    }

    fn save_trend(&mut self, asked: bool) {
        if let Err(e) = self.trend.save(&self.env) && asked {
            self.notice = Some(Err(tf!("Riwayat ruang tidak bisa disimpan: {e}", "The space history could not be saved: {e}")));
        }
    }

    /// Takes files that just left for iCloud off the lists.
    pub(super) fn offloaded(&mut self) {
        for g in &mut self.offload {
            g.items.retain(|i| {
                let gone = i.selected && !self.failures.iter().any(|f| f.0 == i.path);
                if gone {
                    for a in self.cloud.iter_mut().flatten() {
                        lens::detach(&mut a.tree, &i.path);
                    }
                }
                !gone
            });
        }
        self.offload.retain(|g| !g.items.is_empty());
        // The map still counts what was on this Mac.
        self.lens = None;
        self.lens_path.clear();
        self.lens_picked.clear();
    }
}
