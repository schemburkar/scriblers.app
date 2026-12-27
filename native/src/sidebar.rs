use std::collections::{HashMap, HashSet};

use eframe::egui::{self, Color32, Pos2, Rect, Response, Sense, Stroke, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub struct TabInfo {
    pub id: u64,
    pub name: String,
    pub path: Option<String>,
    pub dirty: bool,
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
    entries: Vec<Entry>,
    drag: Option<Row>,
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
            entries,
            drag: None,
            dialog: None,
            show_drag_handles: true,
            collapsed: false,
        }
    }

    pub fn value(&self) -> Value {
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
        let live: HashSet<_> = tabs.iter().map(|tab| tab.id).collect();
        let mut placed = HashSet::new();
        let mut group_ids = HashSet::new();
        self.entries.retain_mut(|entry| match entry {
            Entry::Tab(id) => live.contains(id) && placed.insert(*id),
            Entry::Group(group) => {
                if !group_ids.insert(group.id.clone()) {
                    return false;
                }
                group
                    .tabs
                    .retain(|id| live.contains(id) && placed.insert(*id));
                true
            }
        });
        self.entries.extend(
            tabs.iter()
                .filter_map(|tab| placed.insert(tab.id).then_some(Entry::Tab(tab.id))),
        );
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
            self.entries.push(Entry::Tab(id));
        }
    }

    fn groups(&self) -> impl Iterator<Item = &Group> {
        self.entries.iter().filter_map(|entry| match entry {
            Entry::Group(group) => Some(group),
            Entry::Tab(_) => None,
        })
    }

    fn group_mut(&mut self, id: &str) -> Option<&mut Group> {
        self.entries.iter_mut().find_map(|entry| match entry {
            Entry::Group(group) if group.id == id => Some(group),
            _ => None,
        })
    }

    fn container(&self, id: u64) -> Option<&Group> {
        self.groups().find(|group| group.tabs.contains(&id))
    }

    fn remove(&mut self, row: &Row) -> Option<Entry> {
        if let Some(index) = self.entries.iter().position(|entry| entry.matches(row)) {
            return Some(self.entries.remove(index));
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
            self.entries
                .insert(index + usize::from(position == Position::After), entry);
        }
    }

    fn ungroup(&mut self, id: &str) {
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.matches(&Row::Group(id.to_owned())))
            && let Entry::Group(group) = self.entries.remove(index)
        {
            self.entries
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
                self.entries.insert(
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
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let editing = matches!(dialog.edit, GroupEdit::Existing(_));
        let modal = egui::Modal::new(egui::Id::new("sidebar group dialog")).show(ctx, |ui| {
            ui.set_width(300.0);
            ui.heading(if editing { "Edit Group" } else { "New Group" });
            ui.add_space(10.0);
            let name = ui.add_sized(
                [ui.available_width(), 28.0],
                egui::TextEdit::singleline(&mut dialog.name).hint_text("Group name"),
            );
            if dialog.focus {
                name.request_focus();
                dialog.focus = false;
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Color");
                for color in GroupColor::ALL {
                    let text = egui::RichText::new("●").size(17.0).color(color.paint());
                    let button = ui
                        .add(egui::Button::new(text).selected(dialog.color == color))
                        .on_hover_text(format!("{color:?}"));
                    if button.clicked() {
                        dialog.color = color;
                    }
                }
            });
            ui.add_space(10.0);
            let can_submit = !dialog.name.trim().is_empty();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let submit = ui
                    .add_enabled(
                        can_submit,
                        egui::Button::new(if editing { "Save" } else { "Create" }),
                    )
                    .clicked()
                    || (can_submit
                        && name.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                let cancel = ui.button("Cancel").clicked();
                (submit, cancel)
            })
            .inner
        });
        let (submit, cancel) = modal.inner;
        if submit {
            if let Some(dialog) = self.dialog.take() {
                self.commit_group(dialog);
            }
        } else if cancel || modal.should_close() {
            self.dialog = None;
        }
    }

    pub fn show(&mut self, ui: &mut Ui, tabs: &[TabInfo], selected: u64) -> Option<Action> {
        self.sync(tabs);
        if !self.show_drag_handles || self.collapsed {
            self.drag = None;
        }
        let mut action = None;
        let toggle_collapse = if self.collapsed {
            icon_button(ui, Icon::Expand, "Expand Sidebar").clicked()
        } else {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Files").strong().size(12.0));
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
        ui.add_space(5.0);

        let tabs: HashMap<_, _> = tabs.iter().map(|tab| (tab.id, tab)).collect();
        let entries = self.entries.clone();
        let controls_height = if self.collapsed { 88.0 } else { 57.0 };
        egui::ScrollArea::vertical()
            .id_salt("file sidebar")
            .auto_shrink([false, true])
            .max_height((ui.available_height() - controls_height).max(0.0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let mut rows = Vec::new();
                for entry in &entries {
                    match entry {
                        Entry::Tab(id) => {
                            if let Some(tab) = tabs.get(id) {
                                rows.push(self.tab_row(ui, tab, None, selected, &mut action));
                            }
                        }
                        Entry::Group(group) => {
                            rows.push(self.group_row(ui, group, selected, &mut action));
                            if !group.collapsed {
                                for id in &group.tabs {
                                    if let Some(tab) = tabs.get(id) {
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
                self.finish_drag(ui, &rows);
            });

        ui.add_space(9.0);
        if self.collapsed {
            if icon_button(ui, Icon::Plus, "New Tab").clicked() {
                action = Some(Action::New);
            }
            if icon_button(ui, Icon::Open, "Open File").clicked() {
                action = Some(Action::Open);
            }
        } else {
            ui.horizontal(|ui| {
                let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
                if ui
                    .add_sized([width, 26.0], egui::Button::new("New Tab"))
                    .clicked()
                {
                    action = Some(Action::New);
                }
                if ui
                    .add_sized([width, 26.0], egui::Button::new("Open File"))
                    .clicked()
                {
                    action = Some(Action::Open);
                }
            });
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
        let close_rect = Rect::from_min_max(pos2(rect.right() - 23.0, rect.top()), rect.max);
        let main_rect = Rect::from_min_max(
            pos2(grip_rect.right(), rect.top()),
            if self.collapsed {
                rect.max
            } else {
                pos2(close_rect.left(), rect.bottom())
            },
        );
        let id = ui.make_persistent_id(("file tab", tab.id));
        let response = ui.interact(main_rect, id, Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, &tab.name)
        });
        let close =
            (!self.collapsed).then(|| ui.interact(close_rect, id.with("close"), Sense::click()));
        let hover = ui.rect_contains_pointer(rect);
        row_background(ui, rect, active, hover, response.has_focus());
        let foreground = ui.visuals().text_color();
        let center = if self.collapsed {
            rect.center()
        } else {
            pos2(main_rect.left() + 11.0, rect.center().y)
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
                center.x + 12.0,
                rect.center().y,
                close_rect.left() - 3.0,
            );
        }
        if has_grip {
            self.drag_handle(ui, key.clone(), grip_rect, id.with("drag"), hover);
        }
        if hover || close.as_ref().is_some_and(Response::has_focus) {
            if let Some(close) = close {
                close.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        true,
                        format!("Close {}", tab.name),
                    )
                });
                close.context_menu(|ui| self.tab_menu(ui, tab, group, action));
                let color = if close.hovered() {
                    ui.visuals().error_fg_color
                } else {
                    ui.visuals().weak_text_color()
                };
                paint_icon(ui, Icon::Close, close_rect.center(), color, false);
                if close.on_hover_text(format!("Close {}", tab.name)).clicked() {
                    *action = Some(Action::Close(tab.id));
                }
            }
        } else if tab.dirty || tab.path.is_none() {
            let indicator = if self.collapsed {
                pos2(rect.right() - 5.0, rect.top() + 5.0)
            } else {
                close_rect.center()
            };
            let color = if tab.dirty {
                Color32::from_rgb(232, 164, 61)
            } else {
                Color32::from_rgb(125, 181, 85)
            };
            ui.painter().circle_filled(indicator, 2.6, color);
        }
        if response.clicked() {
            *action = Some(Action::Select(tab.id));
        }
        if response.middle_clicked() {
            *action = Some(Action::Close(tab.id));
        }
        response.context_menu(|ui| self.tab_menu(ui, tab, group, action));
        let status = if tab.dirty {
            "Edited"
        } else if tab.path.is_some() {
            "Saved"
        } else {
            "New"
        };
        let tooltip = tab.path.as_ref().map_or_else(
            || format!("{}\n{status}", tab.name),
            |path| format!("{}\n{path}\n{status}", tab.name),
        );
        response.on_hover_text(tooltip);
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
        action: &mut Option<Action>,
    ) {
        ui.strong(&tab.name);
        let has_path = tab.path.is_some();
        for (name, item) in [
            ("Save", Action::Save(tab.id)),
            ("Save As…", Action::SaveAs(tab.id)),
        ] {
            if menu_item(ui, name, true) {
                *action = Some(item);
            }
        }
        ui.separator();
        ui.menu_button("Move to Group", |ui| {
            if menu_item(ui, "New Group…", true) {
                self.new_group(Some(tab.id));
            }
            let destinations: Vec<_> = self
                .groups()
                .filter(|destination| group.is_none_or(|source| source.id != destination.id))
                .map(|group| (group.id.clone(), group.name.clone(), group.color))
                .collect();
            for (id, name, color) in destinations {
                let label =
                    egui::RichText::new(format!("●  {name}")).color(menu_group_color(ui, color));
                if ui.button(label).clicked() {
                    self.move_row(&Row::Tab(tab.id), &Row::Group(id), Position::Inside);
                    ui.close();
                }
            }
        });
        if let Some(group) = group
            && menu_item(ui, "Remove from Group", true)
        {
            self.move_row(
                &Row::Tab(tab.id),
                &Row::Group(group.id.clone()),
                Position::After,
            );
        }
        ui.separator();
        for (name, enabled, item) in [
            (
                if has_path {
                    "Rename File…"
                } else {
                    "Rename Tab…"
                },
                true,
                Action::Rename(tab.id),
            ),
            ("Reload", has_path, Action::Reload(tab.id)),
            ("Duplicate", true, Action::Duplicate(tab.id)),
        ] {
            if menu_item(ui, name, enabled) {
                *action = Some(item);
            }
        }
        ui.separator();
        for (name, item) in [
            ("Copy Path", Action::CopyPath(tab.id)),
            ("Copy File Name", Action::CopyName(tab.id)),
        ] {
            if menu_item(ui, name, has_path) {
                *action = Some(item);
            }
        }
        ui.separator();
        if menu_item(ui, "Close", true) {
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
        let id = ui.make_persistent_id(("file group", &group.id));
        let response = ui.interact(main, id, Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::CollapsingHeader,
                true,
                !group.collapsed,
                &group.name,
            )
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
                ui.visuals().weak_text_color(),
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
        response.context_menu(|ui| {
            if menu_item(ui, "New File", true) {
                *action = Some(Action::NewInGroup(group.id.clone()));
            }
            ui.separator();
            if menu_item(ui, "Edit Group…", true) {
                self.edit_group(group);
            }
            if menu_item(ui, "Ungroup Tabs", true) {
                self.ungroup(&group.id);
            }
        });
        let count = group.tabs.len();
        response.on_hover_text(format!(
            "{}\n{count} {}",
            group.name,
            if count == 1 { "tab" } else { "tabs" }
        ));
        DropRow {
            key,
            rect,
            nested: false,
        }
    }

    fn drag_handle(&mut self, ui: &Ui, key: Row, rect: Rect, id: egui::Id, row_hovered: bool) {
        let response = ui.interact(rect, id, Sense::drag());
        if response.drag_started() {
            self.drag = Some(key.clone());
        }
        let active = self.drag.as_ref() == Some(&key);
        let color = if row_hovered || active {
            ui.visuals().text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        paint_icon(ui, Icon::Grip, rect.center(), color, false);
        response.on_hover_cursor(egui::CursorIcon::Grab);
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

fn row_rect(ui: &mut Ui, nested: bool) -> Rect {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 29.0));
    let indent = if nested { 13.0 } else { 0.0 };
    Rect::from_min_max(rect.min + vec2(indent, 0.0), rect.max)
}

fn highlight_color(ui: &Ui) -> Color32 {
    ui.visuals().selection.stroke.color
}

fn row_background(ui: &Ui, rect: Rect, selected: bool, hover: bool, focused: bool) {
    if selected {
        let visuals = ui.visuals();
        let fill = visuals.selection.bg_fill;
        ui.painter().rect_filled(rect, 5.0, fill);
    } else if hover {
        ui.painter()
            .rect_filled(rect, 5.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    if focused {
        ui.painter().rect_stroke(
            rect,
            5.0,
            Stroke::new(1.0_f32, highlight_color(ui)),
            egui::StrokeKind::Inside,
        );
    }
}

fn row_label(ui: &Ui, label: &str, x: f32, y: f32, max_x: f32) {
    let mut job = egui::text::LayoutJob::simple(
        label.to_owned(),
        egui::FontId::proportional(12.0),
        ui.visuals().text_color(),
        (max_x - x).max(0.0),
    );
    job.wrap.max_rows = 1;
    job.break_on_newline = false;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(x, y - galley.size().y / 2.0),
        galley,
        ui.visuals().text_color(),
    );
}

fn menu_item(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
        ui.close();
        true
    } else {
        false
    }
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
    Open,
    Sun,
    Moon,
}

fn icon_button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(27.0, 24.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let visuals = ui.style().interact(&response);
    ui.painter().rect(
        rect,
        5.0,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    paint_icon(ui, icon, rect.center(), visuals.fg_stroke.color, false);
    response.on_hover_text(label)
}

fn paint_icon(ui: &Ui, icon: Icon, center: Pos2, color: Color32, filled: bool) {
    let painter = ui.painter();
    let point = |x, y| center + vec2(x, y);
    let stroke = Stroke::new(1.15_f32, color);
    let line = |x1, y1, x2, y2| painter.line_segment([point(x1, y1), point(x2, y2)], stroke);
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
            let fold = if filled {
                Color32::from_gray(59)
            } else {
                color
            };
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
        Icon::Folder | Icon::FolderPlus | Icon::Open => {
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
            if matches!(icon, Icon::FolderPlus) {
                line(-2.0, 1.0, 2.0, 1.0);
                line(0.0, -1.0, 0.0, 3.0);
            } else if matches!(icon, Icon::Open) {
                line(-5.0, 1.0, 6.0, 1.0);
            }
        }
        Icon::Close => {
            line(-3.1, -3.1, 3.1, 3.1);
            line(-3.1, 3.1, 3.1, -3.1);
        }
        Icon::Plus => {
            line(-5.0, 0.0, 5.0, 0.0);
            line(0.0, -5.0, 0.0, 5.0);
        }
        Icon::ChevronRight => {
            painter.add(egui::Shape::line(
                path(&[(-2.0, -3.0), (1.2, 0.0), (-2.0, 3.0)]),
                stroke,
            ));
        }
        Icon::ChevronDown => {
            painter.add(egui::Shape::line(
                path(&[(-3.0, -1.5), (0.0, 1.5), (3.0, -1.5)]),
                stroke,
            ));
        }
        Icon::Collapse | Icon::Expand => {
            let direction = if matches!(icon, Icon::Collapse) {
                -1.0
            } else {
                1.0
            };
            for x in [-2.1, 2.1] {
                let outer = x + 1.6 * direction;
                let inner = x - 1.6 * direction;
                painter.add(egui::Shape::line(
                    path(&[(inner, -3.0), (outer, 0.0), (inner, 3.0)]),
                    stroke,
                ));
            }
        }
        Icon::Grip => {
            for x in [-1.8, 1.8] {
                for y in [-3.6, 0.0, 3.6] {
                    painter.circle_filled(point(x, y), 0.85, color);
                }
            }
        }
        Icon::Sun => {
            painter.circle_stroke(center, 3.0, stroke);
            for step in 0..8 {
                let angle = std::f32::consts::TAU * step as f32 / 8.0;
                let axis = vec2(angle.cos(), angle.sin());
                painter.line_segment([center + axis * 4.8, center + axis * 6.5], stroke);
            }
        }
        Icon::Moon => {
            painter.add(egui::Shape::line(
                path(&[
                    (3.0, -5.5),
                    (0.0, -5.0),
                    (-3.5, -2.0),
                    (-3.6, 2.0),
                    (-1.0, 5.0),
                    (3.0, 5.3),
                    (5.3, 3.0),
                    (2.5, 2.8),
                    (0.7, 0.5),
                    (0.9, -2.4),
                    (3.0, -5.5),
                ]),
                stroke,
            ));
        }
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
            dirty: false,
        }
    }

    fn group(id: &str) -> Row {
        Row::Group(id.to_owned())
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
