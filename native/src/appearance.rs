use eframe::egui::{
    self, Color32 as Color, CursorIcon, ResizeDirection, Stroke, Ui, ViewportCommand, vec2,
};

pub fn configure(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        for (kind, size) in [
            (egui::TextStyle::Small, 12.),
            (egui::TextStyle::Body, 14.),
            (egui::TextStyle::Button, 13.5),
        ] {
            style
                .text_styles
                .insert(kind, egui::FontId::proportional(size));
        }
        style.spacing.interact_size.y = 24.;
        style.spacing.button_padding = vec2(6., 3.);
        let v = &mut style.visuals;
        let dark = v.dark_mode;
        let ink = if dark {
            Color::from_rgb(239, 240, 244)
        } else {
            Color::from_rgb(21, 25, 35)
        };
        let line = if dark {
            Color::from_rgb(66, 69, 78)
        } else {
            Color::from_rgb(225, 226, 231)
        };
        let hover = if dark {
            Color::from_rgb(49, 53, 62)
        } else {
            Color::from_rgb(239, 241, 245)
        };
        let focus = focus_color(dark);
        v.panel_fill = if dark {
            Color::from_rgb(22, 23, 26)
        } else {
            Color::WHITE
        };
        v.window_fill = if dark {
            Color::from_rgb(33, 34, 38)
        } else {
            Color::WHITE
        };
        v.window_stroke = Stroke::new(1_f32, line);
        v.window_corner_radius = egui::CornerRadius::same(11);
        v.menu_corner_radius = egui::CornerRadius::same(8);
        v.popup_shadow = egui::epaint::Shadow {
            offset: [0, 3],
            blur: 12,
            spread: 0,
            color: Color::from_black_alpha(if dark { 100 } else { 35 }),
        };
        style.spacing.menu_margin = egui::Margin::same(5);
        style.spacing.scroll = egui::style::ScrollStyle::solid();
        style.spacing.scroll.bar_width = 10.;
        style.spacing.scroll.handle_min_length = 20.;
        v.weak_text_color = Some(if dark {
            Color::from_rgb(185, 193, 206)
        } else {
            Color::from_rgb(80, 89, 105)
        });
        v.selection.bg_fill = if dark {
            Color::from_rgb(25, 76, 125)
        } else {
            Color::from_rgb(197, 222, 255)
        };
        v.selection.stroke = Stroke::new(1.5_f32, focus);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, line);
        v.widgets.inactive.bg_stroke = Stroke::new(1_f32, line);
        v.widgets.inactive.weak_bg_fill = v.panel_fill;
        v.widgets.hovered.weak_bg_fill = hover;
        v.widgets.hovered.bg_stroke = Stroke::new(1_f32, focus);
        v.widgets.active.weak_bg_fill = hover;
        v.widgets.active.bg_stroke = Stroke::new(1.5_f32, focus);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.fg_stroke.color = ink;
            w.corner_radius = egui::CornerRadius::same(6);
        }
    });
}
fn focus_color(dark: bool) -> Color {
    if dark {
        Color::from_rgb(132, 195, 255)
    } else {
        Color::from_rgb(30, 94, 174)
    }
}
pub fn focus(ui: &Ui) -> Color {
    focus_color(ui.visuals().dark_mode)
}

