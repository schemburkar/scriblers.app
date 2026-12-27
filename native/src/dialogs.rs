use super::*;
use crate::appearance;
use egui::{Align, Color32, Key, Layout, RichText, Stroke, Ui};

pub(super) fn modal(ctx: &egui::Context, id: &str) -> egui::Modal {
    let style = ctx.style();
    egui::Modal::new(egui::Id::new(id))
        .backdrop_color(Color32::from_black_alpha(128))
        .frame(
            egui::Frame::popup(&style)
                .fill(style.visuals.window_fill())
                .stroke(style.visuals.window_stroke())
                .corner_radius(10)
                .inner_margin(24),
        )
}

pub(super) fn actions<T>(
    ui: &mut Ui,
    contents: impl FnOnce(&mut Ui) -> T,
) -> egui::InnerResponse<T> {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 34.),
        Layout::right_to_left(Align::Center),
        contents,
    )
}

pub(super) fn width(ui: &mut Ui, width: f32) {
    ui.set_width(width.min((ui.ctx().screen_rect().width() - 66.).max(150.)));
}

pub(super) fn header(ui: &mut Ui, title: &str) -> bool {
    let closed = ui
        .horizontal(|ui| {
            ui.label(appearance::strong(title, 18.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let color = appearance::muted(ui);
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(24., 24.), egui::Sense::click());
                let widgets = ui.style().interact(&response);
                if response.hovered() || response.has_focus() {
                    ui.painter().rect_filled(rect, 4., widgets.weak_bg_fill);
                }
                if response.has_focus() {
                    ui.painter().rect_stroke(
                        rect,
                        4.,
                        Stroke::new(1.5_f32, appearance::focus(ui)),
                        egui::StrokeKind::Inside,
                    );
                }
                appearance::icon(ui, rect.center(), "x", color);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Close dialog")
                });
                ui.ctx()
                    .accesskit_node_builder(response.id, |node| node.set_label("Close dialog"));
                response.on_hover_text("Close").clicked()
            })
            .inner
        })
        .inner;
    ui.add_space(12.);
    closed
}

pub(super) fn outline(ui: &mut Ui, label: &str) -> bool {
    let button = egui::Button::new(appearance::strong(label, 13.))
        .stroke(Stroke::new(1_f32, appearance::border(ui)))
        .corner_radius(5)
        .min_size(egui::vec2(64., 34.));
    ui.add(button).clicked()
}

pub(super) fn primary(ui: &mut Ui, label: &str, enabled: bool, danger: bool) -> bool {
    let (fill, ink) = if danger {
        (Color32::from_rgb(177, 43, 51), Color32::WHITE)
    } else if ui.visuals().dark_mode {
        (
            Color32::from_rgb(238, 240, 244),
            Color32::from_rgb(27, 29, 33),
        )
    } else {
        (Color32::from_rgb(32, 34, 40), Color32::WHITE)
    };
    let focus = appearance::focus(ui);
    ui.scope(|ui| {
        ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::new(1_f32, focus);
        ui.visuals_mut().widgets.active.bg_stroke = Stroke::new(1_f32, focus);
        ui.add_enabled(
            enabled,
            egui::Button::new(appearance::strong(label, 13.).color(ink))
                .fill(fill)
                .corner_radius(5)
                .min_size(egui::vec2(64., 34.)),
        )
        .clicked()
    })
    .inner
}

pub(super) fn text_field(
    ui: &mut Ui,
    text: &mut String,
    label: &str,
    hint: &str,
    width: f32,
    first: &mut bool,
    invalid: bool,
) -> egui::Response {
    let border = if invalid {
        ui.visuals().error_fg_color
    } else {
        appearance::border(ui)
    };
    let focus = appearance::focus(ui);
    let fill = appearance::surface(ui);
    let margin = egui::Margin::symmetric(10, 6);
    let output = ui
        .scope(|ui| {
            let visuals = ui.visuals_mut();
            visuals.widgets.inactive.bg_stroke = Stroke::new(1_f32, border);
            visuals.selection.stroke = Stroke::new(1.5_f32, if invalid { border } else { focus });
            egui::TextEdit::singleline(text)
                .hint_text(hint)
                .font(egui::FontId::proportional(13.))
                .margin(margin)
                .background_color(fill)
                .desired_width(width - margin.sum().x)
                .min_size(egui::vec2(width, 34.))
                .show(ui)
        })
        .inner;
    ui.ctx()
        .accesskit_node_builder(output.response.id, |node| node.set_label(label));
    if *first && ui.is_visible() {
        output.response.request_focus();
        let mut state = output.state;
        let end = egui::text::CCursor::new(text.chars().count());
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                end,
            )));
        state.store(ui.ctx(), output.response.id);
        *first = false;
        ui.ctx().request_repaint();
    }
    output.response
}

