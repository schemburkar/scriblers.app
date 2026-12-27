use std::collections::{HashMap, HashSet};
use std::{cell::OnceCell, sync::Arc};

use eframe::egui::{self, Color32, Pos2, Rect, Response, Sense, Stroke, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::appearance;

pub struct TabInfo {
    pub id: u64,
    pub name: String,
    pub path: Option<std::path::PathBuf>,
    pub state: &'static str,
}

pub enum Action {
    Select(u64),
    Close(u64),
    Duplicate(u64),
    Rename(u64),
    Save(u64),
    SaveAs(u64),
    Reload(u64),
    CopyPath(u64),
    CopyName(u64),
    New,
    Open,
    NewInGroup(String),
    ToggleTheme,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
enum GroupColor {
    #[default]
    Blue,
    Purple,
    Pink,
    Red,
    Orange,
    Green,
    Teal,
}

impl GroupColor {
    const ALL: [Self; 7] = [
        Self::Blue,
        Self::Purple,
        Self::Pink,
        Self::Red,
        Self::Orange,
        Self::Green,
        Self::Teal,
    ];

    fn paint(self) -> Color32 {
        let (r, g, b) = match self {
            Self::Blue => (0xa8, 0xc7, 0xf0),
            Self::Purple => (0xc6, 0xb2, 0xed),
            Self::Pink => (0xef, 0xb5, 0xd3),
            Self::Red => (0xef, 0xaa, 0xa7),
            Self::Orange => (0xf0, 0xc1, 0x9c),
            Self::Green => (0xb0, 0xd4, 0xa3),
            Self::Teal => (0xa0, 0xd5, 0xcc),
        };
        Color32::from_rgb(r, g, b)
    }
}

#[derive(Clone, Debug)]
struct Group {
    id: String,
    name: String,
    color: GroupColor,
    collapsed: bool,
    tabs: Vec<u64>,
}

#[derive(Clone, Debug)]
enum Entry {
    Tab(u64),
    Group(Group),
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Row {
    Tab(u64),
    Group(String),
}

impl Entry {
    fn matches(&self, row: &Row) -> bool {
        match (self, row) {
            (Self::Tab(id), Row::Tab(other)) => id == other,
            (Self::Group(group), Row::Group(id)) => group.id == *id,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Position {
    Before,
    After,
    Inside,
}

#[derive(Clone)]
enum GroupEdit {
    New(Option<u64>),
    Existing(String),
}

struct GroupDialog {
    edit: GroupEdit,
    name: String,
    color: GroupColor,
    focus: bool,
}

struct DropRow {
    key: Row,
    rect: Rect,
    nested: bool,
}

pub struct Sidebar {
    entries: Arc<Vec<Entry>>,
    tab_indices: Option<HashMap<u64, usize>>,
    revision: u64,
    serialized: OnceCell<Value>,
    drag: Option<Row>,
    focus: Option<Row>,
    dialog: Option<GroupDialog>,
    pub show_drag_handles: bool,
    pub collapsed: bool,
}

fn tab_id(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

impl Sidebar {
    pub fn new(value: Value) -> Self {
        let entries = value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| match item["kind"].as_str()? {
                "tab" => Some(Entry::Tab(tab_id(&item["id"])?)),
                "group" => {
                    let group = &item["group"];
                    Some(Entry::Group(Group {
                        id: item["id"].as_str()?.to_owned(),
                        name: group["name"].as_str()?.to_owned(),
                        color: serde_json::from_value(group["color"].clone()).unwrap_or_default(),
                        collapsed: group["collapsed"].as_bool().unwrap_or_default(),
                        tabs: group["tabs"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(tab_id)
                            .collect(),
                    }))
                }
                _ => None,
            })
            .collect();
        Self {
            entries: Arc::new(entries),
            tab_indices: None,
            revision: 0,
            serialized: OnceCell::new(),
            drag: None,
            focus: None,
            dialog: None,
            show_drag_handles: true,
            collapsed: false,
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn entries_mut(&mut self) -> &mut Vec<Entry> {
        self.revision = self.revision.wrapping_add(1);
        self.serialized.take();
        Arc::make_mut(&mut self.entries)
    }

    pub fn value(&self) -> Value {
        self.serialized
            .get_or_init(|| self.serialize_entries())
            .clone()
    }

    fn serialize_entries(&self) -> Value {
        Value::Array(
            self.entries
                .iter()
                .map(|entry| match entry {
                    Entry::Tab(id) => serde_json::json!({"kind": "tab", "id": id.to_string()}),
                    Entry::Group(group) => serde_json::json!({
                        "kind": "group",
                        "id": group.id,
                        "group": {
                            "id": group.id,
                            "name": group.name,
                            "color": group.color,
                            "collapsed": group.collapsed,
                            "tabs": group.tabs.iter().map(u64::to_string).collect::<Vec<_>>(),
                        },
                    }),
                })
                .collect(),
        )
    }

    pub fn sync(&mut self, tabs: &[TabInfo]) {
        if self.tab_indices.as_ref().is_some_and(|indices| {
            indices.len() == tabs.len()
                && tabs
                    .iter()
                    .enumerate()
                    .all(|(i, tab)| indices.get(&tab.id) == Some(&i))
        }) {
            return;
        }
        let live: HashMap<_, _> = tabs
            .iter()
            .enumerate()
            .map(|(i, tab)| (tab.id, i))
            .collect();
        let mut placed = HashSet::new();
        let mut group_ids = HashSet::new();
        let entries = self.entries_mut();
        entries.retain_mut(|entry| match entry {
            Entry::Tab(id) => live.contains_key(id) && placed.insert(*id),
            Entry::Group(group) => {
                if !group_ids.insert(group.id.clone()) {
                    return false;
                }
                group
                    .tabs
                    .retain(|id| live.contains_key(id) && placed.insert(*id));
                true
            }
        });
        entries.extend(
            tabs.iter()
                .filter_map(|tab| placed.insert(tab.id).then_some(Entry::Tab(tab.id))),
        );
        self.tab_indices = Some(live);
    }

    pub fn ordered_ids(&self) -> Vec<u64> {
        self.entries
            .iter()
            .flat_map(|entry| match entry {
                Entry::Tab(id) => std::slice::from_ref(id),
                Entry::Group(group) => group.tabs.as_slice(),
            })
            .copied()
            .collect()
    }

    pub fn color(&self, id: u64) -> Option<Color32> {
        self.container(id).map(|group| group.color.paint())
    }

    pub fn create_group(&mut self) {
        self.new_group(None);
    }

    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn insert_in_group(&mut self, group_id: &str, id: u64) {
        self.remove(&Row::Tab(id));
        if let Some(group) = self.group_mut(group_id) {
            group.tabs.push(id);
            group.collapsed = false;
        } else {
            self.entries_mut().push(Entry::Tab(id));
        }
    }

    fn groups(&self) -> impl Iterator<Item = &Group> {
        self.entries.iter().filter_map(|entry| match entry {
            Entry::Group(group) => Some(group),
            Entry::Tab(_) => None,
        })
    }

    fn group_mut(&mut self, id: &str) -> Option<&mut Group> {
        self.entries_mut().iter_mut().find_map(|entry| match entry {
            Entry::Group(group) if group.id == id => Some(group),
            _ => None,
        })
    }

    fn container(&self, id: u64) -> Option<&Group> {
        self.groups().find(|group| group.tabs.contains(&id))
    }

    fn remove(&mut self, row: &Row) -> Option<Entry> {
        if let Some(index) = self.entries.iter().position(|entry| entry.matches(row)) {
            return Some(self.entries_mut().remove(index));
        }
        if let Row::Tab(id) = row {
            let group_id = self.container(*id)?.id.clone();
            self.group_mut(&group_id)?.tabs.retain(|tab| tab != id);
            return Some(Entry::Tab(*id));
        }
        None
    }

    fn move_row(&mut self, source: &Row, target: &Row, position: Position) {
        if source == target {
            return;
        }
        let target_group = match target {
            Row::Group(id) if position == Position::Inside => {
                if !self.groups().any(|group| group.id == *id) {
                    return;
                }
                Some(id.clone())
            }
            Row::Tab(id) => self.container(*id).map(|group| group.id.clone()),
            _ => None,
        };
        if let Some(group_id) = target_group {
            let Row::Tab(id) = source else {
                return;
            };
            if self.remove(source).is_none() {
                return;
            }
            if let Some(group) = self.group_mut(&group_id) {
                let index = match target {
                    Row::Tab(id) => group
                        .tabs
                        .iter()
                        .position(|tab| tab == id)
                        .map_or(group.tabs.len(), |index| {
                            index + usize::from(position == Position::After)
                        }),
                    Row::Group(_) => group.tabs.len(),
                };
                group.tabs.insert(index, *id);
            }
        } else if self.entries.iter().any(|entry| entry.matches(target))
            && let Some(entry) = self.remove(source)
        {
            let index = self
                .entries
                .iter()
                .position(|entry| entry.matches(target))
                .unwrap_or(self.entries.len());
            self.entries_mut()
                .insert(index + usize::from(position == Position::After), entry);
        }
    }

    fn ungroup(&mut self, id: &str) {
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.matches(&Row::Group(id.to_owned())))
            && let Entry::Group(group) = self.entries_mut().remove(index)
        {
            self.entries_mut()
                .splice(index..index, group.tabs.into_iter().map(Entry::Tab));
        }
    }

    fn new_group(&mut self, tab: Option<u64>) {
        let used: HashSet<_> = self.groups().map(|group| group.color).collect();
        let colors = GroupColor::ALL;
        let start = self.groups().count() % colors.len();
        let color = colors
            .iter()
            .cycle()
            .skip(start)
            .take(colors.len())
            .find(|color| !used.contains(color))
            .copied()
            .unwrap_or(colors[start]);
        self.dialog = Some(GroupDialog {
            edit: GroupEdit::New(tab),
            name: String::new(),
            color,
            focus: true,
        });
    }

    fn edit_group(&mut self, group: &Group) {
        self.dialog = Some(GroupDialog {
            edit: GroupEdit::Existing(group.id.clone()),
            name: group.name.clone(),
            color: group.color,
            focus: true,
        });
    }

    fn commit_group(&mut self, dialog: GroupDialog) {
        let name = dialog.name.trim().to_owned();
        match dialog.edit {
            GroupEdit::Existing(id) => {
                if let Some(group) = self.group_mut(&id) {
                    group.name = name;
                    group.color = dialog.color;
                }
            }
            GroupEdit::New(tab) => {
                let id = (1..)
                    .map(|n| format!("native-group-{n}"))
                    .find(|id| self.groups().all(|group| &group.id != id))
                    .expect("a group identifier is available");
                let index = tab
                    .and_then(|tab| {
                        let root = self
                            .container(tab)
                            .map_or(Row::Tab(tab), |group| Row::Group(group.id.clone()));
                        self.entries.iter().position(|entry| entry.matches(&root))
                    })
                    .map_or(self.entries.len(), |index| index + 1);
                self.entries_mut().insert(
                    index,
                    Entry::Group(Group {
                        id: id.clone(),
                        name,
                        color: dialog.color,
                        collapsed: false,
                        tabs: Vec::new(),
                    }),
                );
                if let Some(tab) = tab {
                    self.move_row(&Row::Tab(tab), &Row::Group(id), Position::Inside);
                }
            }
        }
    }

    pub fn show_dialog(&mut self, ctx: &egui::Context) {
        use crate::dialogs;

        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let original = match &dialog.edit {
            GroupEdit::Existing(id) => self.groups().find(|group| group.id == *id),
            GroupEdit::New(_) => None,
        };
        let id = if original.is_some() {
            "edit group dialog"
        } else {
            "new group dialog"
        };
        let modal = dialogs::modal(ctx, id).show(ctx, |ui| {
            dialogs::width(ui, 430.);
            let editing = original.is_some();
            let close = dialogs::header(ui, if editing { "Edit Group" } else { "New Group" });
            let name = ui
                .horizontal(|ui| {
                    let width = ui.available_width() - 58. - ui.spacing().item_spacing.x;
                    let name = dialogs::text_field(
                        ui,
                        &mut dialog.name,
                        "Group name",
                        "Group name",
                        width,
                        &mut dialog.focus,
                        false,
                    );
                    group_color_control(ui, &mut dialog.color);
                    name
                })
                .inner;
            ui.add_space(14.);
            let trimmed = dialog.name.trim();
            let can_submit = !trimmed.is_empty()
                && original
                    .is_none_or(|group| group.name != trimmed || group.color != dialog.color);
            dialogs::actions(ui, |ui| {
                let submit = dialogs::primary(
                    ui,
                    if editing { "Save" } else { "Create" },
                    can_submit,
                    false,
                ) || (can_submit && dialogs::submitted(ui, &name));
                let cancel = dialogs::outline(ui, "Cancel") || close;
                (submit, cancel)
            })
            .inner
        });
        let (submit, cancel) = modal.inner;
        if submit {
            self.commit_group(dialog);
        } else if !cancel && !modal.should_close() {
            self.dialog = Some(dialog);
        }
    }

    fn row_id(row: &Row) -> egui::Id {
        match row {
            Row::Tab(id) => egui::Id::new(("file tab", id)),
            Row::Group(id) => egui::Id::new(("file group", id)),
        }
    }
    pub fn has_focus(&self, ctx: &egui::Context) -> bool {
        let Some(id) = ctx.memory(|m| m.focused()) else {
            return false;
        };
        self.entries.iter().any(|entry| match entry {
            Entry::Tab(t) => Self::row_id(&Row::Tab(*t)) == id,
            Entry::Group(g) => {
                Self::row_id(&Row::Group(g.id.clone())) == id
                    || g.tabs.iter().any(|t| Self::row_id(&Row::Tab(*t)) == id)
            }
        })
    }
    pub fn focus_active(&mut self, id: u64) {
        let row = self
            .groups()
            .find(|g| g.collapsed && g.tabs.contains(&id))
            .map_or(Row::Tab(id), |g| Row::Group(g.id.clone()));
        self.focus = Some(row);
    }
    fn keyboard(&mut self, ui: &Ui, rows: &[DropRow]) {
        let focused = ui.memory(|m| m.focused());
        if let Some(i) = rows
            .iter()
            .position(|r| Some(Self::row_id(&r.key)) == focused)
        {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    Self::row_id(&rows[i].key),
                    egui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
            let alt = |key| ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, key));
            let up = alt(egui::Key::ArrowUp);
            if up || alt(egui::Key::ArrowDown) {
                let source = &rows[i].key;
                let allowed = |row: &&DropRow| !matches!(source, Row::Group(_)) || !row.nested;
                let target = if up {
                    rows[..i].iter().rev().find(allowed)
                } else {
                    rows[i + 1..].iter().find(allowed)
                };
                if let Some(target) = target {
                    self.move_row(
                        source,
                        &target.key,
                        if up {
                            Position::Before
                        } else {
                            Position::After
                        },
                    );
                    self.focus = Some(source.clone());
                }
                return;
            }
            let key = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
            if key(egui::Key::ArrowDown) {
                self.focus = Some(rows[(i + 1) % rows.len()].key.clone())
            }
            if key(egui::Key::ArrowUp) {
                self.focus = Some(rows[(i + rows.len() - 1) % rows.len()].key.clone())
            }
            if let Row::Group(id) = &rows[i].key
                && let Some(collapsed) = if key(egui::Key::ArrowLeft) {
                    Some(true)
                } else if key(egui::Key::ArrowRight) {
                    Some(false)
                } else {
                    None
                }
                && let Some(g) = self.group_mut(id)
            {
                g.collapsed = collapsed;
            }
        }
        if let Some(target) = self.focus.take()
            && let Some(row) = rows.iter().find(|r| r.key == target)
        {
            ui.memory_mut(|m| m.request_focus(Self::row_id(&target)));
            ui.scroll_to_rect(row.rect, None);
            ui.ctx().request_repaint();
        }
    }
    pub fn show(&mut self, ui: &mut Ui, tabs: &[TabInfo], selected: u64) -> Option<Action> {
        if !self.show_drag_handles || self.collapsed {
            self.drag = None;
        }
        let mut action = None;
        let toggle_collapse = if self.collapsed {
            sidebar_button(ui, Icon::Expand, "Expand Sidebar", ui.available_width()).clicked()
        } else {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Files")
                        .size(12.0)
                        .color(appearance::ink(ui)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let toggle = icon_button(ui, Icon::Collapse, "Collapse Sidebar").clicked();
                    if icon_button(ui, Icon::FolderPlus, "New Group").clicked() {
                        self.create_group();
                    }
                    toggle
                })
                .inner
            })
            .inner
        };
        ui.add_space(2.0);

        let entries = self.entries.clone();
        let controls_height = if self.collapsed { 100.0 } else { 72.0 };
        ui.scope(|ui| {
            ui.spacing_mut().scroll = egui::style::ScrollStyle::thin();
            egui::ScrollArea::vertical()
                .id_salt("file sidebar")
                .auto_shrink([false, true])
                .max_height((ui.available_height() - controls_height).max(0.0))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let mut rows = Vec::new();
                    for entry in entries.iter() {
                        match entry {
                            Entry::Tab(id) => {
                                if let Some(tab) = self
                                    .tab_indices
                                    .as_ref()
                                    .and_then(|m| m.get(id))
                                    .and_then(|&i| tabs.get(i))
                                {
                                    rows.push(self.tab_row(ui, tab, None, selected, &mut action));
                                }
                            }
                            Entry::Group(group) => {
                                rows.push(self.group_row(ui, group, selected, &mut action));
                                if !group.collapsed {
                                    for id in &group.tabs {
                                        if let Some(tab) = self
                                            .tab_indices
                                            .as_ref()
                                            .and_then(|m| m.get(id))
                                            .and_then(|&i| tabs.get(i))
                                        {
                                            rows.push(self.tab_row(
                                                ui,
                                                tab,
                                                Some(group),
                                                selected,
                                                &mut action,
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    self.keyboard(ui, &rows);
                    self.finish_drag(ui, &rows);
                });
        });

        ui.add_space(9.0);
        if let Some(button_action) = file_buttons(ui, self.collapsed) {
            action = Some(button_action);
        }

        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let theme = if ui.visuals().dark_mode {
                Icon::Sun
            } else {
                Icon::Moon
            };
            if icon_button(ui, theme, "Toggle Theme").clicked() {
                action = Some(Action::ToggleTheme);
            }
        });
        if toggle_collapse {
            self.collapsed = !self.collapsed;
            ui.ctx().request_repaint();
        }
        action
    }

    fn tab_row(
        &mut self,
        ui: &mut Ui,
        tab: &TabInfo,
        group: Option<&Group>,
        selected: u64,
        action: &mut Option<Action>,
    ) -> DropRow {
        let active = tab.id == selected;
        let key = Row::Tab(tab.id);
        let rect = row_rect(ui, group.is_some() && !self.collapsed);
        let has_grip = self.show_drag_handles && !self.collapsed;
        let grip_width = if has_grip { 16.0 } else { 0.0 };
        let grip_rect = Rect::from_min_max(rect.min, pos2(rect.left() + grip_width, rect.bottom()));
        let close_rect =
            Rect::from_center_size(pos2(rect.right() - 11.0, rect.center().y), vec2(16.0, 18.0));
        let main_rect = Rect::from_min_max(pos2(grip_rect.right(), rect.top()), rect.max);
        let id = Self::row_id(&key);
        let response = ui.interact(main_rect, id, Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                active,
                format!("{}, {}", tab.name, tab.state),
            )
        });
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_role(egui::accesskit::Role::Tab);
            node.set_selected(active);
        });
        let hover = ui.rect_contains_pointer(rect);
        let focused = response.has_focus();
        let close_id = id.with("close");
        let show_close =
            !self.collapsed && (hover || focused || ui.memory(|memory| memory.has_focus(close_id)));
        let close = show_close.then(|| ui.interact(close_rect, close_id, Sense::click()));
        row_background(ui, rect, active, hover, focused);
        let foreground = appearance::ink(ui);
        let center = if self.collapsed {
            rect.center()
        } else {
            pos2(main_rect.left() + 12.0, rect.center().y)
        };
        let color = group.map(|group| group.color.paint());
        let extension = tab.name.rsplit_once('.').map(|(_, ext)| ext);
        let icon = match extension {
            Some(ext) if ext.eq_ignore_ascii_case("json") => Icon::Json,
            Some(ext) if ext.eq_ignore_ascii_case("xml") => Icon::Xml,
            _ => Icon::File,
        };
        paint_icon(
            ui,
            icon,
            center,
            color.unwrap_or(foreground),
            color.is_some(),
        );
        if !self.collapsed {
            row_label(
                ui,
                &tab.name,
                center.x + 13.0,
                rect.center().y,
                close_rect.left() - 3.0,
            );
        }
        if has_grip {
            self.drag_handle(ui, key.clone(), grip_rect, id.with("drag"), hover);
        }
        if let Some(close) = close {
            close.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    true,
                    format!("Close {}", tab.name),
                )
            });
            if close.has_focus() {
                ui.painter().rect_stroke(
                    close_rect,
                    4.,
                    Stroke::new(1.5_f32, highlight_color(ui)),
                    egui::StrokeKind::Inside,
                );
            }
            crate::menus::context_menu(ui, &close, crate::menus::CONTEXT_WIDTH, |ui| {
                self.tab_menu(ui, tab, group, active, action);
            });
            let color = if close.hovered() {
                ui.visuals().error_fg_color
            } else {
                appearance::muted(ui)
            };
            paint_icon(ui, Icon::Close, close_rect.center(), color, false);
            if close.on_hover_text(format!("Close {}", tab.name)).clicked() {
                *action = Some(Action::Close(tab.id));
            }
        } else if matches!(tab.state, "New" | "Edited" | "Unavailable") {
            let indicator = if self.collapsed {
                pos2(rect.right() - 5.0, rect.top() + 5.0)
            } else {
                close_rect.center()
            };
            ui.painter()
                .circle_filled(indicator, 3.3, appearance::state_color(ui, tab.state));
        }
        if response.clicked() {
            if response.has_focus() {
                ui.input_mut(|input| {
                    input.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
                    input.consume_key(egui::Modifiers::NONE, egui::Key::Space);
                });
            }
            *action = Some(Action::Select(tab.id));
        }
        if response.middle_clicked() {
            *action = Some(Action::Close(tab.id));
        }
        crate::menus::context_menu(ui, &response, crate::menus::CONTEXT_WIDTH, |ui| {
            self.tab_menu(ui, tab, group, active, action);
        });
        row_tooltip(ui, &response, rect, |ui| {
            ui.label(
                egui::RichText::new(&tab.name)
                    .monospace()
                    .size(12.0)
                    .color(appearance::ink(ui)),
            );
            if let Some(path) = &tab.path {
                ui.label(
                    egui::RichText::new(path.to_string_lossy())
                        .monospace()
                        .size(12.0)
                        .color(appearance::muted(ui)),
                );
            }
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(vec2(8.0, 12.0), Sense::hover());
                ui.painter().circle_filled(
                    dot.center(),
                    3.2,
                    appearance::state_color(ui, tab.state),
                );
                ui.label(
                    egui::RichText::new(tab.state)
                        .size(12.0)
                        .color(appearance::ink(ui)),
                );
            });
        });
        DropRow {
            key,
            rect,
            nested: group.is_some(),
        }
    }

    fn tab_menu(
        &mut self,
        ui: &mut Ui,
        tab: &TabInfo,
        group: Option<&Group>,
        active: bool,
        action: &mut Option<Action>,
    ) {
        use crate::menus::{folder_item, heading, item, separator, submenu};

        heading(ui, &tab.name);
        let has_path = tab.path.is_some();
        for (icon, name, key, command) in [
            ("save", "Save", "Ctrl + S", Action::Save(tab.id)),
            (
                "save-as",
                "Save As…",
                "Ctrl + Shift + S",
                Action::SaveAs(tab.id),
            ),
        ] {
            if item(ui, icon, name, key, true) {
                *action = Some(command);
            }
        }
        separator(ui);
        submenu(ui, "folder", "Move to Group", |ui| {
            if item(ui, "folder-plus", "New Group…", "", true) {
                self.new_group(Some(tab.id));
            }
            let destinations: Vec<_> = self
                .groups()
                .filter(|destination| group.is_none_or(|source| source.id != destination.id))
                .map(|group| (group.id.clone(), group.name.clone(), group.color))
                .collect();
            for (id, name, color) in destinations {
                if folder_item(ui, &name, menu_group_color(ui, color)) {
                    self.move_row(&Row::Tab(tab.id), &Row::Group(id), Position::Inside);
                }
            }
        });
        if let Some(group) = group
            && item(ui, "folder-minus", "Remove from Group", "", true)
        {
            self.move_row(
                &Row::Tab(tab.id),
                &Row::Group(group.id.clone()),
                Position::After,
            );
        }
        separator(ui);
        for (icon, name, enabled, command) in [
            (
                "rename",
                if has_path {
                    "Rename File…"
                } else {
                    "Rename Tab…"
                },
                true,
                Action::Rename(tab.id),
            ),
            ("reload", "Reload", has_path, Action::Reload(tab.id)),
            ("duplicate", "Duplicate", true, Action::Duplicate(tab.id)),
        ] {
            if item(ui, icon, name, "", enabled) {
                *action = Some(command);
            }
        }
        separator(ui);
        for (name, command) in [
            ("Copy Path", Action::CopyPath(tab.id)),
            ("Copy File Name", Action::CopyName(tab.id)),
        ] {
            if item(ui, "copy", name, "", has_path) {
                *action = Some(command);
            }
        }
        separator(ui);
        if item(
            ui,
            "close",
            "Close",
            if active { "Ctrl + W" } else { "" },
            true,
        ) {
            *action = Some(Action::Close(tab.id));
        }
    }

    fn group_row(
        &mut self,
        ui: &mut Ui,
        group: &Group,
        selected: u64,
        action: &mut Option<Action>,
    ) -> DropRow {
        let key = Row::Group(group.id.clone());
        let rect = row_rect(ui, false);
        let has_grip = self.show_drag_handles && !self.collapsed;
        let grip_width = if has_grip { 16.0 } else { 0.0 };
        let handle = Rect::from_min_max(rect.min, pos2(rect.left() + grip_width, rect.bottom()));
        let main = Rect::from_min_max(pos2(handle.right(), rect.top()), rect.max);
        let id = Self::row_id(&key);
        let response = ui.interact(main, id, Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::CollapsingHeader,
                true,
                !group.collapsed,
                &group.name,
            )
        });
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_expanded(!group.collapsed);
            node.set_description(format!("{} files", group.tabs.len()));
        });
        let hover = ui.rect_contains_pointer(rect);
        row_background(
            ui,
            rect,
            group.collapsed && group.tabs.contains(&selected),
            hover,
            response.has_focus(),
        );
        let center = if self.collapsed {
            rect.center()
        } else {
            pos2(main.left() + 11.0, rect.center().y)
        };
        paint_icon(ui, Icon::Folder, center, group.color.paint(), true);
        if !self.collapsed {
            let right = pos2(rect.right() - 12.0, rect.center().y);
            paint_icon(
                ui,
                if group.collapsed {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronDown
                },
                right,
                appearance::muted(ui),
                false,
            );
            row_label(
                ui,
                &group.name,
                center.x + 12.0,
                rect.center().y,
                right.x - 8.0,
            );
        }
        if has_grip {
            self.drag_handle(ui, key.clone(), handle, id.with("drag"), hover);
        }
        if response.clicked()
            && let Some(group) = self.group_mut(&group.id)
        {
            group.collapsed = !group.collapsed;
        }
        use crate::menus::{CONTEXT_WIDTH, context_menu, item, separator};
        context_menu(ui, &response, CONTEXT_WIDTH, |ui| {
            if item(ui, "plus", "New File", "", true) {
                *action = Some(Action::NewInGroup(group.id.clone()));
            }
            separator(ui);
            if item(ui, "folder-edit", "Edit Group…", "", true) {
                self.edit_group(group);
            }
            if item(ui, "folder-minus", "Ungroup Tabs", "", true) {
                self.ungroup(&group.id);
            }
        });
        let count = group.tabs.len();
        row_tooltip(ui, &response, rect, |ui| {
            ui.horizontal(|ui| {
                let (folder, _) = ui.allocate_exact_size(vec2(15.0, 14.0), Sense::hover());
                paint_icon(ui, Icon::Folder, folder.center(), group.color.paint(), true);
                ui.label(
                    egui::RichText::new(&group.name)
                        .monospace()
                        .size(12.0)
                        .color(appearance::ink(ui)),
                );
            });
            ui.label(
                egui::RichText::new(format!(
                    "{count} {}",
                    if count == 1 { "tab" } else { "tabs" }
                ))
                .size(12.0)
                .color(appearance::muted(ui)),
            );
        });
        DropRow {
            key,
            rect,
            nested: false,
        }
    }

    fn drag_handle(&mut self, ui: &Ui, key: Row, rect: Rect, id: egui::Id, row_hovered: bool) {
        let response = ui.interact(rect, id, Sense::drag());
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_role(egui::accesskit::Role::GenericContainer)
        });
        if response.drag_started() {
            self.drag = Some(key.clone());
        }
        let active = self.drag.as_ref() == Some(&key);
        let color = if row_hovered || active {
            appearance::ink(ui)
        } else {
            appearance::muted(ui)
        };
        paint_icon(ui, Icon::Grip, rect.center(), color, false);
        response
            .on_hover_cursor(egui::CursorIcon::Grab)
            .on_hover_text("Drag to move, or use Alt+Up / Down in the file list");
    }

    fn finish_drag(&mut self, ui: &Ui, rows: &[DropRow]) {
        let Some(source) = self.drag.clone() else {
            return;
        };
        let (pointer, down, released, escape) = ui.input(|input| {
            (
                input.pointer.interact_pos(),
                input.pointer.primary_down(),
                input.pointer.button_released(egui::PointerButton::Primary),
                input.key_pressed(egui::Key::Escape),
            )
        });
        if escape || (!down && !released) {
            self.drag = None;
            return;
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        let clip = ui.clip_rect();
        if let Some(pointer) = pointer.filter(|point| clip.contains(*point)) {
            let edge = 18.0;
            if down && pointer.y < clip.top() + edge {
                ui.scroll_with_delta(vec2(0.0, 11.0));
                ui.ctx().request_repaint();
            } else if down && pointer.y > clip.bottom() - edge {
                ui.scroll_with_delta(vec2(0.0, -11.0));
                ui.ctx().request_repaint();
            }

            if let Some(row) = rows.iter().find(|row| {
                row.rect.contains(pointer)
                    && row.key != source
                    && !(matches!(source, Row::Group(_)) && row.nested)
            }) {
                let fraction = (pointer.y - row.rect.top()) / row.rect.height();
                let inside = matches!((&source, &row.key), (Row::Tab(_), Row::Group(_)))
                    && (0.25..0.75).contains(&fraction);
                let position = if inside {
                    Position::Inside
                } else if fraction < 0.5 {
                    Position::Before
                } else {
                    Position::After
                };
                let stroke = Stroke::new(1.5_f32, highlight_color(ui));
                match position {
                    Position::Inside => {
                        ui.painter()
                            .rect_stroke(row.rect, 5.0, stroke, egui::StrokeKind::Inside);
                    }
                    Position::Before | Position::After => {
                        let y = if position == Position::Before {
                            row.rect.top()
                        } else {
                            row.rect.bottom()
                        };
                        ui.painter().hline(row.rect.x_range(), y, stroke);
                    }
                }
                if released {
                    self.move_row(&source, &row.key, position);
                }
            }
        }
        if released {
            self.drag = None;
        }
    }
}

