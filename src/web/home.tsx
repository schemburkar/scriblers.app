import { useState } from "react";
import {
  ArrowDown, ArrowDownToLine, ArrowRight, ChevronDown, FileText, Folder,
  GripVertical, LockKeyhole, Minus, ScanLine, Search, ShieldCheck, Square, X, ZoomIn, ZoomOut,
} from "lucide-react";
import { windowsInstaller } from "./data";

const notes = [
  { id: "launch", name: "Launch checklist.txt", color: "lilac", text: "Launch checklist\n\n[ ] Confirm the launch date with Alex\n[x] Update the download page\n[x] Export screenshots in both themes\n[ ] Send the release notes\n\nKeep the announcement short. Lead with\nwhat changed and where to try it." },
  { id: "release", name: "Release notes.txt", color: "lilac", text: "Release notes\n\nThis update adds tab groups and the ability\nto search across open notes.\n\nBefore launch\n[ ] Run the installer on a clean machine\n[ ] Review the shortcuts in the help menu" },
  { id: "scratch", name: "Ideas for later", color: "mint", text: "Ideas for later\n\nA reading list for the train.\nA quieter way to plan the week.\nA place to keep lines I want to remember." },
  { id: "meeting", name: "Monday notes.txt", color: "mint", text: "Monday notes\n\nAlex will confirm the launch date on Thursday.\nKeep the first announcement to three lines.\n\nNext meeting\nBring the final screenshots." },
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
          <div className="preview-menu" aria-hidden="true"><span>File</span><span>Edit</span><span>View</span><span>Help</span></div>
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
            <pre aria-label={active.name}>{active.text}</pre>
            <div className="preview-status">
              <span className="preview-status-name" title={active.name}>{active.name}</span>
              <span className="preview-save-state">
                <i className={active.id === "scratch" ? "is-new" : ""} aria-hidden="true" />
                {active.id === "scratch" ? "New" : "Saved"}
              </span>
              <span className="preview-count">{active.text.split("\n").length} lines · {active.text.length} chars</span>
              <span className="preview-zoom"><ZoomOut size={12} /> 100% <ZoomIn size={12} /></span>
            </div>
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
      <div className="stage-caption"><span>Interactive preview</span><span>Try searching for <button type="button" onClick={() => setQuery("launch")}>launch</button> or <button type="button" onClick={() => setQuery("Alex")}>Alex</button>.</span></div>
    </div>
  );
}

const features = [
  { title: "Give drafts a name", description: "Start writing, name the tab, and come back later. Scriblers restores your open drafts.", icon: FileText, color: "lilac" },
  { title: "Group what belongs together", description: "Color-code related tabs and drag them into the order you want.", icon: Folder, color: "mint" },
  { title: "Find the words you remember", description: "Search the text of every open tab, including unsaved drafts.", icon: Search, color: "sand" },
];

const writingFeatures = [
  { title: "Private by default", description: "Your notes stay on your device. Write and search offline without an account.", icon: LockKeyhole, color: "lilac" },
  { title: "Distraction-free writing", description: "A plain-text editor with a clean writing area and keyboard shortcuts for everyday actions.", icon: ScanLine, color: "mint" },
  { title: "Drafts autosave", description: "Scriblers saves draft changes in the background and restores your open drafts when you return.", icon: ShieldCheck, color: "sand" },
];

function FeatureSection({ id, heading, items }: { id: string; heading: string; items: typeof features }) {
  return (
    <section id={id} className="site-features" aria-labelledby={id + "-title"}>
      <h2 id={id + "-title"}>{heading}</h2>
      <div className="feature-grid">
        {items.map(({ title, description, icon: Icon, color }) => (
          <article key={title}>
            <span className={`feature-icon ${color}`}><Icon size={20} aria-hidden="true" /></span>
            <h3>{title}</h3>
            <p>{description}</p>
          </article>
        ))}
      </div>
    </section>
  );
}

export function Home() {
  return (
    <main className="site-main">
      <section className="site-hero" aria-labelledby="hero-title">
        <div>
          <p className="site-platform"><span /> A lightweight notepad for Windows</p>
          <h1 id="hero-title">Fast, simple,<br /><em>tabbed</em> writing.</h1>
        </div>
        <div className="hero-intro">
          <p>Open a dozen notes. Group the ones that belong together. Find the line you were looking for.</p>
          <div className="hero-actions">
            <a className="site-primary" href={windowsInstaller}><ArrowDownToLine size={17} /> Download for Windows</a>
            <a className="site-inline" href="#preview">Try the preview <ArrowDown size={15} /></a>
          </div>
        </div>
      </section>
      <WorkspacePreview />
      <FeatureSection id="features" heading="A little order for your open notes." items={features} />
      <FeatureSection id="writing" heading="A quiet place to write." items={writingFeatures} />
      <section className="site-bottom">
        <h2>Open a fresh tab.</h2>
        <a className="site-primary" href={windowsInstaller}>Download Windows MSI · x64 <ArrowRight size={17} /></a>
      </section>
    </main>
  );
}
