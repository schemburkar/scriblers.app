use super::*;
use Action::*;
use egui::{Align, Key, Layout, Modifiers, RichText, Ui};

fn item(ui: &mut Ui, label: &str, key: &str, enabled: bool) -> bool {
    if ui
        .add_enabled(enabled, egui::Button::new(label).shortcut_text(key))
        .clicked()
    {
        ui.close();
        true
    } else {
        false
    }
}
impl App {
    fn check_updates(&mut self) {
        self.check_at = None;
        self.update = updates::State::Checking;
        self.worker(|| Event::Update(updates::check()));
    }
    fn update_panel(&mut self, ui: &mut Ui) {
        use updates::State::*;
        match &self.update {
            Checking => {
                ui.label("Checking for a signed native release…");
            }
            Downloading => {
                ui.label("Downloading and verifying the installer…");
            }
            Ready(_) => {
                ui.label("The update is ready.");
                if ui.button("Install and restart").clicked() {
                    self.install = true;
                    self.quitting = true;
                    self.changed();
                }
            }
            Available(r) => {
                ui.label(format!("Scriblers Native {} is available.", r.version));
                if ui.button("Download update").clicked() {
                    let release = r.clone();
                    self.update = Downloading;
                    self.worker(move || Event::Update(updates::download(release)));
                }
            }
            _ => {
                if let Failed(e) = &self.update {
                    ui.label(format!("Native release channel unavailable. {e}"));
                }
                if matches!(self.update, Current) {
                    ui.label("You have the latest native version.");
                }
                if ui.button("Check now").clicked() {
                    self.check_updates();
                }
            }
        }
    }
    fn zoom_by(&mut self, amount: f32) {
        self.zoom = if amount == 0. {
            100.
        } else {
            (self.zoom + amount).clamp(5., 300.)
        };
        self.changed();
    }
    fn shortcuts(&mut self, ctx: &egui::Context) {
        let id = self.selected;
        let key = |k, shift| {
            ctx.input_mut(|i| {
                i.consume_key(
                    Modifiers {
                        command: true,
                        shift,
                        ..Default::default()
                    },
                    k,
                )
            })
        };
        if key(Key::F, true) {
            self.search.open()
        }
        if key(Key::H, true) {
            self.sidebar.show_drag_handles ^= true;
            self.changed();
        }
        if key(Key::B, false) {
            self.sidebar.collapsed ^= true
        }
        if key(Key::S, true) {
            self.action(SaveAs(id))
        } else if key(Key::S, false) {
            self.action(Save(id))
        }
        if key(Key::N, false) {
            self.action(New)
        }
        if key(Key::O, false) {
            self.action(Open)
        }
        if key(Key::W, false) {
            self.action(Close(id))
        }
        if key(Key::T, false) {
            self.action(ToggleTheme)
        }
        let reverse = key(Key::Tab, true);
        if reverse || key(Key::Tab, false) {
            let order = self.sidebar.ordered_ids();
            if !order.is_empty() {
                let (start, from) = self.switch.unwrap_or((Instant::now(), id));
                let pos = order.iter().position(|&n| n == from).unwrap_or_default();
                self.switch = Some((
                    start,
                    order[(pos + if reverse { order.len() - 1 } else { 1 }) % order.len()],
                ));
                ctx.request_repaint_after(Duration::from_millis(205));
            }
        }
        if self.switch.is_some()
            && !ctx.input(|i| i.modifiers.command)
            && let Some((_, to)) = self.switch.take()
        {
            self.select(to)
        }
    }
    fn switcher(&mut self, ctx: &egui::Context) {
        let Some((start, to)) = self.switch else {
            return;
        };
        if start.elapsed() < Duration::from_millis(200) {
            return;
        }
        egui::Window::new("Switch tab")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0., 0.])
            .show(ctx, |ui| {
                ui.set_width(410.);
                egui::ScrollArea::vertical()
                    .max_height(ctx.screen_rect().height() * 0.72)
                    .show(ui, |ui| {
                        for id in self.sidebar.ordered_ids() {
                            let Some(t) = self.tabs.iter().find(|t| t.meta.id == id) else {
                                continue;
                            };
                            let r = egui::Frame::new()
                                .inner_margin(7)
                                .corner_radius(4)
                                .fill(if id == to {
                                    ui.visuals().selection.bg_fill
                                } else {
                                    egui::Color32::TRANSPARENT
                                })
                                .show(ui, |ui| {
                                    ui.set_width(380.);
                                    ui.horizontal(|ui| {
                                        ui.colored_label(
                                            self.sidebar
                                                .color(id)
                                                .unwrap_or(ui.visuals().text_color()),
                                            if t.dirty() { "●" } else { "≡" },
                                        );
                                        ui.add(
                                            egui::Label::new(RichText::new(&t.meta.name).strong())
                                                .truncate(),
                                        );
                                    });
                                    if let Some(p) = &t.meta.path {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(p.display().to_string())
                                                    .small()
                                                    .weak(),
                                            )
                                            .truncate(),
                                        );
                                    }
                                });
                            if id == to {
                                r.response.scroll_to_me(None)
                            }
                        }
                    });
            });
    }
    fn menu(&mut self, ctx: &egui::Context) {
        let id = self.selected;
        let backed = self.tab(id).is_some_and(|t| t.meta.path.is_some());
        let ready = self.tab(id).is_some_and(|t| !t.meta.unloaded && !t.loading);
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.strong("Scriblers");
                ui.separator();
                ui.menu_button("File", |ui| {
                    ui.set_min_width(225.);
                    if item(ui, "New File", "Ctrl+N", true) {
                        self.action(New)
                    }
                    if item(ui, "New Group…", "", true) {
                        self.sidebar.create_group()
                    }
                    if item(ui, "Open File…", "Ctrl+O", true) {
                        self.action(Open)
                    }
                    if item(ui, "Save", "Ctrl+S", ready) {
                        self.action(Save(id))
                    }
                    if item(ui, "Save As…", "Ctrl+Shift+S", ready) {
                        self.action(SaveAs(id))
                    }
                    ui.separator();
                    if item(
                        ui,
                        if backed {
                            "Rename File…"
                        } else {
                            "Rename Tab…"
                        },
                        "",
                        true,
                    ) {
                        self.action(Rename(id))
                    }
                    if item(ui, "Reload File", "", backed) {
                        self.action(Reload(id))
                    }
                    if item(ui, "Duplicate", "", true) {
                        self.action(Duplicate(id))
                    }
                    if item(ui, "Copy Path", "", backed) {
                        self.action(CopyPath(id))
                    }
                    if item(ui, "Copy File Name", "", true) {
                        self.action(CopyName(id))
                    }
                    ui.separator();
                    if item(ui, "Close Tab", "Ctrl+W", true) {
                        self.action(Close(id))
                    }
                    if item(ui, "Close Window", "Alt+F4", true) {
                        self.quitting = true;
                    }
                });
                ui.menu_button("Edit", |ui| {
                    ui.set_min_width(224.);
                    for (label, key, cmd) in [
                        ("Undo", "Z", "undo"),
                        ("Redo", "Y", "redo"),
                        ("Cut", "X", "cut"),
                        ("Copy", "C", "copy"),
                        ("Paste", "V", "paste"),
                        ("Select All", "A", "select_all"),
                    ] {
                        if item(ui, label, &format!("Ctrl+{key}"), ready)
                            && let Some(t) = self.tab(id)
                        {
                            t.editor.command(cmd);
                            t.editor.request_focus();
                            self.changed();
                            self.search.refresh();
                        }
                    }
                    ui.separator();
                    if item(ui, "Search Open Tabs", "Ctrl+Shift+F", true) {
                        self.search.open()
                    }
                });
                ui.menu_button("View", |ui| {
                    ui.set_min_width(230.);
                    for (label, amount) in [("Zoom In", 5.), ("Zoom Out", -5.), ("Reset Zoom", 0.)]
                    {
                        if item(ui, label, "", true) {
                            self.zoom_by(amount)
                        }
                    }
                    ui.separator();
                    if item(ui, "Toggle Sidebar", "Ctrl+B", true) {
                        self.sidebar.collapsed ^= true
                    }
                    if item(ui, "Toggle Theme", "Ctrl+T", true) {
                        self.action(ToggleTheme)
                    }
                    if ui
                        .checkbox(
                            &mut self.sidebar.show_drag_handles,
                            "Show Drag Handles   Ctrl+Shift+H",
                        )
                        .changed()
                    {
                        self.changed()
                    }
                    if ui.checkbox(&mut self.wrap, "Word Wrap").changed() {
                        self.changed()
                    }
                    if ui
                        .add_enabled(
                            cfg!(windows),
                            egui::Checkbox::new(&mut self.spell, "Spell Check"),
                        )
                        .changed()
                    {
                        self.changed()
                    }
                });
                ui.menu_button("Help", |ui| {
                    for label in [
                        "Keyboard Shortcuts",
                        "About",
                        "Open Source Credits",
                        "Check for Updates",
                    ] {
                        if item(ui, label, "", true) {
                            self.dialog = Some(Dialog::Help(label))
                        }
                    }
                    ui.hyperlink_to("scriblers.app", "https://scriblers.app?rel=app");
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button("Search tabs")
                        .on_hover_text("Ctrl+Shift+F")
                        .clicked()
                    {
                        self.search.open()
                    }
                    if matches!(
                        self.update,
                        updates::State::Available(_) | updates::State::Ready(_)
                    ) && ui.button("Update available").clicked()
                    {
                        self.dialog = Some(Dialog::Help("Check for Updates"))
                    }
                    if self.persisting {
                        ui.weak("Saving drafts…");
                    }
                });
            });
        });
    }
    fn footer(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(t) = self.tabs.iter().find(|t| t.meta.id == self.selected) {
                    let state = if t.loading {
                        "Loading"
                    } else if t.saving {
                        "Saving"
                    } else if t.meta.unloaded {
                        "Unavailable"
                    } else if t.dirty() {
                        "Edited"
                    } else if t.meta.path.is_none() {
                        "New"
                    } else {
                        "Saved"
                    };
                    ui.add_sized(
                        [ui.available_width().min(160.), 22.],
                        egui::Label::new(RichText::new(&t.meta.name).strong().small()).truncate(),
                    )
                    .on_hover_text(&t.meta.name);
                    ui.separator();
                    ui.small(state);
                    let path = t
                        .meta
                        .path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    let stats = format!(
                        "{} lines  ·  {} chars",
                        t.editor.text.len_lines(),
                        t.editor.text.len_chars()
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("+").clicked() {
                            self.zoom_by(5.)
                        }
                        if ui.small_button(format!("{}%", self.zoom)).clicked() {
                            self.zoom_by(0.)
                        }
                        if ui.small_button("−").clicked() {
                            self.zoom_by(-5.)
                        }
                        ui.separator();
                        ui.small(stats);
                        ui.separator();
                        ui.add(egui::Label::new(RichText::new(&path).small().weak()).truncate())
                            .on_hover_text(path);
                    });
                }
            });
        });
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        self.sidebar.show_dialog(ctx);
        let Some(mut d) = self.dialog.take() else {
            return;
        };
        let mut done = false;
        egui::Modal::new("dialog".into()).show(ctx, |ui| {
            ui.set_width(365.);
            match &mut d {
                Dialog::Rename(id, name, first) => {
                    ui.heading("Rename");
                    let r = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                    if *first {
                        r.request_focus();
                        *first = false
                    }
                    if ui.button("Rename").clicked()
                        || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    {
                        match self.rename(*id, name) {
                            Ok(()) => done = true,
                            Err(e) => self.error = Some(e),
                        }
                    }
                }
                Dialog::Close(id) | Dialog::Reload(id) => {
                    let id = *id;
                    let close = matches!(d, Dialog::Close(_));
                    ui.heading("Discard unsaved changes?");
                    if let Some(t) = self.tab(id) {
                        ui.label(&t.meta.name);
                    }
                    if ui
                        .button(if close {
                            "Discard and close"
                        } else {
                            "Discard and reload"
                        })
                        .clicked()
                    {
                        if close {
                            self.close(id)
                        } else {
                            self.load(id)
                        }
                        done = true;
                    }
                }
                Dialog::Help(title) => {
                    ui.heading(*title);
                    match *title {
                        "Keyboard Shortcuts" => {
                            egui::Grid::new("shortcuts").striped(true).show(ui, |ui| {
                                for (key, action) in [
                                    ("N", "New tab"),
                                    ("O", "Open files"),
                                    ("Tab / Shift+Tab", "Cycle through tabs"),
                                    ("S", "Save"),
                                    ("Shift+S", "Save as"),
                                    ("W", "Close tab"),
                                    ("T", "Toggle theme"),
                                    ("B", "Toggle sidebar"),
                                    ("Shift+F", "Search open tabs"),
                                    ("Shift+H", "Toggle drag handles"),
                                    ("Z / Y", "Undo / Redo"),
                                ] {
                                    ui.monospace(format!("Ctrl+{key}"));
                                    ui.label(action);
                                    ui.end_row();
                                }
                            });
                        }
                        "About" => {
                            ui.label(concat!("Scriblers Native ", env!("CARGO_PKG_VERSION")));
                            ui.label("A native Rust edition of Scriblers by Shubham Schemburkar.");
                            ui.hyperlink_to(
                                "GNU AGPL v3",
                                "https://github.com/schemburkar/scriblers.app/blob/main/LICENSE",
                            );
                        }
                        "Open Source Credits" => {
                            for name in [
                                "eframe",
                                "egui",
                                "ropey",
                                "arboard",
                                "rfd",
                                "directories",
                                "serde",
                                "serde_json",
                                "tempfile",
                                "regex",
                                "windows",
                                "ureq",
                                "sha2",
                                "base64",
                                "minisign-verify",
                                "semver",
                                "unicode-segmentation",
                            ] {
                                ui.hyperlink_to(name, format!("https://crates.io/crates/{name}"));
                            }
                        }
                        _ => self.update_panel(ui),
                    }
                }
            }
            if ui
                .button(if matches!(d, Dialog::Help(_)) {
                    "Close"
                } else {
                    "Cancel"
                })
                .clicked()
                || ui.input(|i| i.key_pressed(Key::Escape))
            {
                done = true;
            }
        });
        if !done {
            self.dialog = Some(d)
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.draw(ctx);
    }
}
impl App {
    pub(super) fn draw(&mut self, ctx: &egui::Context) {
        ctx.request_repaint_after(Duration::from_millis(350));
        if ctx.input(|i| i.viewport().close_requested()) && !self.closed && !self.restore_failed {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.quitting = true;
            self.changed();
        }
        while let Ok(event) = self.rx.try_recv() {
            self.event(event)
        }
        if self.restoring || self.restore_failed || self.quitting || self.closed {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.centered_and_justified(|ui| {
                    if self.restore_failed {
                        ui.label(self.error.as_deref().unwrap_or_default());
                    } else {
                        ui.label(if self.restoring {
                            "Opening drafts…"
                        } else {
                            "Saving drafts…"
                        });
                    }
                });
            });
            self.flush();
            return;
        }
        if self.check_at.is_some_and(|at| Instant::now() >= at) {
            self.check_updates()
        }
        while let Ok(paths) = self.inbox.try_recv() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            for p in paths {
                self.open(p)
            }
        }
        for file in ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files)) {
            if let Some(p) = file.path {
                self.open(p)
            }
        }
        self.sidebar.sync(&self.info());
        if self.dialog.is_none() && !self.sidebar.dialog_open() {
            self.shortcuts(ctx)
        }
        self.menu(ctx);
        if let Some(msg) = self.error.clone() {
            egui::TopBottomPanel::top("message").show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Dismiss").clicked() {
                        self.error = None
                    }
                    ui.colored_label(ui.visuals().error_fg_color, msg);
                });
            });
        }
        let info = self.info();
        let before = self.sidebar.value();
        let panel = if self.sidebar.collapsed {
            egui::SidePanel::left("rail")
                .exact_width(48.)
                .resizable(false)
        } else {
            egui::SidePanel::left("files")
                .width_range(160.0..=500.)
                .default_width(224.)
        };
        if let Some(action) = panel
            .show(ctx, |ui| self.sidebar.show(ui, &info, self.selected))
            .inner
        {
            self.action(action)
        }
        self.footer(ctx);
        if self.search.open {
            let tabs = &self.tabs;
            if let Some(hit) = self
                .search
                .show(ctx, || tabs.iter().map(Tab::record).collect())
            {
                self.select(hit.id);
                if let Some(t) = self.tab(hit.id) {
                    t.jump = hit.range;
                    if !t.meta.unloaded {
                        t.jump();
                    }
                }
            }
        }
        let interactive =
            self.dialog.is_none() && !self.sidebar.dialog_open() && self.switch.is_none();
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(3))
            .show(ctx, |ui| {
                let Some(t) = self.tabs.iter_mut().find(|t| t.meta.id == self.selected) else {
                    return;
                };
                if t.loading {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Loading file…");
                    });
                    return;
                }
                if t.meta.unloaded {
                    ui.label(t.meta.warning.as_deref().unwrap_or("File unavailable."));
                    if ui.button("Reload").clicked() {
                        self.load(self.selected)
                    }
                    return;
                }
                let e = &mut t.editor;
                let old = (e.revision, e.anchor, e.cursor);
                e.word_wrap = self.wrap;
                e.spell = self.spell;
                ui.push_id(t.meta.id, |ui| {
                    e.show(ui, 15. * self.zoom / 100., interactive)
                });
                if old.0 != e.revision {
                    self.search.refresh();
                }
                if old != (e.revision, e.anchor, e.cursor) {
                    self.changed();
                }
            });
        self.switcher(ctx);
        self.dialogs(ctx);
        if before != self.sidebar.value() {
            self.changed()
        }
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let painter =
                ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, "drop".into()));
            painter.rect_filled(ctx.screen_rect(), 0., egui::Color32::from_black_alpha(190));
            painter.text(
                ctx.screen_rect().center(),
                egui::Align2::CENTER_CENTER,
                "Drop files here to open",
                egui::FontId::proportional(24.),
                egui::Color32::WHITE,
            );
        }
        self.flush();
    }
}