fn group_color_control(ui: &mut Ui, current: &mut GroupColor) {
    let trigger = group_swatch_button(ui, *current, false, true);
    let frame = egui::Frame::popup(ui.style())
        .fill(crate::appearance::panel(ui))
        .stroke(Stroke::new(1_f32, crate::appearance::border(ui)))
        .corner_radius(7)
        .inner_margin(7);
    egui::Popup::from_toggle_button_response(&trigger)
        .align(egui::RectAlign::BOTTOM_END)
        .gap(5.)
        .frame(frame)
        .show(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.horizontal(|ui| {
                for color in GroupColor::ALL {
                    if group_swatch_button(ui, color, color == *current, false).clicked() {
                        *current = color;
                        ui.close();
                    }
                }
            });
        });
}

fn group_swatch_button(ui: &mut Ui, color: GroupColor, selected: bool, trigger: bool) -> Response {
    use crate::appearance;

    let size = if trigger {
        vec2(58., 34.)
    } else {
        vec2(28., 28.)
    };
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, 5., ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let border = if response.has_focus() || selected {
        Some(appearance::focus(ui))
    } else {
        trigger.then(|| appearance::border(ui))
    };
    if let Some(border) = border {
        ui.painter().rect_stroke(
            rect,
            5.,
            Stroke::new(1_f32, border),
            egui::StrokeKind::Inside,
        );
    }
    let center = rect.center();
    let swatch = Rect::from_center_size(
        if trigger {
            center - vec2(10., 0.)
        } else {
            center
        },
        vec2(16., 16.),
    );
    ui.painter().rect_filled(swatch, 3., color.paint());
    ui.painter().rect_stroke(
        swatch,
        3.,
        Stroke::new(1_f32, Color32::from_black_alpha(38)),
        egui::StrokeKind::Inside,
    );
    if trigger {
        appearance::icon(
            ui,
            center + vec2(11., 0.),
            "chevron-down",
            appearance::muted(ui),
        );
    }
    let label = if trigger {
        format!("Group color: {color:?}")
    } else {
        format!("{color:?}")
    };
    response.widget_info(|| {
        if trigger {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label)
        } else {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &label)
        }
    });
    response.on_hover_text(label)
}

