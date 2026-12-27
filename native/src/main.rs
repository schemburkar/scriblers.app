#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod appearance;
mod dialogs;
mod editor;
mod instance;
mod menus;
mod profile;
mod search;
mod sidebar;
mod spell;
mod storage;
mod ui;
#[cfg(windows)]
mod unicode;
mod updates;

use editor::Editor;
use eframe::egui::{self, ViewportCommand};
use ropey::Rope;
use sidebar::{Action, Sidebar, TabInfo};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use storage::{FileStamp, Record, Session};

fn main() -> eframe::Result {
    #[cfg(windows)]
    // Match the installed shortcuts and the existing Tauri taskbar identity.
    unsafe {
        windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(windows_sys::w!(
            "app.scriblers"
        ));
    }
    let files = std::env::args_os()
        .skip(1)
        .filter_map(|s| std::path::absolute(s).ok())
        .collect();
    let wake = std::sync::Arc::new(std::sync::OnceLock::new());
    let (_lock, inbox) = match instance::start(files, wake.clone()) {
        Ok(Some(pair)) => pair,
        Ok(None) => return Ok(()),
        Err(e) => {
            rfd::MessageDialog::new()
                .set_title("Scriblers")
                .set_description(e)
                .show();
            return Ok(());
        }
    };
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../../public/Square71x71Logo.png"))
            .unwrap();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(!cfg!(windows))
            .with_inner_size([1280., 800.])
            .with_min_inner_size([540., 330.])
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        "Scriblers",
        options,
        Box::new(move |cc| {
            let _ = wake.set(cc.egui_ctx.clone());
            #[cfg(windows)]
            appearance::enable_shadow(cc);
            Ok(Box::new(App::new(cc.egui_ctx.clone(), inbox)))
        }),
    )
}

struct Tab {
    meta: Record,
    editor: Editor,
    saved: Option<u64>,
    loading: bool,
    saving: bool,
    save_when_loaded: Option<bool>,
    jump: Option<(usize, usize, String)>,
}
impl Tab {
    fn new(mut meta: Record) -> Self {
        let mut editor = Editor::new(std::mem::take(&mut meta.text));
        if !meta.unloaded {
            editor.cursor = meta.cursor.min(editor.text.len_chars());
            editor.anchor = meta.anchor.min(editor.text.len_chars());
            editor.reveal_cursor();
        }
        let saved = (!meta.dirty).then_some(editor.revision);
        Self {
            meta,
            editor,
            saved,
            loading: false,
            saving: false,
            save_when_loaded: None,
            jump: None,
        }
    }
    fn state(&self) -> &'static str {
        if self.loading {
            "Loading"
        } else if self.saving {
            "Saving"
        } else if self.meta.unloaded && self.meta.warning.is_some() {
            "Unavailable"
        } else if self.meta.path.is_none() {
            "New"
        } else if self.dirty() {
            "Edited"
        } else {
            "Saved"
        }
    }
    fn dirty(&self) -> bool {
        self.saved != Some(self.editor.revision)
    }
    fn record(&self) -> Record {
        let mut r = self.meta.clone();
        if !r.unloaded {
            r.text = self.editor.text.clone();
            r.cursor = self.editor.cursor;
            r.anchor = self.editor.anchor;
            r.revision = self.editor.revision;
            r.dirty = self.dirty();
        }
        r
    }
    fn jump(&mut self) {
        if let Some((a, b, matched)) = self.jump.take()
            && b <= self.editor.text.len_chars()
            && self.editor.text.slice(a..b) == matched.as_str()
        {
            self.editor.anchor = a;
            self.editor.cursor = b;
            self.editor.reveal_cursor();
        }
    }
}

