import { useState } from "react";
import {
  ArrowDown, ArrowDownToLine, ArrowRight, ArrowUpRight, ChevronDown, FileText, Folder,
  GripVertical, LockKeyhole, Minus, Search, Square, X,
} from "lucide-react";
import { latestRelease } from "./data";

const notes = [
  { id: "launch", name: "Launch checklist.txt", color: "lilac", text: "Launch checklist\n\n[ ] Confirm the launch date with Maya\n[x] Update the download page\n[x] Export screenshots in both themes\n[ ] Send the release notes\n\nKeep the announcement short. Lead with\nwhat changed and where to try it." },
  { id: "release", name: "Release notes.txt", color: "lilac", text: "Release notes\n\nThis update adds tab groups and the ability\nto search across open notes.\n\nBefore launch\n[ ] Run the installer on a clean machine\n[ ] Review the shortcuts in the help menu" },
  { id: "scratch", name: "Ideas for later", color: "mint", text: "Ideas for later\n\nA reading list for the train.\nA quieter way to plan the week.\nA place to keep lines I want to remember." },
  { id: "meeting", name: "Monday notes.txt", color: "mint", text: "Monday notes\n\nMaya will confirm the launch date on Thursday.\nKeep the first announcement to three lines.\n\nNext meeting\nBring the final screenshots." },
  { id: "links", name: "Links.txt", color: "neutral", text: "Links\n\nProject repository\nhttps://github.com/schemburkar/scriblers.app" },
];

function Highlight({ text, query }: { text: string; query: string }) {
  if (!query) return text;
  const pattern = new RegExp("(" + query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + ")", "gi");
  return text.split(pattern).map((part, index) =>
    index % 2 === 1 ? <mark key={index}>{part}</mark> : part,
  );
}

function WorkspacePreview() {
  const [active, setActive] = useState(notes[0]);
  const [query, setQuery] = useState("launch");
  const term = query.trim();
  const results = term
    ? notes.flatMap((note) => {
        const line = note.text.split("\n").slice(1).find((part) =>
          part.toLowerCase().includes(term.toLowerCase()));
        if (!line && !note.name.toLowerCase().includes(term.toLowerCase())) return [];
        return [{ note, line }];
      })
    : [];

  const tabRow = (note: typeof notes[number]) => (
    <button key={note.id} type="button" className="preview-tab" aria-pressed={active.id === note.id} onClick={() => setActive(note)}>
      <GripVertical size={12} className="preview-grip" aria-hidden="true" />
      <FileText size={14} className={`note-icon ${note.color}`} aria-hidden="true" />
      <span>{note.name}</span>
    </button>
  );

  return (
    <div className="workspace-stage" id="preview">
      <div className="workspace">
        <div className="preview-titlebar">
          <span><img src="/Square71x71Logo.png" width="17" height="17" alt="" /> Scriblers</span>
          <div aria-hidden="true"><Minus size={12} /><Square size={10} /><X size={13} /></div>
        </div>
        <div className="preview-body">
          <nav className="preview-files" aria-label="Preview files">
            <p className="preview-label">Files</p>
            <div className="preview-group"><Folder size={15} className="note-icon lilac" /> Studio <ChevronDown size={13} /></div>
            {notes.slice(0, 2).map(tabRow)}
            <div className="preview-group"><Folder size={15} className="note-icon mint" /> Personal <ChevronDown size={13} /></div>
            {notes.slice(2, 4).map(tabRow)}
            <div className="preview-ungrouped">{tabRow(notes[4])}</div>
          </nav>
          <div className="preview-editor">
            <div className="preview-file-title"><FileText size={14} className={`note-icon ${active.color}`} /> {active.name}</div>
            <pre aria-label={active.name}><Highlight text={active.text} query={term} /></pre>
            <div className="preview-status"><span>{active.text.split("\n").length} lines</span><span>Plain text</span><span>100%</span></div>
          </div>
          <div className="preview-search">
            <p className="preview-label">Search Open Tabs</p>
            <label className="preview-query"><Search size={15} /><input aria-label="Search sample notes" value={query} onChange={(event) => setQuery(event.target.value)} /></label>
            <p className="preview-result-count" aria-live="polite">{term ? `${results.length} matching ${results.length === 1 ? "tab" : "tabs"}` : "Search the sample notes"}</p>
            {results.map(({ note, line }) => (
              <button type="button" key={note.id} className="preview-result" onClick={() => setActive(note)}>
                <strong>{note.name}</strong>
                {line && <span><Highlight text={line} query={term} /></span>}
              </button>
            ))}
          </div>
        </div>
      </div>
      <div className="stage-caption"><span>Interactive preview</span><span>Try searching for <button type="button" onClick={() => setQuery("launch")}>launch</button> or <button type="button" onClick={() => setQuery("Maya")}>Maya</button>.</span></div>
    </div>
  );
}

const features = [
  { title: "Give drafts a name", description: "Start writing, name the tab, and come back later. Scriblers restores your open drafts.", icon: FileText, color: "lilac" },
  { title: "Group what belongs together", description: "Color-code related tabs and drag them into the order you want.", icon: Folder, color: "mint" },
  { title: "Find the words you remember", description: "Search the text of every open tab, including unsaved drafts.", icon: Search, color: "sand" },
];

export function Home() {
  return (
    <main className="site-main">
      <section className="site-hero" aria-labelledby="hero-title">
        <div>
          <p className="site-platform"><span /> Plain-text notepad for Windows</p>
          <h1 id="hero-title">Keep a tab <em>on it.</em></h1>
        </div>
        <div className="hero-intro">
          <p>Open a dozen notes. Group the ones that belong together. Find the line you were looking for.</p>
          <div className="hero-actions">
            <a className="site-primary" href={latestRelease}><ArrowDownToLine size={17} /> Download for Windows</a>
            <a className="site-inline" href="#preview">Try the preview <ArrowDown size={15} /></a>
          </div>
        </div>
      </section>
      <WorkspacePreview />
      <section id="features" className="site-features" aria-labelledby="features-title">
        <h2 id="features-title">A little order for your open notes.</h2>
        <div className="feature-grid">
          {features.map(({ title, description, icon: Icon, color }) => (
            <article key={title}>
              <span className={`feature-icon ${color}`}><Icon size={20} /></span>
              <h3>{title}</h3>
              <p>{description}</p>
            </article>
          ))}
        </div>
      </section>
      <section className="site-local">
        <LockKeyhole size={22} />
        <div><h2>Your notes stay on your device.</h2><p>Write, organize, and search offline. No account required.</p></div>
        <a className="site-inline" href="https://github.com/schemburkar/scriblers.app">View source <ArrowUpRight size={16} /></a>
      </section>
      <section className="site-bottom">
        <h2>Open a fresh tab.</h2>
        <a className="site-primary" href={latestRelease}>Get Scriblers <ArrowRight size={17} /></a>
      </section>
    </main>
  );
}
