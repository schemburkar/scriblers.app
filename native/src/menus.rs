use eframe::egui::{
    self, Align2, Color32, FontId, Frame, Popup, Rect, Response, Sense, Stroke, Ui, WidgetInfo,
    WidgetType, pos2, vec2,
};

use crate::{
    App, Dialog,
    appearance::{border, focus, icon, ink, muted, panel},
    sidebar::Action::*,
};

pub(crate) const EDIT_WIDTH: f32 = 278.;
pub(crate) const CONTEXT_WIDTH: f32 = 266.;
const TOP_WIDTH: f32 = 292.;
const ROW_HEIGHT: f32 = 26.;
const LABEL_INSET: f32 = 32.;
const TRAILING_INSET: f32 = 35.;

fn popup_style(style: &mut egui::Style) {
    egui::containers::menu::menu_style(style);
    style.spacing.menu_margin = egui::Margin::same(5);
    style.visuals.menu_corner_radius = egui::CornerRadius::same(7);
}

fn popup_frame(ui: &Ui) -> Frame {
    Frame::popup(ui.style())
        .inner_margin(5)
        .corner_radius(7)
        .fill(panel(ui))
        .stroke(Stroke::new(1_f32, border(ui)))
}

fn popup_width(ui: &Ui, width: f32) -> f32 {
    width.min((ui.ctx().screen_rect().width() - 16.).max(100.))
}

pub(crate) fn context_menu<R>(
    ui: &Ui,
    response: &Response,
    width: f32,
    content: impl FnOnce(&mut Ui) -> R,
) {
    Popup::context_menu(response)
        .width(popup_width(ui, width) + 12.)
        .style(popup_style)
        .frame(popup_frame(ui))
        .show(|ui| {
            prepare(ui, width);
            content(ui)
        });
}

fn top_menu(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(("top-menu", title));
    let open = Popup::is_id_open(ui.ctx(), id);
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = vec2(8., 0.);
            if open {
                let hovered = ui.visuals().widgets.hovered;
                ui.visuals_mut().widgets.inactive = hovered;
            }
            let button =
                egui::Button::new(egui::RichText::new(title).size(13.5)).min_size(vec2(0., 26.));
            ui.add(button)
        })
        .inner;
    Popup::menu(&response)
        .id(id)
        .gap(3.)
        .width(popup_width(ui, TOP_WIDTH) + 12.)
        .style(popup_style)
        .frame(popup_frame(ui))
        .show(|ui| {
            prepare(ui, TOP_WIDTH);
            content(ui);
        });
}

pub(crate) fn prepare(ui: &mut Ui, width: f32) {
    ui.set_width(popup_width(ui, width));
    let fill = panel(ui);
    let stroke = Stroke::new(1_f32, border(ui));
    popup_style(ui.style_mut());
    ui.visuals_mut().window_fill = fill;
    ui.visuals_mut().window_stroke = stroke;
    ui.spacing_mut().item_spacing.y = 1.;
}

pub(crate) fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.), Sense::hover());
    ui.painter().hline(
        rect.left() + 2. ..=rect.right() - 2.,
        rect.center().y,
        Stroke::new(1_f32, border(ui)),
    );
}

fn paint_label(ui: &Ui, rect: Rect, label: &str, color: Color32, size: f32) {
    let font = FontId::proportional(size);
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width().max(1.));
    let galley = ui.fonts(|fonts| fonts.layout_job(job));
    let pos = pos2(rect.left(), rect.center().y - galley.size().y / 2.);
    ui.painter().galley(pos, galley, color);
}

pub(crate) fn heading(ui: &mut Ui, label: &str) {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    paint_label(ui, rect.shrink2(vec2(8., 0.)), label, muted(ui), 12.5);
    response.on_hover_text(label);
}

#[derive(Default)]
struct RowStyle<'a> {
    shortcut: &'a str,
    trailing: &'a str,
    disabled: bool,
    check_state: Option<bool>,
    icon_color: Option<Color32>,
}