fn row_tooltip(ui: &Ui, response: &Response, rect: Rect, content: impl FnOnce(&mut Ui)) {
    let mut tooltip = egui::Tooltip::for_enabled(response);
    let viewport_width = ui.ctx().screen_rect().right() - rect.right() - 24.0;
    tooltip.popup = tooltip
        .popup
        .anchor(rect)
        .align(egui::emath::RectAlign::RIGHT)
        .align_alternatives(&[
            egui::emath::RectAlign::RIGHT_START,
            egui::emath::RectAlign::RIGHT_END,
        ])
        .gap(10.0)
        .width(viewport_width.clamp(100.0, 360.0))
        .frame(
            egui::Frame::new()
                .fill(appearance::surface(ui))
                .stroke(Stroke::new(1.0_f32, appearance::border(ui)))
                .inner_margin(10)
                .corner_radius(7.0)
                .shadow(egui::epaint::Shadow {
                    offset: [0, 3],
                    blur: 12,
                    spread: 0,
                    color: Color32::from_black_alpha(65),
                }),
        );
    tooltip.show(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        ui.set_max_width(viewport_width.clamp(100.0, 360.0));
        content(ui);
    });
}

fn file_buttons(ui: &mut Ui, collapsed: bool) -> Option<Action> {
    let (_, rect) = ui.allocate_space(vec2(
        ui.available_width(),
        if collapsed { 56.0 } else { 28.0 },
    ));
    let (first, second) = if collapsed {
        (
            Rect::from_min_max(rect.min, pos2(rect.right(), rect.center().y)),
            Rect::from_min_max(pos2(rect.left(), rect.center().y), rect.max),
        )
    } else {
        (
            Rect::from_min_max(rect.min, pos2(rect.center().x, rect.bottom())),
            Rect::from_min_max(pos2(rect.center().x, rect.top()), rect.max),
        )
    };
    let stroke = Stroke::new(1.0_f32, appearance::border(ui));
    ui.painter().rect(
        rect,
        6.0,
        appearance::surface(ui),
        stroke,
        egui::StrokeKind::Inside,
    );

    let mut action = None;
    for (segment, icon, label, activate) in [
        (first, Icon::Plus, "New Tab", Action::New),
        (second, Icon::File, "Open File", Action::Open),
    ] {
        let response = ui.interact(segment, ui.id().with(label), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        if response.hovered() || response.is_pointer_button_down_on() {
            ui.painter().with_clip_rect(segment).rect_filled(
                rect.shrink(1.0),
                5.0,
                ui.visuals().widgets.hovered.weak_bg_fill,
            );
        }
        let foreground = appearance::ink(ui);
        let center = segment.center();
        if collapsed {
            paint_icon(ui, icon, center, foreground, false);
        } else {
            let galley = ui.painter().layout_no_wrap(
                label.to_owned(),
                egui::FontId::proportional(12.0),
                foreground,
            );
            let left = center.x - (galley.size().x + 18.0) / 2.0;
            paint_icon(ui, icon, pos2(left + 6.0, center.y), foreground, false);
            let top = center.y - galley.size().y / 2.0;
            ui.painter()
                .galley(pos2(left + 18.0, top), galley, foreground);
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                segment.shrink(2.0),
                3.0,
                Stroke::new(1.5_f32, highlight_color(ui)),
                egui::StrokeKind::Inside,
            );
        }
        if response.on_hover_text(label).clicked() {
            action = Some(activate);
        }
    }
    if collapsed {
        ui.painter().hline(rect.x_range(), rect.center().y, stroke);
    } else {
        ui.painter().vline(rect.center().x, rect.y_range(), stroke);
    }
    action
}

