use crate::{
    appearance, dialogs,
    storage::{self, Record},
};
use eframe::egui;
use regex::{Regex, RegexBuilder};
use ropey::Rope;
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

const DEBOUNCE: Duration = Duration::from_millis(180);

#[derive(Clone)]
pub struct Hit {
    pub id: u64,
    pub range: Option<(usize, usize, String)>,
    name: String,
    path: String,
    before: String,
    after: String,
}

fn locate(
    text: &Rope,
    re: &Regex,
    overlap: usize,
    cancel: impl Fn() -> bool,
) -> Option<(usize, usize)> {
    // Bound the temporary UTF-8 string even when one line spans the entire file.
    let mut start = 0;
    let step = 65536.max(overlap);
    while start < text.len_chars() {
        if cancel() {
            return None;
        }
        let end = (start + step + overlap).min(text.len_chars());
        let part = text.slice(start..end).to_string();
        if let Some(found) = re.find(&part) {
            let a = start + part[..found.start()].chars().count();
            return Some((a, a + found.as_str().chars().count()));
        }
        start += step;
    }
    None
}

fn run(tabs: Vec<Record>, query: String, cancel: impl Fn() -> bool) -> Vec<Hit> {
    let Ok(re) = RegexBuilder::new(&regex::escape(&query))
        .case_insensitive(true)
        .build()
    else {
        return vec![];
    };
    let mut hits = vec![];
    for mut t in tabs {
        if cancel() {
            break;
        }
        if t.unloaded
            && let Some(path) = &t.path
            && let Ok(text) = storage::load(path)
        {
            t.text = text
        }
        let result = locate(&t.text, &re, query.chars().count(), &cancel);
        if result.is_none() && !re.is_match(&t.name) {
            continue;
        }
        let mut h = Hit {
            id: t.id,
            name: t.name,
            path: t.path.map(|p| p.display().to_string()).unwrap_or_default(),
            before: String::new(),
            after: String::new(),
            range: None,
        };
        if let Some((a, b)) = result {
            h.before = t.text.slice(a.saturating_sub(45)..a).to_string();
            h.after = t
                .text
                .slice(b..(b + 65).min(t.text.len_chars()))
                .to_string();
            h.range = Some((a, b, t.text.slice(a..b).to_string()));
        }
        hits.push(h);
    }
    hits
}

#[derive(Default)]
pub struct Search {
    pub open: bool,
    focus: bool,
    query: String,
    hits: Vec<Hit>,
    generation: Arc<AtomicUsize>,
    due: Option<Instant>,
    result: Option<mpsc::Receiver<Vec<Hit>>>,
    ctx: Option<egui::Context>,
}
impl Search {
    pub fn open(&mut self) {
        self.open = true;
        self.focus = true;
        self.refresh();
    }
    pub fn refresh(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.result = None;
        self.due = (self.open && !self.query.trim().is_empty()).then(|| Instant::now() + DEBOUNCE);
        if self.due.is_some()
            && let Some(ctx) = &self.ctx
        {
            ctx.request_repaint_after(DEBOUNCE);
        }
    }
    pub fn show(&mut self, ctx: &egui::Context, tabs: impl FnOnce() -> Vec<Record>) -> Option<Hit> {
        let mut pick = None;
        self.ctx.get_or_insert_with(|| ctx.clone());
        if let Some(due) = self.due {
            if let Some(remaining) = due.checked_duration_since(Instant::now()) {
                ctx.request_repaint_after(remaining);
            } else {
                self.due = None;
                let (tx, rx) = mpsc::channel();
                self.result = Some(rx);
                let g = self.generation.clone();
                let n = g.load(Ordering::Relaxed);
                let q = self.query.trim().to_owned();
                let tabs = tabs();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    if tx
                        .send(run(tabs, q, || g.load(Ordering::Relaxed) != n))
                        .is_ok()
                    {
                        ctx.request_repaint();
                    }
                });
            }
        }
        if let Some(rx) = &self.result
            && let Ok(hits) = rx.try_recv()
        {
            self.hits = hits;
            self.result = None;
        }
        let max_width = (ctx.available_rect().width() - 208.).clamp(200., 520.);
        egui::SidePanel::right("search")
            .default_width(320_f32.min(max_width))
            .width_range(204_f32.min(max_width)..=max_width)
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .inner_margin(0)
                    .fill(appearance::panel_fill(ctx.style().visuals.dark_mode)),
            )
            .show(ctx, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 16,
                        right: 16,
                        top: 10,
                        bottom: 7,
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(appearance::strong("Search Open Tabs", 15.));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let (rect, r) = ui.allocate_exact_size(
                                        egui::vec2(30., 30.),
                                        egui::Sense::click(),
                                    );
                                    r.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::WidgetType::Button,
                                            true,
                                            "Close search",
                                        )
                                    });
                                    if r.hovered() || r.has_focus() {
                                        ui.painter().rect_filled(
                                            rect,
                                            6.,
                                            ui.visuals().widgets.hovered.weak_bg_fill,
                                        );
                                    }
                                    if r.has_focus() {
                                        ui.painter().rect_stroke(
                                            rect,
                                            6.,
                                            egui::Stroke::new(1.5_f32, appearance::focus(ui)),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    appearance::icon(ui, rect.center(), "x", appearance::ink(ui));
                                    if r.on_hover_text("Close search (Esc)").clicked() {
                                        self.open = false
                                    }
                                },
                            );
                        });
                        ui.add_space(5.);
                        let input = dialogs::text_field(
                            ui,
                            &mut self.query,
                            "Search open tabs",
                            "Search open tabs…",
                            ui.available_width(),
                            &mut self.focus,
                            false,
                        );
                        if input.changed() {
                            self.hits.clear();
                            self.refresh();
                        }
                        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                        {
                            self.open = false
                        }
                        if input.lost_focus()
                            && ui.input_mut(|i| {
                                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                            })
                        {
                            pick = self.hits.first().cloned()
                        }
                        ui.add_space(4.);
                        let label = if self.due.is_some() || self.result.is_some() {
                            "Searching…".into()
                        } else if self.query.trim().is_empty() {
                            String::new()
                        } else {
                            match self.hits.len() {
                                0 => "No matching tabs".into(),
                                1 => "1 matching tab".into(),
                                n => format!("{n} matching tabs"),
                            }
                        };
                        ui.label(
                            egui::RichText::new(label)
                                .size(12.5)
                                .color(appearance::muted(ui)),
                        );
                    });
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(egui::Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                for h in &self.hits {
                                    let r = ui.push_id(h.id, |ui| hit_card(ui, h)).inner;
                                    if r.clicked() {
                                        pick = Some(h.clone());
                                    }
                                    ui.add_space(4.);
                                }
                            });
                    });
            });
        if !self.open {
            self.refresh()
        }
        pick
    }
}

