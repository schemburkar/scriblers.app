use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, Event, FontId, Key, Modifiers, Pos2, Rect, Response, Sense, Stroke,
};
use ropey::{Rope, RopeSlice};
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

const HISTORY_LIMIT: usize = 100;
const UNDO_GROUP: Duration = Duration::from_millis(750);
const SCROLLBAR: f32 = 14.0;
const PAD: f32 = 8.0;
const SOFT_WRAP_LIMIT: usize = 4096;
const TAB_WIDTH: usize = 4;
const PAINT_CACHE_ROWS: usize = 128;
const PAINT_CACHE_CHARS: usize = 1024;
const INLINE_LAYOUT_LIMIT: usize = 128 * 1024;
static NEXT_REVISION: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static CLIPBOARD: RefCell<Option<arboard::Clipboard>> = const { RefCell::new(None) };
}

fn with_clipboard<T>(action: impl FnOnce(&mut arboard::Clipboard) -> Option<T>) -> Option<T> {
    CLIPBOARD.with(|clipboard| {
        let mut clipboard = clipboard.borrow_mut();
        if clipboard.is_none() {
            *clipboard = arboard::Clipboard::new().ok();
        }
        action(clipboard.as_mut()?)
    })
}

struct Correction {
    revision: u64,
    range: Range<usize>,
    rx: mpsc::Receiver<Vec<String>>,
    options: Vec<String>,
}
pub struct Editor {
    correction: Option<Correction>,
    pub text: Rope,
    pub revision: u64,
    pub anchor: usize,
    pub cursor: usize,
    pub word_wrap: bool,
    pub spell: bool,
    accessible_rows: Vec<(egui::accesskit::NodeId, Range<usize>)>,
    x: f64,
    y: f64,
    longest_line: Option<usize>,
    wraps: Option<WrapIndex>,
    layout_task: Option<LayoutTask>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    group: Option<(EditKind, Instant)>,
    preferred_col: Option<usize>,
    row_affinity: Option<(usize, usize)>,
    reveal: bool,
    focus: bool,
    selecting: bool,
    scroll_grab: Option<(bool, f32)>,
    preedit: String,
    paint_cache: PaintCache,
    crlf: bool,
}

type FontAtlas = egui::epaint::mutex::Mutex<egui::epaint::TextureAtlas>;

#[derive(Default)]
struct PaintCache {
    style: Option<(u64, FontId, Color32, Weak<FontAtlas>)>,
    rows: HashMap<usize, PaintedRow>,
}

