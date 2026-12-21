export const groupColors = {
  Blue: "text-[#a8c7f0]",
  Purple: "text-[#c6b2ed]",
  Pink: "text-[#efb5d3]",
  Red: "text-[#efaaa7]",
  Orange: "text-[#f0c19c]",
  Green: "text-[#b0d4a3]",
  Teal: "text-[#a0d5cc]",
};

export type GroupColor = keyof typeof groupColors;

export type TabGroup = {
  id: string;
  name: string;
  color: GroupColor;
  collapsed: boolean;
  tabs: string[];
};

export type SidebarEntry =
  | { kind: "tab"; id: string }
  | { kind: "group"; id: string; group: TabGroup };

export type SidebarDrop = {
  id: string;
  position: "before" | "after" | "inside";
};

export function moveSidebarEntry(
  entries: SidebarEntry[],
  id: string,
  target: SidebarDrop,
): SidebarEntry[] {
  if (id === target.id) return entries;
  const rootEntry = entries.find((entry) => entry.id === id);
  const fromGroup = entries.some((entry) =>
    entry.kind === "group" && entry.group.tabs.includes(id),
  );
  if (!rootEntry && !fromGroup) return entries;

  const moving: SidebarEntry = rootEntry ?? { kind: "tab", id };
  const rootTarget = entries.find((entry) => entry.id === target.id);
  const targetGroupId = target.position === "inside" && rootTarget?.kind === "group"
    ? rootTarget.id
    : entries.find((entry) =>
        entry.kind === "group" && entry.group.tabs.includes(target.id),
      )?.id;
  if (targetGroupId === id || (targetGroupId && moving.kind === "group")) return entries;
  if (!targetGroupId && !rootTarget) return entries;

  const remaining = entries.filter((entry) => entry.id !== id).map((entry) =>
    entry.kind === "group" && entry.group.tabs.includes(id)
      ? { ...entry, group: { ...entry.group, tabs: entry.group.tabs.filter((tab) => tab !== id) } }
      : entry,
  );

  if (targetGroupId) {
    return remaining.map((entry) => {
      if (entry.kind !== "group" || entry.id !== targetGroupId) return entry;
      const tabs = [...entry.group.tabs];
      const index = target.position === "inside"
        ? tabs.length
        : tabs.indexOf(target.id) + Number(target.position === "after");
      tabs.splice(index, 0, id);
      return { ...entry, group: { ...entry.group, tabs } };
    });
  }

  const index = remaining.findIndex((entry) => entry.id === target.id);
  remaining.splice(index + Number(target.position === "after"), 0, moving);
  return remaining;
}