fn hit_card(ui: &mut egui::Ui, h: &Hit) -> egui::Response {
    let bg = ui.painter().add(egui::Shape::Noop);
    let r = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(11, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.style_mut().interaction.selectable_labels = false;
            ui.spacing_mut().item_spacing.y = 4.;
            ui.add(egui::Label::new(appearance::strong(&h.name, 14.5)).truncate());
            if !h.path.is_empty() {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&h.path)
                            .size(12.)
                            .color(appearance::muted(ui)),
                    )
                    .truncate(),
                );
            }
            if let Some((_, _, term)) = &h.range {
                let mut job = egui::text::LayoutJob::default();
                job.wrap.max_rows = 2;
                job.wrap.break_anywhere = true;
                let (gold, ink) = if ui.visuals().dark_mode {
                    (
                        egui::Color32::from_rgb(104, 79, 25),
                        egui::Color32::from_rgb(255, 239, 191),
                    )
                } else {
                    (
                        egui::Color32::from_rgb(255, 229, 144),
                        egui::Color32::from_rgb(69, 42, 8),
                    )
                };
                for (s, highlight) in [(&h.before, false), (term, true), (&h.after, false)] {
                    job.append(
                        &s.replace(['\r', '\n'], " "),
                        0.,
                        egui::TextFormat {
                            font_id: egui::FontId::proportional(13.),
                            line_height: Some(18.),
                            color: if highlight {
                                ink
                            } else {
                                appearance::muted(ui)
                            },
                            background: if highlight {
                                gold
                            } else {
                                egui::Color32::TRANSPARENT
                            },
                            ..Default::default()
                        },
                    );
                }
                ui.label(job);
            }
        })
        .response
        .interact(egui::Sense::click());
    r.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Open {}", h.name))
    });
    if r.hovered() || r.has_focus() {
        ui.painter().set(
            bg,
            egui::Shape::rect_filled(r.rect, 7., ui.visuals().widgets.hovered.weak_bg_fill),
        );
        if r.has_focus() {
            ui.painter().rect_stroke(
                r.rect,
                7.,
                egui::Stroke::new(1.5_f32, appearance::focus(ui)),
                egui::StrokeKind::Inside,
            );
        }
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_schedules_the_debounce_even_outside_the_panel() {
        let ctx = egui::Context::default();
        let (tx, rx) = mpsc::channel();
        ctx.set_request_repaint_callback(move |repaint| {
            let _ = tx.send(repaint.delay);
        });
        let mut search = Search {
            open: true,
            query: "first".into(),
            ctx: Some(ctx),
            ..Default::default()
        };
        search.refresh();
        let delay = rx.try_recv().unwrap();
        assert!(delay > Duration::from_millis(65) && delay <= DEBOUNCE);

        let first_deadline = search.due.unwrap();
        search.query = "latest".into();
        search.refresh();
        assert!(search.due.unwrap() >= first_deadline);
        search.query.clear();
        search.refresh();
        assert!(search.due.is_none());
    }

    #[test]
    fn crosses_chunk_boundary_and_preserves_unicode_offsets() {
        let text = Rope::from_str(&("🦀".repeat(65534) + "Δelta.[1]"));
        let hits = run(
            vec![Record {
                text,
                ..Default::default()
            }],
            "δELTA.[1]".into(),
            || false,
        );
        assert_eq!(hits[0].range, Some((65534, 65543, "Δelta.[1]".into())));
    }
}