fn row(ui: &mut Ui, glyph: &str, label: &str, options: RowStyle<'_>) -> Response {
    let enabled = !options.disabled;
    let foreground = if enabled {
        ink(ui)
    } else {
        muted(ui).gamma_multiply(0.64)
    };
    let decoration = if enabled { muted(ui) } else { foreground };
    let width = ui.available_width();

    ui.add_enabled_ui(enabled, |ui| {
        let (rect, response) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click());
        response.widget_info(|| match options.check_state {
            Some(checked) => WidgetInfo::selected(WidgetType::Checkbox, enabled, checked, label),
            None => WidgetInfo::labeled(WidgetType::Button, enabled, label),
        });
        if enabled
            && (response.hovered() || response.has_focus() || response.is_pointer_button_down_on())
        {
            let hover = ui.visuals().widgets.hovered.weak_bg_fill;
            ui.painter().rect_filled(rect, 4., hover);
            if response.has_focus() {
                ui.painter().rect_stroke(
                    rect.shrink(0.5),
                    4.,
                    Stroke::new(1_f32, focus(ui)),
                    egui::StrokeKind::Inside,
                );
            }
        }
        let y = rect.center().y;
        if !glyph.is_empty() {
            icon(
                ui,
                pos2(rect.left() + 16., y),
                glyph,
                options.icon_color.unwrap_or(decoration),
            );
        }

        let shortcut_end = rect.right() - TRAILING_INSET;
        let mut label_end = if options.trailing.is_empty() && options.check_state.is_none() {
            rect.right() - 8.
        } else {
            shortcut_end
        };
        if !options.shortcut.is_empty() {
            let font = FontId::proportional(12.);
            let pos = pos2(shortcut_end, y);
            let shortcut = ui.painter().text(
                pos,
                Align2::RIGHT_CENTER,
                options.shortcut,
                font,
                decoration,
            );
            label_end = shortcut.left() - 12.;
        }
        let label_rect = Rect::from_min_max(
            pos2(rect.left() + LABEL_INSET, rect.top()),
            pos2(label_end, rect.bottom()),
        );
        paint_label(ui, label_rect, label, foreground, 13.5);

        if !options.trailing.is_empty() {
            icon(
                ui,
                pos2(rect.right() - 14., y),
                options.trailing,
                decoration,
            );
        }
        response
    })
    .inner
}

pub(crate) fn item(ui: &mut Ui, glyph: &str, label: &str, shortcut: &str, enabled: bool) -> bool {
    let options = RowStyle {
        shortcut,
        disabled: !enabled,
        ..Default::default()
    };
    activate(ui, glyph, label, options)
}