pub fn control(ui: &mut Ui, label: &str, icon: &str) -> egui::Response {
    let percentage = icon.ends_with('%');
    let (rect, r) = ui.allocate_exact_size(
        vec2(if percentage { 42. } else { 25. }, 24.),
        egui::Sense::click(),
    );
    let painter = ui.painter();
    let center = rect.center();
    let color = if icon == "×" && r.hovered() {
        ui.visuals().error_fg_color
    } else {
        ui.visuals().text_color()
    };
    let stroke = Stroke::new(1.3_f32, color);
    if r.hovered() || r.is_pointer_button_down_on() {
        painter.rect_filled(rect, 5., ui.visuals().widgets.hovered.weak_bg_fill);
    }
    if matches!(icon, "×" | "□" | "❐" | "−") {
        painter.rect_stroke(
            rect.shrink(1.5),
            7.,
            ui.visuals().widgets.noninteractive.bg_stroke,
            egui::StrokeKind::Inside,
        );
    }
    let line = |x1, y1, x2, y2| {
        painter.line_segment([center + vec2(x1, y1), center + vec2(x2, y2)], stroke);
    };
    match icon {
        "×" => {
            line(-4., -4., 4., 4.);
            line(-4., 4., 4., -4.);
        }
        "−" => line(-4.5, 0., 4.5, 0.),
        "□" | "❐" => {
            let restore = icon == "❐";
            if restore {
                line(-2., -5., 5., -5.);
                line(5., -5., 5., 2.);
            }
            let square = if restore {
                egui::Rect::from_center_size(center + vec2(-1., 1.), vec2(8., 8.))
            } else {
                egui::Rect::from_center_size(center, vec2(9., 9.))
            };
            painter.rect_stroke(square, 1., stroke, egui::StrokeKind::Middle);
        }
        "⌕" | "zoom-in" | "zoom-out" => {
            self::icon(
                ui,
                center,
                if icon == "⌕" { "search" } else { icon },
                muted(ui),
            );
        }
        _ => {
            painter.text(
                center,
                egui::Align2::CENTER_CENTER,
                icon,
                egui::FontId::proportional(12.5),
                color,
            );
        }
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    ui.ctx()
        .accesskit_node_builder(r.id, |node| node.set_label(label));
    if r.has_focus() {
        ui.painter().rect_stroke(
            r.rect,
            5.,
            Stroke::new(1.5_f32, focus(ui)),
            egui::StrokeKind::Inside,
        );
    }
    r.on_hover_text(label)
}

pub fn caption(ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let toggle = || ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    if control(ui, "Close window", "×").clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
    if control(
        ui,
        if maximized {
            "Restore window"
        } else {
            "Maximize window"
        },
        if maximized { "❐" } else { "□" },
    )
    .clicked()
    {
        toggle()
    }
    if control(ui, "Minimize window", "−").clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
}

pub fn drag_area(ui: &mut Ui) {
    let rect = ui.available_rect_before_wrap();
    if rect.width() <= 1. {
        return;
    }
    let r = ui.interact(
        rect,
        ui.id().with("title drag"),
        egui::Sense::click_and_drag(),
    );
    ui.ctx().accesskit_node_builder(r.id, |node| {
        node.set_role(egui::accesskit::Role::GenericContainer)
    });
    if r.double_clicked() {
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    } else if r.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

#[cfg(windows)]
pub fn enable_shadow(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{Graphics::Dwm::DwmExtendFrameIntoClientArea, UI::Controls::MARGINS};
    if let Ok(handle) = cc.window_handle()
        && let RawWindowHandle::Win32(window) = handle.as_raw()
    {
        let margins = MARGINS {
            cxLeftWidth: 1,
            cxRightWidth: 1,
            cyTopHeight: 1,
            cyBottomHeight: 1,
        };
        // The creation context keeps this HWND alive for the synchronous DWM call.
        unsafe {
            DwmExtendFrameIntoClientArea(window.hwnd.get() as *mut _, &margins);
        }
    }
}

pub fn resize(ctx: &egui::Context) {
    use ResizeDirection::*;
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    // Keep the compact window distinct even when Windows shadows are disabled.
    let edge_color = egui::Color32::from_gray(if ctx.style().visuals.dark_mode {
        100
    } else {
        148
    });
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("window outline"),
    ))
    .rect_stroke(
        ctx.screen_rect(),
        0.,
        egui::Stroke::new(1. / ctx.pixels_per_point(), edge_color),
        egui::StrokeKind::Inside,
    );
    let Some(mouse) = ctx.pointer_hover_pos() else {
        return;
    };
    let rect = ctx.screen_rect();
    let edge = 4.;
    let x = mouse.x - rect.left();
    let y = mouse.y - rect.top();
    let right = rect.width() - x;
    let bottom = rect.height() - y;
    if x.min(y).min(right).min(bottom) > edge {
        return;
    }
    let (direction, icon) = match (x < 10., right < 10., y < 10., bottom < 10.) {
        (true, _, true, _) => (NorthWest, CursorIcon::ResizeNwSe),
        (_, true, true, _) => (NorthEast, CursorIcon::ResizeNeSw),
        (true, _, _, true) => (SouthWest, CursorIcon::ResizeNeSw),
        (_, true, _, true) => (SouthEast, CursorIcon::ResizeNwSe),
        (true, _, _, _) => (West, CursorIcon::ResizeHorizontal),
        (_, true, _, _) => (East, CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (North, CursorIcon::ResizeVertical),
        _ => (South, CursorIcon::ResizeVertical),
    };
    ctx.set_cursor_icon(icon);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

pub fn logo(ui: &mut Ui) {
    let key = egui::Id::new("logo");
    let texture = ui
        .ctx()
        .data(|d| d.get_temp::<egui::TextureHandle>(key))
        .unwrap_or_else(|| {
            let img = eframe::icon_data::from_png_bytes(include_bytes!(
                "../../public/Square71x71Logo.png"
            ))
            .unwrap();
            let texture = ui.ctx().load_texture(
                "Scriblers",
                egui::ColorImage::from_rgba_unmultiplied(
                    [img.width as usize, img.height as usize],
                    &img.rgba,
                ),
                Default::default(),
            );
            ui.ctx().data_mut(|d| d.insert_temp(key, texture.clone()));
            texture
        });
    ui.image((texture.id(), vec2(22., 22.)));
}

// Shared surfaces and typography for the editor chrome, dialogs, and menus.
pub fn surface(ui: &Ui) -> Color {
    ui.visuals().panel_fill
}
pub fn panel(ui: &Ui) -> Color {
    panel_fill(ui.visuals().dark_mode)
}
pub fn panel_fill(dark: bool) -> Color {
    if dark {
        Color::from_rgb(29, 30, 34)
    } else {
        Color::from_rgb(250, 250, 251)
    }
}
pub fn border(ui: &Ui) -> Color {
    ui.visuals().widgets.noninteractive.bg_stroke.color
}
pub fn muted(ui: &Ui) -> Color {
    ui.visuals().weak_text_color()
}
pub fn ink(ui: &Ui) -> Color {
    ui.visuals().text_color()
}
pub fn state_color(ui: &Ui, state: &str) -> Color {
    match state {
        "New" => Color::from_rgb(165, 226, 62),
        "Edited" => Color::from_rgb(250, 188, 36),
        "Unavailable" => ui.visuals().error_fg_color,
        _ => {
            if ui.visuals().dark_mode {
                Color::from_gray(157)
            } else {
                Color::from_gray(176)
            }
        }
    }
}
thread_local! {static SEMIBOLD:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
// Look at visible labels, editor runs and menus only, never the full document.
#[cfg(windows)]
pub fn needs_cjk(ctx: &egui::Context) -> bool {
    fn needs(shape: &egui::Shape) -> bool {
        match shape {
            egui::Shape::Text(t) => {
                let s = t.galley.text();
                !s.is_ascii()
                    && s.chars().any(|c| {
                        matches!(c as u32,
                    0x1100..=0x11ff | 0x2e80..=0xa4cf | 0xa960..=0xa97f |
                    0xac00..=0xd7ff | 0xf900..=0xfaff | 0xfe30..=0xfe4f |
                    0xff00..=0xffef | 0x20000..=0x323af)
                    })
            }
            egui::Shape::Vec(shapes) => shapes.iter().any(needs),
            _ => false,
        }
    }
    let layers = ctx.memory(|mem| mem.layer_ids().collect::<Vec<_>>());
    ctx.graphics(|graphics| {
        layers
            .into_iter()
            .chain([egui::LayerId::background()])
            .any(|layer| {
                graphics
                    .get(layer)
                    .is_some_and(|list| list.all_entries().any(|s| needs(&s.shape)))
            })
    })
}

#[cfg(windows)]
pub fn load_cjk(ctx: egui::Context) {
    use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
    std::thread::spawn(move || {
        let Some(root) = std::env::var_os("WINDIR") else {
            return;
        };
        let dir = std::path::PathBuf::from(root).join("Fonts");
        let mut families = vec![egui::FontFamily::Monospace, egui::FontFamily::Proportional];
        if dir.join("seguisb.ttf").exists() {
            families.push(egui::FontFamily::Name("Semibold".into()));
        }
        for name in ["msyh.ttc", "malgun.ttf", "meiryo.ttc"] {
            if let Ok(bytes) = std::fs::read(dir.join(name)) {
                ctx.add_font(FontInsert::new(
                    name,
                    egui::FontData::from_owned(bytes),
                    families
                        .iter()
                        .cloned()
                        .map(|family| InsertFontFamily {
                            family,
                            priority: FontPriority::Lowest,
                        })
                        .collect(),
                ));
            }
        }
        ctx.request_repaint();
    });
}

#[cfg(windows)]
pub fn install_semibold(fonts: &mut egui::FontDefinitions, bytes: Vec<u8>) {
    let mut family = fonts.families[&egui::FontFamily::Proportional].clone();
    fonts.font_data.insert(
        "Segoe UI Semibold".into(),
        egui::FontData::from_owned(bytes).into(),
    );
    family.insert(0, "Segoe UI Semibold".into());
    fonts
        .families
        .insert(egui::FontFamily::Name("Semibold".into()), family);
    SEMIBOLD.set(true);
}
pub fn strong(text: impl Into<String>, size: f32) -> egui::RichText {
    let t = egui::RichText::new(text.into()).size(size);
    if SEMIBOLD.get() {
        t.family(egui::FontFamily::Name("Semibold".into()))
    } else {
        t.strong()
    }
}

// Lucide icons from the existing frontend. Each cell is a white 48 px alpha mask.
// Keep the license in the binary, including portable builds.
pub const ICON_LICENSE: &str = include_str!("../assets/LUCIDE-LICENSE");
pub fn icon(ui: &Ui, center: egui::Pos2, name: &str, color: Color) {
    let Some(i) = include_str!("../assets/icons.txt")
        .lines()
        .position(|s| s == name)
    else {
        return;
    };
    let key = egui::Id::new("Scriblers icon atlas");
    let texture = ui
        .ctx()
        .data(|d| d.get_temp::<egui::TextureHandle>(key))
        .unwrap_or_else(|| {
            let data =
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icons.png")).unwrap();
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [data.width as usize, data.height as usize],
                &data.rgba,
            );
            let t = ui.ctx().load_texture("Lucide", image, Default::default());
            ui.ctx().data_mut(|d| d.insert_temp(key, t.clone()));
            t
        });
    let size = vec2(1. / 8., 1. / 6.);
    let uv = egui::Rect::from_min_size(
        egui::pos2((i % 8) as f32 * size.x, (i / 8) as f32 * size.y),
        size,
    );
    ui.painter().image(
        texture.id(),
        egui::Rect::from_center_size(center, vec2(15., 15.)),
        uv,
        color,
    );
}
