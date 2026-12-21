import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { readTextFile } from "@tauri-apps/plugin-fs";
import { XIcon } from "lucide-react";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { useTabs } from "./tab-provider";
import { setSelection, TextAreaElement } from "@/lib/text-area-helper";

interface TabMatch {
  id: string;
  name: string;
  path?: string;
  match?: { start: number; end: number; preview: string };
}

export function TabSearch({
  open,
  onOpenChange,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const { tabs, currentId, selectTab } = useTabs();
  const [query, setQuery] = useState("");
  const [matches, setMatches] = useState<TabMatch[]>([]);
  const [chosen, setChosen] = useState<TabMatch | null>(null);
  const activeTab = tabs.get(currentId);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.ctrlKey && event.shiftKey && !event.altKey && event.code === "KeyF") {
        event.preventDefault();
        onOpenChange(true);
        input.current?.focus();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [onOpenChange]);

  useEffect(() => {
    if (open) input.current?.focus();
  }, [open]);

  useEffect(() => {
    setMatches([]);
    if (!open || !query.trim()) return;
    const pattern = new RegExp(query.trim().replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "iu");
    let cancelled = false;
    async function search() {
      const results: TabMatch[] = [];
      for (const tab of tabs.values()) {
        let source = tab.content;
        if (source === null && tab.path) {
          try {
            source = await readTextFile(tab.path);
          } catch {
            // A missing or inaccessible file can still match by name.
          }
        }
        if (cancelled) return;
        const name = tab.name || "Untitled";
        // Textarea selection offsets use LF even when the file uses CRLF.
        const content = (source ?? "").replace(/\r\n?/g, "\n");
        const match = pattern.exec(content);
        if (match) {
          const start = match.index;
          const end = start + match[0].length;
          const from = Math.max(0, start - 45);
          const to = Math.min(content.length, end + 65);
          const preview = (from > 0 ? "…" : "") + content.slice(from, to) +
            (to < content.length ? "…" : "");
          results.push({ id: tab.id, name, path: tab.path, match: { start, end, preview } });
        } else if (pattern.test(name)) {
          results.push({ id: tab.id, name, path: tab.path });
        }
      }
      if (!cancelled) setMatches(results);
    }
    void search();
    return () => { cancelled = true; };
  }, [open, query, tabs]);

  function choose(result: TabMatch) {
    setChosen(result);
    selectTab(result.id);
  }

  useLayoutEffect(() => {
    if (!chosen || chosen.id !== currentId || activeTab?.content == null) return;
    setChosen(null);
    const editor = TextAreaElement();
    if (editor?.dataset.tabId !== chosen.id) return;
    if (!chosen.match) {
      editor.focus();
      return;
    }
    const { start, end } = chosen.match;
    setSelection(start, end);
    // Measure the prefix using the editor's font, zoom, and wrapping.
    const measure = editor.cloneNode(false) as HTMLTextAreaElement;
    measure.removeAttribute("data-active");
    Object.assign(measure.style, {
      position: "absolute",
      visibility: "hidden",
      height: "0",
      minHeight: "0",
      width: editor.clientWidth + "px",
    });
    measure.value = editor.value.slice(0, start) + " ";
    editor.after(measure);
    editor.scrollTop = Math.max(0, measure.scrollHeight - editor.clientHeight / 2);
    measure.remove();
  }, [chosen, currentId, activeTab?.content]);

  function close() {
    onOpenChange(false);
    TextAreaElement()?.focus();
  }

  if (!open) return null;

  return (
    <aside
      aria-labelledby="tab-search-heading"
      className="flex w-80 max-w-[50vw] shrink-0 flex-col border-l bg-sidebar text-sidebar-foreground"
      onKeyDown={(event) => {
        if (event.key === "Escape" && !event.nativeEvent.isComposing) close();
      }}
    >
      <div className="space-y-2 p-3">
        <div className="flex items-center justify-between gap-2">
          <h2 id="tab-search-heading" className="text-sm font-medium">Search Open Tabs</h2>
          <Button variant="ghost" size="icon-sm" aria-label="Close search" onClick={close}>
            <XIcon />
          </Button>
        </div>
        <Input
          ref={input}
          aria-label="Search open tabs"
          placeholder="Search open tabs…"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !event.nativeEvent.isComposing && matches.length) {
              choose(matches[0]);
            }
          }}
        />
        <p className="min-h-4 text-xs text-muted-foreground" role="status">
          {query.trim() && (matches.length === 0 ? "No matching tabs" : matches.length + " matching " +
            (matches.length === 1 ? "tab" : "tabs"))}
        </p>
      </div>
        {matches.length > 0 && (
          <ul className="min-h-0 flex-1 space-y-1 overflow-y-auto px-3 pb-3">
            {matches.map((result) => (
              <li key={result.id}>
                <button
                  type="button"
                  className="grid w-full gap-1 rounded-md p-2 text-left text-sm hover:bg-accent focus-visible:bg-accent"
                  onClick={() => choose(result)}
                >
                  <span className="truncate font-medium">{result.name}</span>
                  {result.path && <span className="truncate text-xs text-muted-foreground">{result.path}</span>}
                  {result.match && (
                    <span className="line-clamp-2 break-all text-xs text-muted-foreground">{result.match.preview}</span>
                  )}
                </button>
              </li>
            ))}
          </ul>
        )}
    </aside>
  );
}