impl PaintCache {
    fn prepare(&mut self, revision: u64, font: &FontId, color: Color32, atlas: &Arc<FontAtlas>) {
        let atlas = Arc::downgrade(atlas);
        if self.style.as_ref().is_some_and(
            |(saved_revision, saved_font, saved_color, saved_atlas)| {
                *saved_revision == revision
                    && saved_font == font
                    && *saved_color == color
                    && saved_atlas.ptr_eq(&atlas)
            },
        ) {
            return;
        }

        self.rows.clear();
        self.style = Some((revision, font.clone(), color, atlas));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PaintedSpan {
    line: usize,
    start: usize,
    end: usize,
    first_col: usize,
    last_col: usize,
}

struct PaintedRow {
    span: PaintedSpan,
    cells: RowCells,
    line_end: usize,
    ends_line: bool,
    from: usize,
    to: usize,
    text: String,
    galley: Option<Arc<egui::Galley>>,
    #[cfg(windows)]
    shaped: Option<crate::unicode::Run>,
    accessibility: Option<RunAccessibility>,
    misspellings: Option<crate::spell::Misspellings>,
}

struct RunAccessibility {
    origin: f32,
    value: String,
    lengths: Vec<u8>,
    words: Vec<u8>,
    positions: Vec<f32>,
    widths: Vec<f32>,
}

impl PaintedRow {
    fn new(
        editor: &Editor,
        span: PaintedSpan,
        painter: &egui::Painter,
        font: &FontId,
        color: Color32,
    ) -> Self {
        let PaintedSpan {
            line,
            start,
            end,
            first_col,
            last_col,
        } = span;
        let cells = editor.row_cells(line, start, end);
        let from = start
            + cells
                .offset(first_col.saturating_sub(TAB_WIDTH))
                .min(end - start);
        let to = start
            + cells
                .offset(last_col.saturating_add(TAB_WIDTH))
                .min(end - start);
        let text = editor.text.slice(from..to).to_string();
        let display = cells.render(&text, from - start);
        #[cfg(windows)]
        let shaped = crate::unicode::shape(painter.ctx(), &display, font.size, color);
        let galley = (from < to).then(|| painter.layout_no_wrap(display, font.clone(), color));
        Self {
            span,
            cells,
            line_end: editor.text.line_to_char(line + 1),
            ends_line: end == editor.text.line_to_char(line) + content_len(editor.text.line(line)),
            from,
            to,
            text,
            galley,
            #[cfg(windows)]
            shaped,
            accessibility: None,
            misspellings: None,
        }
    }
}

struct Snapshot {
    text: Rope,
    revision: u64,
    anchor: usize,
    cursor: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum EditKind {
    Insert,
    Backspace,
    Delete,
}

struct LayoutTask {
    revision: u64,
    columns: Option<usize>,
    receiver: mpsc::Receiver<Layout>,
}

enum Layout {
    Width(usize),
    Wrapped(WrapIndex),
}

impl Layout {
    fn new(text: &Rope, columns: Option<usize>) -> Self {
        if let Some(columns) = columns {
            Self::Wrapped(WrapIndex::new(text, columns))
        } else {
            Self::Width(text.lines().map(line_width).max().unwrap_or(0))
        }
    }
}

struct WrapIndex {
    columns: usize,
    rows: usize,
    entries: Vec<WrappedLine>,
}

struct WrappedLine {
    line: usize,
    first_row: usize,
    row_count: usize,
    // Short lines wrap at whitespace where possible. Long lines use arithmetic
    // boundaries so that a single huge line never produces millions of entries.
    starts: Vec<usize>,
}

impl WrapIndex {
    fn new(text: &Rope, columns: usize) -> Self {
        let mut rows = 0;
        let mut entries = Vec::new();
        for (line, content) in text.lines().enumerate() {
            let len = content_len(content);
            if line_width(content) > columns {
                let starts = wrap_starts(content, len, columns);
                let row_count = if starts.is_empty() {
                    len.div_ceil(columns)
                } else {
                    starts.len()
                };
                entries.push(WrappedLine {
                    line,
                    first_row: rows,
                    row_count,
                    starts,
                });
                rows += row_count;
            } else {
                rows += 1;
            }
        }
        Self {
            columns,
            rows,
            entries,
        }
    }

    fn locate_row(&self, row: usize) -> (usize, usize, usize) {
        let index = self.entries.partition_point(|entry| entry.first_row <= row);
        if let Some(entry) = index.checked_sub(1).map(|i| &self.entries[i]) {
            let offset = row - entry.first_row;
            if offset < entry.row_count {
                return (
                    entry.line,
                    self.start(entry, offset),
                    entry.starts.get(offset + 1).copied().unwrap_or_else(|| {
                        if entry.starts.is_empty() {
                            (offset + 1).saturating_mul(self.columns)
                        } else {
                            usize::MAX
                        }
                    }),
                );
            }
            return (entry.line + offset + 1 - entry.row_count, 0, usize::MAX);
        }
        (row, 0, usize::MAX)
    }

    fn locate_char(&self, line: usize, col: usize) -> (usize, usize) {
        let index = self.entries.partition_point(|entry| entry.line <= line);
        if let Some(entry) = index.checked_sub(1).map(|i| &self.entries[i]) {
            if entry.line == line {
                let offset = if entry.starts.is_empty() {
                    (col / self.columns).min(entry.row_count - 1)
                } else {
                    entry.starts.partition_point(|start| *start <= col) - 1
                };
                return (entry.first_row + offset, col - self.start(entry, offset));
            }
            return (
                entry.first_row + entry.row_count - 1 + line - entry.line,
                col,
            );
        }
        (line, col)
    }

    fn start(&self, entry: &WrappedLine, row: usize) -> usize {
        entry
            .starts
            .get(row)
            .copied()
            .unwrap_or(row.saturating_mul(self.columns))
    }

    fn update_single_line(&mut self, line: usize, content: RopeSlice<'_>) -> bool {
        let len = content_len(content);
        let index = self.entries.partition_point(|entry| entry.line < line);
        let previous = self.entries.get(index).filter(|entry| entry.line == line);
        if line_width(content) <= self.columns {
            return previous.is_none();
        }
        let Some(previous) = previous else {
            return false;
        };
        let starts = wrap_starts(content, len, self.columns);
        let rows = if starts.is_empty() {
            len.div_ceil(self.columns)
        } else {
            starts.len()
        };
        if rows != previous.row_count {
            return false;
        }
        self.entries[index].starts = starts;
        true
    }
}

fn wrap_starts(line: RopeSlice<'_>, len: usize, columns: usize) -> Vec<usize> {
    if len > SOFT_WRAP_LIMIT {
        return Vec::new();
    }
    let chars: Vec<_> = line.chars().take(len).collect();
    let mut starts = vec![0];
    let mut start = 0;
    while start < len {
        let mut col = 0;
        let mut end = start;
        let mut space = None;
        while end < len {
            let ch = chars[end];
            let width = if ch == '\t' {
                TAB_WIDTH - col % TAB_WIDTH
            } else {
                1
            };
            if col + width > columns && end != start {
                break;
            }
            col += width;
            end += 1;
            if ch.is_whitespace() {
                space = Some(end);
            }
        }
        if end == len {
            break;
        }
        start = space.unwrap_or(end);
        starts.push(start);
    }
    starts
}

#[derive(Default)]
struct RowCells {
    tabs: Vec<TabCell>,
}

struct TabCell {
    offset: usize,
    col: usize,
    width: usize,
}

impl RowCells {
    fn new(line: RopeSlice<'_>) -> Self {
        if line.len_chars() > SOFT_WRAP_LIMIT || !line.chunks().any(|chunk| chunk.contains('\t')) {
            return Self::default();
        }
        let mut tabs = Vec::new();
        let mut extra = 0;
        for (offset, ch) in line.chars().enumerate() {
            if ch == '\t' {
                let col = offset + extra;
                let width = TAB_WIDTH - col % TAB_WIDTH;
                tabs.push(TabCell { offset, col, width });
                extra += width - 1;
            }
        }
        Self { tabs }
    }

    fn column(&self, offset: usize) -> usize {
        let prior = self.tabs.partition_point(|tab| tab.offset < offset);
        if prior == 0 {
            offset
        } else {
            let tab = &self.tabs[prior - 1];
            tab.col + tab.width + offset - tab.offset - 1
        }
    }

    fn offset(&self, col: usize) -> usize {
        let prior = self.tabs.partition_point(|tab| tab.col < col);
        if prior == 0 {
            return col;
        }
        let tab = &self.tabs[prior - 1];
        if col < tab.col + tab.width {
            tab.offset + usize::from((col - tab.col) * 2 >= tab.width)
        } else {
            tab.offset + 1 + col - tab.col - tab.width
        }
    }

    fn render(&self, text: &str, start: usize) -> String {
        if !text.contains('\t') {
            return text.to_owned();
        }
        let mut display = String::with_capacity(text.len());
        for (i, ch) in text.chars().enumerate() {
            if ch == '\t' {
                let offset = start + i;
                let width = self.column(offset + 1) - self.column(offset);
                display.extend(std::iter::repeat_n(' ', width));
            } else {
                display.push(ch);
            }
        }
        display
    }
}

fn line_width(line: RopeSlice<'_>) -> usize {
    let len = content_len(line);
    RowCells::new(line).column(len)
}

fn is_line_break(ch: char) -> bool {
    matches!(
        ch,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

fn content_len(line: RopeSlice<'_>) -> usize {
    let len = line.len_chars();
    if len == 0 || !is_line_break(line.char(len - 1)) {
        len
    } else if len >= 2 && line.char(len - 1) == '\n' && line.char(len - 2) == '\r' {
        len - 2
    } else {
        len - 1
    }
}

impl Editor {
    #[cfg(all(test, windows))]
    pub fn has_shaped_run(&self) -> bool {
        self.paint_cache.rows.values().any(|r| r.shaped.is_some())
    }
    pub fn new(text: Rope) -> Self {
        let first = text.line(0);
        let end = first.len_chars();
        let crlf = end >= 2 && first.char(end - 2) == '\r' && first.char(end - 1) == '\n';
        Self {
            text,
            revision: 0,
            anchor: 0,
            cursor: 0,
            word_wrap: false,
            spell: true,
            accessible_rows: vec![],
            x: 0.0,
            y: 0.0,
            correction: None,
            longest_line: None,
            wraps: None,
            layout_task: None,
            undo: Vec::new(),
            redo: Vec::new(),
            group: None,
            preferred_col: None,
            row_affinity: None,
            reveal: false,
            focus: true,
            selecting: false,
            scroll_grab: None,
            preedit: String::new(),
            paint_cache: PaintCache::default(),
            crlf,
        }
    }

    pub fn mark_modified(&mut self) {
        self.revision = NEXT_REVISION.fetch_add(1, Ordering::Relaxed);
    }

    pub fn end_typing_group(&mut self) {
        self.group = None;
    }
    pub fn request_focus(&mut self) {
        self.end_typing_group();
        self.focus = true;
    }

    pub fn reveal_cursor(&mut self) {
        self.reveal = true;
    }

    #[cfg(test)]
    fn replace_range(&mut self, start: usize, end: usize, replacement: &str) {
        let len = self.text.len_chars();
        let range = start.min(end).min(len)..start.max(end).min(len);
        self.replace(range, replacement, None);
    }

    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text.clone(),
            revision: self.revision,
            anchor: self.anchor,
            cursor: self.cursor,
        }
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.text = snapshot.text;
        self.revision = snapshot.revision;
        self.anchor = snapshot.anchor;
        self.cursor = snapshot.cursor;
        self.longest_line = None;
        self.wraps = None;
        self.group = None;
        self.preferred_col = None;
        self.row_affinity = None;
        self.reveal = true;
    }

    fn replace(&mut self, range: Range<usize>, replacement: &str, kind: Option<EditKind>) {
        if range.is_empty() && replacement.is_empty() {
            return;
        }
        let now = Instant::now();
        let continues = kind.is_some()
            && self.anchor == self.cursor
            && self.group.is_some_and(|(previous, at)| {
                Some(previous) == kind && now.duration_since(at) < UNDO_GROUP
            });
        if !continues {
            if self.undo.len() == HISTORY_LIMIT {
                self.undo.remove(0);
            }
            self.undo.push(self.snapshot());
        }
        self.redo.clear();
        let line = self.text.char_to_line(range.start);
        let end_line = self.text.char_to_line(range.end);
        let old_lines = self.text.len_lines();
        let old_line_len = line_width(self.text.line(line));
        let start = range.start;
        self.text.remove(range);
        self.text.insert(start, replacement);
        self.cursor = start + replacement.chars().count();
        self.anchor = self.cursor;
        let changed_end_line = self.text.char_to_line(self.cursor);
        if ((end_line != line || changed_end_line != line || old_lines != self.text.len_lines())
            || self
                .wraps
                .as_mut()
                .is_some_and(|wraps| !wraps.update_single_line(line, self.text.line(line))))
            && let Some(wraps) = self.wraps.take()
        {
            self.y = wraps.locate_row(self.y as usize).0 as f64;
        }
        if let Some(longest) = self.longest_line {
            if line != end_line || line != changed_end_line || old_lines != self.text.len_lines() {
                self.longest_line = None;
            } else {
                let width = line_width(self.text.line(line));
                self.longest_line = if old_line_len == longest && width < longest {
                    None
                } else {
                    Some(longest.max(width))
                };
            }
        }
        self.mark_modified();
        self.group = kind.map(|kind| (kind, now));
        self.preferred_col = None;
        self.row_affinity = None;
        self.reveal = true;
    }

    fn insert(&mut self, text: &str, kind: Option<EditKind>) {
        self.replace(self.selection(), text, kind);
    }

    fn paste(&mut self, text: &str) {
        if !text.contains(['\r', '\n']) {
            self.insert(text, None);
            return;
        }
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        if self.crlf && normalized.contains('\n') {
            self.insert(&normalized.replace('\n', "\r\n"), None);
        } else {
            self.insert(&normalized, None);
        }
    }

    fn selected_text(&self) -> Option<String> {
        let selection = self.selection();
        (!selection.is_empty()).then(|| self.text.slice(selection).to_string())
    }

    pub fn command(&mut self, command: &str) {
        match command {
            "cut" | "copy" => {
                if let Some(text) = self.selected_text()
                    && with_clipboard(|clipboard| clipboard.set_text(text).ok()).is_some()
                    && command == "cut"
                {
                    self.insert("", None);
                }
            }
            "paste" => {
                if let Some(text) = with_clipboard(|clipboard| clipboard.get_text().ok()) {
                    self.paste(&text);
                }
            }
            "select_all" => {
                self.anchor = 0;
                self.cursor = self.text.len_chars();
                self.preferred_col = None;
                self.row_affinity = None;
                self.group = None;
            }
            "undo" => {
                if let Some(previous) = self.undo.pop() {
                    self.redo.push(self.snapshot());
                    self.restore(previous);
                }
            }
            "redo" => {
                if let Some(next) = self.redo.pop() {
                    self.undo.push(self.snapshot());
                    self.restore(next);
                }
            }
            _ => {}
        }
    }

    fn row_count(&self) -> usize {
        if self.word_wrap {
            self.wraps
                .as_ref()
                .map_or(self.text.len_lines(), |wraps| wraps.rows)
        } else {
            self.text.len_lines()
        }
    }

    fn row_span(&self, row: usize) -> (usize, usize, usize) {
        let (line, from, to) = if self.word_wrap {
            self.wraps
                .as_ref()
                .map_or((row, 0, usize::MAX), |wraps| wraps.locate_row(row))
        } else {
            (row, 0, usize::MAX)
        };
        let start = self.text.line_to_char(line);
        let len = content_len(self.text.line(line));
        (line, start + from, start + to.min(len))
    }

    fn row_cells(&self, line: usize, start: usize, end: usize) -> RowCells {
        if self.text.line(line).len_chars() > SOFT_WRAP_LIMIT {
            RowCells::default()
        } else {
            RowCells::new(self.text.slice(start..end))
        }
    }

    fn position(&self, cursor: usize) -> (usize, usize) {
        let line = self.text.char_to_line(cursor);
        let col = (cursor - self.text.line_to_char(line)).min(content_len(self.text.line(line)));
        let (row, offset) = if self.word_wrap
            && let Some(wraps) = &self.wraps
        {
            wraps.locate_char(line, col)
        } else {
            (line, col)
        };
        if let Some((index, affinity)) = self.row_affinity
            && index == cursor
            && affinity < self.row_count()
        {
            let (_, start, end) = self.row_span(affinity);
            if (start..=end).contains(&cursor) {
                return (
                    affinity,
                    self.row_cells(line, start, end).column(cursor - start),
                );
            }
        }
        let (_, start, end) = self.row_span(row);
        (row, self.row_cells(line, start, end).column(offset))
    }

    fn offset_in_row(&self, row: usize, col: usize) -> usize {
        let (line, start, end) = self.row_span(row);
        let offset = self.row_cells(line, start, end).offset(col);
        start.saturating_add(offset).min(end)
    }

    fn move_cursor(&mut self, cursor: usize, extend: bool) {
        self.cursor = cursor;
        if !extend {
            self.anchor = cursor;
        }
        self.group = None;
        self.preferred_col = None;
        self.row_affinity = None;
        self.reveal = true;
    }

    fn step_left(&self, index: usize) -> usize {
        self.grapheme_boundary(index, false)
    }

    fn step_right(&self, index: usize) -> usize {
        self.grapheme_boundary(index, true)
    }

    fn grapheme_boundary(&self, index: usize, forward: bool) -> usize {
        let byte = self.text.char_to_byte(index);
        let len = self.text.len_bytes();
        if (forward && byte == len) || (!forward && byte == 0) {
            return index;
        }
        let mut cursor = GraphemeCursor::new(byte, len, true);
        let (mut chunk, mut offset, _, _) =
            self.text
                .chunk_at_byte(if forward { byte } else { byte - 1 });
        loop {
            let boundary = if forward {
                cursor.next_boundary(chunk, offset)
            } else {
                cursor.prev_boundary(chunk, offset)
            };
            let next_chunk = match boundary {
                Ok(index) => {
                    return index.map_or(if forward { self.text.len_chars() } else { 0 }, |idx| {
                        self.text.byte_to_char(idx)
                    });
                }
                Err(GraphemeIncomplete::NextChunk) => offset + chunk.len(),
                Err(GraphemeIncomplete::PrevChunk) => offset - 1,
                Err(GraphemeIncomplete::PreContext(end)) => {
                    let (previous, start, _, _) = self.text.chunk_at_byte(end - 1);
                    cursor.provide_context(&previous[..end - start], start);
                    continue;
                }
                Err(GraphemeIncomplete::InvalidOffset) => {
                    return if forward {
                        (index + 1).min(self.text.len_chars())
                    } else {
                        index.saturating_sub(1)
                    };
                }
            };
            (chunk, offset, _, _) = self.text.chunk_at_byte(next_chunk);
        }
    }

    fn word_boundary(&self, index: usize, forward: bool) -> usize {
        let mut chars = self.text.chars_at(index);
        let mut index = index;
        let skip = |ch: char| !word_char(ch);
        if forward {
            while chars.next().is_some_and(skip) {
                index += 1;
            }
            if index < self.text.len_chars() {
                index += 1;
                while chars.next().is_some_and(word_char) {
                    index += 1;
                }
            }
        } else {
            while chars.prev().is_some_and(skip) {
                index -= 1;
            }
            if index > 0 {
                index -= 1;
                while chars.prev().is_some_and(word_char) {
                    index -= 1;
                }
            }
        }
        index
    }

    fn select_word(&mut self, index: usize) {
        let line = self.text.char_to_line(index);
        let line_start = self.text.line_to_char(line);
        let line_end = line_start + content_len(self.text.line(line));
        if line_start == line_end {
            self.anchor = index;
            self.cursor = index;
            return;
        }
        let target = index.min(line_end - 1);
        let class = char_class(self.text.char(target));
        let left = self.text.slice(line_start..target);
        let right = self.text.slice(target..line_end);
        let mut left_chars = left.chars_at(left.len_chars());
        let mut right_chars = right.chars();
        self.anchor = target;
        self.cursor = target;
        while left_chars.prev().is_some_and(|ch| char_class(ch) == class) {
            self.anchor -= 1;
        }
        while right_chars.next().is_some_and(|ch| char_class(ch) == class) {
            self.cursor += 1;
        }
    }

    fn key(&mut self, key: Key, modifiers: Modifiers, page: usize) {
        let command = modifiers.command || modifiers.ctrl;
        let extend = modifiers.shift;
        let selection = self.selection();
        match key {
            Key::A if command => self.command("select_all"),
            Key::Z if command => self.command(if extend { "redo" } else { "undo" }),
            Key::Y if command => self.command("redo"),
            Key::ArrowLeft | Key::ArrowRight => {
                let right = key == Key::ArrowRight;
                let next = if !extend && !selection.is_empty() && !command {
                    if right {
                        selection.end
                    } else {
                        selection.start
                    }
                } else if command || modifiers.alt {
                    self.word_boundary(self.cursor, right)
                } else if right {
                    self.step_right(self.cursor)
                } else {
                    self.step_left(self.cursor)
                };
                self.move_cursor(next, extend);
            }
            Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown => {
                let (row, col) = self.position(self.cursor);
                let col = self.preferred_col.unwrap_or(col);
                let target = match key {
                    Key::ArrowUp => row.saturating_sub(1),
                    Key::PageUp => row.saturating_sub(page),
                    Key::ArrowDown => row + 1,
                    _ => row + page,
                }
                .min(self.row_count() - 1);
                self.move_cursor(self.offset_in_row(target, col), extend);
                self.preferred_col = Some(col);
                self.row_affinity = Some((self.cursor, target));
            }
            Key::Home | Key::End => {
                let end_key = key == Key::End;
                let mut affinity = None;
                let target = if command {
                    if end_key { self.text.len_chars() } else { 0 }
                } else {
                    let (row, _) = self.position(self.cursor);
                    let (_, start, end) = self.row_span(row);
                    affinity = Some(row);
                    if end_key { end } else { start }
                };
                self.move_cursor(target, extend);
                self.row_affinity = affinity.map(|row| (target, row));
            }
            Key::Backspace | Key::Delete => {
                let backspace = key == Key::Backspace;
                let range = if selection.is_empty() {
                    if backspace {
                        let left = if command || modifiers.alt {
                            self.word_boundary(self.cursor, false)
                        } else {
                            self.step_left(self.cursor)
                        };
                        left..self.cursor
                    } else {
                        let right = if command || modifiers.alt {
                            self.word_boundary(self.cursor, true)
                        } else {
                            self.step_right(self.cursor)
                        };
                        self.cursor..right
                    }
                } else {
                    selection.clone()
                };
                let kind = if selection.is_empty() && !command && !modifiers.alt {
                    Some(if backspace {
                        EditKind::Backspace
                    } else {
                        EditKind::Delete
                    })
                } else {
                    None
                };
                self.replace(range, "", kind);
            }
            Key::Enter => self.insert(if self.crlf { "\r\n" } else { "\n" }, None),
            Key::Tab => self.insert("\t", None),
            _ => {}
        }
    }
}

fn word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn char_class(ch: char) -> u8 {
    if word_char(ch) {
        0
    } else if ch.is_whitespace() {
        1
    } else {
        2
    }
}

impl Editor {
    fn accept_layout(&mut self, layout: Layout) {
        match layout {
            Layout::Width(width) => self.longest_line = Some(width),
            Layout::Wrapped(wraps) => {
                self.wraps = Some(wraps);
                if self.cursor != 0 {
                    self.reveal = true;
                }
                // Keep the viewport on the same logical line while wrapping.
                let line = (self.y as usize).min(self.text.len_lines() - 1);
                self.y = self.wraps.as_ref().unwrap().locate_char(line, 0).0 as f64;
            }
        }
    }

    fn sync_layout(&mut self, columns: usize, context: &egui::Context) {
        let wrap = self.word_wrap.then_some(columns);
        if self
            .wraps
            .as_ref()
            .is_some_and(|wraps| Some(wraps.columns) != wrap)
        {
            if self.word_wrap {
                let logical_line = self.wraps.as_ref().unwrap().locate_row(self.y as usize).0;
                self.y = logical_line as f64;
            } else if let Some(previous) = &self.wraps {
                let logical_line = previous.locate_row(self.y as usize).0;
                self.y = logical_line as f64;
            }
            self.wraps = None;
        }

        if let Some(task) = &self.layout_task {
            match task.receiver.try_recv() {
                Ok(layout) => {
                    if task.revision == self.revision && task.columns == wrap {
                        self.accept_layout(layout);
                    }
                    self.layout_task = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.layout_task = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        let ready = if self.word_wrap {
            self.wraps.is_some()
        } else {
            self.longest_line.is_some()
        };
        if ready || self.layout_task.is_some() {
            return;
        }
        if self.text.len_bytes() <= INLINE_LAYOUT_LIMIT {
            self.accept_layout(Layout::new(&self.text, wrap));
        } else {
            let (sender, receiver) = mpsc::channel();
            let text = self.text.clone();
            let context = context.clone();
            std::thread::spawn(move || {
                let _ = sender.send(Layout::new(&text, wrap));
                context.request_repaint();
            });
            self.layout_task = Some(LayoutTask {
                revision: self.revision,
                columns: wrap,
                receiver,
            });
        }
    }

    fn accepts_key(key: Key, modifiers: Modifiers) -> bool {
        let command = modifiers.command || modifiers.ctrl;
        match key {
            Key::A | Key::Z | Key::Y => command && !modifiers.alt,
            Key::Tab | Key::Enter => !command && !modifiers.alt,
            Key::ArrowLeft
            | Key::ArrowRight
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::PageUp
            | Key::PageDown
            | Key::Home
            | Key::End
            | Key::Backspace
            | Key::Delete
            | Key::Escape => true,
            _ => false,
        }
    }

    fn handle_events(&mut self, ui: &egui::Ui, response: &Response, columns: usize, page: usize) {
        let mut events = Vec::new();
        ui.input_mut(|input| {
            input.events.retain(|event| {
                let used = match event {
                    Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        ..
                    } => Self::accepts_key(*key, *modifiers),
                    Event::Text(_) | Event::Paste(_) | Event::Copy | Event::Cut | Event::Ime(_) => {
                        true
                    }
                    _ => false,
                };
                if used {
                    events.push(event.clone());
                }
                !used
            });
        });
        for event in events {
            match event {
                Event::Text(text) if self.preedit.is_empty() => {
                    if !text.is_empty() && !text.chars().all(char::is_control) {
                        self.insert(&text, Some(EditKind::Insert));
                    }
                }
                Event::Paste(text) => self.paste(&text),
                Event::Copy | Event::Cut => {
                    if let Some(text) = self.selected_text() {
                        ui.ctx().copy_text(text);
                        if matches!(event, Event::Cut) {
                            self.insert("", None);
                        }
                    }
                }
                Event::Key {
                    key: Key::Escape, ..
                } => {
                    self.preedit.clear();
                    response.surrender_focus();
                    break;
                }
                Event::Key { key, modifiers, .. } if self.preedit.is_empty() => {
                    if matches!(
                        key,
                        Key::ArrowUp
                            | Key::ArrowDown
                            | Key::PageUp
                            | Key::PageDown
                            | Key::Home
                            | Key::End
                    ) {
                        self.sync_layout(columns, ui.ctx());
                    }
                    self.key(key, modifiers, page);
                }
                Event::Ime(egui::ImeEvent::Preedit(text)) => self.preedit = text,
                Event::Ime(egui::ImeEvent::Commit(text)) => {
                    self.preedit.clear();
                    self.paste(&text);
                }
                Event::Ime(egui::ImeEvent::Disabled) => self.preedit.clear(),
                _ => {}
            }
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, font_size: f32, interactive: bool, name: &str) {
        let available = ui.available_size().max(egui::vec2(1.0, 1.0));
        let (_, outer) = ui.allocate_space(available);
        let font = FontId::monospace(font_size.max(1.0));
        let scale = ui.ctx().pixels_per_point();
        let snap = |points: f32| (points * scale).round().max(1.) / scale;
        let (cell, row_height) = ui.fonts(|fonts| {
            (
                snap(fonts.glyph_width(&font, 'M')),
                snap((fonts.row_height(&font) + 2.0).max(font_size * 1.40)),
            )
        });
        let mut viewport = Rect::from_min_max(outer.min + egui::vec2(PAD, PAD), outer.max);
        viewport.max.x = (viewport.max.x - SCROLLBAR - PAD).max(viewport.min.x + 1.0);
        viewport.max.y = (viewport.max.y - PAD).max(viewport.min.y + 1.0);
        // Leave room for the end-of-row caret, pixel snapping and glyph overhang.
        let wrap_width = viewport.width()
            - if self.word_wrap {
                2.0 + 1.0 / scale
            } else {
                0.
            };
        let columns = ((wrap_width / cell).floor() as usize).max(1);
        self.sync_layout(columns, ui.ctx());
        let widest = if self.word_wrap {
            self.x = 0.0;
            columns
        } else {
            self.longest_line.unwrap_or_else(|| {
                let first = (self.y as usize).min(self.text.len_lines() - 1);
                let visible = (viewport.height() / row_height).ceil() as usize + 1;
                let cursor_line = self.text.char_to_line(self.cursor);
                self.text
                    .lines_at(first)
                    .take(visible)
                    .map(line_width)
                    .max()
                    .unwrap_or(0)
                    .max(line_width(self.text.line(cursor_line)))
            })
        };
        let width = widest as f64 + 1.0;
        let view_columns = f64::from(viewport.width() / cell);
        let max_x = if self.word_wrap {
            0.0
        } else {
            (width - view_columns).max(0.0)
        };
        if max_x > 0.0 {
            viewport.max.y = (viewport.max.y - SCROLLBAR).max(viewport.min.y + 1.0);
        }
        let view_rows = f64::from(viewport.height() / row_height);
        let page = (view_rows.floor() as usize).saturating_sub(1).max(1);

        let interactive_sense = if interactive {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let response = ui.interact(
            viewport,
            ui.make_persistent_id("scriblers-editor"),
            interactive_sense,
        );
        if interactive {
            if response.secondary_clicked()
                && let Some(pointer) = response.interact_pointer_pos()
            {
                self.correction = None;
                let index = self.hit_test(viewport, pointer, cell, row_height);
                if self.selection().is_empty() || !self.selection().contains(&index) {
                    self.move_cursor(index, false);
                }
                if self.spell {
                    let mut a = index;
                    let mut b = index;
                    while a > 0 && index - a < 80 && word_char(self.text.char(a - 1)) {
                        a -= 1;
                    }
                    while b < self.text.len_chars()
                        && b - index < 80
                        && word_char(self.text.char(b))
                    {
                        b += 1;
                    }
                    if b > a && b - a < 80 {
                        let word = self.text.slice(a..b).to_string();
                        let (tx, rx) = mpsc::channel();
                        let ctx = ui.ctx().clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(crate::spell::suggestions(&word));
                            ctx.request_repaint();
                        });
                        self.correction = Some(Correction {
                            revision: self.revision,
                            range: a..b,
                            rx,
                            options: vec![],
                        });
                    }
                }
            }
            crate::menus::context_menu(ui, &response, crate::menus::EDIT_WIDTH, |ui| {
                let mut chosen = None;
                if let Some(c) = &mut self.correction
                    && c.revision == self.revision
                    && self.spell
                {
                    if let Ok(words) = c.rx.try_recv() {
                        c.options = words;
                    }
                    for word in &c.options {
                        if ui.button(word).clicked() {
                            chosen = Some((c.range.clone(), word.clone()));
                        }
                    }
                    if !c.options.is_empty() {
                        ui.separator();
                    }
                }
                if let Some((range, word)) = chosen {
                    self.replace(range, &word, None);
                    self.request_focus();
                    ui.close();
                }
                for (label, command, glyph, shortcut, enabled) in [
                    ("Undo", "undo", "undo", "Ctrl+Z", !self.undo.is_empty()),
                    ("Redo", "redo", "redo", "Ctrl+Y", !self.redo.is_empty()),
                    ("Cut", "cut", "cut", "Ctrl+X", !self.selection().is_empty()),
                    (
                        "Copy",
                        "copy",
                        "copy",
                        "Ctrl+C",
                        !self.selection().is_empty(),
                    ),
                    ("Paste", "paste", "paste", "Ctrl+V", true),
                    (
                        "Select All",
                        "select_all",
                        "select-all",
                        "Ctrl+A",
                        self.text.len_chars() > 0,
                    ),
                ] {
                    if matches!(command, "cut" | "select_all") {
                        crate::menus::separator(ui);
                    }
                    if crate::menus::item(ui, glyph, label, shortcut, enabled) {
                        self.command(command);
                        self.request_focus();
                    }
                }
            });
        }
        use egui::accesskit::{Action, ActionData, Role};
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(Role::MultilineTextInput);
            node.set_label(format!("Editor, {name}"));
            node.set_description("F6 moves focus to the file list. Tab inserts a tab character.");
            node.add_action(Action::SetTextSelection);
        });
        if interactive
            && let Some(selection) = ui.input(|i| {
                i.accesskit_action_requests(response.id, Action::SetTextSelection)
                    .find_map(|r| match &r.data {
                        Some(ActionData::SetTextSelection(s)) => Some(*s),
                        _ => None,
                    })
            })
        {
            let position = |p: egui::accesskit::TextPosition| {
                self.accessible_rows
                    .iter()
                    .find(|(id, _)| *id == p.node)
                    .map(|(_, range)| range.start + p.character_index.min(range.len()))
            };
            if let (Some(a), Some(b)) = (position(selection.anchor), position(selection.focus))
                && a.max(b) <= self.text.len_chars()
            {
                self.anchor = a;
                self.cursor = b;
                self.request_focus();
                self.reveal_cursor();
            }
        }
        if self.focus && interactive {
            response.request_focus();
            self.focus = false;
        }
        if interactive && response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }
        if interactive && response.has_focus() {
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    response.id,
                    egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                )
            });
            self.handle_events(ui, &response, columns, page);
            self.sync_layout(columns, ui.ctx());
        } else {
            self.preedit.clear();
        }

