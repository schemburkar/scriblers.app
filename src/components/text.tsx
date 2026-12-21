import { ZoomInIcon, ZoomOutIcon } from "lucide-react";
import { useTabs } from "./tab-provider";
import { Button } from "./ui/button";
import { Textarea } from "./ui/textarea";
import { useZoom } from "./zoom-provider";
import { cn } from "@/lib/utils";
import { Activity, useEffect, useRef } from "react";
import { TextAreaClassName } from "../lib/text-area-helper";

export const Text = () => {
  const { currentId, text, tabs } = useTabs();
  const { zoom, zoomIn, zoomOut, spellCheck, wordWrap } = useZoom();
  const visited = useRef(new Set<string>());
  const activeTab = tabs.get(currentId);
  const ready = activeTab?.content != null;

  useEffect(() => {
    if (!ready) return;
    visited.current.add(currentId);
    document.querySelector<HTMLTextAreaElement>(`[data-active].${TextAreaClassName}`)?.focus();
  }, [currentId, ready]);

  useEffect(() => {
    for (const id of visited.current) {
      if (!tabs.has(id)) visited.current.delete(id);
    }
  }, [tabs]);

  if (!activeTab) return null;
  const { name, path, state } = activeTab;
  const saveLabel = state === "error" ? "Unavailable" : state === "modified" ? "Edited" :
    state === "new" ? "New" : ready ? "Saved" : "Loading";

  return (
    <>
      {Array.from(tabs.entries()).map(([id, tab]) => {
        const isActive = id === currentId;
        if (tab.content === null || (!isActive && !visited.current.has(id))) return null;
        return (
          <Activity key={id} mode={isActive ? "visible" : "hidden"}>
            <Textarea
              data-tab-id={id}
              {...(isActive ? { "data-active": "true" } : {})}
              onSelect={(e) => {
                e.currentTarget.setAttribute(
                  "selectionStart",
                  e.currentTarget.selectionStart.toString(),
                );
                e.currentTarget.setAttribute(
                  "selectionEnd",
                  e.currentTarget.selectionEnd.toString(),
                );
              }}
              onFocusCapture={(e) => {
                const el = e.currentTarget;
                setTimeout(() => {
                  if (document.activeElement !== el) return;
                  const start = el.getAttribute("selectionStart");
                  const end = el.getAttribute("selectionEnd");
                  if (start !== null && end !== null) el.setSelectionRange(+start, +end);
                }, 5);
              }}
              spellCheck={spellCheck}
              onKeyDown={(e) => {
                if (e.key === "Tab" && !e.ctrlKey) {
                  e.preventDefault();
                  const start = e.currentTarget.selectionStart ?? 0;
                  const end = e.currentTarget.selectionEnd ?? 0;
                  const newValue =
                    e.currentTarget.value.substring(0, start) +
                    `\t` +
                    e.currentTarget.value.substring(end);
                  text(id, newValue, undefined, true);
                  const target = e.currentTarget;
                  window.requestAnimationFrame(() => {
                    target.setSelectionRange(start + 1, start + 1);
                    target.setAttribute("selectionStart", `${start + 1}`);
                    target.setAttribute("selectionEnd", `${start + 1}`);
                  });
                }
                if (e.key === "Escape") {
                  e.currentTarget.blur();
                }
              }}
              onChange={(e) => {
                text(id, e.target.value, undefined, true);
              }}
              value={tab.content}
              style={{ zoom: zoom / 100 }}
              className={cn(
                TextAreaClassName,
                wordWrap ? "whitespace-normal" : " whitespace-pre",
                "dark:bg-background/85 rounded-none focus-visible:ring-[1px]  border-none focus-visible:ring-secondary-foreground/50 ",
                "selection:bg-blue-100 dark:selection:bg-sky-800 ",
                  " resize-none font-mono flex overflow-auto p-2 m-0.5 h-full content-div w-[calc(100%-0.25rem)] ",
              )}
            />
          </Activity>
        );
      })}
      {!ready && (
        <div className="flex-1 p-3 text-sm text-muted-foreground" role="status">
          {state === "error" ? "Could not load this file. Use Reload to try again." : "Loading file…"}
        </div>
      )}
      <footer className="flex min-w-0 shrink-0 items-center gap-2 bg-background px-2 py-0.5 text-xs">
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <span className="min-w-0 max-w-[60%] truncate font-semibold" title={path || name}>{name}</span>
          <span className="flex shrink-0 items-center gap-1 border-l border-border pl-2 text-[11px] font-medium text-muted-foreground">
            <span
              className={cn(
                "size-1.5 rounded-full",
                state === "modified" ? "bg-amber-300" : state === "new" ? "bg-lime-300" :
                state === "error" ? "bg-destructive" : "bg-muted-foreground/50",
              )}
              aria-hidden="true"
            />
            {saveLabel}
          </span>
          {path && <span className="min-w-0 truncate border-l border-border pl-2 text-[11px] text-muted-foreground" title={path}>{path}</span>}
        </div>
        {activeTab.content !== null && (
          <span className="min-w-0 max-w-[28%] truncate whitespace-nowrap border-l border-border pl-2 text-[11px] tabular-nums text-muted-foreground">
            {activeTab.content.split("\n").length} lines · {activeTab.content.length} chars
          </span>
        )}
        <div className="flex shrink-0 items-center gap-1 border-l pl-2 text-muted-foreground">
          <Button className="size-4" variant="ghost" aria-label="Zoom out" onClick={zoomOut}><ZoomOutIcon /></Button>
          <span className="min-w-[4ch] text-center text-[11px] tabular-nums">{zoom}%</span>
          <Button className="size-4" variant="ghost" aria-label="Zoom in" onClick={zoomIn}><ZoomInIcon /></Button>
        </div>
      </footer>
    </>
  );
};