fn row_rect(ui: &mut Ui, nested: bool) -> Rect {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 34.0));
    let indent = if nested { 6.0 } else { 0.0 };
    Rect::from_min_max(rect.min + vec2(indent, 0.0), rect.max)
}

fn highlight_color(ui: &Ui) -> Color32 {
    appearance::focus(ui)
}

fn row_background(ui: &Ui, rect: Rect, selected: bool, hover: bool, focused: bool) {
    if selected {
        ui.painter().rect(
            rect,
            5.0,
            ui.visuals().widgets.active.weak_bg_fill,
            Stroke::new(1.0_f32, appearance::border(ui)),
            egui::StrokeKind::Inside,
        );
    } else if hover {
        ui.painter()
            .rect_filled(rect, 5.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    if focused {
        ui.painter().rect_stroke(
            rect,
            5.0,
            Stroke::new(1.5_f32, highlight_color(ui)),
            egui::StrokeKind::Inside,
        );
    }
}

fn row_label(ui: &Ui, label: &str, x: f32, y: f32, max_x: f32) {
    let mut job = egui::text::LayoutJob::simple(
        label.to_owned(),
        egui::FontId::proportional(12.0),
        appearance::ink(ui),
        (max_x - x).max(0.0),
    );
    job.wrap.max_rows = 1;
    job.break_on_newline = false;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(x, y - galley.size().y / 2.0),
        galley,
        appearance::ink(ui),
    );
}

fn menu_group_color(ui: &Ui, color: GroupColor) -> Color32 {
    if ui.visuals().dark_mode {
        color.paint()
    } else {
        let [r, g, b, _] = color.paint().gamma_multiply(0.55).to_array();
        Color32::from_rgb(r, g, b)
    }
}

#[derive(Clone, Copy)]
enum Icon {
    Close,
    File,
    Json,
    Xml,
    Folder,
    FolderPlus,
    ChevronRight,
    ChevronDown,
    Collapse,
    Expand,
    Grip,
    Plus,
    Sun,
    Moon,
}

fn icon_button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let width = if matches!(icon, Icon::Collapse) {
        32.0
    } else {
        24.0
    };
    sidebar_button(ui, icon, label, width)
}