pub(super) fn submitted(ui: &Ui, field: &egui::Response) -> bool {
    field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter))
}

fn name_error(name: &str, has_path: bool) -> Option<&'static str> {
    if name.trim().is_empty() {
        return Some(if has_path {
            "Enter a file name."
        } else {
            "Enter a tab name."
        });
    }
    if !has_path {
        return None;
    }
    if name
        .chars()
        .any(|c| c <= '\u{1f}' || "<>:\"/\\|?*".contains(c))
    {
        return Some("The file name contains invalid characters.");
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_lowercase();
    let numbered_device = ["com", "lpt"].iter().any(|prefix| {
        stem.strip_prefix(prefix)
            .is_some_and(|suffix| matches!(suffix.as_bytes(), [b'1'..=b'9']))
    });
    if matches!(stem.as_str(), "con" | "prn" | "aux" | "nul") || numbered_device {
        return Some("This file name is reserved by the system.");
    }
    if name.ends_with([' ', '.']) {
        return Some("A file name cannot end with a space or dot.");
    }
    None
}

impl App {
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        self.sidebar.show_dialog(ctx);
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let closing = matches!(dialog, Dialog::Close(_));
        let id = match &dialog {
            Dialog::Rename(..) => "rename dialog",
            Dialog::Close(_) => "close dialog",
            Dialog::Reload(_) => "reload dialog",
            Dialog::Help(title) => *title,
        };
        let modal = modal(ctx, id).show(ctx, |ui| {
            width(ui, 430.);
            match &mut dialog {
                Dialog::Rename(id, name, first) => {
                    let Some(tab) = self.tab(*id) else { return true };
                    let has_path = tab.meta.path.is_some();
                    let original = tab.meta.name.clone();
                    let (title, label) = if has_path {
                        ("Rename File", "File name")
                    } else {
                        ("Rename Tab", "Tab name")
                    };
                    let close = header(ui, title);
                    ui.label(RichText::new(label).size(13.));
                    ui.add_space(3.);
                    let error_id = egui::Id::new(("rename error", *id));
                    if *first {
                        ctx.data_mut(|data| data.remove::<String>(error_id));
                    }
                    let field_width = ui.available_width();
                    let invalid = name_error(name, has_path).is_some();
                    let field = text_field(ui, name, label, "", field_width, first, invalid);
                    if field.changed() {
                        ctx.data_mut(|data| data.remove::<String>(error_id));
                    }
                    let next = if has_path { name.as_str() } else { name.trim() };
                    let error = name_error(next, has_path);
                    let operation_error = ctx.data(|data| data.get_temp::<String>(error_id));
                    if let Some(error) = error.or(operation_error.as_deref()) {
                        ui.label(RichText::new(error).size(12.).color(ui.visuals().error_fg_color));
                    }
                    ui.add_space(14.);
                    let enabled = error.is_none() && next != original;
                    let (submit, cancel) = actions(ui, |ui| {
                            let cancel = outline(ui, "Cancel");
                            let rename = primary(ui, "Rename", enabled, false);
                            (rename, cancel)
                        })
                        .inner;
                    if enabled && (submit || submitted(ui, &field)) {
                        match self.rename(*id, next) {
                            Ok(()) => return true,
                            Err(error) => {
                                ctx.data_mut(|data| data.insert_temp(error_id, error));
                                ctx.request_repaint();
                            }
                        }
                    }
                    close || cancel
                }
                Dialog::Close(id) | Dialog::Reload(id) => {
                    let close = header(ui, "Discard unsaved changes?");
                    if let Some(tab) = self.tab(*id) {
                        ui.label(
                            RichText::new(format!("Unsaved changes to {} will be lost.", tab.meta.name))
                                .color(appearance::muted(ui)),
                        );
                    }
                    ui.add_space(14.);
                    let (discard, cancel) = actions(ui, |ui| {
                            let discard = primary(
                                ui,
                                if closing { "Discard and close" } else { "Discard and reload" },
                                true,
                                true,
                            );
                            (discard, outline(ui, "Cancel"))
                        })
                        .inner;
                    if discard {
                        if closing {
                            self.close(*id);
                        } else {
                            self.load(*id);
                        }
                    }
                    close || cancel || discard
                }
                Dialog::Help(title) => {
                    let heading = match *title {
                        "About" => concat!("Scriblers v", env!("CARGO_PKG_VERSION")),
                        "Keyboard Shortcuts" => "Keyboard shortcuts",
                        "Check for Updates" => "Check for updates",
                        other => other,
                    };
                    let close = header(ui, heading);
                    let max_height = (ctx.screen_rect().height() - 170.).max(100.);
                    egui::ScrollArea::vertical()
                        .max_height(max_height)
                        .auto_shrink([false, true])
                        .show(ui, |ui| match *title {
                            "Keyboard Shortcuts" => shortcuts_table(ui),
                            "About" => {
                                ui.label("Scriblers is a lightweight, tabbed notepad for distraction-free writing.");
                                ui.add_space(6.);
                                ui.hyperlink_to(
                                    "GNU AGPL v3 License",
                                    "https://github.com/schemburkar/scriblers.app/blob/main/LICENSE",
                                );
                                ui.hyperlink_to("Created by Shubhan Chemburkar", "https://x.com/shubhan3009");
                            }
                            "Open Source Credits" => credits(ui),
                            _ => self.update_panel(ui),
                        });
                    ui.add_space(14.);
                    actions(ui, |ui| {
                        let done = outline(ui, "Close");
                        match *title {
                            "About" if outline(ui, "Open Source Credits") => *title = "Open Source Credits",
                            "Open Source Credits" if outline(ui, "Back to About") => *title = "About",
                            _ => {}
                        }
                        close || done
                    })
                    .inner
                }
            }
        });
        if !modal.inner && !modal.should_close() {
            self.dialog = Some(dialog);
        }
    }
}

