import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";
import { Tab, useTabs } from "./tab-provider";
import { useTabSwitcher } from "../lib/tab-switch";
import { useEffect, useMemo } from "react";
import { CircleSmallIcon } from "lucide-react";
import { TabFileIcon } from "./tab-file-icon";
import type { GroupColor, SidebarEntry } from "@/lib/tab-groups";

const TabSwitcherDialog = ({
  isOpen,
  tabs,
  highlightedId,
  colors,
}: {
  isOpen: boolean;
  tabs: Map<string, Tab>;
  highlightedId: string | null;
  colors: Map<string, GroupColor>;
}) => {
  useEffect(() => {
    if (isOpen && highlightedId) {
      const activeElement = document.querySelector(`.switcher .selected`);

      if (activeElement) {
        activeElement.scrollIntoView({
          behavior: "smooth",
          block: "nearest",
        });
      }
    }
  }, [highlightedId, isOpen]);

  return (
    <Dialog open={isOpen}>
      <DialogContent
        className="max-w-md  max-h-[80dvh] p-1 switcher grid-rows-[auto_1fr] [&_button[data-slot=dialog-close]]:hidden"
        onInteractOutside={(e) => e.preventDefault()}
        onEscapeKeyDown={(e) => e.preventDefault()}
        aria-describedby={undefined}
      >
        <DialogTitle className="sr-only">Switch tab</DialogTitle>
        <ul
          style={{
            minHeight: tabs.size < 15 ? `${tabs.size * 2.5}rem` : undefined,
          }}
          className={`flex flex-col gap-1 m-2 overflow-auto h-[calc(100%-2rem)]`}
        >
          <>
            {Array.from(tabs.values()).map((tab) => (
              <li
                key={tab.id}
                className={`p-2 rounded transition-colors text-xs border flex gap-1 items-center ${
                  highlightedId === tab.id
                    ? "bg-accent border-border selected"
                    : "border-transparent "
                }`}
              >
                <TabFileIcon name={tab.name} color={colors.get(tab.id)} className="size-4 shrink-0" />
                <span className="min-w-0 grow truncate">{tab.name || "Untitled"}</span>
                {tab.path && <span className="max-w-[55%] truncate font-mono text-muted-foreground" title={tab.path}>{tab.path}</span>}
                {tab.state == "modified" ? (
                  <CircleSmallIcon className="fill-amber-300 stroke-0 size-4 self-center" />
                ) : tab.state == "new" ? (
                  <CircleSmallIcon className="fill-lime-300 stroke-0 size-4 self-center" />
                ) : null}
              </li>
            ))}
          </>
        </ul>
      </DialogContent>
    </Dialog>
  );
};

export const TabHandler = ({ layout }: { layout: SidebarEntry[] | null }) => {
  const { tabs, selectTab, currentId } = useTabs();
  const { orderedTabs, colors } = useMemo(() => {
    const orderedTabs = new Map<string, Tab>();
    const colors = new Map<string, GroupColor>();
    for (const entry of layout ?? []) {
      const ids = entry.kind === "group" ? entry.group.tabs : [entry.id];
      for (const id of ids) {
        const tab = tabs.get(id);
        if (!tab) continue;
        orderedTabs.set(id, tab);
        if (entry.kind === "group") colors.set(id, entry.group.color);
      }
    }
    for (const [id, tab] of tabs) {
      if (!orderedTabs.has(id)) orderedTabs.set(id, tab);
    }
    return { orderedTabs, colors };
  }, [layout, tabs]);
  const { isOpen, highlightedId } = useTabSwitcher(orderedTabs, selectTab, currentId);

  return (
    <TabSwitcherDialog
      isOpen={isOpen}
      tabs={orderedTabs}
      colors={colors}
      highlightedId={highlightedId}
    />
  );
};