fn sidebar_button(ui: &mut Ui, icon: Icon, label: &str, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let visuals = ui.style().interact(&response);
    let fill = if response.hovered() || response.is_pointer_button_down_on() {
        visuals.weak_bg_fill
    } else {
        appearance::surface(ui)
    };
    let stroke = if response.has_focus() {
        Stroke::new(1.5_f32, highlight_color(ui))
    } else {
        Stroke::new(1.0_f32, appearance::border(ui))
    };
    ui.painter()
        .rect(rect, 5.0, fill, stroke, egui::StrokeKind::Inside);
    paint_icon(ui, icon, rect.center(), appearance::ink(ui), false);
    response.on_hover_text(label)
}

fn paint_icon(ui: &Ui, icon: Icon, center: Pos2, color: Color32, filled: bool) {
    let shared = match icon {
        Icon::Close => Some("x"),
        Icon::File if !filled => Some("file"),
        Icon::FolderPlus => Some("folder-plus"),
        Icon::ChevronRight => Some("chevron-right"),
        Icon::ChevronDown => Some("chevron-down"),
        Icon::Collapse => Some("chevrons-left"),
        Icon::Expand => Some("chevrons-right"),
        Icon::Grip => Some("grip"),
        Icon::Plus => Some("plus"),
        Icon::Sun => Some("sun"),
        Icon::Moon => Some("moon"),
        _ => None,
    };
    if let Some(name) = shared {
        appearance::icon(ui, center, name, color);
        return;
    }
    let painter = ui.painter();
    let point = |x, y| center + vec2(x, y);
    let stroke = Stroke::new(1.15_f32, color);
    let path = |points: &[(f32, f32)]| points.iter().map(|&(x, y)| point(x, y)).collect();
    match icon {
        Icon::File | Icon::Json | Icon::Xml => {
            let outline = path(&[
                (-5.0, -7.0),
                (1.0, -7.0),
                (5.0, -3.0),
                (5.0, 7.0),
                (-5.0, 7.0),
            ]);
            let fold = if filled { appearance::panel(ui) } else { color };
            painter.add(egui::Shape::convex_polygon(
                outline,
                if filled { color } else { Color32::TRANSPARENT },
                stroke,
            ));
            let fold_stroke = Stroke::new(1.0_f32, fold);
            painter.add(egui::Shape::line(
                path(&[(0.8, -6.5), (0.8, -3.0), (4.8, -3.0)]),
                fold_stroke,
            ));
            if matches!(icon, Icon::Json) {
                for side in [-1.0, 1.0] {
                    painter.add(egui::Shape::line(
                        path(&[
                            (2.5 * side, -0.3),
                            (1.8 * side, 0.1),
                            (1.8 * side, 1.5),
                            (1.0 * side, 2.1),
                            (1.8 * side, 2.7),
                            (1.8 * side, 4.2),
                            (2.5 * side, 4.6),
                        ]),
                        fold_stroke,
                    ));
                }
            } else if matches!(icon, Icon::Xml) {
                for side in [-1.0, 1.0] {
                    painter.add(egui::Shape::line(
                        path(&[(1.8 * side, 0.6), (3.2 * side, 2.2), (1.8 * side, 3.8)]),
                        fold_stroke,
                    ));
                }
            }
        }
        Icon::Folder => {
            let outline = path(&[
                (-7.0, -5.0),
                (-2.0, -5.0),
                (0.0, -3.3),
                (7.0, -3.3),
                (7.0, 5.5),
                (-7.0, 5.5),
            ]);
            painter.add(egui::Shape::convex_polygon(
                outline,
                if filled { color } else { Color32::TRANSPARENT },
                stroke,
            ));
        }
        _ => unreachable!("shared sidebar icon was handled above"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: u64) -> TabInfo {
        TabInfo {
            id,
            name: format!("note-{id}.txt"),
            path: None,
            state: "New",
        }
    }

    fn group(id: &str) -> Row {
        Row::Group(id.to_owned())
    }

    #[test]
    fn sidebar_reuses_layout_until_order_or_groups_change() {
        let mut sidebar = Sidebar::new(Value::Null);
        let tabs = [tab(1), tab(2)];
        sidebar.sync(&tabs);
        let first = sidebar.value();
        let revision = sidebar.revision();
        sidebar.sync(&tabs);
        assert_eq!(revision, sidebar.revision());
        assert!(sidebar.serialized.get().is_some());
        sidebar.move_row(&Row::Tab(2), &Row::Tab(1), Position::Before);
        assert!(sidebar.serialized.get().is_none());
        assert_ne!(sidebar.value(), first);
        sidebar.sync(&tabs);
        assert_eq!(sidebar.ordered_ids(), [2, 1]);
        sidebar.sync(&tabs[..1]);
        assert_eq!(sidebar.ordered_ids(), [1]);
    }

    #[test]
    fn legacy_order_round_trips_and_syncs_missing_or_repeated_tabs() {
        let legacy = serde_json::json!([
            {"kind": "tab", "id": "2"},
            {"kind": "group", "id": "legacy", "group": {
                "id": "legacy", "name": "Notes", "color": "Teal",
                "collapsed": true, "tabs": ["3", "2", "42"]
            }},
            {"kind": "tab", "id": "bogus"},
            {"kind": "tab", "id": "3"},
        ]);
        let mut sidebar = Sidebar::new(legacy);
        sidebar.sync(&[tab(1), tab(2), tab(3)]);
        assert_eq!(sidebar.ordered_ids(), [2, 3, 1]);
        assert_eq!(sidebar.color(3), Some(GroupColor::Teal.paint()));
        let value = sidebar.value();
        assert_eq!(value[1]["group"]["tabs"], serde_json::json!(["3"]));
        assert_eq!(value[1]["group"]["collapsed"], true);
        assert_eq!(Sidebar::new(value).ordered_ids(), [2, 3, 1]);
    }

    #[test]
    fn tabs_move_into_within_and_out_of_groups() {
        let mut sidebar = Sidebar::new(serde_json::json!([
            {"kind": "tab", "id": "1"},
            {"kind": "group", "id": "group", "group": {
                "name": "Notes", "color": "Blue", "collapsed": false, "tabs": ["2", "3"]
            }},
            {"kind": "tab", "id": "4"},
        ]));
        sidebar.move_row(&Row::Tab(1), &group("group"), Position::Inside);
        assert_eq!(sidebar.ordered_ids(), [2, 3, 1, 4]);
        sidebar.move_row(&Row::Tab(1), &Row::Tab(2), Position::Before);
        assert_eq!(sidebar.ordered_ids(), [1, 2, 3, 4]);
        sidebar.move_row(&Row::Tab(2), &group("group"), Position::After);
        assert_eq!(sidebar.ordered_ids(), [1, 3, 2, 4]);
        assert_eq!(sidebar.color(2), None);
        sidebar.move_row(&group("group"), &Row::Tab(4), Position::After);
        assert_eq!(sidebar.ordered_ids(), [2, 4, 1, 3]);
        sidebar.ungroup("group");
        assert_eq!(sidebar.ordered_ids(), [2, 4, 1, 3]);
        assert_eq!(sidebar.color(1), None);
    }

    #[test]
    fn invalid_and_recursive_drops_preserve_layout() {
        let mut sidebar = Sidebar::new(serde_json::json!([
            {"kind": "tab", "id": "1"},
            {"kind": "group", "id": "group", "group": {
                "name": "Notes", "color": "Blue", "collapsed": false, "tabs": ["2"]
            }},
        ]));
        let old = sidebar.value();
        sidebar.move_row(&group("group"), &Row::Tab(2), Position::Before);
        sidebar.move_row(&Row::Tab(1), &group("invalid"), Position::Inside);
        sidebar.move_row(&Row::Tab(1), &Row::Tab(1), Position::Before);
        assert_eq!(sidebar.value(), old);
    }

    #[test]
    fn creates_a_group_from_a_tab_and_adds_new_file_to_it() {
        let mut sidebar = Sidebar::new(Value::Null);
        sidebar.sync(&[tab(1), tab(2)]);
        sidebar.commit_group(GroupDialog {
            edit: GroupEdit::New(Some(1)),
            name: " Notes ".to_owned(),
            color: GroupColor::Pink,
            focus: false,
        });
        let group_id = sidebar.groups().next().unwrap().id.clone();
        assert_eq!(sidebar.groups().next().unwrap().name, "Notes");
        assert_eq!(sidebar.ordered_ids(), [1, 2]);
        sidebar.insert_in_group(&group_id, 3);
        sidebar.sync(&[tab(1), tab(2), tab(3)]);
        assert_eq!(sidebar.ordered_ids(), [1, 3, 2]);
        assert_eq!(sidebar.color(3), Some(GroupColor::Pink.paint()));
    }
}
