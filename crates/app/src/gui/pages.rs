//! What each section shows.

use super::*;

/// Checkbox lists shared by every module that finds files. Returns what the user wants left alone for good.
fn group_list(ui: &mut Ui, env: &Env, groups: &mut [Group]) -> Option<PathBuf> {
    let mut except = None;
    let stage = Stage::get(ui.ctx());
    let biggest = groups.iter().map(Group::total).max().unwrap_or(0).max(1);
    for (gi, g) in groups.iter_mut().enumerate() {
        ui.scope(|ui| {
            ui.multiply_opacity(stage.enter(0.08 + 0.05 * gi.min(8) as f32));
            card(ui, |ui| group(ui, env, g, gi, biggest, &mut except));
        });
    }
    except
}

fn group(ui: &mut Ui, env: &Env, g: &mut Group, gi: usize, biggest: u64, except: &mut Option<PathBuf>) {
    let id = ui.make_persistent_id(("group", gi, &g.title));
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(gi == 0 || g.keep_one);
    let (n, on) = (g.items.len(), g.items.iter().filter(|i| i.selected).count());
    let read_only = g.removal == Removal::ReadOnly;
    let total = g.total();
    let turn = ui.ctx().animate_bool(id.with("panah"), open);
    let head = ui.scope(|ui| {
        // The whole heading opens the group; its checkbox, drawn later, takes precedence.
        let area = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 28.0));
        let click = ui.interact(area, id.with("kepala"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        click.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, &g.title));
        row(ui, |ui| {
            look::chevron(ui, turn);
            let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 5.0, HUES[gi % HUES.len()]);
            if !g.keep_one && !read_only {
                let mut all = on == n;
                let c = ui.add(egui::Checkbox::without_text(&mut all).indeterminate(on > 0 && on < n));
                if c.clicked() {
                    g.items.iter_mut().for_each(|i| i.selected = all);
                }
            }
            ui.label(RichText::new(&g.title).size(15.0).bold());
            if g.safety == Safety::Review && g.removal != Removal::Offload {
                badge(ui, t("perlu ditinjau", "needs review"), WARN);
            }
        }, |ui| {
            ui.label(RichText::new(human(total)).size(15.0).bold());
            ui.label(muted(count(n)));
        });
        click.clicked()
    }).inner;
    if head {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    if !g.detail.is_empty() {
        ui.label(muted(&g.detail));
    }
    look::bar(ui, percent(total, biggest), HUES[gi % HUES.len()], 4.0);
    if !open {
        return;
    }
    ui.add_space(2.0);
    ui.spacing_mut().item_spacing.y = 3.0;
    for i in 0..n.min(ROWS) {
        // The last unselected copy cannot be ticked.
        let last = g.keep_one && !g.items[i].selected && on + 1 >= n;
        let item = &mut g.items[i];
        let (size, path) = (item.size, item.path.clone());
        let area = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 32.0));
        if ui.rect_contains_pointer(area) {
            ui.painter().rect_filled(area.expand2(vec2(6.0, 0.0)), 8.0, glass(22));
        }
        ui.allocate_ui_with_layout(area.size(), Layout::left_to_right(Align::Center), |ui| {
            row(ui, |ui| {
                if !read_only {
                    ui.add_enabled(!last, egui::Checkbox::without_text(&mut item.selected))
                        .on_disabled_hover_text(t("Minimal satu salinan harus tersisa", "At least one copy has to stay"));
                }
                look::file_glyph(ui, item.path.extension().is_none());
                ui.label(&item.label).on_hover_text(env.pretty(&item.path));
                let place = if item.note.is_empty() { item.path.parent().map(|p| env.pretty(p)).unwrap_or_default() } else { item.note.clone() };
                ui.label(muted(&place)).on_hover_text(&place);
            }, |ui| {
                if look::reveal_button(ui) {
                    reveal(&path);
                }
                // What is in the Trash already is there to be deleted.
                if !read_only && g.removal != Removal::Permanent && look::except_button(ui) {
                    *except = Some(path.clone());
                }
                ui.label(human(size));
            });
        });
    }
    if n > ROWS {
        ui.label(RichText::new(tf!("… dan {} item lain yang lebih kecil, mengikuti pilihan grup", "… and {} smaller items, which follow the group's choice", n - ROWS)).color(WARN));
    }
}

pub(super) fn count(n: usize) -> String {
    if n == 1 { "1 item".to_owned() } else { tf!("{n} item", "{n} items") }
}

fn percent(part: u64, whole: u64) -> f32 {
    part as f32 / whole.max(1) as f32
}

impl Sapu {
    /// Object shown while the open page works.
    pub(super) fn object(&self) -> Object {
        match self.view {
            View::Cleanup => about(self.cleanup).2,
            View::Clutter => about(self.clutter).2,
            v => v.object(),
        }
    }