fn activate(ui: &mut Ui, glyph: &str, label: &str, options: RowStyle<'_>) -> bool {
    let clicked = row(ui, glyph, label, options).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

fn toggle(
    ui: &mut Ui,
    glyph: &str,
    label: &str,
    shortcut: &str,
    value: &mut bool,
    enabled: bool,
) -> bool {
    let options = RowStyle {
        shortcut,
        trailing: if *value { "check" } else { "" },
        disabled: !enabled,
        check_state: Some(*value),
        icon_color: None,
    };
    if activate(ui, glyph, label, options) {
        *value = !*value;
        return true;
    }
    false
}

pub(crate) fn folder_item(ui: &mut Ui, label: &str, color: Color32) -> bool {
    let options = RowStyle {
        icon_color: Some(color),
        ..Default::default()
    };
    let response = row(ui, "folder", label, options);
    if response.on_hover_text(label).clicked() {
        ui.close();
        return true;
    }
    false
}

pub(crate) fn submenu(ui: &mut Ui, glyph: &str, label: &str, content: impl FnOnce(&mut Ui)) {
    let options = RowStyle {
        trailing: "chevron-right",
        ..Default::default()
    };
    let response = row(ui, glyph, label, options);
    egui::containers::menu::SubMenu::new().show(ui, &response, |ui| {
        prepare(ui, 222.);
        content(ui);
    });
}

impl App {
    pub(super) fn top_menus(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let id = self.selected;
        let backed = self.tab(id).is_some_and(|tab| tab.meta.path.is_some());
        let ready = self
            .tab(id)
            .is_some_and(|tab| !tab.meta.unloaded && !tab.loading);

        top_menu(ui, "File", |ui| {
            if item(ui, "plus", "New File", "Ctrl + N", true) {
                self.action(New);
            }
            if item(ui, "folder-plus", "New Group…", "", true) {
                self.sidebar.create_group();
            }
            for (glyph, label, shortcut, enabled, action) in [
                ("file", "Open File…", "Ctrl + O", true, Open),
                ("save", "Save", "Ctrl + S", ready, Save(id)),
                ("save-as", "Save As…", "Ctrl + Shift + S", ready, SaveAs(id)),
            ] {
                if item(ui, glyph, label, shortcut, enabled) {
                    self.action(action);
                }
            }
            separator(ui);
            let rename = if backed {
                "Rename File…"
            } else {
                "Rename Tab…"
            };
            for (glyph, label, enabled, action) in [
                ("rename", rename, true, Rename(id)),
                ("reload", "Reload File", backed, Reload(id)),
                ("duplicate", "Duplicate", true, Duplicate(id)),
            ] {
                if item(ui, glyph, label, "", enabled) {
                    self.action(action);
                }
            }
            separator(ui);
            if item(ui, "copy", "Copy Path", "", backed) {
                self.action(CopyPath(id));
            }
            if item(ui, "copy", "Copy File Name", "", true) {
                self.action(CopyName(id));
            }
            separator(ui);
            if item(ui, "close", "Close Tab", "Ctrl + W", true) {
                self.action(Close(id));
            }
            if item(ui, "close-circle", "Close Window", "Alt + F4", true) {
                self.quitting = true;
            }
        });

        top_menu(ui, "Edit", |ui| {
            for (glyph, label, shortcut, command) in [
                ("undo", "Undo", "Ctrl + Z", "undo"),
                ("redo", "Redo", "Ctrl + Y", "redo"),
                ("cut", "Cut", "Ctrl + X", "cut"),
                ("copy", "Copy", "Ctrl + C", "copy"),
                ("paste", "Paste", "Ctrl + V", "paste"),
                ("select-all", "Select All", "Ctrl + A", "select_all"),
            ] {
                if item(ui, glyph, label, shortcut, ready)
                    && let Some(tab) = self.tab(id)
                {
                    tab.editor.command(command);
                    tab.editor.request_focus();
                    self.changed();
                    self.search.refresh();
                }
            }
            separator(ui);
            if item(ui, "search", "Search Open Tabs", "Ctrl + Shift + F", true) {
                self.search.open();
            }
        });

        top_menu(ui, "View", |ui| {
            for (glyph, label, shortcut, amount) in [
                ("zoom-in", "Zoom In", "Ctrl + +", 5.),
                ("zoom-out", "Zoom Out", "Ctrl + −", -5.),
                ("zoom-reset", "Reset Zoom", "Ctrl + 0", 0.),
            ] {
                if item(ui, glyph, label, shortcut, true) {
                    self.zoom_by(amount);
                }
            }
            separator(ui);
            if item(ui, "sidebar", "Toggle Sidebar", "Ctrl + B", true) {
                self.sidebar.collapsed = !self.sidebar.collapsed;
            }
            if toggle(
                ui,
                "grip",
                "Show Drag Handles",
                "Ctrl + Shift + H",
                &mut self.sidebar.show_drag_handles,
                true,
            ) {
                self.changed();
            }
            if item(ui, "palette", "Toggle Theme", "Ctrl + T", true) {
                self.action(ToggleTheme);
            }
            separator(ui);
            if cfg!(windows)
                && toggle(
                    ui,
                    "window",
                    "Compact Title Bar",
                    "",
                    &mut self.compact_title,
                    true,
                )
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!self.compact_title));
            }
            if toggle(ui, "wrap", "Word Wrap", "", &mut self.wrap, true) {
                self.changed();
            }
            if toggle(
                ui,
                "spell",
                "Spell Check",
                "",
                &mut self.spell,
                cfg!(windows),
            ) {
                self.changed();
            }
        });

        top_menu(ui, "Help", |ui| {
            for (glyph, label) in [
                ("download", "Check for Updates"),
                ("keyboard", "Keyboard Shortcuts"),
                ("help", "About"),
                ("credits", "Open Source Credits"),
            ] {
                if item(ui, glyph, label, "", true) {
                    self.dialog = Some(Dialog::Help(label));
                }
            }
            let options = RowStyle {
                trailing: "external",
                ..Default::default()
            };
            if activate(ui, "globe", "scriblers.app", options) {
                ctx.open_url(egui::OpenUrl::new_tab("https://scriblers.app?rel=app"));
            }
        });
    }
}
