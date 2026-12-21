import { useEffect, useRef, useState, type PointerEvent } from "react";
import { ChevronDownIcon, ChevronRightIcon, FilePlusIcon, FolderIcon, GripVerticalIcon } from "lucide-react";
import { FileTab } from "./file-tab";
import { SidebarMenu } from "./sidebar";
import { useTabs } from "./tab-provider";
import { Button } from "./ui/button";
import { ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuSeparator, ContextMenuTrigger } from "./ui/context-menu";
import { Dialog, DialogContent, DialogFooter, DialogTitle } from "./ui/dialog";
import { Input } from "./ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "./ui/popover";
import { Tooltip, TooltipContent, TooltipTrigger } from "./ui/tooltip";
import { FileOrderStore } from "@/lib/store";
import {
  groupColors, moveSidebarEntry, type GroupColor, type SidebarDrop,
  type SidebarEntry, type TabGroup,
} from "@/lib/tab-groups";
import { cn } from "@/lib/utils";

const store = FileOrderStore();
const colors = Object.keys(groupColors) as GroupColor[];

function nextGroupColor(groups: TabGroup[]) {
  const start = groups.length % colors.length;
  const used = new Set(groups.map(({ color }) => color));
  const rotated = [...colors.slice(start), ...colors.slice(0, start)];
  return rotated.find((color) => !used.has(color)) ?? rotated[0];
}