fn shortcuts_table(ui: &mut Ui) {
    egui::Grid::new("keyboard shortcuts")
        .num_columns(2)
        .spacing([24., 7.])
        .striped(true)
        .show(ui, |ui| {
            for (key, action) in [
                ("Ctrl+N", "New tab"),
                ("Ctrl+O", "Open files"),
                ("Ctrl+Tab / Ctrl+Shift+Tab", "Cycle through tabs"),
                ("Ctrl+S", "Save"),
                ("Ctrl+Shift+S", "Save as"),
                ("Ctrl+W", "Close tab"),
                ("Ctrl+T", "Toggle theme"),
                ("Ctrl+B", "Toggle sidebar"),
                ("Ctrl+Shift+F", "Search open tabs"),
                ("Ctrl+Shift+H", "Toggle drag handles"),
                ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
                ("Ctrl++ / Ctrl+− / Ctrl+0", "Zoom in, out or reset"),
                ("F6", "Switch focus between editor and files"),
                ("Alt+↑ / Alt+↓", "Move a file or group"),
                ("↑ / ↓", "Browse files"),
                ("← / →", "Fold or expand"),
            ] {
                ui.monospace(key);
                ui.label(action);
                ui.end_row();
            }
        });
}

fn credits(ui: &mut Ui) {
    ui.label(RichText::new("Libraries and tools used by Scriblers.").color(appearance::muted(ui)));
    ui.add_space(8.);
    egui::Grid::new("open source credits")
        .num_columns(3)
        .spacing([20., 8.])
        .show(ui, |ui| {
            for (index, name) in [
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
                "notify",
                "windows-numerics",
                "base64",
                "minisign-verify",
                "semver",
                "unicode-segmentation",
            ]
            .into_iter()
            .enumerate()
            {
                ui.hyperlink_to(name, format!("https://crates.io/crates/{name}"));
                if index % 3 == 2 {
                    ui.end_row();
                }
            }
        });
    ui.add_space(12.);
    ui.collapsing("Lucide icon license", |ui| {
        ui.label(RichText::new(appearance::ICON_LICENSE).size(12.));
    });
}