enum Event {
    Update(Result<updates::State, String>),
    Restored(Result<Session, String>),
    Loaded(u64, Result<(Rope, FileStamp), String>),
    Saved(u64, u64, PathBuf, Result<FileStamp, String>),
    Persisted(Result<(), String>),
}
enum Dialog {
    Rename(u64, String, bool),
    Close(u64),
    Reload(u64),
    Help(&'static str),
}
struct App {
    ctx: egui::Context,
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
    inbox: mpsc::Receiver<Vec<PathBuf>>,
    tabs: Vec<Tab>,
    tab_info: Vec<TabInfo>,
    #[cfg(windows)]
    requested_cjk: bool,
    selected: u64,
    next: u64,
    sidebar: Sidebar,
    compact_title: bool,
    search: search::Search,
    zoom: f32,
    dark: Option<bool>,
    wrap: bool,
    reopen: bool,
    spell: bool,
    restoring: bool,
    restore_failed: bool,
    persisting: bool,
    due: Option<Instant>,
    quitting: bool,
    closed: bool,
    update: updates::State,
    check_at: Option<Instant>,
    install: bool,
    dialog: Option<Dialog>,
    error: Option<String>,
    switch: Option<(Instant, u64)>,
}

fn filename(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn safe_name(name: &str) -> String {
    let name = name.trim_end_matches([' ', '.']);
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("LPT") || stem.starts_with("COM"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'));
    if device {
        format!("_{name}")
    } else if name.is_empty() {
        "Untitled".into()
    } else {
        name.replace(char::is_control, "_")
    }
}
fn picker() -> rfd::FileDialog {
    let filters = [
        ("Text & Markdown", "txt md mdown markdown rtf"),
        ("Data Files", "json xml xaml csv tsv"),
        ("Web Files", "htm html svg css scss sass less"),
        (
            "Source Code",
            "cs tsx jsx js mjs ts c cpp h hpp java py php rb go rs sql",
        ),
        (
            "Configuration",
            "local env config conf ini yml yaml toml cfg properties",
        ),
        ("Scripts", "ps1 sh bat cmd bash zsh"),
        ("Logs & Subtitles", "log nfo srt vtt"),
        ("Other", "vcf asc reg"),
    ];
    let all = filters
        .iter()
        .flat_map(|(_, s)| s.split_whitespace())
        .collect::<Vec<_>>();
    let mut dialog = rfd::FileDialog::new().add_filter("All Supported Files", &all);
    for (name, list) in filters {
        dialog = dialog.add_filter(name, &list.split_whitespace().collect::<Vec<_>>());
    }
    dialog.add_filter("Any File", &["*"])
}

impl App {
    fn configure_fonts(ctx: &egui::Context) {
        #[cfg(windows)]
        if let Some(windows) = std::env::var_os("WINDIR") {
            let mut fonts = egui::FontDefinitions::default();
            let dir = PathBuf::from(windows).join("Fonts");
            for name in ["Nirmala.ttc", "Nirmala.ttf", "seguisym.ttf"] {
                if let Ok(bytes) = std::fs::read(dir.join(name)) {
                    fonts
                        .font_data
                        .insert(name.into(), egui::FontData::from_owned(bytes).into());
                    for family in fonts.families.values_mut() {
                        family.push(name.into())
                    }
                }
            }
            for (name, family) in [
                ("segoeui.ttf", egui::FontFamily::Proportional),
                ("consola.ttf", egui::FontFamily::Monospace),
            ] {
                if let Ok(bytes) = std::fs::read(dir.join(name)) {
                    fonts
                        .font_data
                        .insert(name.into(), egui::FontData::from_owned(bytes).into());
                    fonts
                        .families
                        .entry(family)
                        .or_default()
                        .insert(0, name.into());
                }
            }
            if let Ok(bytes) = std::fs::read(dir.join("seguisb.ttf")) {
                appearance::install_semibold(&mut fonts, bytes);
            }
            ctx.set_fonts(fonts);
        }
        #[cfg(not(windows))]
        let _ = ctx;
    }

    fn new(ctx: egui::Context, inbox: mpsc::Receiver<Vec<PathBuf>>) -> Self {
        Self::configure_fonts(&ctx);
        appearance::configure(&ctx);
        let app = Self::empty(ctx, inbox);
        app.worker(|| Event::Restored(storage::restore()));
        app
    }
    fn empty(ctx: egui::Context, inbox: mpsc::Receiver<Vec<PathBuf>>) -> Self {
        let (tx, rx) = mpsc::channel();

        Self {
            ctx,
            tx,
            rx,
            inbox,
            tabs: vec![],
            tab_info: vec![],
            #[cfg(windows)]
            requested_cjk: false,
            selected: 0,
            next: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_micros() as u64,
            compact_title: cfg!(windows),
            sidebar: Sidebar::new(serde_json::Value::Null),
            search: Default::default(),
            zoom: 100.,
            dark: None,
            wrap: false,
            reopen: true,
            spell: cfg!(windows),
            restoring: true,
            restore_failed: false,
            persisting: false,
            due: None,
            quitting: false,
            closed: false,
            update: updates::State::Idle,
            install: false,
            check_at: if cfg!(all(windows, target_arch = "x86_64"))
                && std::env::var_os("SCRIBLERS_NATIVE_HOME").is_none()
            {
                Some(Instant::now() + Duration::from_secs(5))
            } else {
                None
            },
            dialog: None,
            error: None,
            switch: None,
        }
    }
    fn worker(&self, job: impl FnOnce() -> Event + Send + 'static) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }
    fn tab(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.meta.id == id)
    }
    fn sync_sidebar(&mut self) {
        self.tab_info.truncate(self.tabs.len());
        for (index, tab) in self.tabs.iter().enumerate() {
            let meta = &tab.meta;
            if let Some(info) = self.tab_info.get_mut(index) {
                info.id = meta.id;
                info.state = tab.state();
                if info.name != meta.name {
                    info.name.clone_from(&meta.name);
                }
                if info.path != meta.path {
                    info.path.clone_from(&meta.path);
                }
            } else {
                self.tab_info.push(TabInfo {
                    id: meta.id,
                    name: meta.name.clone(),
                    path: meta.path.clone(),
                    state: tab.state(),
                });
            }
        }
        self.sidebar.sync(&self.tab_info);
    }
    fn changed(&mut self) {
        self.due
            .get_or_insert(Instant::now() + Duration::from_millis(500));
        self.ctx.request_repaint_after(Duration::from_millis(510));
    }
    fn snapshot(&mut self) -> Session {
        self.sync_sidebar();
        Session {
            tabs: self.tabs.iter().map(Tab::record).collect(),
            selected: self.selected,
            sidebar: self.sidebar.value(),
            dark: self.dark,
            reopen: self.reopen,
            zoom: self.zoom,
            wrap: self.wrap,
            spell: Some(self.spell),
            handles: Some(self.sidebar.show_drag_handles),
        }
    }
    fn flush(&mut self) {
        if self.restoring || self.restore_failed || self.persisting || self.closed {
            return;
        }
        if self.quitting && self.tabs.iter().any(|t| t.saving) {
            return;
        }
        if self.quitting || self.due.is_some_and(|d| Instant::now() >= d) {
            self.due = None;
            self.persisting = true;
            let s = self.snapshot();
            self.worker(move || Event::Persisted(storage::persist(&s)));
        }
    }
    fn restore(&mut self, s: Session) {
        self.restoring = false;
        self.sidebar = Sidebar::new(s.sidebar);
        self.sidebar.show_drag_handles = s.handles.unwrap_or(true);
        self.dark = s.dark;
        if let Some(dark) = s.dark {
            self.theme(dark)
        }
        self.wrap = s.wrap;
        self.reopen = s.reopen;
        self.spell = cfg!(windows) && s.spell.unwrap_or(true);
        if (5.0..=300.).contains(&s.zoom) {
            self.zoom = s.zoom;
        }
        for record in s.tabs {
            self.next = self.next.max(record.id);
            self.tabs.push(Tab::new(record));
        }
        self.sync_sidebar();
        if self.tabs.is_empty() {
            self.add(Record::default())
        } else {
            let id = if self.tab(s.selected).is_some() {
                s.selected
            } else {
                self.tabs[0].meta.id
            };
            self.select(id);
        }
    }
    fn event(&mut self, event: Event) {
        match event {
            Event::Update(result) => {
                self.update = result.unwrap_or_else(updates::State::Failed);
            }
            Event::Restored(Ok(s)) => self.restore(s),
            Event::Restored(Err(e)) => {
                self.restoring = false;
                self.restore_failed = true;
                self.error = Some(format!(
                    "Could not restore drafts. The profile has been left untouched. {e}"
                ));
            }
            Event::Persisted(result) => {
                self.persisting = false;
                if let Err(e) = result {
                    self.install = false;
                    self.error = Some(format!("Could not save drafts. {e}"));
                    self.quitting = false;
                } else if self.quitting && self.due.is_none() && !self.tabs.iter().any(|t| t.saving)
                {
                    if self.install
                        && let updates::State::Ready(path) = &self.update
                        && let Err(e) = std::process::Command::new(path)
                            .args(["/P", "/UPDATE", "/R"])
                            .spawn()
                    {
                        self.update = updates::State::Failed(e.to_string());
                        self.quitting = false;
                        self.error = Some(e.to_string());
                        return;
                    }
                    self.closed = true;
                    self.ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
            Event::Loaded(id, result) => {
                let active = id == self.selected;
                let Some(t) = self.tab(id) else { return };
                t.loading = false;
                let pending_save = t.save_when_loaded.take();
                match result {
                    Ok((text, stamp)) => {
                        let mut r = t.record();
                        r.text = text;
                        r.unloaded = false;
                        r.stamp = Some(stamp);
                        r.warning = None;
                        r.dirty = false;
                        let jump = t.jump.take();
                        *t = Tab::new(r);
                        t.jump = jump;
                        t.jump();
                        if active {
                            t.editor.request_focus();
                        }
                        if let Some(as_new) = pending_save
                            && !self.quitting
                        {
                            self.save(id, as_new);
                        }
                    }
                    Err(e) => {
                        if t.meta.unloaded {
                            t.meta.warning = Some(e.clone());
                        }
                        self.error = Some(e);
                    }
                }
                self.changed();
            }
            Event::Saved(id, revision, path, result) => {
                let Some(t) = self.tab(id) else { return };
                t.saving = false;
                match result {
                    Ok(stamp) => {
                        t.meta.name = filename(&path);
                        t.meta.path = Some(path);
                        t.meta.stamp = Some(stamp);
                        t.saved = Some(revision);
                        self.changed();
                        self.search.refresh();
                    }
                    Err(e) => {
                        self.install = false;
                        self.error = Some(e);
                        self.quitting = false;
                    }
                }
            }
        }
    }
    fn add(&mut self, mut r: Record) {
        self.next += 1;
        r.id = self.next;
        if r.name.is_empty() {
            r.name = "Untitled".into()
        }
        self.tabs.push(Tab::new(r));
        self.select(self.next);
        self.search.refresh();
    }
    fn select(&mut self, id: u64) {
        let Some(t) = self.tab(id) else { return };
        t.editor.request_focus();
        let load = t.meta.unloaded && t.meta.warning.is_none();
        self.selected = id;
        if load {
            self.load(id)
        }
        self.changed();
    }
    fn load(&mut self, id: u64) {
        let Some(t) = self.tab(id) else { return };
        let Some(p) = t.meta.path.clone() else { return };
        if t.loading || t.saving {
            return;
        }
        t.loading = true;
        self.worker(move || Event::Loaded(id, storage::load_stamped(&p)));
    }
    fn open(&mut self, path: PathBuf) {
        self.add(Record {
            name: filename(&path),
            path: Some(path),
            unloaded: true,
            ..Default::default()
        });
    }
    fn save(&mut self, id: u64, as_new: bool) {
        let Some(t) = self.tab(id) else { return };
        if t.meta.unloaded {
            t.save_when_loaded = Some(as_new);
            self.load(id);
            return;
        }
        if t.loading || t.saving {
            return;
        }
        let path = if !as_new && let Some(path) = &t.meta.path {
            path.clone()
        } else {
            let name = t
                .meta
                .name
                .replace(['<', '>', ':', '"', '/', '\\', '|', '?', '*'], "_");
            let name = safe_name(&name);
            let Some(p) = picker()
                .set_file_name(name.trim_end_matches([' ', '.']))
                .save_file()
            else {
                return;
            };
            p
        };
        let same = t.meta.path.as_ref() == Some(&path);
        let stamp = t.meta.stamp;
        let text = t.editor.text.clone();
        let rev = t.editor.revision;
        t.editor.end_typing_group();
        t.saving = true;
        self.worker(move || {
            let expected = if same {
                Ok(stamp)
            } else {
                storage::stamp(&path)
            };
            let result =
                expected.and_then(|expected| storage::save_checked(&path, &text, expected));
            Event::Saved(id, rev, path, result)
        });
    }
    fn close(&mut self, id: u64) {
        self.sync_sidebar();
        let order = self.sidebar.ordered_ids();
        let i = order.iter().position(|&n| n == id).unwrap_or_default();
        self.tabs.retain(|t| t.meta.id != id);
        if self.tabs.is_empty() {
            self.add(Record::default())
        } else if self.selected == id {
            self.select(
                order
                    .get(i + 1)
                    .copied()
                    .unwrap_or(order[i.saturating_sub(1)]),
            )
        }
        self.search.refresh();
        self.changed();
    }
    fn rename(&mut self, id: u64, name: &str) -> Result<(), String> {
        let Some(t) = self.tab(id) else { return Ok(()) };
        let name = if t.meta.path.is_some() {
            name
        } else {
            name.trim()
        };
        if name.is_empty() {
            return Err("Enter a name.".into());
        }
        if let Some(old) = t.meta.path.clone() {
            if Path::new(name).file_name() != Some(name.as_ref()) || name.contains(['/', '\\', ':'])
            {
                return Err("Enter a single filename.".into());
            }
            let new = old.with_file_name(name);
            if new == old {
                return Ok(());
            }
            if new.try_exists().map_err(|e| e.to_string())? {
                return Err("A file with that name exists.".into());
            }
            if self
                .tabs
                .iter()
                .any(|t| t.meta.path.as_ref() == Some(&old) && (t.saving || t.loading))
            {
                return Err("Wait for file operations to finish.".into());
            }
            let before = storage::stamp(&old)?;
            std::fs::rename(&old, &new).map_err(|e| e.to_string())?;
            let after = storage::stamp(&new).ok().flatten();
            for t in &mut self.tabs {
                if t.meta.path.as_ref() == Some(&old) {
                    if t.meta.stamp == before {
                        t.meta.stamp = after;
                    }
                    t.meta.path = Some(new.clone());
                    t.meta.name = name.into();
                }
            }
        } else {
            t.meta.name = name.into();
        }
        self.changed();
        self.search.refresh();
        Ok(())
    }
    fn theme(&mut self, dark: bool) {
        self.dark = Some(dark);
        self.ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        self.changed();
    }
    fn action(&mut self, a: Action) {
        use Action::*;
        match a {
            New => self.add(Record::default()),
            NewInGroup(group) => {
                self.add(Record::default());
                self.sidebar.insert_in_group(&group, self.selected);
            }
            Open => {
                if let Some(files) = picker().pick_files() {
                    for p in files {
                        self.open(p)
                    }
                }
            }
            ToggleTheme => self.theme(!self.ctx.style().visuals.dark_mode),
            Select(id) => self.select(id),
            Save(id) => self.save(id, false),
            SaveAs(id) => self.save(id, true),
            Close(id) => {
                if let Some(t) = self.tab(id)
                    && !t.saving
                {
                    if t.dirty() {
                        self.dialog = Some(Dialog::Close(id))
                    } else {
                        self.close(id)
                    }
                }
            }
            Reload(id) => {
                if let Some(t) = self.tab(id) {
                    if t.dirty() {
                        self.dialog = Some(Dialog::Reload(id))
                    } else {
                        self.load(id)
                    }
                }
            }
            Duplicate(id) => {
                if let Some(t) = self.tab(id) {
                    let record = t.record();
                    self.add(record)
                }
            }
            Rename(id) => {
                if let Some(t) = self.tab(id) {
                    self.dialog = Some(Dialog::Rename(id, t.meta.name.clone(), true))
                }
            }
            CopyName(id) | CopyPath(id) => {
                if let Some(t) = self.tab(id) {
                    let s = if matches!(a, CopyName(_)) {
                        t.meta.name.clone()
                    } else {
                        t.meta
                            .path
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default()
                    };
                    self.ctx.copy_text(s);
                }
            }
        }
    }
}

#[cfg(test)]
mod integration {
    use super::*;
    use egui::{Event as Input, Key, Modifiers, RawInput};
    fn app() -> App {
        let mut a = App::empty(egui::Context::default(), mpsc::channel().1);
        a.check_at = None;
        a.persisting = true; // Frame tests never access a real user profile.
        a.restore(Session {
            spell: Some(false),
            ..Default::default()
        });
        frame(&mut a, vec![]);
        a
    }
    fn frame(a: &mut App, events: Vec<Input>) {
        let modifiers = events
            .iter()
            .find_map(|e| {
                if let Input::Key { modifiers, .. } = e {
                    Some(*modifiers)
                } else {
                    None
                }
            })
            .unwrap_or_default();
        draw(
            a,
            RawInput {
                events,
                modifiers,
                ..Default::default()
            },
        );
    }
    fn draw(a: &mut App, mut input: RawInput) {
        input.screen_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1100., 700.),
        ));
        let ctx = a.ctx.clone();
        let _ = ctx.run(input, |ctx| a.draw(ctx));
    }
    fn key(key: Key) -> Input {
        Input::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers {
                command: true,
                ctrl: true,
                ..Default::default()
            },
        }
    }
    #[test]
    fn click_search_result_title_selects_unloaded_match() {
        let mut a = app();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("target.txt");
        std::fs::write(&path, "first\r\nhello").unwrap();
        a.add(Record {
            name: "target.txt".into(),
            path: Some(path),
            unloaded: true,
            ..Default::default()
        });
        let id = a.selected;
        // Keep the tab dormant until the result is clicked.
        let loaded = a.rx.recv_timeout(Duration::from_secs(5)).unwrap();
        a.event(loaded);
        let t = a.tab(id).unwrap();
        t.meta.unloaded = true;
        t.editor = Editor::new(Rope::new());
        a.action(Action::New);
        frame(&mut a, vec![]);
        a.search.open();
        frame(&mut a, vec![]);
        frame(&mut a, vec![Input::Text("hello".into())]);
        let mut target = None;
        for _ in 0..100 {
            let ctx = a.ctx.clone();
            let output = ctx.run(
                RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100., 700.),
                    )),
                    ..Default::default()
                },
                |ctx| a.draw(ctx),
            );
            for shape in output.shapes {
                if let egui::Shape::Text(text) = shape.shape
                    && text.pos.x > 700.
                    && text.galley.text() == "target.txt"
                {
                    target = Some(text.pos + egui::vec2(12., 6.));
                }
            }
            if target.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let pos = target.expect("search result title");
        for pressed in [true, false] {
            frame(
                &mut a,
                vec![
                    Input::PointerMoved(pos),
                    Input::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::default(),
                    },
                ],
            );
        }
        assert_eq!(a.selected, id);
        if a.tab(id).unwrap().loading {
            let event = a.rx.recv_timeout(Duration::from_secs(5)).unwrap();
            a.event(event);
        }
        let e = &a.tab(id).unwrap().editor;
        assert_eq!((e.anchor, e.cursor), (7, 12));
    }
    #[test]
    #[cfg(windows)]
    fn sidebar_requests_fallback_fonts_and_editor_uses_directwrite() {
        let mut a = app();
        let render = |a: &mut App| {
            let mut required = false;
            let _ = a.ctx.clone().run(RawInput::default(), |ctx| {
                a.draw(ctx);
                required = appearance::needs_cjk(ctx);
            });
            required
        };
        assert!(!render(&mut a));
        a.tabs[0].meta.name = "文件".into();
        assert!(render(&mut a));
        a.tabs[0].meta.name = "Untitled".into();
        frame(&mut a, vec![Input::Text("本文".into())]);
        assert!(a.tabs[0].editor.has_shaped_run());
        // Shaped editor text is already rasterized and needs no second font load.
        assert!(!render(&mut a));
    }

    #[test]
    fn caret_tracks_ascenders_without_moving_after_descenders_or_punctuation() {
        let mut a = app();
        App::configure_fonts(&a.ctx);
        let mut span = None;
        for ch in ["h", "g", "e", "."] {
            let output = a.ctx.clone().run(
                RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100., 700.),
                    )),
                    events: vec![Input::Text(ch.into())],
                    ..Default::default()
                },
                |ctx| a.draw(ctx),
            );
            let caret = output.platform_output.ime.unwrap().cursor_rect;
            if let Some(previous) = span {
                assert_eq!(caret.y_range(), previous);
            } else {
                let glyph = output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == "h" => {
                            Some(t.galley.mesh_bounds.translate(t.pos.to_vec2()))
                        }
                        _ => None,
                    })
                    .unwrap();
                assert!((caret.center().y - glyph.center().y).abs() <= 0.5);
                assert!(caret.height() > glyph.height());
                span = Some(caret.y_range());
            }
        }
    }

    #[test]
    fn wrapped_rows_leave_room_for_the_caret_across_zoom_and_dpi() {
        let mut a = app();
        App::configure_fonts(&a.ctx);
        a.wrap = true;
        frame(&mut a, vec![Input::Text("W".repeat(800))]);
        for scale in [1., 1.25, 1.5] {
            for zoom in [85., 100., 110., 125., 150., 200.] {
                a.zoom = zoom;
                let mut input = RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1003., 600.),
                    )),
                    ..Default::default()
                };
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .native_pixels_per_point = Some(scale);
                let output = a.ctx.clone().run(input, |ctx| a.draw(ctx));
                let mut rows = 0;
                for shape in output.shapes {
                    if let egui::Shape::Text(t) = shape.shape
                        && t.galley.text().starts_with("WWW")
                    {
                        rows += 1;
                        let remaining = shape.clip_rect.right() - t.pos.x - t.galley.size().x;
                        assert!(
                            remaining >= 1.,
                            "zoom {zoom}, scale {scale}, remaining {remaining}"
                        );
                    }
                }
                assert!(rows > 1);
            }
        }
    }

    #[test]
    fn credits_does_not_stretch_rename() {
        let mut a = app();
        let height = |a: &mut App, title| {
            for _ in 0..4 {
                frame(a, vec![]);
            }
            egui::AreaState::load(&a.ctx, egui::Id::new(title))
                .unwrap()
                .size
                .unwrap()
                .y
        };
        a.dialog = Some(Dialog::Help("Open Source Credits"));
        let credits = height(&mut a, "Open Source Credits");
        a.dialog = None;
        frame(&mut a, vec![]);
        a.action(Action::Rename(a.selected));
        let rename = height(&mut a, "rename dialog");
        assert!(
            rename < 240. && rename < credits,
            "credits {credits}, rename {rename}"
        );
    }

    #[test]
    fn rename_selects_the_name_and_keeps_text_in_the_editor_intact() {
        let mut a = app();
        frame(&mut a, vec![Input::Text("draft".into())]);
        a.action(Action::Rename(a.selected));
        for _ in 0..3 {
            frame(&mut a, vec![]);
        }
        frame(&mut a, vec![Input::Text("Notebook".into())]);
        assert!(matches!(&a.dialog,Some(Dialog::Rename(_,name,_)) if name=="Notebook"));
        frame(
            &mut a,
            vec![Input::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(a.dialog.is_none());
        assert_eq!(a.tabs[0].meta.name, "Notebook");
        frame(&mut a, vec![]);
        frame(&mut a, vec![Input::Text("!".into())]);
        assert_eq!(a.tabs[0].editor.text, "draft!");
    }
    #[test]
    fn search_escape_restores_editor_focus_and_selection() {
        let mut a = app();
        frame(&mut a, vec![Input::Text("draft".into())]);
        frame(&mut a, vec![key(Key::A)]);
        a.search.open();
        frame(&mut a, vec![]);
        frame(&mut a, vec![Input::Text("search".into())]);
        frame(
            &mut a,
            vec![Input::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(!a.search.open);
        assert_eq!(a.tabs[0].editor.text, "draft");
        frame(&mut a, vec![Input::Text("new".into())]);
        assert_eq!(a.tabs[0].editor.text, "new");
    }
    #[test]
    fn keyboard_reordering_preserves_active_editor() {
        let mut a = app();
        let first = a.selected;
        frame(&mut a, vec![key(Key::N)]);
        let second = a.selected;
        let press = |key, modifiers| Input::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        };
        frame(&mut a, vec![press(Key::F6, Modifiers::NONE)]);
        frame(&mut a, vec![]);
        frame(&mut a, vec![press(Key::ArrowUp, Modifiers::ALT)]);
        assert_eq!(a.sidebar.ordered_ids(), vec![second, first]);
        assert_eq!(a.selected, second);
    }
    #[test]
    fn keyboard_navigation_transfers_focus_without_editing() {
        let mut a = app();
        let first = a.selected;
        frame(&mut a, vec![key(Key::N)]);
        let second = a.selected;
        let plain = |key| Input::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        frame(&mut a, vec![plain(Key::F6)]);
        frame(&mut a, vec![]);
        assert!(a.sidebar.has_focus(&a.ctx));
        frame(&mut a, vec![plain(Key::ArrowUp)]);
        frame(&mut a, vec![]);
        frame(&mut a, vec![plain(Key::Enter)]);
        assert_eq!(a.selected, first);
        assert!(a.tab(first).unwrap().editor.text.len_chars() == 0);
        assert!(a.tab(second).unwrap().editor.text.len_chars() == 0);
        frame(&mut a, vec![Input::Text("active".into())]);
        assert_eq!(a.tab(first).unwrap().editor.text, "active");
    }

    #[test]
    fn screen_reader_sees_visible_unicode_text_and_selection() {
        let mut a = app();
        a.ctx.enable_accesskit();
        frame(&mut a, vec![Input::Text("café😀".into())]);
        frame(&mut a, vec![key(Key::A)]);
        let ctx = a.ctx.clone();
        let tree = ctx
            .run(RawInput::default(), |ctx| a.draw(ctx))
            .platform_output
            .accesskit_update
            .unwrap();
        use egui::accesskit::Role;
        let (_, editor) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::MultilineTextInput)
            .unwrap();
        assert_eq!(editor.label(), Some("Editor, Untitled"));
        let sel = editor.text_selection().unwrap();
        assert_eq!(sel.anchor.character_index, 0);
        assert_eq!(sel.focus.character_index, 5);
        let (_, run) = tree
            .nodes
            .iter()
            .find(|(id, _)| *id == sel.focus.node)
            .unwrap();
        assert_eq!(run.value(), Some("café😀"));
        assert_eq!(run.character_lengths(), &[1, 1, 1, 2, 4]);
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| n.role() == Role::Tab && n.is_selected() == Some(true))
        );
    }
    #[test]
    fn ctrl_tab_keeps_each_edit_history_and_selection() {
        let mut a = app();
        let first = a.selected;
        frame(&mut a, vec![Input::Text("first".into())]);
        frame(&mut a, vec![key(Key::A)]);
        frame(&mut a, vec![key(Key::N)]);
        let second = a.selected;
        assert_ne!(first, second);
        frame(&mut a, vec![Input::Text("second".into())]);
        frame(&mut a, vec![key(Key::Tab)]);
        frame(&mut a, vec![]);
        assert_eq!(a.selected, first);
        let e = &a.tab(first).unwrap().editor;
        assert_eq!((e.anchor, e.cursor), (0, 5));
        frame(&mut a, vec![key(Key::Z)]);
        assert_eq!(a.tab(first).unwrap().editor.text.len_chars(), 0);
        assert_eq!(a.tab(second).unwrap().editor.text, "second");
        frame(&mut a, vec![key(Key::Y)]);
        assert_eq!(a.tab(first).unwrap().editor.text, "first");
        a.select(second);
        frame(&mut a, vec![key(Key::Z)]);
        assert_eq!(a.tab(second).unwrap().editor.text.len_chars(), 0);
    }
    #[test]
    fn dropped_files_load_in_background_and_cannot_steal_focus() {
        let mut a = app();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drop.txt");
        std::fs::write(&path, "hello").unwrap();
        draw(
            &mut a,
            RawInput {
                dropped_files: vec![egui::DroppedFile {
                    path: Some(path),
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
        let dropped = a.selected;
        a.action(Action::New);
        let active = a.selected;
        let event = a.rx.recv_timeout(Duration::from_secs(5)).unwrap();
        a.event(event);
        assert_eq!(active, a.selected);
        assert_eq!(a.tab(dropped).unwrap().editor.text, "hello");
        a.select(dropped);
        frame(&mut a, vec![Input::Text("write".into())]);
        a.save(dropped, false);
        frame(&mut a, vec![Input::Text("more".into())]);
        if a.tab(dropped).unwrap().saving {
            let event = a.rx.recv_timeout(Duration::from_secs(5)).unwrap();
            a.event(event);
        }
        assert!(a.tab(dropped).unwrap().dirty());
    }
    #[test]
    #[ignore = "explicit large-file benchmark"]
    fn large_file() {
        use std::io::Write;
        let mut a = app();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("large.txt");
        let block = "0123456789abcde\n".repeat(65536);
        let mut file = std::fs::File::create(&path).unwrap();
        for _ in 0..256 {
            file.write_all(block.as_bytes()).unwrap();
        }
        drop(file);
        let start = Instant::now();
        a.open(path);
        let id = a.selected;
        a.action(Action::New);
        let mut frames = 0;
        let mut worst = Duration::ZERO;
        while a.tab(id).unwrap().loading {
            let before = Instant::now();
            frame(&mut a, vec![]);
            worst = worst.max(before.elapsed());
            frames += 1;
            assert!(start.elapsed() < Duration::from_secs(120));
            thread::sleep(Duration::from_millis(4));
        }
        let loaded = start.elapsed();
        a.select(id);
        assert_eq!(
            a.tab(id).unwrap().editor.text.len_bytes(),
            256 * 1024 * 1024
        );
        let before = Instant::now();
        frame(&mut a, vec![]);
        eprintln!(
            "256 MiB, 16,777,216 lines. Load {loaded:?}, {frames} other-tab frames, slowest {worst:?}, first active frame {:?}",
            before.elapsed()
        );
    }
}