        let rows = self.row_count() as f64;
        let max_y = (rows - view_rows).max(0.0);
        if interactive && ui.rect_contains_pointer(outer) {
            let delta = ui.input_mut(|input| {
                let delta = input.smooth_scroll_delta;
                input.smooth_scroll_delta = egui::Vec2::ZERO;
                delta
            });
            self.x -= f64::from(delta.x / cell);
            self.y -= f64::from(delta.y / row_height);
        }
        self.x = self.x.clamp(0.0, max_x);
        self.y = self.y.clamp(0.0, max_y);
        if interactive {
            self.handle_pointer(ui, &response, viewport, cell, row_height, (max_x, max_y));
        }

        if self.reveal {
            let (row, col) = self.position(self.cursor);
            let row = row as f64;
            let col = col as f64;
            if row < self.y {
                self.y = row;
            } else if row + 1.0 > self.y + view_rows {
                self.y = row + 1.0 - view_rows;
            }
            if col < self.x {
                self.x = col;
            } else if col + 1.0 > self.x + view_columns {
                self.x = col + 1.0 - view_columns;
            }
            self.y = self.y.clamp(0.0, max_y);
            if self.x > max_x && !self.word_wrap {
                // A new edit may have extended the line since sizing this frame.
                ui.ctx().request_repaint();
            } else {
                self.x = self.x.clamp(0.0, max_x);
                self.reveal = false;
            }
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                outer,
                2.,
                Stroke::new(1.5_f32, crate::appearance::focus(ui)),
                egui::StrokeKind::Inside,
            );
        }
        self.paint(ui, &response, viewport, &font, cell, row_height);

        if max_y > 0.0 {
            let track = Rect::from_min_max(
                Pos2::new(outer.right() - SCROLLBAR, viewport.top()),
                Pos2::new(outer.right() - 2.0, viewport.bottom()),
            );
            self.scrollbar(ui, response.id, track, true, (rows, view_rows), interactive);
        }
        if max_x > 0.0 {
            let track = Rect::from_min_max(
                Pos2::new(viewport.left(), outer.bottom() - SCROLLBAR),
                Pos2::new(viewport.right(), outer.bottom() - 2.0),
            );
            self.scrollbar(
                ui,
                response.id,
                track,
                false,
                (width, view_columns),
                interactive,
            );
        }
    }

    fn handle_pointer(
        &mut self,
        ui: &egui::Ui,
        response: &Response,
        viewport: Rect,
        cell: f32,
        row_height: f32,
        (max_x, max_y): (f64, f64),
    ) {
        let primary = egui::PointerButton::Primary;
        let (pressed, down, shift, mouse) = ui.input(|input| {
            (
                input.pointer.button_pressed(primary),
                input.pointer.button_down(primary),
                input.modifiers.shift,
                input.pointer.interact_pos(),
            )
        });
        let Some(mouse) = mouse else { return };
        if pressed && response.is_pointer_button_down_on() {
            response.request_focus();
            let index = self.hit_test(viewport, mouse, cell, row_height);
            self.move_cursor(index, shift);
            self.reveal = false;
            self.selecting = true;
        } else if self.selecting && (down || response.drag_stopped_by(primary)) {
            let outside = mouse - viewport.clamp(mouse);
            self.x = (self.x + f64::from(outside.x / cell) * 0.2).clamp(0.0, max_x);
            self.y = (self.y + f64::from(outside.y / row_height) * 0.2).clamp(0.0, max_y);
            if outside != egui::Vec2::ZERO {
                ui.ctx().request_repaint();
            }
            self.cursor = self.hit_test(viewport, viewport.clamp(mouse), cell, row_height);
        }
        if !down {
            self.selecting = false;
        }
        if response.triple_clicked() {
            let index = self.hit_test(viewport, mouse, cell, row_height);
            let line = self.text.char_to_line(index);
            self.anchor = self.text.line_to_char(line);
            self.cursor = self.text.line_to_char(line + 1);
        } else if response.double_clicked() {
            let index = self.hit_test(viewport, mouse, cell, row_height);
            self.select_word(index);
        }
    }

    fn hit_test(&self, viewport: Rect, mouse: Pos2, cell: f32, row_height: f32) -> usize {
        let row = (self.y + f64::from((mouse.y - viewport.top()) / row_height)).floor() as usize;
        let row = row.min(self.row_count() - 1);
        #[cfg(windows)]
        if let Some(painted) = self.paint_cache.rows.get(&row)
            && let Some(shaped) = &painted.shaped
            && self
                .paint_cache
                .style
                .as_ref()
                .is_some_and(|s| s.0 == self.revision)
        {
            use unicode_segmentation::UnicodeSegmentation;
            let offset = painted.from - painted.span.start;
            let base = painted.cells.column(offset);
            let x = mouse.x - viewport.left() - (base as f64 - self.x) as f32 * cell;
            let mut best = (f32::INFINITY, painted.from);
            let mut index = 0;
            for cluster in painted.text.graphemes(true).chain(std::iter::once("")) {
                let col = painted.cells.column(offset + index) - base;
                if let Some(pos) = shaped.positions.get(col) {
                    let distance = (x - pos).abs();
                    if distance < best.0 {
                        best = (distance, painted.from + index);
                    }
                }
                index += cluster.chars().count();
            }
            return best.1;
        }
        let col = (self.x + f64::from((mouse.x - viewport.left()) / cell)).round() as usize;
        self.offset_in_row(row, col)
    }

    fn paint(
        &mut self,
        ui: &egui::Ui,
        response: &Response,
        viewport: Rect,
        font: &FontId,
        cell: f32,
        row_height: f32,
    ) {
        let painter = ui
            .painter()
            .with_clip_rect(viewport.intersect(ui.clip_rect()));
        let (selection, caret) = (self.selection(), self.position(self.cursor));
        let selected = ui.visuals().selection.bg_fill;
        let text_color = ui.visuals().text_color();
        let first_row = self.y.floor() as usize;
        let last_row = ((self.y + f64::from(viewport.height() / row_height)).ceil() as usize)
            .min(self.row_count());
        let first_col = self.x.floor() as usize;
        let last_col = (self.x + f64::from(viewport.width() / cell)).ceil() as usize;
        let screen_x =
            |col: usize| viewport.left() + ((col as f64 - self.x) * f64::from(cell)) as f32;
        let screen_y =
            |row: usize| viewport.top() + ((row as f64 - self.y) * f64::from(row_height)) as f32;
        use egui::accesskit::{self, TextPosition};
        let ctx = ui.ctx();
        let accessible = ctx.accesskit_node_builder(response.id, |_| ()).is_some();
        self.accessible_rows.clear();
        let scale = ctx.pixels_per_point();
        let snap = |v: f32| (v * scale).round() / scale;
        let height = ui.fonts(|fonts| fonts.row_height(font));
        let text_top = |top: f32| snap(top + (row_height - height) * 0.5);
        let mut caret_pos = Pos2::new(snap(screen_x(caret.1)), text_top(screen_y(caret.0)));
        let atlas = ui.fonts(|fonts| fonts.texture_atlas());
        self.paint_cache
            .prepare(self.revision, font, text_color, &atlas);
        self.paint_cache
            .rows
            .retain(|row, _| (first_row..last_row).contains(row));
        for row in first_row..last_row {
            let (line, start, end) = self.row_span(row);
            let span = PaintedSpan {
                line,
                start,
                end,
                first_col,
                last_col,
            };
            let mut painted = self
                .paint_cache
                .rows
                .remove(&row)
                .filter(|cached| cached.span == span)
                .unwrap_or_else(|| PaintedRow::new(self, span, &painter, font, text_color));
            let PaintedRow {
                cells,
                from,
                to,
                line_end,
                ends_line,
                text,
                galley,
                #[cfg(windows)]
                shaped,
                accessibility,
                misspellings,
                ..
            } = &mut painted;
            let (from, to, line_end) = (*from, *to, *line_end);
            let top = screen_y(row);
            let newline_selected =
                selection.start <= end && end < selection.end && line_end > end && *ends_line;
            // Use the painted run for glyph boundaries, including expanded tabs and fallback fonts.
            let base = cells.column(from - start);
            let origin = Pos2::new(snap(screen_x(base)), text_top(top));
            let run = galley.as_ref().and_then(|g| g.rows.first());
            let screen_x = |col: usize| {
                #[cfg(windows)]
                if let Some(shaped) = shaped.as_ref()
                    && let Some(offset) =
                        col.checked_sub(base).and_then(|i| shaped.positions.get(i))
                {
                    return origin.x + offset;
                }
                if let Some(run) = run
                    && (base..=base + run.glyphs.len()).contains(&col)
                {
                    origin.x + run.pos.x + run.x_offset(col - base)
                } else {
                    snap(screen_x(col))
                }
            };
            if row == caret.0 {
                caret_pos.x = snap(screen_x(caret.1));
            }
            let left = cells
                .column(selection.start.saturating_sub(start))
                .max(first_col);
            let right = cells.column(selection.end.min(end).saturating_sub(start))
                + usize::from(newline_selected);
            if !selection.is_empty() && right.min(last_col) > left {
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(screen_x(left), top),
                        Pos2::new(screen_x(right.min(last_col)), top + row_height),
                    ),
                    0.0,
                    selected,
                );
            }
            if accessible {
                // Bound the UI Automation tree to visible text, including the caret on empty rows.
                let run_id = response.id.with(("text", row));
                let limit = if to == end && *ends_line {
                    line_end
                } else {
                    to
                };
                let origin = screen_x(base);
                let data = if let Some(data) =
                    accessibility.as_ref().filter(|data| data.origin == origin)
                {
                    data
                } else {
                    let value = self.text.slice(from..limit).to_string();
                    let lengths: Vec<_> = value.chars().map(|ch| ch.len_utf8() as u8).collect();
                    let mut words: Vec<u8> = Vec::new();
                    let mut previous = None;
                    for ch in value.chars() {
                        let class = char_class(ch);
                        if previous != Some(class) || words.last() == Some(&u8::MAX) {
                            words.push(0);
                        }
                        if let Some(last) = words.last_mut() {
                            *last += 1;
                        }
                        previous = Some(class);
                    }
                    let positions: Vec<_> = (from..limit)
                        .map(|i| screen_x(cells.column(i - start)) - origin)
                        .collect();
                    let widths: Vec<_> = (from..limit)
                        .map(|i| {
                            if i >= end {
                                0.
                            } else {
                                screen_x(cells.column(i - start + 1))
                                    - screen_x(cells.column(i - start))
                            }
                        })
                        .collect();
                    accessibility.insert(RunAccessibility {
                        origin,
                        value,
                        lengths,
                        words,
                        positions,
                        widths,
                    })
                };
                ctx.with_accessibility_parent(response.id, || {
                    ctx.accesskit_node_builder(run_id, |n| {
                        n.set_role(accesskit::Role::TextRun);
                        n.set_value(data.value.clone());
                        n.set_text_direction(accesskit::TextDirection::LeftToRight);
                        n.set_character_lengths(data.lengths.clone());
                        n.set_word_lengths(data.words.clone());
                        n.set_character_positions(data.positions.clone());
                        n.set_character_widths(data.widths.clone());
                        n.set_bounds(accesskit::Rect {
                            x0: origin as f64,
                            y0: top as f64,
                            x1: screen_x(cells.column(to - start)).max(origin + 1.) as f64,
                            y1: (top + row_height) as f64,
                        });
                    });
                });
                self.accessible_rows
                    .push((run_id.value().into(), from..limit));
            }
            if let Some(galley) = &galley {
                #[cfg(windows)]
                let drawn = if let Some(shaped) = shaped.as_ref()
                    && let Some(run) = run
                    && let Some(first) = run.glyphs.first()
                {
                    shaped.paint(&painter, origin.x, origin.y + run.pos.y + first.pos.y);
                    true
                } else {
                    false
                };
                #[cfg(not(windows))]
                let drawn = false;
                if !drawn {
                    painter.galley(origin, galley.clone(), text_color);
                }
                if self.spell
                    && let Some(run) = run
                    && let Some(first) = run.glyphs.first()
                {
                    let baseline = origin.y + run.pos.y + first.pos.y;
                    if misspellings.is_none() {
                        *misspellings = crate::spell::check(text, ctx);
                    }
                    for misspelling in misspellings.iter().flat_map(|ranges| ranges.iter()) {
                        if (misspelling.start == 0
                            && from > self.text.line_to_char(line)
                            && word_char(self.text.char(from - 1)))
                            || (from + misspelling.end == to
                                && to < line_end
                                && word_char(self.text.char(to)))
                        {
                            continue;
                        }
                        let x = screen_x(cells.column(from - start + misspelling.start));
                        let end = screen_x(cells.column(from - start + misspelling.end));
                        let y = snap(baseline + (font.size * 0.2).clamp(2.5, 5.));
                        let mut points = Vec::new();
                        let mut point = x;
                        while point < end {
                            points.push(Pos2::new(point, y - (points.len() % 2) as f32 * 1.5));
                            point += 2.0;
                        }
                        points.push(Pos2::new(end, y));
                        painter.add(egui::Shape::line(
                            points,
                            Stroke::new(1.0_f32, Color32::from_rgb(222, 92, 92)),
                        ));
                    }
                }
            }
            if row - first_row < PAINT_CACHE_ROWS && to - from <= PAINT_CACHE_CHARS {
                self.paint_cache.rows.insert(row, painted);
            }
        }
        if accessible && !self.accessible_rows.is_empty() {
            let position = |index: usize| {
                let (node, range) = self
                    .accessible_rows
                    .iter()
                    .rev()
                    .find(|(_, r)| r.start <= index)
                    .unwrap_or(&self.accessible_rows[0]);
                TextPosition {
                    node: *node,
                    character_index: index.saturating_sub(range.start).min(range.len()),
                }
            };
            ctx.accesskit_node_builder(response.id, |n| {
                n.set_text_selection(accesskit::TextSelection {
                    anchor: position(self.anchor),
                    focus: position(self.cursor),
                })
            });
        }
        if response.has_focus() {
            // Keep a stable ascender-to-baseline span even after punctuation or a descender.
            // The line box includes extra leading below the baseline on Windows.
            let reference = painter.layout_no_wrap("h".into(), font.clone(), text_color);
            let ink = reference.mesh_bounds;
            let mut caret_rect = Rect::from_min_size(caret_pos, egui::vec2(1.0, height));
            if ink.is_positive() && ink.is_finite() {
                let padding = snap((font.size * 0.14).max(1.));
                caret_rect.min.y = snap(caret_pos.y + ink.top() - padding);
                caret_rect.max.y = snap(caret_pos.y + ink.bottom() + padding);
            }
            ui.output_mut(|output| {
                output.ime = Some(egui::output::IMEOutput {
                    rect: viewport,
                    cursor_rect: caret_rect.intersect(viewport),
                });
            });
            if viewport.intersects(caret_rect) {
                if self.selection().is_empty() {
                    painter.rect_filled(caret_rect, 0., text_color);
                }
                if !self.preedit.is_empty() {
                    let bounds = painter.text(
                        caret_pos,
                        Align2::LEFT_TOP,
                        &self.preedit,
                        font.clone(),
                        text_color,
                    );
                    painter.line_segment(
                        [bounds.left_bottom(), bounds.right_bottom()],
                        Stroke::new(1.0_f32, text_color),
                    );
                }
            }
        }
    }

    fn scrollbar(
        &mut self,
        ui: &egui::Ui,
        id: egui::Id,
        track: Rect,
        vertical: bool,
        (total, visible): (f64, f64),
        interactive: bool,
    ) {
        let track_length = if vertical {
            track.height()
        } else {
            track.width()
        };
        let thumb_length = (track_length * (visible / total) as f32)
            .max(16.0)
            .min(track_length);
        let travel = track_length - thumb_length;
        let max = total - visible;
        let scroll = if vertical { &mut self.y } else { &mut self.x };
        let mut thumb_start = travel * (*scroll / max).clamp(0.0, 1.0) as f32;
        let response = ui.interact(
            track,
            id.with(("scrollbar", vertical)),
            if interactive {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            },
        );
        let primary = egui::PointerButton::Primary;
        if interactive && travel > 0.0 {
            let pressed = ui.input(|input| input.pointer.button_pressed(primary));
            if let Some(mouse) = response.interact_pointer_pos() {
                let pos = if vertical {
                    mouse.y - track.top()
                } else {
                    mouse.x - track.left()
                };
                if pressed && response.is_pointer_button_down_on() {
                    let grab = if pos >= thumb_start && pos <= thumb_start + thumb_length {
                        pos - thumb_start
                    } else {
                        thumb_length / 2.0
                    };
                    self.scroll_grab = Some((vertical, grab));
                }
                if let Some((axis, grab)) = self.scroll_grab
                    && axis == vertical
                    && (response.is_pointer_button_down_on() || response.drag_stopped_by(primary))
                {
                    let next = (pos - grab).clamp(0.0, travel);
                    *scroll = f64::from(next / travel) * max;
                    thumb_start = next;
                    ui.ctx().request_repaint();
                }
            }
            if let Some((axis, _)) = self.scroll_grab
                && axis == vertical
                && !ui.input(|input| input.pointer.button_down(primary))
            {
                self.scroll_grab = None;
            }
        }
        let thumb = if vertical {
            Rect::from_min_size(
                track.min + egui::vec2(0.0, thumb_start),
                egui::vec2(track.width(), thumb_length),
            )
        } else {
            Rect::from_min_size(
                track.min + egui::vec2(thumb_start, 0.0),
                egui::vec2(thumb_length, track.height()),
            )
        };
        let widgets = &ui.visuals().widgets;
        let thumb_color = if response.hovered() || response.dragged() {
            widgets.hovered.fg_stroke.color
        } else {
            ui.visuals().weak_text_color()
        };
        ui.painter()
            .rect_filled(track, 4., ui.visuals().widgets.inactive.bg_fill);
        ui.painter().rect_filled(thumb.shrink(1.), 5.0, thumb_color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_cache_reuses_visible_layout_and_updates_accessible_text_after_edit() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut editor = Editor::new(Rope::from_str("a\té\r\nsecond"));
        editor.spell = false;
        let paint = |editor: &mut Editor| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(450.0, 250.0))),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    editor.show(ui, 14.0, true, "test");
                });
            });
        };

        paint(&mut editor);
        let row = &editor.paint_cache.rows[&0];
        let original = row.galley.clone().unwrap();
        assert_eq!(row.accessibility.as_ref().unwrap().value, "a\té\r\n");

        editor.move_cursor(1, false);
        paint(&mut editor);
        let row = &editor.paint_cache.rows[&0];
        assert!(Arc::ptr_eq(row.galley.as_ref().unwrap(), &original));

        editor.replace_range(0, 1, "β");
        paint(&mut editor);
        let row = &editor.paint_cache.rows[&0];
        assert!(!Arc::ptr_eq(row.galley.as_ref().unwrap(), &original));
        assert_eq!(row.accessibility.as_ref().unwrap().value, "β\té\r\n");
    }

    #[test]
    fn caret_is_painted_while_focused_and_hidden_after_focus_leaves() {
        let ctx = egui::Context::default();
        let mut editor = Editor::new(Rope::from_str("hello"));
        editor.spell = false;
        let paint = |editor: &mut Editor| {
            ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    editor.show(ui, 14.0, true, "test");
                });
            })
        };
        let first = paint(&mut editor);
        let ime = first
            .platform_output
            .ime
            .expect("focused editor must place IME");
        let has_caret = |output: &egui::FullOutput| {
            output.shapes.iter().any(|clipped| {
                matches!(&clipped.shape, egui::Shape::Rect(shape) if shape.rect == ime.cursor_rect)
            })
        };
        assert!(has_caret(&first));
        assert!(has_caret(&paint(&mut editor)));

        ctx.memory_mut(|memory| {
            let focused = memory.focused().unwrap();
            memory.surrender_focus(focused);
        });
        let blurred = paint(&mut editor);
        assert!(blurred.platform_output.ime.is_none());
        assert!(!has_caret(&blurred));
    }

    #[test]
    fn grouped_typing_and_undo_restore_revisions_and_selections() {
        let mut editor = Editor::new(Rope::from_str("ab"));
        editor.move_cursor(1, false);
        editor.insert("é", Some(EditKind::Insert));
        let first = editor.revision;
        editor.insert("🪶", Some(EditKind::Insert));
        let second = editor.revision;
        assert_ne!(first, second);
        assert_eq!(editor.text, "aé🪶b");
        editor.command("undo");
        assert_eq!(editor.text, "ab");
        assert_eq!((editor.revision, editor.anchor, editor.cursor), (0, 1, 1));
        editor.command("redo");
        assert_eq!(editor.text, "aé🪶b");
        assert_eq!(
            (editor.revision, editor.anchor, editor.cursor),
            (second, 3, 3)
        );
        editor.command("undo");
        editor.replace_range(0, 1, "A");
        assert_ne!(editor.revision, second);
        editor.command("redo");
        assert_eq!(editor.text, "Ab");
    }

    #[test]
    fn grapheme_movement_handles_clusters_across_rope_chunks() {
        let emoji = "👩‍👩‍👧‍👦";
        let input = format!(
            "{}a{}{}\r\nline",
            "x".repeat(12_000),
            "\u{0301}".repeat(2_000),
            emoji
        );
        let editor = Editor::new(Rope::from_str(&input));
        let accent_start = 12_000;
        let accent_end = 14_001;
        let emoji_end = accent_end + emoji.chars().count();
        assert_eq!(editor.step_right(accent_start), accent_end);
        assert_eq!(editor.step_left(accent_end), accent_start);
        assert_eq!(editor.step_right(accent_end), emoji_end);
        assert_eq!(editor.step_left(emoji_end), accent_end);
        assert_eq!(editor.step_right(emoji_end), emoji_end + 2);
        assert_eq!(editor.step_left(emoji_end + 2), emoji_end);
    }

    #[test]
    fn editor_preserves_windows_line_endings() {
        let mut editor = Editor::new(Rope::from_str("a\r\nb"));
        editor.move_cursor(1, false);
        editor.key(Key::Delete, Modifiers::NONE, 10);
        assert_eq!(editor.text, "ab");
        editor.key(Key::Enter, Modifiers::NONE, 10);
        assert_eq!(editor.text, "a\r\nb");
        editor.paste("c\nd\re\r\nf");
        assert_eq!(editor.text, "a\r\nc\r\nd\r\ne\r\nfb");
    }

    #[test]
    fn tabs_and_soft_wrap_share_the_same_visual_coordinates() {
        let mut editor = Editor::new(Rope::from_str("a\tbc def\nsecond"));
        assert_eq!(editor.position(2), (0, 4));
        assert_eq!(editor.offset_in_row(0, 3), 2);
        assert_eq!(editor.offset_in_row(0, 2), 1);
        editor.word_wrap = true;
        editor.wraps = Some(WrapIndex::new(&editor.text, 7));
        assert_eq!(editor.row_count(), 3);
        assert_eq!(editor.row_span(0), (0, 0, 5));
        assert_eq!(editor.row_span(1), (0, 5, 8));
        assert_eq!(editor.position(5), (1, 0));
        editor.key(Key::End, Modifiers::NONE, 10);
        assert_eq!(editor.cursor, 5);
        assert_eq!(editor.position(editor.cursor), (0, 7));
    }

    #[test]
    fn giant_line_wrap_uses_arithmetic_and_can_seek_directly() {
        let mut text = "wide\n".to_owned();
        text.push_str(&"x".repeat(1_000_000));
        text.push_str("\ntail");
        let mut editor = Editor::new(Rope::from_str(&text));
        editor.word_wrap = true;
        editor.wraps = Some(WrapIndex::new(&editor.text, 80));
        let wraps = editor.wraps.as_ref().unwrap();
        assert_eq!(wraps.entries.len(), 1);
        assert!(wraps.entries[0].starts.is_empty());
        assert_eq!(editor.row_count(), 12_502);
        assert_eq!(editor.row_span(5_001), (1, 400_005, 400_085));
        assert_eq!(editor.position(400_009), (5_001, 4));
        assert_eq!(editor.row_span(12_501), (2, 1_000_006, 1_000_010));
    }

    #[test]
    fn large_file_layout_is_built_off_thread() {
        let text = Rope::from_str(&"text\n".repeat(INLINE_LAYOUT_LIMIT));
        let mut editor = Editor::new(text);
        let context = egui::Context::default();
        editor.sync_layout(80, &context);
        assert!(editor.longest_line.is_none());
        let task = editor.layout_task.take().unwrap();
        let layout = task.receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        editor.accept_layout(layout);
        assert_eq!(editor.longest_line, Some(4));
    }

    #[test]
    fn application_shortcuts_are_not_handled_by_editor() {
        assert!(Editor::accepts_key(Key::Tab, Modifiers::NONE));
        assert!(!Editor::accepts_key(Key::Tab, Modifiers::CTRL));
        assert!(!Editor::accepts_key(Key::S, Modifiers::CTRL));
    }
}