export function TabGroupList({ newGroupRequest, showDragHandles, layout, onLayoutChange }: {
  newGroupRequest: number;
  showDragHandles: boolean;
  layout: SidebarEntry[] | null;
  onLayoutChange: (layout: SidebarEntry[]) => void;
}) {
  const { tabs, newTab } = useTabs();
  const [drop, setDrop] = useState<SidebarDrop | null>(null);
  const [edit, setEdit] = useState<{ groupId?: string; tabId?: string; name: string; color: GroupColor } | null>(null);
  const drag = useRef<{ id: string; x: number; y: number } | null>(null);
  const list = useRef<HTMLUListElement>(null);
  const handledGroupRequest = useRef(0);
  const [colorPickerOpen, setColorPickerOpen] = useState(false);

  useEffect(() => {
    if (!showDragHandles) {
      drag.current = null;
      setDrop(null);
    }
  }, [showDragHandles]);

  useEffect(() => {
    let mounted = true;
    store.get("sidebar").then((value) => {
      if (mounted) onLayoutChange(value ?? []);
    }).catch((error) => {
      console.error("Could not load tab groups", error);
      if (mounted) onLayoutChange([]);
    });
    return () => { mounted = false; };
  }, [onLayoutChange]);

  useEffect(() => {
    if (!layout || handledGroupRequest.current === newGroupRequest) return;
    handledGroupRequest.current = newGroupRequest;
    const existingGroups = layout.flatMap((entry) => entry.kind === "group" ? [entry.group] : []);
    setColorPickerOpen(false);
    setEdit({ name: "", color: nextGroupColor(existingGroups) });
  }, [layout, newGroupRequest]);

  const entries = (layout ?? []).flatMap<SidebarEntry>((entry) => {
    if (entry.kind === "tab") return tabs.has(entry.id) ? [entry] : [];
    return [{ ...entry, group: { ...entry.group, tabs: entry.group.tabs.filter((id) => tabs.has(id)) } }];
  });
  const groups = entries.flatMap((entry) => entry.kind === "group" ? [entry.group] : []);
  const placed = new Set(entries.flatMap((entry) => entry.kind === "group" ? entry.group.tabs : [entry.id]));
  for (const id of tabs.keys()) {
    if (!placed.has(id)) entries.push({ kind: "tab", id });
  }

  function save(next: SidebarEntry[]) {
    if (layout === null) return;
    onLayoutChange(next);
    void store.set("sidebar", next).catch((error) => console.error("Could not save tab groups", error));
  }

  function updateGroup(group: TabGroup) {
    save(entries.map((entry) => entry.id === group.id ? { kind: "group", id: group.id, group } : entry));
  }

  function moveTab(id: string, groupId?: string) {
    if (groupId) {
      save(moveSidebarEntry(entries, id, { id: groupId, position: "inside" }));
    } else {
      const group = groups.find((group) => group.tabs.includes(id));
      if (group) save(moveSidebarEntry(entries, id, { id: group.id, position: "after" }));
    }
  }

  function saveGroup() {
    if (!edit?.name.trim()) return;
    const name = edit.name.trim();
    const existing = groups.find(({ id }) => id === edit.groupId);
    if (existing) {
      updateGroup({ ...existing, name, color: edit.color });
    } else {
      const id = crypto.randomUUID();
      const group: TabGroup = { id, name, color: edit.color, collapsed: false, tabs: [] };
      const groupEntry: SidebarEntry = { kind: "group", id, group };
      const tabId = edit.tabId;
      if (!tabId || !tabs.has(tabId)) {
        save([...entries, groupEntry]);
        setEdit(null);
        return;
      }
      const source = groups.find(({ tabs }) => tabs.includes(tabId))?.id ?? tabId;
      const next = [...entries];
      next.splice(next.findIndex((entry) => entry.id === source) + 1, 0, groupEntry);
      save(moveSidebarEntry(next, tabId, { id, position: "inside" }));
    }
    setEdit(null);
  }

  function findDrop(event: PointerEvent): SidebarDrop | null {
    const source = drag.current;
    if (!source || Math.hypot(event.clientX - source.x, event.clientY - source.y) < 4) return null;
    const row = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>("[data-reorder-id]");
    if (!row || !list.current?.contains(row)) return null;
    const id = row.dataset.reorderId!;
    if (id === source.id) return null;
    const { top, height } = row.getBoundingClientRect();
    const fraction = (event.clientY - top) / height;
    const movingGroup = groups.some((group) => group.id === source.id);
    if (movingGroup && row.dataset.groupChild) return null;
    const inside = row.dataset.groupHeader && !movingGroup && fraction > 0.25 && fraction < 0.75;
    return { id, position: inside ? "inside" : fraction < 0.5 ? "before" : "after" };
  }

  function resetDrag() {
    drag.current = null;
    setDrop(null);
  }

  function handle(id: string, name: string) {
    if (!showDragHandles) return null;
    return (
      <span
        title={`Drag to move ${name}`}
        aria-hidden="true"
        className="flex w-4 shrink-0 touch-none cursor-grab items-center justify-center text-muted-foreground active:cursor-grabbing group-data-[collapsible=icon]:hidden"
        onPointerDown={(event) => {
          if (event.button !== 0 || !event.isPrimary || layout === null) return;
          event.preventDefault();
          drag.current = { id, x: event.clientX, y: event.clientY };
          event.currentTarget.setPointerCapture(event.pointerId);
        }}
        onPointerMove={(event) => {
          if (!drag.current) return;
          const bounds = list.current?.getBoundingClientRect();
          if (bounds && event.clientY < bounds.top + 24) list.current?.scrollBy(0, -14);
          if (bounds && event.clientY > bounds.bottom - 24) list.current?.scrollBy(0, 14);
          setDrop(findDrop(event));
        }}
        onPointerUp={(event) => {
          const target = findDrop(event);
          if (target && drag.current) save(moveSidebarEntry(entries, drag.current.id, target));
          resetDrag();
        }}
        onPointerCancel={resetDrag}
        onLostPointerCapture={resetDrag}
      >
        <GripVerticalIcon className="size-3" />
      </span>
    );
  }

  function indicator(id: string) {
    if (id !== drop?.id) return;
    if (drop.position === "inside") return "bg-accent ring-1 ring-inset ring-primary";
    return drop.position === "before"
      ? "before:absolute before:inset-x-0 before:top-0 before:z-10 before:h-0.5 before:bg-primary"
      : "after:absolute after:inset-x-0 after:bottom-0 after:z-10 after:h-0.5 after:bg-primary";
  }

  function renderTab(id: string, group?: TabGroup) {
    const item = tabs.get(id);
    if (!item) return null;
    return (
      <li key={id} data-reorder-id={id} data-group-child={group?.id} className={cn("relative flex min-w-0", indicator(id))}>
        {handle(id, item.name)}
        <ul className="min-w-0 flex-1">
          <FileTab
            item={item}
            group={group}
            groups={groups}
            onMove={(groupId) => moveTab(id, groupId)}
            onCreateGroup={() => {
              setColorPickerOpen(false);
              setEdit({ tabId: id, name: "", color: nextGroupColor(groups) });
            }}
          />
        </ul>
      </li>
    );
  }

  return (
    <>
      <SidebarMenu ref={list} className="max-h-[calc(100vh-10.5rem)] overflow-auto p-0.5 group-data-[collapsible=icon]:max-h-[calc(100vh-12.5rem)]">
        {entries.map((entry) => {
          if (entry.kind === "tab") return renderTab(entry.id);
          const { group } = entry;
          const Chevron = group.collapsed ? ChevronRightIcon : ChevronDownIcon;
          return (
            <li key={group.id}>
              <ContextMenu>
                <Tooltip delayDuration={800}>
                  <TooltipTrigger asChild>
                  <ContextMenuTrigger asChild>
                    <div data-reorder-id={group.id} data-group-header="true" className={cn("relative flex rounded-md", indicator(group.id))}>
                      {handle(group.id, group.name)}
                      <button
                        type="button"
                        aria-expanded={!group.collapsed}
                        aria-label={group.name}
                        className="flex min-w-0 flex-1 items-center gap-1.5 rounded-md px-1 py-1.5 text-left text-xs font-medium hover:bg-accent"
                        onClick={() => updateGroup({ ...group, collapsed: !group.collapsed })}
                      >
                        <FolderIcon className={cn("size-4 shrink-0 fill-current", groupColors[group.color])} />
                        <span className="truncate group-data-[collapsible=icon]:hidden">{group.name}</span>
                        <span className="ml-auto flex w-5 shrink-0 justify-center text-muted-foreground group-data-[collapsible=icon]:hidden">
                          <Chevron className="size-3" />
                        </span>
                      </button>
                    </div>
                  </ContextMenuTrigger>
                  </TooltipTrigger>
                  <TooltipContent className="bg-background text-foreground border border-border shadow" side="right" sideOffset={5}>
                    <div className="flex flex-col gap-1">
                      <pre>{group.name}</pre>
                      <span className="flex items-center gap-1">
                        <FolderIcon className={cn("size-3 fill-current", groupColors[group.color])} />
                        {group.tabs.length} {group.tabs.length === 1 ? "tab" : "tabs"}
                      </span>
                    </div>
                  </TooltipContent>
                </Tooltip>
                <ContextMenuContent className="**:text-xs">
                  <ContextMenuItem onSelect={() => {
                    const id = newTab();
                    updateGroup({ ...group, collapsed: false, tabs: [...group.tabs, id] });
                  }}>
                    <FilePlusIcon /> New File
                  </ContextMenuItem>
                  <ContextMenuSeparator />
                  <ContextMenuItem onSelect={() => {
                    setColorPickerOpen(false);
                    setEdit({ groupId: group.id, name: group.name, color: group.color });
                  }}>
                    Edit Group…
                  </ContextMenuItem>
                  <ContextMenuItem onSelect={() => save(entries.flatMap<SidebarEntry>((entry) =>
                    entry.id === group.id ? group.tabs.map((id) => ({ kind: "tab", id })) : [entry],
                  ))}>
                    Ungroup Tabs
                  </ContextMenuItem>
                </ContextMenuContent>
              </ContextMenu>
              {!group.collapsed && (
                <ul className="ml-1.5 space-y-0.5 group-data-[collapsible=icon]:ml-0">
                  {group.tabs.map((id) => renderTab(id, group))}
                </ul>
              )}
            </li>
          );
        })}
      </SidebarMenu>
      <Dialog open={!!edit} onOpenChange={(open) => { if (!open) setEdit(null); }}>
        {edit && (
          <DialogContent aria-describedby={undefined}>
            <DialogTitle>{edit.groupId ? "Edit Group" : "New Group"}</DialogTitle>
            <form className="space-y-4" onSubmit={(event) => { event.preventDefault(); saveGroup(); }}>
              <div className="flex items-center gap-2">
                <Input aria-label="Group name" placeholder="Group name" required value={edit.name} onChange={(event) => setEdit({ ...edit, name: event.target.value })} />
                <Popover open={colorPickerOpen} onOpenChange={setColorPickerOpen}>
                  <PopoverTrigger asChild>
                    <Button type="button" variant="outline" aria-label={`Group color: ${edit.color}`}>
                      <span className={cn("size-4 rounded-sm border border-black/15 bg-current", groupColors[edit.color])} />
                      <ChevronDownIcon className="size-3" />
                    </Button>
                  </PopoverTrigger>
                  <PopoverContent align="end" className="flex w-auto gap-1 p-2" aria-label="Group colors">
                    {colors.map((color) => (
                      <Button
                        key={color}
                        type="button"
                        variant="ghost"
                        size="icon-sm"
                        title={color}
                        aria-label={color}
                        aria-pressed={color === edit.color}
                        className="aria-pressed:ring-1 aria-pressed:ring-ring"
                        onClick={() => {
                          setEdit({ ...edit, color });
                          setColorPickerOpen(false);
                        }}
                      >
                        <span className={cn("size-4 rounded-sm border border-black/15 bg-current", groupColors[color])} />
                      </Button>
                    ))}
                  </PopoverContent>
                </Popover>
              </div>
              <DialogFooter>
                <Button type="button" variant="outline" onClick={() => setEdit(null)}>Cancel</Button>
                <Button type="submit" disabled={!edit.name.trim()}>{edit.groupId ? "Save" : "Create"}</Button>
              </DialogFooter>
            </form>
          </DialogContent>
        )}
      </Dialog>
    </>
  );
}
