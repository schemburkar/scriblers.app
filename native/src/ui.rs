use super::*;
use Action::*;
use egui::{Align, Key, Layout, Modifiers, RichText, Ui};

impl App {
    fn check_updates(&mut self) {
        self.check_at = None;
        self.update = updates::State::Checking;
        self.worker(|| Event::Update(updates::check()));
    }
    pub(super) fn update_panel(&mut self, ui: &mut Ui) {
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
    pub(super) fn zoom_by(&mut self, amount: f32) {
        self.zoom = if amount == 0. {
            100.
        } else {
            (self.zoom + amount).clamp(5., 300.)
        };
        self.changed();
    }
    fn shortcuts(&mut self, ctx: &egui::Context) {
        let id = self.selected;
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F6)) {
            if self.sidebar.has_focus(ctx) {
                if let Some(t) = self.tab(id) {
                    t.editor.request_focus();
                }
            } else {
                self.sidebar.focus_active(id);
            }
        }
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
        if key(Key::Plus, false) || key(Key::Equals, false) {
            self.zoom_by(5.)
        }
        if key(Key::Minus, false) {
            self.zoom_by(-5.)
        }
        if key(Key::Num0, false) {
            self.zoom_by(0.)
        }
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
                                        let (_, file) = ui.allocate_space(egui::vec2(16., 16.));
                                        appearance::icon(
                                            ui,
                                            file.center(),
                                            "file",
                                            self.sidebar.color(id).unwrap_or(appearance::muted(ui)),
                                        );
                                        if matches!(t.state(), "New" | "Edited") {
                                            let (_, dot) = ui.allocate_space(egui::vec2(8., 12.));
                                            ui.painter().circle_filled(
                                                dot.center(),
                                                3.2,
                                                appearance::state_color(ui, t.state()),
                                            );
                                        }
                                        ui.add(
                                            egui::Label::new(appearance::strong(
                                                &t.meta.name,
                                                13.5,
                                            ))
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
        egui::TopBottomPanel::top("menu")
            .exact_height(31.)
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .inner_margin(egui::Margin::symmetric(7, 2)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().interact_size.y = 26.;
                egui::MenuBar::new().ui(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    if self.compact_title {
                        appearance::logo(ui);
                        ui.label(appearance::strong("Scriblers", 13.5));
                        ui.add_space(4.);
                    }

                    self.top_menus(ui, ctx);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 3.;
                        if self.compact_title {
                            appearance::caption(ui);
                            ui.separator();
                        }
                        if appearance::control(ui, "Search open tabs (Ctrl+Shift+F)", "⌕").clicked()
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
                        if self.compact_title {
                            appearance::drag_area(ui);
                        }
                    });
                });
            });
    }
    fn footer(&mut self, ctx: &egui::Context) {
        let Some(t) = self.tabs.iter().find(|t| t.meta.id == self.selected) else {
            return;
        };
        let state = t.state();
        let name = t.meta.name.clone();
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
        let loaded = !t.meta.unloaded;
        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .inner_margin(egui::Margin::symmetric(7, 1)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    let width = ui.available_width();
                    let reserved = if width > 490. { 365. } else { 215. };
                    let text = appearance::strong(&name, 12.5);
                    let cap = ui
                        .painter()
                        .layout_no_wrap(
                            name.clone(),
                            egui::FontId::proportional(12.5),
                            appearance::ink(ui),
                        )
                        .size()
                        .x
                        + 6.;
                    ui.add_sized(
                        [cap.min((width - reserved).max(32.)).min(width * 0.38), 24.],
                        egui::Label::new(text).truncate(),
                    )
                    .on_hover_text(&name);
                    ui.separator();
                    let (_, dot) = ui.allocate_space(egui::vec2(9., 12.));
                    ui.painter().circle_filled(
                        dot.center(),
                        3.3,
                        appearance::state_color(ui, state),
                    );
                    ui.label(RichText::new(state).size(12.).color(appearance::muted(ui)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.;
                        if appearance::control(ui, "Zoom in (Ctrl++)", "zoom-in").clicked() {
                            self.zoom_by(5.)
                        }
                        if appearance::control(
                            ui,
                            &format!("Reset zoom (Ctrl+0), currently {}%", self.zoom),
                            &format!("{}%", self.zoom),
                        )
                        .clicked()
                        {
                            self.zoom_by(0.)
                        }
                        if appearance::control(ui, "Zoom out (Ctrl+−)", "zoom-out").clicked() {
                            self.zoom_by(-5.)
                        }
                        if loaded && width > 490. {
                            ui.separator();
                            ui.label(RichText::new(stats).size(12.).color(appearance::muted(ui)));
                        }
                        if !path.is_empty() && ui.available_width() > 44. {
                            ui.separator();
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.separator();
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&path).size(12.).color(appearance::muted(ui)),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(&path);
                            });
                        }
                    });
                });
            });
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        crate::profile::frame(ctx, || {
            self.draw(ctx);
            #[cfg(windows)]
            if !self.requested_cjk && appearance::needs_cjk(ctx) {
                self.requested_cjk = true;
                appearance::load_cjk(ctx.clone());
            }
        });
    }
}
impl App {
    pub(super) fn draw(&mut self, ctx: &egui::Context) {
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
        if let Some(at) = self.check_at {
            if let Some(delay) = at.checked_duration_since(Instant::now()) {
                ctx.request_repaint_after(delay);
            } else {
                self.check_updates()
            }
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
        if ctx.input(|i| i.viewport().minimized == Some(true)) {
            self.flush();
            return;
        }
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
        self.sync_sidebar();
        let before = self.sidebar.revision();
        let panel = if self.sidebar.collapsed {
            egui::SidePanel::left("rail")
                .exact_width(48.)
                .resizable(false)
        } else {
            egui::SidePanel::left("files")
                .width_range(
                    166.0..=if self.search.open {
                        (ctx.screen_rect().width() - 468.).clamp(166., 500.)
                    } else {
                        (ctx.screen_rect().width() - 300.).clamp(166., 500.)
                    },
                )
                .default_width(194.)
        };
        if let Some(action) = panel
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .inner_margin(8)
                    .fill(appearance::panel_fill(ctx.style().visuals.dark_mode)),
            )
            .show(ctx, |ui| {
                self.sidebar.show(ui, &self.tab_info, self.selected)
            })
            .inner
        {
            self.action(action)
        }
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
            if !self.search.open
                && let Some(t) = self.tab(self.selected)
            {
                t.editor.request_focus();
            }
        }
        self.footer(ctx);
        let interactive =
            self.dialog.is_none() && !self.sidebar.dialog_open() && self.switch.is_none();
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(2))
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
                    e.show(ui, 14. * self.zoom / 100., interactive, &t.meta.name)
                });
                if old.0 != e.revision {
                    self.search.refresh();
                }
                if old != (e.revision, e.anchor, e.cursor) {
                    self.changed();
                }
            });
        if self.compact_title {
            appearance::resize(ctx);
        }
        self.switcher(ctx);
        let modal_open = self.dialog.is_some() || self.sidebar.dialog_open();
        self.dialogs(ctx);
        if modal_open
            && self.dialog.is_none()
            && !self.sidebar.dialog_open()
            && let Some(t) = self.tab(self.selected)
        {
            t.editor.request_focus();
            ctx.request_repaint();
        }
        if before != self.sidebar.revision() {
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
