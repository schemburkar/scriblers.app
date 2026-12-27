# Windows desktop benchmark

Run these commands from the repository root in PowerShell 7.3 or newer. Use an unlocked desktop with the PowerShell window in the foreground. Leave mouse and keyboard input idle while the test runs. Keep display scaling and power settings fixed between runs.

```powershell
cargo build --release --manifest-path native/Cargo.toml
$previousTarget = $env:CARGO_TARGET_DIR
$env:CARGO_TARGET_DIR = Join-Path $PWD 'src-tauri/target-benchmark'
try {
    npm run tauri -- build --no-bundle --config native/bench/tauri.conf.json
    if ($LASTEXITCODE -ne 0) { throw 'Tauri build failed' }
} finally {
    $env:CARGO_TARGET_DIR = $previousTarget
}

pwsh -NoProfile -File native/bench/Measure-Scriblers.ps1 `
    -NativeExe native/target/release/scriblers-native.exe `
    -TauriExe src-tauri/target-benchmark/release/scriblers.exe `
    -Trials 3 -LargeMiB 4 -IdleSeconds 15 -Actions 15
```

Use `-Trials 1 -LargeMiB 1 -IdleSeconds 3 -Actions 3` for a quick check. Use `-Variant Native` or `-Variant Tauri` with its corresponding executable path to measure one executable. The default is `Both`. The harness exercises only the executables it starts and writes byte-identical fixture documents into separate trial directories. Native uses `SCRIBLERS_NATIVE_HOME`. Tauri uses a dedicated bundle identifier and WebView2 profile. Its test-only roaming directory is archived beside the test directory in Windows roaming application data after the process exits. A pre-existing benchmark instance or roaming test profile causes the harness to stop. The updater endpoint points to loopback in the Tauri test build. Native skips its scheduled update check under the profile override.

Each invocation prints a new results directory. `-OutputDirectory` selects the existing parent directory. The harness retains raw samples on failure for diagnosis. The output files are:

- `run.json` contains executable hashes and run parameters.
- `idle.csv` contains repeated process-tree measurements with two small tabs, sampled focused, visible but unfocused, and minimized. `FocusedLarge` repeats focused sampling after opening the large fixture as a third tab. Private working set comes from Windows performance counters and private commit from process private bytes. CPU is the sum of processor-time deltas across continuing tree processes, expressed as a percentage of one logical processor. The first CPU sample is empty.
- `latency.csv` records time to a visible window, time to the first document's visible editor text, Ctrl+Tab to the expected document repaint, and a single character insertion to the first visible change in the large document. Ctrl+Tab includes a fixed 25 ms key hold. The final edit is saved and checked against the fixture size.

Use medians by variant and state for idle comparisons and report latency distributions by metric. Visual timings include input injection, display refresh, and capture polling. Startup uses fresh app profiles with the machine's current OS file cache. Process-tree sampling can miss subprocesses that start and exit between snapshots.