    pub(super) fn sidebar(&mut self, ui: &mut Ui) {
        // Room for the window buttons that macOS draws over the content.
        ui.add_space(if cfg!(target_os = "macos") { 30.0 } else { 6.0 });
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.label(RichText::new("Sapu").size(21.0).bold());
        });
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        for v in NAV {
            if look::nav_item(ui, v, self.view == v) && self.view != v {
                self.view = v;
                self.cue(Cue::Tick);
                if v == View::Settings {
                    self.menu.lock().unwrap().login = login::state(&self.env);
                }
            }
        }
        let (mut english, mut toggle, mut open) = (lang::english(), false, false);
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0), Layout::left_to_right(Align::Center), |ui| {
                ui.add_enabled_ui(self.job.is_none(), |ui| tabs(ui, &mut english, &[(false, "Indonesia"), (true, "English")]));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| toggle = look::speaker(ui, !self.muted));
            });
            if let Some(s) = &self.stat {
                let gauges = [
                    ("CPU", s.cpu / 100.0, HUES[0]),
                    ("RAM", percent(s.mem_used, s.mem_total), HUES[3]),
                    ("Disk", percent(s.disk_total - s.disk_free.min(s.disk_total), s.disk_total), HUES[2]),
                ];
                let free = tf!("{} disk tersisa", "{} of disk free", human(s.disk_free));
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 116.0), Layout::top_down(Align::Min), |ui| open = look::gauges(ui, gauges, &free));
            }
        });
        if open {
            self.view = View::Status;
            self.cue(Cue::Tick);
        }
        if toggle {
            self.set_muted(!self.muted);
        }
        if english != lang::english() {
            self.set_english(english);
        }
    }

    /// One bar for every page: its title or its tabs, and extra actions on the right.
    pub(super) fn toolbar(&mut self, ui: &mut Ui, busy: bool) {
        let bar = ui.max_rect().expand2(vec2(18.0, 0.0));
        let grip = ui.interact(bar, ui.scope_id().with("geser"), Sense::click_and_drag());
        if grip.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if grip.double_clicked() {
            let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
        }
        ui.painter().hline(bar.x_range(), bar.bottom(), Stroke::new(1.0, Color32::from_black_alpha(80)));
        ui.painter().hline(bar.x_range(), bar.bottom() - 1.0, Stroke::new(1.0, glass(24)));
        let (tools, mut act) = (std::mem::take(&mut self.tools), None);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            for (label, a) in tools.iter().filter(|_| !busy) {
                if ui.button(*label).clicked() {
                    act = Some(a.clone());
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let named = |all: &[Module]| all.iter().map(|m| (*m, about(*m).0)).collect::<Vec<_>>();
                match self.view {
                    _ if busy => { ui.label(RichText::new(self.view.name()).size(16.0).bold()); }
                    View::Cleanup => tabs(ui, &mut self.cleanup, &named(&[Module::Junk, Module::Ai, Module::Mail, Module::System, Module::Trash])),
                    View::Protection => tabs(ui, &mut self.protection, &[(ProtectionTab::Threats, about(Module::Threats).0), (ProtectionTab::Privacy, about(Module::Privacy).0), (ProtectionTab::Permissions, t("Izin aplikasi", "App permissions"))]),
                    View::Apps => tabs(ui, &mut self.apps_tab, &[(AppsTab::Uninstall, t("Hapus aplikasi", "Uninstall")), (AppsTab::Updates, t("Pembaruan", "Updates")), (AppsTab::Leftovers, about(Module::Leftovers).0)]),
                    View::Clutter => tabs(ui, &mut self.clutter, &named(&[Module::Large, Module::Duplicates, Module::Similar, Module::Downloads, Module::Projects])),
                    View::Lens => tabs(ui, &mut self.lens_tab, &[(LensTab::Map, View::Lens.name()), (LensTab::Trend, t("Riwayat ruang", "Space history"))]),
                    View::Settings => tabs(ui, &mut self.settings_tab, &[(settings::Tab::General, t("Umum", "General")), (settings::Tab::Exceptions, t("Pengecualian", "Exceptions")), (settings::Tab::History, t("Riwayat", "History"))]),
                    View::About => tabs(ui, &mut self.about_tab, &[(AboutTab::Sapu, t("Tentang", "About")), (AboutTab::Terms, t("Ketentuan", "Terms")), (AboutTab::Privacy, t("Privasi", "Privacy")), (AboutTab::Licenses, t("Lisensi", "Licenses"))]),
                    v => { ui.label(RichText::new(v.name()).size(16.0).bold()); }
                }
            });
        });
        if let Some(a) = act {
            self.act(a);
        }
    }

    pub(super) fn notice_bar(&mut self, ui: &mut Ui) {
        let (mut dismiss, mut history) = (false, false);
        if let Some(n) = &self.notice {
            let (text, color) = match n { Ok(text) => (text, GOOD), Err(text) => (text, BAD) };
            Frame::new().inner_margin(Margin { left: 6, right: 12, top: 0, bottom: 10 }).show(ui, |ui| card(ui, |ui| {
                row(ui, |ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    let (p, c) = (ui.painter(), r.center());
                    p.circle_filled(c, 10.0, color);
                    let ink = Stroke::new(2.0, Color32::from_rgb(40, 28, 74));
                    if n.is_ok() {
                        p.line(vec![c + vec2(-4.5, 0.3), c + vec2(-1.3, 3.6), c + vec2(4.6, -3.4)], ink);
                    } else {
                        p.line_segment([c - vec2(0.0, 5.0), c + vec2(0.0, 1.5)], ink);
                        p.circle_filled(c + vec2(0.0, 4.8), 1.3, ink.color);
                    }
                    ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
                }, |ui| {
                    dismiss = ui.button(t("Tutup", "Close")).clicked();
                    history = self.undo && ui.button(t("Kembalikan…", "Put back…")).clicked();
                });
                if !self.failures.is_empty() {
                    ui.collapsing(tf!("{} item dilewati", "{} items skipped", self.failures.len()), |ui| {
                        egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                            for (p, why) in &self.failures {
                                ui.label(muted(format!("{}: {why}", self.env.pretty(p))));
                            }
                        });
                    });
                }
            }));
        }
        if history {
            self.act(Act::History);
        }
        if dismiss {
            self.notice = None;
            self.failures.clear();
        }
    }

    /// Explains Full Disk Access while it is missing. macOS has no prompt an app could trigger.
    /// `always` is for pages that would look empty without an explanation.
    fn access_card(&mut self, ui: &mut Ui, always: bool) {
        if self.access != Access::Missing || self.access_hidden && !always {
            return;
        }
        card(ui, |ui| {
            ui.label(RichText::new(t("Sapu belum bisa membaca semua folder", "Sapu cannot read every folder yet")).bold().color(WARN));
            ui.label(t("Tanpa izin Full Disk Access, Tempat Sampah, Mail, Safari, dan izin aplikasi tampak kosong.", "Without Full Disk Access, the Trash, Mail, Safari and app permissions look empty."));
            for step in [
                t("1. Klik Buka pengaturan, lalu masukkan kata sandi Mac bila diminta.", "1. Click Open settings and enter your Mac password if asked."),
                t("2. Nyalakan Sapu di daftar. Bila belum ada, klik + dan pilih Sapu.app.", "2. Turn on Sapu in the list. If it is missing, click + and choose Sapu.app."),
                t("3. Keluar dari Sapu, lalu buka lagi.", "3. Quit Sapu, then open it again."),
            ] {
                ui.label(muted(step));
            }
            ui.horizontal(|ui| {
                if primary(ui, true, t("Buka pengaturan", "Open settings")) && let Err(e) = access::open_settings(&self.env) {
                    self.notice = Some(Err(e));
                }
                if !always && ui.button(t("Nanti saja", "Not now")).clicked() {
                    self.access_hidden = true;
                }
            });
        });
    }

    pub(super) fn care(&mut self, ui: &mut Ui) {
        self.access_card(ui, false);
        if let Some(v) = self.newest.clone() {
            self.new_version(ui, &v);
        }
        if !CARE.iter().any(|c| self.found.contains_key(&c.0)) {
            hero(ui, View::Care, Object::Broom, View::Care.name(), t("Lima pemeriksaan sekaligus: sampah sistem, sampah AI, item mencurigakan, sisa aplikasi, dan duplikat.", "Five checks at once: system junk, AI junk, suspicious items, app leftovers and duplicates."), None);
            self.offer(t("Pindai", "Scan"), String::new(), Act::Care, true);
            return;
        }
        let safe = Target::Modules(vec![Module::Junk, Module::Ai]);
        let bytes: u64 = self.targeted(&safe).iter().map(Group::selected).sum();
        let title = if bytes > 0 {
            self.offer(t("Bersihkan", "Clean"), human(bytes), Act::Confirm(safe), true);
            self.tools.push((t("Pindai ulang", "Scan again"), Act::Care));
            tf!("{} siap dibersihkan", "{} ready to clean", human(bytes))
        } else {
            self.offer(t("Ulangi", "Repeat"), String::new(), Act::Care, true);
            let left = CARE.iter().any(|c| self.found.get(&c.0).is_some_and(|g| !g.is_empty()));
            if left { t("Sisanya menunggu tinjauan Anda", "The rest awaits your review") } else { t("Mac Anda sudah rapi", "Your Mac is tidy") }.to_owned()
        };
        ui.label(RichText::new(title).size(28.0).bold());
        ui.label(muted(t("Hanya cache dan log yang dipilih otomatis. Sisanya Anda yang memutuskan.", "Only caches and logs are chosen for you. The rest is your decision.")));
        for (_, w) in self.stat.iter().flat_map(monitor::health) {
            ui.label(RichText::new(w).color(WARN));
        }
        let height = ((ui.clip_rect().bottom() - ui.cursor().top() - 34.0) / 2.0).clamp(150.0, 230.0);
        let mut go = None;
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.spacing_mut().item_spacing.y = 12.0;
        for (first, tiles) in [(0, &CARE[..3]), (3, &CARE[3..])] {
            ui.columns(tiles.len(), |cols| {
                for (i, (ui, (m, view))) in cols.iter_mut().zip(tiles).enumerate() {
                    if self.care_tile(ui, *m, *view, first + i, height) {
                        go = Some((*m, *view));
                    }
                }
            });
        }
        if let Some((m, view)) = go {
            self.view = view;
            self.cue(Cue::Tick);
            match m {
                Module::Junk | Module::Ai => self.cleanup = m,
                Module::Threats => self.protection = ProtectionTab::Threats,
                Module::Leftovers => self.apps_tab = AppsTab::Leftovers,
                _ => self.clutter = m,
            }
        }
    }

    /// Tiles rise into place one after another while their numbers count up.
    fn care_tile(&self, ui: &mut Ui, m: Module, view: View, i: usize, height: f32) -> bool {
        let shown = Stage::get(ui.ctx()).enter(0.07 * i as f32);
        ui.set_opacity(shown);
        ui.add_space(18.0 * (1.0 - shown));
        let found = self.found.get(&m).map(|g| (g.iter().map(Group::reclaimable).sum::<u64>(), g.iter().map(|g| g.items.len()).sum::<usize>()));
        let (figure, color) = match found {
            None => (t("Dilewati", "Skipped").to_owned(), WARN),
            Some((_, 0)) => (t("Bersih", "Clean").to_owned(), GOOD),
            Some((_, n)) if m == Module::Threats => (tf!("{n} temuan", "{n} found"), WARN),
            Some((size, _)) => (human((size as f64 * shown as f64) as u64), Color32::WHITE),
        };
        let review = found.is_some_and(|f| f.1 > 0);
        let (title, _, object) = about(m);
        let (button, rect) = look::card_of(ui, Margin::same(18), |ui| {
            ui.set_height(height - 36.0);
            ui.label(RichText::new(title).size(14.5).color(Color32::from_rgb(226, 224, 240)));
            ui.label(RichText::new(figure).size(27.0).color(color).bold());
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| review && ui.button(t("Tinjau", "Review")).clicked()).inner
        });
        let side = (height * 0.74).min(rect.width() * 0.6);
        let c = rect.right_bottom() - vec2(side * 0.5 + 6.0, side * 0.5 + 2.0);
        look::glow(ui.painter(), c, side * 0.56, view.skin().accent.lerp_to_gamma(Color32::WHITE, 0.2).gamma_multiply(0.8));
        motion::object(ui, view, object, Rect::from_center_size(c, Vec2::splat(side)));
        button
    }

    /// Introduction, results and main button for one module.
    pub(super) fn module(&mut self, ui: &mut Ui, m: Module) {
        if self.access == Access::Missing && [Module::Mail, Module::Trash, Module::Privacy].contains(&m) {
            self.access_card(ui, true);
        }
        let (title, detail, object) = about(m);
        let Some(groups) = self.found.get(&m) else {
            hero(ui, self.view, object, title, detail, None);
            self.offer(t("Pindai", "Scan"), String::new(), Act::Scan(vec![m]), true);
            return;
        };
        if groups.is_empty() {
            hero(ui, self.view, object, t("Semuanya rapi", "All tidy"), t("Tidak ada yang ditemukan di sini.", "Nothing was found here."), None);
            self.offer(t("Ulangi", "Repeat"), String::new(), Act::Scan(vec![m]), true);
            return;
        }
        let (n, bytes) = groups.iter().flat_map(|g| &g.items).filter(|i| i.selected).fold((0, 0), |a, i| (a.0 + 1, a.1 + i.size));
        let total: u64 = groups.iter().map(Group::reclaimable).sum();
        let items: usize = groups.iter().map(|g| g.items.len()).sum();
        let shown = Stage::get(ui.ctx()).enter(0.0);
        let figure = if m == Module::Threats { tf!("{items} temuan", "{items} found") } else { human((total as f64 * shown as f64) as u64) };
        let state = if n == 0 {
            tf!("{title}, {}. Centang yang ingin dibuang.", "{title}, {}. Tick what you want to remove.", count(items))
        } else {
            tf!("{title}, {n} dari {items} item dipilih ({})", "{title}, {n} of {items} items selected ({})", human(bytes))
        };
        let parts: Vec<u64> = groups.iter().map(Group::total).collect();
        summary(ui, self.view, object, &figure, &state, |ui| {
            look::share_bar(ui, &parts, 9.0);
            if groups.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    for (i, g) in groups.iter().enumerate().take(HUES.len()) {
                        let (dot, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.0, HUES[i]);
                        ui.label(muted(&g.title));
                        ui.add_space(6.0);
                    }
                });
            }
        });
        self.tools.push((t("Pindai ulang", "Scan again"), Act::Scan(vec![m])));
        let label = if [Module::Trash, Module::System].contains(&m) { t("Hapus", "Delete") } else { t("Buang", "Remove") };
        self.offer(label, human(bytes), Act::Confirm(Target::Modules(vec![m])), n > 0);
        if let Some(path) = self.found.get_mut(&m).and_then(|g| group_list(ui, &self.env, g)) {
            self.except(&path, true);
        }
    }

    pub(super) fn protection(&mut self, ui: &mut Ui) {
        match self.protection {
            ProtectionTab::Threats => return self.module(ui, Module::Threats),
            ProtectionTab::Privacy => return self.module(ui, Module::Privacy),
            ProtectionTab::Permissions => {}
        }
        let idle = self.job.is_none();
        let title = t("Izin aplikasi", "App permissions");
        self.offer(if self.permissions.is_none() { t("Lihat", "Show") } else { t("Ulangi", "Repeat") }, String::new(), Act::Permissions, true);
        let mut reset = None;
        match &self.permissions {
            None => hero(ui, View::Protection, Object::Shield, title, t("Lihat aplikasi mana yang boleh memakai kamera, mikrofon, dan folder Anda, lalu cabut yang tidak perlu.", "See which apps may use your camera, microphone and folders, and revoke what they do not need."), None),
            Some(Err(e)) => hero(ui, View::Protection, Object::Shield, title, e, None),
            Some(Ok(v)) if v.is_empty() => hero(ui, View::Protection, Object::Shield, title, t("Belum ada izin yang tercatat.", "No permissions are recorded yet."), None),
            Some(Ok(v)) => {
                let allowed = v.iter().filter(|x| x.allowed).count();
                summary(ui, View::Protection, Object::Shield, &tf!("{allowed} izin aktif", "{allowed} active permissions"), t("Cabut yang tidak perlu. Aplikasi akan meminta izin lagi saat membutuhkannya.", "Revoke what is not needed. The app will ask again when it needs it."), |_| {});
                for x in v {
                    card(ui, |ui| row(ui, |ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                        look::letter(ui.painter(), x.client.rsplit('.').next().unwrap_or(&x.client), r.center(), 32.0);
                        ui.label(RichText::new(protection::service_title(&x.service)).bold());
                        ui.label(muted(&x.client));
                    }, |ui| {
                        if ui.add_enabled(idle, egui::Button::new(t("Cabut", "Revoke"))).clicked() {
                            reset = Some(x.clone());
                        }
                        if x.allowed { badge(ui, t("Diizinkan", "Allowed"), GOOD) } else { badge(ui, t("Ditolak", "Denied"), WARN) }
                    }));
                }
            }
        }
        if let Some(x) = reset {
            self.start(move |env, _, tx| {
                let r = protection::reset_permission(env, &x).map(|_| tf!("Izin untuk {} dicabut.", "Permission for {} revoked.", x.client));
                let _ = tx.send(Msg::Notice(r));
                let _ = tx.send(Msg::Permissions(protection::permissions(env)));
            });
        }
    }

    pub(super) fn performance(&mut self, ui: &mut Ui) {
        let idle = self.job.is_none();
        if self.agents.is_none() && idle {
            self.agents = Some(vec![]); // one attempt per visit, even if it fails
            self.load_agents();
        }
        let agents = self.agents.as_deref().unwrap_or_default();
        let (on, missing) = (agents.iter().filter(|a| a.enabled).count(), agents.iter().filter(|a| a.program_missing).count());
        let detail = if missing > 0 {
            tf!("{missing} di antaranya kehilangan programnya dan aman dinonaktifkan.", "{missing} of them lost their program and can safely be disabled.")
        } else {
            t("Atur yang berjalan otomatis dan jalankan tugas perawatan bila ada gejala.", "Manage what starts by itself, and run maintenance tasks when something acts up.").to_owned()
        };
        summary(ui, View::Performance, Object::Bolt, &tf!("{on} berjalan otomatis", "{on} start by themselves"), &detail, |_| {});
        ui.add_space(4.0);
        row(ui, |ui| { ui.label(RichText::new(t("Berjalan otomatis", "Starts automatically")).size(17.0).bold()); }, |ui| {
            if ui.button(t("Buka pengaturan Login Items", "Open Login Items settings")).clicked() && let Err(e) = performance::open_login_settings(&self.env) {
                self.notice = Some(Err(e));
            }
        });
        if agents.is_empty() {
            ui.label(muted(t("Tidak ada item pihak ketiga.", "No third-party items.")));
        }
        let mut toggle = None;
        for a in agents {
            card(ui, |ui| {
                look::row_of(ui, 42.0, |ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                    look::letter(ui.painter(), a.label.rsplit('.').next().unwrap_or(&a.label), r.center(), 36.0);
                    look::two_lines(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&a.label).bold());
                            if a.program_missing {
                                badge(ui, t("program hilang", "program missing"), WARN);
                            }
                        });
                    }, muted(a.args.join(" ")));
                }, |ui| {
                    if a.user_owned {
                        let text = if a.enabled { t("Nonaktifkan", "Disable") } else { t("Aktifkan", "Enable") };
                        if ui.add_enabled(idle, egui::Button::new(text)).clicked() {
                            toggle = Some(a.clone());
                        }
                    } else {
                        ui.label(muted(if a.daemon { t("daemon sistem", "system daemon") } else { t("semua pengguna", "all users") }));
                    }
                });
            });
        }
        if let Some(a) = toggle {
            self.start(move |env, _, tx| {
                let r = performance::set_enabled(env, &a, !a.enabled);
                let state = if a.enabled { t("dinonaktifkan", "disabled") } else { t("diaktifkan", "enabled") };
                let _ = tx.send(Msg::Notice(r.map(|_| format!("{} {state}.", a.label))));
                let _ = tx.send(Msg::Agents(performance::agents(env)));
            });
        }
        ui.add_space(8.0);
        ui.label(RichText::new(t("Tugas perawatan", "Maintenance tasks")).bold().size(17.0));
        for task in TASKS {
            let go = card(ui, |ui| {
                let mut go = false;
                look::row_of(ui, 38.0, |ui| {
                    look::two_lines(ui, |ui| { ui.label(RichText::new(task.title()).bold()); }, muted(task.detail()));
                }, |ui| {
                    go = ui.add_enabled(idle, egui::Button::new(t("Jalankan", "Run"))).clicked();
                    if task.admin { ui.label(muted(t("perlu admin", "needs admin"))); }
                });
                go
            });
            if go {
                self.start(move |env, p, tx| {
                    let title = task.title();
                    p.set_stage(title);
                    let r = performance::run_task(env, task, p).map(|o| if o.is_empty() { tf!("{title}: selesai.", "{title}: done.") } else { format!("{title}: {o}") });
                    let _ = tx.send(Msg::Notice(r));
                });
            }
        }
    }

    /// The app's own icon. Reads at most one new file per frame, so long lists open without a stutter.
    fn app_icon(&mut self, ui: &mut Ui, app: &Installed, side: f32, budget: &mut u32) {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
        if !self.icons.contains_key(&app.path) && *budget > 0 && ui.is_rect_visible(r) {
            *budget -= 1;
            let tex = apps::icon(app).map(|(w, h, px)| {
                let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px);
                ui.ctx().load_texture(&app.id, img, egui::TextureOptions::LINEAR)
            });
            self.icons.insert(app.path.clone(), tex);
            ui.ctx().request_repaint();
        }
        match self.icons.get(&app.path) {
            Some(Some(tex)) => { ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }
            _ => look::letter(ui.painter(), &app.name, r.center(), side - 4.0),
        }
    }

    pub(super) fn apps(&mut self, ui: &mut Ui) {
        match self.apps_tab {
            AppsTab::Leftovers => self.module(ui, Module::Leftovers),
            AppsTab::Updates => self.updates(ui),
            AppsTab::Uninstall if self.plan.is_some() => {
                let (app, mut groups) = self.plan.take().unwrap();
                let bytes: u64 = groups.iter().map(Group::selected).sum();
                let (_, rect) = look::card_of(ui, Margin { left: 116, right: 20, top: 20, bottom: 20 }, |ui| {
                    ui.set_min_height(60.0);
                    ui.label(RichText::new(tf!("Hapus {}", "Uninstall {}", app.name)).size(26.0).bold());
                    ui.label(muted(t("Tinjau berkas yang ikut dibuang.", "Review the files that go with it.")));
                });
                let mut side = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(pos2(rect.left() + 60.0, rect.center().y), Vec2::splat(72.0))));
                self.app_icon(&mut side, &app, 72.0, &mut 1);
                let except = group_list(ui, &self.env, &mut groups);
                self.plan = Some((app, groups));
                if let Some(path) = except {
                    self.except(&path, true);
                }
                self.tools.push((t("Kembali", "Back"), Act::LeavePlan));
                self.offer(t("Hapus", "Uninstall"), human(bytes), Act::Confirm(Target::Plan), bytes > 0);
            }
            AppsTab::Uninstall => self.app_list(ui),
        }
    }

    fn app_list(&mut self, ui: &mut Ui) {
        let idle = self.job.is_none();
        let Some(list) = self.apps.take() else {
            hero(ui, View::Apps, Object::Tiles, t("Hapus aplikasi", "Uninstall apps"), t("Buang aplikasi beserta cache, pengaturan, dan data yang biasanya tertinggal.", "Remove apps along with the caches, settings and data they usually leave behind."), None);
            self.offer(t("Pindai", "Scan"), String::new(), Act::Apps, true);
            return;
        };
        self.offer(t("Ulangi", "Repeat"), String::new(), Act::Apps, true);
        let total: u64 = list.iter().map(|a| a.size).sum();
        summary(ui, View::Apps, Object::Tiles, &human(total), &tf!("dipakai {} aplikasi", "used by {} apps", list.len()), |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text(t("Cari aplikasi", "Search apps")).desired_width(260.0).margin(Margin::symmetric(10, 6)));
        });
        let (q, mut pick, mut budget) = (self.filter.to_lowercase(), None, 1);
        let biggest = list.first().map_or(1, |a| a.size.max(1));
        for a in list.iter().filter(|a| a.name.to_lowercase().contains(&q)) {
            card(ui, |ui| look::row_of(ui, 44.0, |ui| {
                self.app_icon(ui, a, 42.0, &mut budget);
                ui.add_space(4.0);
                look::two_lines(ui, |ui| { ui.label(RichText::new(&a.name).size(15.0).bold()); }, muted(tf!("Versi {}  ·  {}", "Version {}  ·  {}", a.version, a.id)));
            }, |ui| {
                if ui.add_enabled(idle, egui::Button::new(t("Hapus…", "Uninstall…"))).clicked() {
                    pick = Some(a.clone());
                }
                ui.add_space(6.0);
                ui.allocate_ui_with_layout(vec2(64.0, 20.0), Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(human(a.size)).bold()));
                ui.allocate_ui_with_layout(vec2(90.0, 20.0), Layout::left_to_right(Align::Center), |ui| look::bar(ui, percent(a.size, biggest), HUES[0], 5.0));
            }));
        }
        self.apps = Some(list);
        if let Some(a) = pick {
            self.start(move |env, p, tx| {
                let g = apps::uninstall_plan(env, &a, p);
                if !p.cancelled() {
                    let _ = tx.send(Msg::Plan(a, g));
                }
            });
        }
    }

    fn updates(&mut self, ui: &mut Ui) {
        let idle = self.job.is_none();
        self.offer(if self.updates.is_none() { t("Periksa", "Check") } else { t("Ulangi", "Repeat") }, String::new(), Act::Updates, true);
        let Some(list) = self.updates.take() else {
            hero(ui, View::Apps, Object::Tiles, t("Pembaruan aplikasi", "App updates"), t("Bertanya ke server tiap pembuat aplikasi yang memakai Sparkle. Tanda tangan diperiksa sebelum dipasang, dan versi lama masuk Tempat Sampah.", "Asks the servers of developers who use Sparkle. Signatures are checked before installing, and the old version goes to the Trash."), None);
            return;
        };
        let (mut install, mut upgrade, mut budget) = (None, None, 1);
        if list.is_empty() && self.brew.is_empty() {
            hero(ui, View::Apps, Object::Tiles, t("Tidak ada pembaruan", "No updates"), t("Semua aplikasi yang bisa diperiksa sudah memakai versi terbaru.", "Every app that could be checked is already up to date."), None);
        } else {
            summary(ui, View::Apps, Object::Tiles, &tf!("{} pembaruan", "{} updates", list.len() + self.brew.len()), t("Versi lama selalu dipindahkan ke Tempat Sampah.", "The old version always goes to the Trash."), |_| {});
        }
        for x in &list {
            card(ui, |ui| look::row_of(ui, 44.0, |ui| {
                self.app_icon(ui, &x.app, 42.0, &mut budget);
                ui.add_space(4.0);
                look::two_lines(ui, |ui| { ui.label(RichText::new(&x.app.name).size(15.0).bold()); }, muted(format!("{} → {}", x.app.version, x.latest)));
            }, |ui| {
                match &x.blocked {
                    None => if primary(ui, idle, t("Pasang", "Install")) { install = Some(x.clone()); },
                    Some(why) => { ui.label(muted(t("tidak bisa dipasang dari sini", "cannot be installed from here"))).on_hover_text(why); }
                }
                if ui.button(t("Buka aplikasi", "Open app")).on_hover_text(t("Perbarui dari dalam aplikasinya", "Update from within the app")).clicked() && cfg!(target_os = "macos") {
                    let _ = std::process::Command::new("/usr/bin/open").arg(&x.app.path).status();
                }
            }));
        }
        self.updates = Some(list);
        if !self.brew.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new("Homebrew").size(17.0).bold());
            ui.label(muted(t("Dipasang oleh Homebrew sendiri. Tutup aplikasinya dahulu sebelum memperbarui.", "Installed by Homebrew itself. Quit an app before updating it.")));
        }
        for x in &self.brew {
            card(ui, |ui| look::row_of(ui, 44.0, |ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                look::letter(ui.painter(), &x.name, r.center(), 38.0);
                ui.add_space(4.0);
                look::two_lines(ui, |ui| { ui.label(RichText::new(&x.name).size(15.0).bold()); }, muted(format!("{} → {}  ·  {}", x.current, x.latest, if x.cask { t("aplikasi", "app") } else { t("alat baris perintah", "command-line tool") })));
            }, |ui| if primary(ui, idle, t("Pasang", "Install")) { upgrade = Some(x.clone()); }));
        }
        if let Some(x) = upgrade {
            self.start(move |env, p, tx| {
                p.set_stage(&tf!("Memperbarui {}", "Updating {}", x.name));
                let r = homebrew::upgrade(env, &x);
                let _ = tx.send(Msg::Upgraded(x, r));
            });
        }
        if let Some(u) = install {
            self.start(move |env, p, tx| {
                let r = install::install(env, &u, p);
                let _ = tx.send(Msg::Installed(u, r));
            });
        }
    }

    pub(super) fn lens(&mut self, ui: &mut Ui) {
        let idle = self.job.is_none();
        self.tools.push((t("Pindai seluruh disk", "Scan whole disk"), Act::Disk));
        if self.lens.is_none() {
            hero(ui, View::Lens, Object::Bubbles, View::Lens.name(), t("Lihat folder mana yang paling memenuhi disk, masuk ke dalamnya, lalu buang yang tidak perlu.", "See which folders fill your disk, go inside, and remove what you do not need."), None);
            self.offer(t("Pindai", "Scan"), t("folder home", "home folder").into(), Act::Home, true);
        } else {
            self.tools.push((t("Pindai folder home", "Scan home folder"), Act::Home));
            if !self.lens_picked.is_empty() {
                self.tools.push((t("Batalkan pilihan", "Clear selection"), Act::ClearPicks));
            }
            let g = &self.targeted(&Target::Lens)[0];
            self.offer(t("Buang", "Remove"), human(g.total()), Act::Confirm(Target::Lens), !g.items.is_empty());
        }
        let Some(root) = &self.lens else { return };
        let (mut node, mut jump, mut enter_child) = (root, None, None);
        ui.horizontal_wrapped(|ui| {
            for depth in 0..=self.lens_path.len() {
                if depth > 0 {
                    node = &node.children[self.lens_path[depth - 1]];
                    look::chevron(ui, 0.0);
                }
                let last = depth == self.lens_path.len();
                let name = if depth == 0 { self.env.pretty(&node.path) } else { node.name.clone() };
                let name = match name.as_str() { "~/" => t("Folder home", "Home folder").to_owned(), "/" => t("Seluruh disk", "Whole disk").to_owned(), _ => name };
                let b = egui::Button::new(RichText::new(name).bold()).fill(glass(if last { 48 } else { 18 })).stroke(Stroke::NONE);
                if ui.add(b).clicked() && !last {
                    jump = Some(depth);
                }
            }
            ui.add_space(4.0);
            ui.label(RichText::new(human(node.size)).size(17.0).bold());
        });
        if node.denied {
            ui.colored_label(WARN, t("Folder ini tidak dapat dibaca. Beri Sapu izin Full Disk Access.", "This folder cannot be read. Give Sapu Full Disk Access."));
        }
        if self.lens_refusals.as_ref().is_none_or(|r| r.0 != node.path) {
            let why = node.children.iter().map(|c| safety::check_manual(&self.env, &c.path).err().map(|e| e.to_string())).collect();
            self.lens_refusals = Some((node.path.clone(), why));
        }
        let refusals = &self.lens_refusals.as_ref().unwrap().1;

        let size = vec2(ui.available_width(), (ui.clip_rect().bottom() - ui.cursor().top() - 22.0).max(300.0));
        let (full, _) = ui.allocate_exact_size(size, Sense::hover());
        let (list, map) = full.split_left_right_at_x(full.left() + 310.0);
        let hue = |i: usize| look::MAP[i % look::MAP.len()];
        let hovered = egui::Id::unique("gelembung");
        let from_map: Option<usize> = ui.data(|d| d.get_temp(hovered)).flatten();
        let mut from_list = None;

        let mut side = ui.new_child(egui::UiBuilder::new().max_rect(list));
        look::card_of(&mut side, Margin::same(8), |ui| {
            ui.set_height(list.height() - 16.0);
            egui::ScrollArea::vertical().id_salt(&node.path).auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (i, c) in node.children.iter().enumerate() {
                    let (area, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 44.0), if c.children.is_empty() { Sense::hover() } else { Sense::click() });
                    if resp.hovered() {
                        from_list = Some(i);
                    }
                    if resp.clicked() {
                        enter_child = Some(i);
                    }
                    if resp.hovered() || from_map == Some(i) {
                        ui.painter().rect_filled(area, 9.0, glass(30));
                    }
                    let mut line = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink2(vec2(8.0, 4.0))));
                    line.spacing_mut().item_spacing.y = 4.0;
                    row(&mut line, |ui| {
                        // Inside a chosen folder everything is already included.
                        let covered = c.path.ancestors().skip(1).any(|a| self.lens_picked.contains_key(a));
                        let mut on = covered || self.lens_picked.contains_key(&c.path);
                        let ok = refusals[i].is_none() && !covered && idle;
                        let why = refusals[i].as_deref().unwrap_or(if covered { t("sudah termasuk dalam folder yang dipilih", "already part of the chosen folder") } else { t("tunggu pekerjaan selesai", "wait for the job to finish") });
                        if ui.add_enabled(ok, egui::Checkbox::without_text(&mut on)).on_disabled_hover_text(why).changed() {
                            if on {
                                self.lens_picked.insert(c.path.clone(), c.size);
                            } else {
                                self.lens_picked.remove(&c.path);
                            }
                        }
                        look::file_glyph(ui, c.is_dir);
                        ui.add(egui::Label::new(&c.name).selectable(false).sense(Sense::hover()));
                    }, |ui| {
                        if look::reveal_button(ui) {
                            reveal(&c.path);
                        }
                        ui.label(RichText::new(human(c.size)).bold());
                    });
                    let track = Rect::from_min_size(pos2(area.left() + 34.0, area.bottom() - 6.0), vec2(area.width() - 46.0, 3.0));
                    ui.painter().rect_filled(track, 1.5, Color32::from_black_alpha(60));
                    ui.painter().rect_filled(track.with_max_x(track.left() + track.width() * percent(c.size, node.size)), 1.5, hue(i));
                }
                if node.other.0 > 0 {
                    ui.label(muted(tf!("{} item lain, {}", "{} other items, {}", node.other.0, human(node.other.1))));
                }
            });
        });

        // Beyond this many, bubbles are too small to tell apart; the rest share one.
        const MOST: usize = 16;
        let shown = node.children.iter().take(MOST).filter(|c| c.size > 0).count();
        let mut sizes: Vec<f32> = node.children[..shown].iter().map(|c| c.size as f32).collect();
        let rest = (node.children.len() - shown + node.other.0, node.children[shown..].iter().map(|c| c.size).sum::<u64>() + node.other.1);
        if rest.1 > 0 {
            sizes.push(rest.1 as f32);
        }
        let stage = Stage::get(ui.ctx());
        let mut over = None;
        for (i, (c, r)) in bubbles::pack(&sizes, map.shrink2(vec2(22.0, 14.0)).translate(vec2(8.0, 0.0))).into_iter().enumerate() {
            let child = (i < shown).then(|| &node.children[i]);
            let (name, size) = child.map_or_else(|| (tf!("{} lainnya", "{} others", rest.0), rest.1), |c| (c.name.clone(), c.size));
            let enter = child.is_some_and(|c| !c.children.is_empty());
            let picked = child.is_some_and(|c| c.path.ancestors().any(|a| self.lens_picked.contains_key(a)));
            let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(r * 1.8)), ui.scope_id().with(("map", i)), if enter { Sense::click() } else { Sense::hover() });
            if resp.hovered() && child.is_some() {
                over = Some(i);
            }
            let hot = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() || from_list == Some(i), 0.18);
            let r = r * stage.enter(0.03 * i as f32) * (1.0 + 0.025 * hot);
            let color = if child.is_some_and(|c| c.is_dir) { hue(i) } else { Color32::from_rgb(134, 138, 176) };
            look::sphere(ui, c, r, color, hot);
            if picked {
                ui.painter().circle_stroke(c, r + 2.5, Stroke::new(3.0, Color32::WHITE));
            }
            if r > 25.0 {
                let big = (r * 0.23).clamp(11.5, 21.0);
                for (text, size, y) in [(&name, big, -0.55), (&human(size), big * 0.82, 0.62)] {
                    let g = look::fitted(ui, text, FontId::new(size, look::bold_family()), Color32::WHITE, r * 1.55);
                    let at = c + vec2(-g.size().x / 2.0, y * big * 1.15 - g.size().y / 2.0);
                    ui.painter().galley(at + vec2(0.0, 1.0), look::fitted(ui, text, FontId::new(size, look::bold_family()), Color32::from_black_alpha(130), r * 1.55), Color32::BLACK);
                    ui.painter().galley(at, g, Color32::WHITE);
                }
            }
            if resp.on_hover_text(format!("{name}\n{}", human(size))).clicked() {
                enter_child = Some(i);
            }
        }
        ui.data_mut(|d| d.insert_temp(hovered, over));
        if let Some(d) = jump {
            self.lens_path.truncate(d);
        } else if let Some(i) = enter_child {
            self.lens_path.push(i);
        }
    }

    pub(super) fn cloud(&mut self, ui: &mut Ui) {
        if self.offload.is_empty() {
            self.offer(if self.cloud.is_none() { t("Pindai", "Scan") } else { t("Ulangi", "Repeat") }, String::new(), Act::Cloud, true);
        } else {
            self.tools.push((t("Pindai ulang", "Scan again"), Act::Cloud));
            let bytes: u64 = self.offload.iter().map(Group::selected).sum();
            self.offer(t("Lepas", "Take off"), human(bytes), Act::Confirm(Target::Cloud), bytes > 0);
        }
        let accounts = match &self.cloud {
            None => return hero(ui, View::Cloud, Object::Cloud, "Cloud", t("Lihat ruang yang dipakai iCloud Drive, Google Drive, OneDrive, dan Dropbox di Mac ini, lalu lepas berkas yang sudah aman di iCloud.", "See how much space iCloud Drive, Google Drive, OneDrive and Dropbox use on this Mac, and take files off it that are safe in iCloud."), None),
            Some(v) if v.is_empty() => return hero(ui, View::Cloud, Object::Cloud, t("Tidak ada folder cloud", "No cloud folders"), t("Tidak ditemukan folder layanan cloud di Mac ini.", "No cloud service folders were found on this Mac."), None),
            Some(v) => v,
        };
        let parts: Vec<u64> = accounts.iter().map(|a| a.tree.size).collect();
        summary(ui, View::Cloud, Object::Cloud, &human(parts.iter().sum()), t("Ruang yang dipakai folder cloud di Mac ini.", "Space used by cloud folders on this Mac."), |ui| look::share_bar(ui, &parts, 9.0));
        let mut except = None;
        if !self.offload.is_empty() {
            ui.label(RichText::new(t("Bisa dilepas dari Mac ini", "Can be taken off this Mac")).size(17.0).bold());
            ui.label(muted(t("Berkasnya tetap ada di iCloud dan tetap terlihat di Finder. macOS mengunduhnya lagi saat dibuka, jadi Anda perlu internet.", "The files stay in iCloud and in the Finder. macOS downloads them again when you open them, so you need the internet.")));
            except = group_list(ui, &self.env, &mut self.offload);
            ui.add_space(4.0);
            ui.label(RichText::new(t("Isi folder cloud", "What is in the cloud folders")).size(17.0).bold());
        }
        ui.label(muted(t("Daftar di bawah hanya untuk dilihat: menghapus dari folder ini juga menghapus berkas di cloud.", "The list below is only for viewing: deleting from these folders also deletes the files in the cloud.")));
        for (n, a) in accounts.iter().enumerate() {
            card(ui, |ui| {
                row(ui, |ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 5.0, HUES[n % HUES.len()]);
                    ui.label(RichText::new(a.provider).size(15.0).bold());
                    ui.label(muted(&a.account));
                }, |ui| { ui.label(RichText::new(human(a.tree.size)).size(15.0).bold()); });
                for c in a.tree.children.iter().take(12) {
                    row(ui, |ui| { look::file_glyph(ui, c.is_dir); ui.label(&c.name); }, |ui| { ui.label(human(c.size)); });
                    look::bar(ui, percent(c.size, a.tree.size), HUES[n % HUES.len()], 3.0);
                }
            });
        }
        if let Some(path) = except {
            self.except(&path, true);
        }
    }

    pub(super) fn status(&mut self, ui: &mut Ui) {
        let Some(s) = &self.stat else {
            hero(ui, View::Status, Object::Gauge, View::Status.name(), t("Mengumpulkan data…", "Collecting data…"), None);
            return;
        };
        let issues = monitor::health(s);
        let title = if issues.is_empty() { t("Mac Anda sehat", "Your Mac is healthy") } else { t("Perlu perhatian", "Needs attention") };
        let hours = s.uptime / 3600;
        summary(ui, View::Status, Object::Gauge, title, &tf!("{}  ·  menyala {hours} jam", "{}  ·  up for {hours} hours", s.os), |ui| {
            if issues.is_empty() {
                badge(ui, t("Tidak ada masalah yang terdeteksi", "No problems detected"), GOOD);
            }
            ui.horizontal_wrapped(|ui| for (_, i) in &issues {
                badge(ui, i, WARN);
            });
        });
        let ram = percent(s.mem_used, s.mem_total);
        let used = s.disk_total - s.disk_free.min(s.disk_total);
        let net = (tf!("↓ {}/dtk", "↓ {}/s", human(s.rx_per_s)), tf!("↑ {}/dtk", "↑ {}/s", human(s.tx_per_s)));
        let mut tiles = vec![
            ("CPU", s.cpu / 100.0, HUES[0], if s.cores == 1 { "1 core".to_owned() } else { tf!("{} core", "{} cores", s.cores) }, String::new()),
            ("RAM", ram, HUES[3], tf!("{} dari {}", "{} of {}", human(s.mem_used), human(s.mem_total)), format!("swap {}", human(s.swap_used))),
            ("Disk", percent(used, s.disk_total), HUES[2], tf!("{} tersisa", "{} free", human(s.disk_free)), tf!("dari {}", "of {}", human(s.disk_total))),
        ];
        if let Some(b) = &s.battery {
            // Only a low battery is a warning, so a full one must not turn the ring red.
            tiles.push((t("Baterai", "Battery"), (b.percent as f32 / 100.0).min(0.9), HUES[4], format!("{}%", b.percent), if b.charging { t("terhubung ke daya", "plugged in") } else { t("memakai baterai", "on battery") }.into()));
        }
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.columns(tiles.len(), |cols| {
            for (ui, (name, f, color, one, two)) in cols.iter_mut().zip(&tiles) {
                card(ui, |ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::hover());
                    let f = ui.ctx().animate_value_with_time(ui.scope_id().with("cincin"), *f, 0.6);
                    let text = if *color == HUES[4] { one.clone() } else { format!("{:.0}%", f * 100.0) };
                    look::ring(ui.painter(), r.center(), 42.0, 10.0, f, *color, &text);
                    ui.vertical_centered(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(*name).size(15.0).bold());
                        ui.label(muted(if *color == HUES[4] { two } else { one }));
                        ui.label(muted(if two.is_empty() || *color == HUES[4] { " " } else { two }));
                    });
                });
            }
        });
        card(ui, |ui| {
            row(ui, |ui| { ui.label(RichText::new(t("CPU, tiga menit terakhir", "CPU, last three minutes")).bold()); }, |ui| {
                ui.label(muted(&net.1));
                ui.label(muted(&net.0));
            });
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 84.0), Sense::hover());
            let p = ui.painter();
            for k in 0..=2 {
                p.hline(r.x_range(), r.top() + r.height() * k as f32 / 2.0, Stroke::new(1.0, glass(22)));
            }
            let pts: Vec<_> = self.cpu_history.iter().rev().enumerate()
                .map(|(i, v)| pos2(r.right() - i as f32 * r.width() / 89.0, r.bottom() - v / 100.0 * r.height())).collect();
            let mut under = egui::Mesh::default();
            for (i, q) in pts.iter().enumerate() {
                under.colored_vertex(*q, HUES[0].gamma_multiply(0.45));
                under.colored_vertex(pos2(q.x, r.bottom()), Color32::TRANSPARENT);
                if i > 0 {
                    let k = i as u32 * 2;
                    under.add_triangle(k - 2, k - 1, k);
                    under.add_triangle(k - 1, k, k + 1);
                }
            }
            p.add(under);
            p.line(pts, Stroke::new(2.2, HUES[0]));
        });
        card(ui, |ui| {
            ui.label(RichText::new(t("Pemakai RAM terbesar", "Top RAM users")).bold());
            let most = s.top.first().map_or(1, |x| x.2.max(1));
            for (name, cpu, mem) in &s.top {
                row(ui, |ui| { ui.label(name); }, |ui| {
                    ui.allocate_ui_with_layout(vec2(70.0, 20.0), Layout::right_to_left(Align::Center), |ui| ui.label(human(*mem)));
                    ui.allocate_ui_with_layout(vec2(140.0, 20.0), Layout::left_to_right(Align::Center), |ui| look::bar(ui, percent(*mem, most), HUES[3], 5.0));
                    ui.label(muted(format!("CPU {cpu:.0}%")));
                });
            }
        });
    }

    pub(super) fn about(&mut self, ui: &mut Ui) {
        use crate::about::{self, Part};
        let texts = |ui: &mut Ui, parts: &[Part]| for [title, body] in parts {
            card(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new(t(title.0, title.1)).size(15.0).bold());
                ui.label(muted(t(body.0, body.1)).size(13.5));
            });
        };
        match self.about_tab {
            AboutTab::Sapu => {
                let detail = t("Pembersih Mac sumber terbuka yang menunjukkan alasannya sebelum membuang.", "An open source Mac cleaner that shows its reasons before removing anything.");
                summary(ui, View::About, Object::Broom, "Sapu", detail, |ui| {
                    ui.horizontal(|ui| {
                        badge(ui, &tf!("Versi {}", "Version {}", env!("CARGO_PKG_VERSION")), GOOD);
                        badge(ui, t("Gratis, lisensi MIT", "Free, MIT license"), GOOD);
                    });
                });
                for (name, value, button, url) in [
                    (t("Dibuat oleh", "Made by"), "Krisna Anggara", t("Buka profil", "Open profile"), about::MAKER),
                    (t("Kode sumber", "Source code"), "github.com/ptkrisnaanggara/Sapu", t("Buka GitHub", "Open GitHub"), about::REPO),
                    (t("Situs", "Website"), "ptkrisnaanggara.github.io/Sapu", t("Buka situs", "Open website"), about::SITE),
                    (t("Masalah atau saran", "Problems or ideas"), t("Laporkan lewat GitHub Issues", "Report them on GitHub Issues"), t("Laporkan", "Report"), about::ISSUES),
                ] {
                    card(ui, |ui| look::row_of(ui, 38.0, |ui| look::two_lines(ui, |ui| { ui.label(RichText::new(name).bold()); }, muted(value)), |ui| {
                        if ui.button(button).clicked() {
                            about::open(url);
                        }
                    }));
                }
                card(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(muted(t("© 2026 Krisna Anggara. Ditulis dengan Rust dan egui, memakai font Inter.", "© 2026 Krisna Anggara. Written in Rust with egui, set in Inter.")));
                    ui.label(muted(t("Sapu proyek mandiri dan tidak berafiliasi dengan Apple atau MacPaw.", "Sapu is an independent project, not affiliated with Apple or MacPaw.")));
                });
            }
            AboutTab::Terms => {
                texts(ui, about::TERMS);
                ui.label(muted(t(about::SINCE.0, about::SINCE.1)));
            }
            AboutTab::Privacy => {
                texts(ui, about::PRIVACY);
                ui.label(muted(t(about::SINCE.0, about::SINCE.1)));
            }
            AboutTab::Licenses => {
                card(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(RichText::new("Sapu").size(15.0).bold());
                    // The file wraps its lines for a fixed width; only blank lines separate paragraphs.
                    for p in about::LICENSE.split("\n\n") {
                        ui.label(muted(p.replace('\n', " ").trim()));
                    }
                });
                card(ui, |ui| {
                    let [title, body] = about::LICENSES;
                    look::row(ui, |ui| { ui.label(RichText::new(t(title.0, title.1)).size(15.0).bold()); }, |ui| {
                        if ui.button(t("Buka teks lengkap", "Open full texts")).clicked() {
                            about::open(about::NOTICES);
                        }
                    });
                    ui.label(muted(t(body.0, body.1)).size(13.5));
                    ui.add_space(6.0);
                    ui.spacing_mut().interact_size.y = 20.0;
                    for line in std::iter::once("Inter\tOFL-1.1").chain(about::LIBRARIES.lines()) {
                        let (name, license) = line.split_once('\t').unwrap_or((line, ""));
                        look::row(ui, |ui| { ui.label(name); }, |ui| { ui.label(muted(license)); });
                    }
                });
            }
        }
    }

    pub(super) fn confirm(&mut self, ctx: &egui::Context) {
        let Some(target) = self.confirm.clone() else { return };
        let groups = self.targeted(&target);
        let cloud = target == Target::Cloud;
        let permanent = !cloud && groups.iter().any(|g| g.removal != Removal::Trash && g.items.iter().any(|i| i.selected));
        let n = groups.iter().flat_map(|g| &g.items).filter(|i| i.selected).count();
        let bytes: u64 = groups.iter().map(Group::selected).sum();
        let (mut yes, mut no) = (false, false);
        let frame = Frame::new().fill(PANEL).stroke(Stroke::new(1.0, glass(60))).corner_radius(14).inner_margin(22)
            .shadow(egui::Shadow { offset: [0, 14], blur: 40, spread: 0, color: Color32::from_black_alpha(130) });
        let modal = egui::Modal::new(egui::Id::unique("konfirmasi")).frame(frame).show(ctx, |ui| {
            ui.set_width(420.0);
            let (art, _) = ui.allocate_exact_size(vec2(420.0, 116.0), Sense::hover());
            look::glow(ui.painter(), art.center(), 80.0, self.view.skin().accent.gamma_multiply(0.7));
            motion::object(ui, self.view, if cloud { Object::Cloud } else { Object::Bin }, Rect::from_center_size(art.center(), Vec2::splat(136.0)));
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(if cloud { t("Lepas dari Mac ini?", "Take off this Mac?") } else if permanent { t("Hapus permanen?", "Delete permanently?") } else { t("Pindahkan ke Tempat Sampah?", "Move to the Trash?") }).size(20.0).bold());
                ui.label(format!("{}, {}", count(n), human(bytes)));
            });
            ui.add_space(4.0);
            for g in groups.iter().filter(|g| g.items.iter().any(|i| i.selected)).take(6) {
                row(ui, |ui| { ui.label(muted(&g.title)); }, |ui| { ui.label(human(g.selected())); });
            }
            ui.add_space(4.0);
            ui.vertical_centered(|ui| ui.label(if cloud {
                muted(t("Berkasnya tetap ada di iCloud dan diunduh lagi saat dibuka.", "The files stay in iCloud and are downloaded again when opened."))
            } else if permanent {
                RichText::new(t("Tindakan ini tidak dapat dibatalkan.", "This cannot be undone.")).color(BAD)
            } else {
                muted(t("Anda masih bisa mengembalikannya dari Tempat Sampah.", "You can still put them back from the Trash."))
            }));
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                yes = primary(ui, true, if cloud { t("Lepas", "Take off") } else if permanent { t("Hapus permanen", "Delete permanently") } else { t("Pindahkan", "Move") });
                no = ui.button(t("Batal", "Cancel")).clicked();
            });
        });
        if yes {
            self.confirm = None;
            self.start(move |env, p, tx| {
                let r = clean::clean(env, &groups, p);
                let _ = tx.send(Msg::Cleaned(target, r));
            });
        } else if no || modal.should_close() {
            self.confirm = None;
        }
    }
}
