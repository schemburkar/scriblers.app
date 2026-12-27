# Scriblers

Scriblers is an offline plain-text editor for Windows. Write in several tabs, group related notes, and search across open files and unsaved drafts. Each tab keeps its own selection and undo history while the app is open.

[Website](https://scriblers.app) · [Download the Windows x64 MSI](https://scriblers.app/download/windows) · [All published installers](https://github.com/schemburkar/scriblers.app/releases/latest)

## Installing and updating

Use the MSI for a machine-wide installation. Windows may ask for administrator approval. When a per-user setup EXE is available, it installs for the current account. Existing users can choose **Help → Check for updates** to stay on their installation type.

The first native launch imports saved Tauri tabs, groups and drafts. It leaves the old stores intact. Unsaved edits made after migration are stored separately, so switching back to an older build will reopen an earlier snapshot.

## Project layout

| Directory | Purpose |
| --- | --- |
| [native](native/) | Windows desktop app in Rust, including the editor, updater, MSI and NSIS packaging |
| [src/web](src/web/) and [functions](functions/) | Public website, interactive preview and download routing |
| [src-tauri](src-tauri/) and the legacy React desktop components in [src](src/) | Previous desktop client retained for migration testing and the [comparison benchmark](native/bench/) |

Only the Rust desktop project produces new Windows releases. The website has its own Vite build. Installer links follow the latest published GitHub release and exclude drafts.

## Development

For the desktop app, use stable Rust with the Windows MSVC toolchain. Run from the repository root in PowerShell with an isolated test profile.

```powershell
$env:SCRIBLERS_NATIVE_HOME = "$PWD\native\target\trial"
cargo run --locked --release --manifest-path native/Cargo.toml
```

See the [native build and upgrade guide](native/README.md) for testing and packaging.

For the public website, install Node.js and run the following commands.

```sh
npm ci
npm run dev:web
npm run build:web
```

Cloudflare Pages serves `dist-web` and the download function. Local Vite previews link to the GitHub releases page.

## Keyboard Shortcuts

| Shortcut          | Action              |
|-------------------|---------------------|
| Ctrl + N          | New Tab             |
| Ctrl + Tab        | Switch Tabs (hold Ctrl to cycle) |
| Ctrl + S          | Save File           |
| Ctrl + W          | Close Current Tab   |
| Ctrl + T          | Toggle Dark Mode    |


## Contributing

We welcome contributions! Please follow these steps:
1. Fork the project.
1. Create your Feature Branch (git checkout -b feature/AmazingFeature).
1. Commit your changes (git commit -m 'Add some AmazingFeature').
1. Push to the Branch (git push origin feature/AmazingFeature).
1. Open a Pull Request

## Development Guidelines
Follow the Conventional Commits specification.

1. Ensure TypeScript types are strictly defined (no any).
1. Run the checks for the project you changed before submitting a PR.


## License
Distributed under the GNU AGPLv3 License. See LICENSE for more information.

## Privacy
Works offline, no content analysis or any tracking. 

  
  


*Built with ❤️ for writers and developers.*
