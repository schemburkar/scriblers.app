# Scriblers Native

The Windows desktop app uses Rust, eframe/egui and Ropey. It runs without Node, a JavaScript engine or a WebView. The Windows x64 build is the tested target.

## Run from the repository root

Use stable Rust with the MSVC toolchain, Visual Studio C++ build tools, Windows SDK and CMake.

```powershell
cargo run --locked --release --manifest-path native/Cargo.toml
```

For a clean test profile, set `$env:SCRIBLERS_NATIVE_HOME = "$PWD\native\target\trial"` before launching. This disables legacy import and automatic update checks. Each profile has a separate instance lock. Other launches forward their file arguments to the running instance.

The production profile is `%APPDATA%\app.scriblers\native`. On first launch it imports the saved Tauri stores from the parent folder, including tab order, groups, selected tab, linked paths, unsaved drafts and theme. The source stores and the separate `app.scriblers.native` preview profile stay untouched. Future launches use the committed native session. Changes made later in Tauri or the preview are not synchronized. In-memory undo history and WebView-only preferences do not transfer. **Linked files still point to the originals.** Save and Rename operate on those files. Use copies for side-by-side testing.

## What the port covers

| Area | Behavior |
| --- | --- |
| Sidebar | Collapsible rail, named colored groups, collapse, reorder, drag handles, group movement, ungroup, context menus and tab indicators |
| Tabs | Independent editor state, scroll, selection, undo/redo, duplicate, rename, close, ordered Ctrl+Tab switcher with delayed overlay |
| Files | Open dialog and multi-file drops, CLI and single-instance handoff, lazy linked tabs, reload, Save, Save As, copy name/path, conflict detection |
| Editor | Viewport rendering, background layout indexing, UTF-8, CRLF, tab insertion, clipboard, keyboard and pointer selection, word wrap, zoom, Windows spelling checks and suggestions |
| Search | Ctrl+Shift+F, cancellable literal search across titles, drafts and unopened linked files, previews and jump to first match per tab |
| Recovery | Background draft snapshots, atomic manifest replacement, close-time flush, per-tab caret and selection restore, theme, zoom and view preferences |
| Desktop | Light and dark themes, system default on first use, status bar, shortcuts, credits, Windows installer, Open With registration and Tauri-compatible installer signature verification |

## Keyboard and accessibility

On Windows, the compact title bar combines the app menu and window controls. Uncheck **View → Compact title bar** to use the system frame for the current session.

- Press **F6** to move between the editor and the active sidebar row. Use **Up** and **Down** to navigate and **Enter** to activate. **Left** and **Right** collapse and expand folders.
- **Alt+Up** and **Alt+Down** reorder the focused sidebar item. **Ctrl+Shift+H** toggles drag handles.
- **Ctrl++**, **Ctrl+−** and **Ctrl+0** zoom in, zoom out and reset the editor text size.
- Windows accessibility tools receive named controls, file state, folder expansion, and the editor's visible text and selection. For large documents, the accessibility tree follows the viewport. Selections that extend offscreen are clipped to that range.

## Verify

```powershell
cargo fmt --manifest-path native/Cargo.toml --check
cargo clippy --locked --manifest-path native/Cargo.toml --all-targets -- -D warnings
cargo test --locked --release --manifest-path native/Cargo.toml -- --include-ignored --nocapture
```

The opt-in load test writes 256 MiB of UTF-8 data with 16,777,216 newline-terminated records to a temporary file. It starts a background read, switches to a new tab, runs headless egui frames and times the first frame on returning to the file. It measures CPU work, excluding OS window composition and GPU presentation. The file may be in the OS cache. Results vary by machine.

## Idle rendering and profiling

The editor uses a steady caret while focused. File launches arrive through filesystem notifications. Search schedules a debounce deadline, and workers wake the UI on completion. Minimized windows still process saves and launch requests.

Set `SCRIBLERS_FRAME_LOG` to a writable file path before starting the native app to trace egui frames. The first column is elapsed microseconds. Each line includes the UI thread ID, cumulative Windows UI thread CPU time, draw duration, event count, focus, minimized state and repaint causes. The trace replaces the file at startup. Leave the variable unset for normal use. Driver and worker CPU are separate from UI thread time.

See [Windows benchmarking](bench/README.md) for the isolated process-tree comparison.

## Windows packaging and upgrades

Run `./native/package.ps1` with NSIS 3 and WiX 3.14.1 installed. Use `-MakeNsis` for a custom NSIS path. The MSI build reads the WiX installation root from `WIX`, searches for `candle.exe` on PATH, then checks the Tauri tool cache. The release folder contains `scriblers.exe` and two x64 installers. Neither uses Authenticode.

| Installer | Scope | Update entry |
| --- | --- | --- |
| `Scriblers_0.3.0_x64_en-US.msi` | Per machine, may require administrator approval | `windows-x86_64-msi` |
| `Scriblers_0.3.0_x64-setup.exe` | Per user | `windows-x86_64-nsis` |

The MSI keeps the published 0.2.0 UpgradeCode, machine scope and executable component. A registry marker identifies the installed MSI executable for subsequent updates. The generic `windows-x86_64` entry remains MSI for older clients. Both installers use the existing Scriblers identity and keep the application data directory.

The Windows workflow runs on desktop changes to main. It builds both installers, signs the updater payloads with the existing Tauri key and stages a draft GitHub release. For a local equivalent use `./native/package.ps1 -Sign` with the signing environment configured. The release requires both installers, their two detached signatures and `latest.json`. The native updater verifies the installer signature and signed version.

Before publishing, exercise an installed 0.2.0 MSI upgrade, a per-user NSIS upgrade and a subsequent launch in each profile. Check the install path, file associations, shortcuts, drafts and linked documents, then test uninstall. Keep the previous installer available. Reopening Tauri reads its old snapshot, without edits made later in the native app.

## Remaining parity checks

- The native editor uses a fixed cell grid. Lines over 4,096 characters use arithmetic wrapping and single-cell tabs. Windows uses DirectWrite for complex editor runs and color emoji. Bidirectional selection, wrap boundaries, IME and assistive technology need side-by-side testing. The undo stack retains 100 edit groups per tab during the session.
- A loaded file resides in memory. The port virtualizes rendering and processes I/O off the UI thread. Very large clipboard operations, editing while wrap indexes rebuild, and files near the machine's memory limit need further testing.
- The title bar, native menus and dialogs differ visually from the WebView. Closing or reloading an edited tab asks before discarding changes. The file status counts Unicode scalar values, while JavaScript counts UTF-16 code units.
- Windows spell checking depends on installed language support. Other platforms have no spelling provider here. macOS and Linux builds have not been validated.
- The installer was built locally. Installation, upgrade, uninstall, signed release publishing, live update, and Explorer drag-and-drop still need end-to-end verification. Automated file-drop tests inject egui drop events. No production release was changed.

Keep the release in draft until the installed upgrade checks pass.
