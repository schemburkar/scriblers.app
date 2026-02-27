# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Commands

```bash
# Desktop app dev (Tauri + React hot reload)
npm run tauri dev

# Web-only dev (marketing site, no Tauri)
npm run dev:web           # http://localhost:5173

# Production builds
npm run tauri build       # Generates installers in src-tauri/target/release/bundle/
npm run build:web         # Web-only build → dist-web/

# Preview web build
npm run preview:web
```

There are no lint or test commands configured in this project.

## Architecture

Scriblers is a **Tauri 2 + React 19 + TypeScript** desktop notepad with a dual build mode:

- **Desktop (`npm run tauri dev`):** Full app with Tauri backend, file I/O, and native dialogs. Entry: `src/App.tsx`.
- **Web (`npm run dev:web`):** Static marketing site only (no editor). Entry: `src/web/router.tsx`.

The split is controlled by `__IS_WEB__` global injected by Vite (`vite.config.ts`), branched in `src/main.tsx`.

### State Management

All tab/file state lives in `src/components/tab-provider.tsx` — a single React Context (`TabContext`) that is the source of truth. Consume it everywhere via `useTabs()`.

Core state shape:
```typescript
tabs: Map<string, Tab>   // keyed by UUID
currentId: string        // active tab ID
theme: "dark" | "light"
```

State changes always go through the context functions (`text`, `selectTab`, `closeTab`, etc.), which simultaneously update in-memory state and persist to Tauri stores.

### Persistence (Three Stores)

All persistence uses Tauri's `plugin-store` (lazy-loaded async JSON files), wrapped in `src/lib/store.ts`:

| Store | File | Contents |
|---|---|---|
| `OpenFileStore()` | `openFiles.json` | Per-tab: `{ name, path, content }` |
| `FileOrderStore()` | `fileorder.json` | `{ order: string[], selected: string }` |
| `SettingsStore()` | `settings.json` | `{ theme }` |

Content is only persisted for unsaved/modified tabs. Saved files are read from disk at startup.

### Editor (text.tsx)

Each tab has its own `<Textarea>` DOM node kept permanently mounted, wrapped in React 19's `<Activity mode="visible|hidden">`. This preserves the browser's native undo history per tab across tab switches. The active textarea is identified by `data-active="true"` — used by `TextAreaElement()` in `src/lib/text-area-helper.ts` and by `menu-bar.tsx` for copy/paste/cut/select-all.

### Keyboard Shortcuts

Defined in `src/lib/tab-switch.ts` (`useKeyboardShortcuts` hook, called from `MenuBar`). Ctrl+Tab opens a tab-switcher dialog after 200ms hold; releasing Ctrl confirms selection.

### Tauri Backend

`src-tauri/src/lib.rs` exposes two commands to the frontend:
- `get_cli_arg()` — file path passed via CLI on launch
- `allow_new_path(path)` — grants FS scope for a new file path

Single-instance enforcement is handled by `plugin-single-instance`, which emits a `new-file-open` event to the existing window when a second instance is launched with a file argument. `TabProvider` listens for this event.

### Version Bumping

Version must be updated in 6 places: `package.json`, `package-lock.json` (2 occurrences), `src/web/data.ts`, `src/components/menu-bar.tsx` (About dialog title), `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`. `Cargo.lock` updates automatically on next build.
