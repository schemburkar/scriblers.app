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
  match?: { start: number; end: number; text: string; before: string; after: string };
}

const querySearchDelay = 180;
const editorSearchDelay = 6000;
const normalizedCacheBudget = 512 * 1024;

export function TabSearch({
  open,
  onOpenChange,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const { tabs, currentId, selectTab } = useTabs();
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<{ query: string; matches: TabMatch[] } | null>(null);
  const [chosen, setChosen] = useState<TabMatch | null>(null);
  const activeTab = tabs.get(currentId);
  const input = useRef<HTMLInputElement>(null);
  const normalized = useRef(new Map<string, { source: string; text: string }>());
  const completedQuery = useRef<string | null>(null);
  const term = query.trim();
  const currentResults = results?.query === term ? results : null;
  const matches = currentResults?.matches.filter((match) => tabs.has(match.id)) ?? [];

  useEffect(() => {
    if (!open) {
      normalized.current.clear();
      setChosen(null);
    }
  }, [open]);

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
    completedQuery.current = null;
    setResults(null);
  }, [open, term]);

  useEffect(() => {
    if (!open || !term) return;
    const pattern = new RegExp(term.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "iu");
    let cancelled = false;

    function normalize(id: string, source: string, cacheable: boolean) {
      if (!source.includes("\r")) return source;
      const existing = normalized.current.get(id);
      if (cacheable && existing?.source === source) return existing.text;
      const text = source.replace(/\r\n?/g, "\n");
      if (cacheable && source.length + text.length <= normalizedCacheBudget) {
        const cache = normalized.current;
        let used = source.length + text.length;
        for (const [key, value] of cache) {
          if (tabs.get(key)?.content !== value.source || key === id) cache.delete(key);
          else used += value.source.length + value.text.length;
        }
        for (const [key, value] of cache) {
          if (used <= normalizedCacheBudget) break;
          cache.delete(key);
          used -= value.source.length + value.text.length;
        }
        cache.set(id, { source, text });
      }
      return text;
    }

    async function search() {
      const results: TabMatch[] = [];
      let scanned = 0;
      for (const tab of tabs.values()) {
        if (scanned++ % 12 === 11) await new Promise((resume) => setTimeout(resume, 0));
        if (cancelled) return;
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
        const content = normalize(tab.id, source ?? "", tab.content !== null);
        const match = pattern.exec(content);
        if (match) {
          const start = match.index;
          const end = start + match[0].length;
          const from = Math.max(0, start - 45);
          const to = Math.min(content.length, end + 65);
          const before = (from > 0 ? "…" : "") + content.slice(from, start);
          const after = content.slice(end, to) + (to < content.length ? "…" : "");
          results.push({ id: tab.id, name, path: tab.path, match: { start, end, text: match[0], before, after } });
        } else if (pattern.test(name)) {
          results.push({ id: tab.id, name, path: tab.path });
        }
      }
      if (!cancelled) {
        completedQuery.current = term;
        setResults({ query: term, matches: results });
      }
    }
    const delay = completedQuery.current === term ? editorSearchDelay : querySearchDelay;
    const timer = setTimeout(() => { void search(); }, delay);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [open, term, tabs]);

  function choose(result: TabMatch) {
    setChosen(result);
    selectTab(result.id);
  }

  useLayoutEffect(() => {
    if (!chosen || chosen.id !== currentId) return;
    if (activeTab?.content == null) {
      if (!activeTab || activeTab.state === "error") setChosen(null);
      return;
    }
    setChosen(null);
    const editor = TextAreaElement();
    if (editor?.dataset.tabId !== chosen.id) return;
    if (!chosen.match || editor.value.slice(chosen.match.start, chosen.match.end) !== chosen.match.text) {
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
  }, [chosen, currentId, activeTab]);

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
      <div className="space-y-2 border-b border-border/70 px-4 pt-3 pb-2">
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
          {term && (!currentResults ? "Searching…" : matches.length === 0 ? "No matching tabs" : matches.length + " matching " +
            (matches.length === 1 ? "tab" : "tabs"))}
        </p>
      </div>
        {matches.length > 0 && (
          <ul className="min-h-0 flex-1 space-y-1.5 overflow-y-auto px-3 py-2">
            {matches.map((result) => (
              <li key={result.id}>
                <button
                  type="button"
                  className="grid w-full gap-1 rounded-md px-3 py-2.5 text-left text-sm hover:bg-accent focus-visible:bg-accent"
                  onClick={() => choose(result)}
                >
                  <span className="truncate font-semibold">{result.name}</span>
                  {result.path && <span className="truncate text-[11px] text-muted-foreground" title={result.path}>{result.path}</span>}
                  {result.match && (
                    <span className="mt-0.5 line-clamp-2 wrap-anywhere text-xs leading-relaxed text-muted-foreground">
                      {result.match.before}
                      <mark className="rounded-sm bg-amber-200 text-amber-950 dark:bg-amber-300/25 dark:text-amber-100">
                        {result.match.text}
                      </mark>
                      {result.match.after}
                    </span>
                  )}
                </button>
              </li>
            ))}
          </ul>
        )}
    </aside>
  );
}
