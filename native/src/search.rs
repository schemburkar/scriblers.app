use crate::storage::{self, Record};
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
        self.due = (self.open && !self.query.trim().is_empty())
            .then(|| Instant::now() + Duration::from_millis(180));
    }
    pub fn show(&mut self, ctx: &egui::Context, tabs: impl FnOnce() -> Vec<Record>) -> Option<Hit> {
        let mut pick = None;
        if self.due.is_some_and(|d| Instant::now() >= d) {
            self.due = None;
            let (tx, rx) = mpsc::channel();
            self.result = Some(rx);
            let g = self.generation.clone();
            let n = g.load(Ordering::Relaxed);
            let q = self.query.trim().to_owned();
            let tabs = tabs();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(run(tabs, q, || g.load(Ordering::Relaxed) != n));
                ctx.request_repaint();
            });
        }
        if let Some(rx) = &self.result
            && let Ok(hits) = rx.try_recv()
        {
            self.hits = hits;
            self.result = None;
        }
        egui::SidePanel::right("search")
            .default_width(310.)
            .min_width(180.)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("Search Open Tabs");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("×").clicked() {
                            self.open = false
                        }
                    });
                });
                let input = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("Search names and text…")
                        .desired_width(f32::INFINITY),
                );
                if self.focus {
                    input.request_focus();
                    self.focus = false;
                }
                if input.changed() {
                    self.hits.clear();
                    self.refresh();
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.open = false;
                }
                if input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    pick = self.hits.first().cloned()
                }
                if self.due.is_some() || self.result.is_some() {
                    ui.weak("Searching…");
                    ctx.request_repaint_after(Duration::from_millis(60));
                } else if !self.query.trim().is_empty() {
                    ui.weak(match self.hits.len() {
                        0 => "No matching tabs".into(),
                        1 => "1 matching tab".into(),
                        n => format!("{n} matching tabs"),
                    });
                }
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for h in &self.hits {
                        let r = ui
                            .push_id(h.id, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(ui.available_width());
                                    ui.style_mut().interaction.selectable_labels = false;
                                    ui.add(
                                        egui::Label::new(egui::RichText::new(&h.name).strong())
                                            .truncate(),
                                    );
                                    if !h.path.is_empty() {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&h.path).weak().small(),
                                            )
                                            .truncate(),
                                        );
                                    }
                                    if let Some((_, _, term)) = &h.range {
                                        let mut job = egui::text::LayoutJob::default();
                                        for (s, highlight) in
                                            [(&h.before, false), (term, true), (&h.after, false)]
                                        {
                                            job.append(
                                                &s.replace(['\n', '\r'], " "),
                                                0.,
                                                egui::TextFormat {
                                                    color: ui.visuals().text_color(),
                                                    background: if highlight {
                                                        ui.visuals().selection.bg_fill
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
                                .interact(egui::Sense::click())
                            })
                            .inner;
                        if r.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand)
                        }
                        if r.clicked()
                            || (r.contains_pointer() && ui.input(|i| i.pointer.primary_clicked()))
                        {
                            pick = Some(h.clone())
                        }
                        ui.separator();
                    }
                });
            });
        if !self.open {
            self.refresh()
        }
        pick
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
