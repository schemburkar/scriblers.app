#Requires -Version 7.3
[CmdletBinding()]
param(
    [string] $NativeExe,
    [string] $TauriExe,
    [ValidateSet('Native', 'Tauri', 'Both')] [string] $Variant = 'Both',
    [ValidateRange(1, 10)] [int] $Trials = 1,
    [ValidateRange(1, 64)] [int] $LargeMiB = 4,
    [ValidateRange(3, 120)] [int] $IdleSeconds = 10,
    [ValidateRange(2, 100)] [int] $Actions = 10,
    [string] $OutputDirectory = [IO.Path]::GetTempPath()
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (!$IsWindows -or ![Environment]::UserInteractive) { throw 'Run on an unlocked Windows desktop.' }

$identifier = 'app.scriblers.benchmark'
$nativeHash = $null
$tauriHash = $null
if ($Variant -ne 'Tauri') {
    if (!$NativeExe) { throw 'Supply the native release executable with -NativeExe.' }
    $NativeExe = (Resolve-Path -LiteralPath $NativeExe).ProviderPath
    if ([IO.Path]::GetFileName($NativeExe) -ne 'scriblers.exe' -or
        ![Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($NativeExe)).Contains('SCRIBLERS_NATIVE_HOME')) {
        throw 'Supply the Scriblers Native release executable.'
    }
    $nativeHash = (Get-FileHash -LiteralPath $NativeExe).Hash
}
if ($Variant -ne 'Native') {
    if (!$TauriExe) { throw 'Supply the isolated Tauri release executable with -TauriExe.' }
    $TauriExe = (Resolve-Path -LiteralPath $TauriExe).ProviderPath
    if ($Variant -eq 'Both' -and $NativeExe -eq $TauriExe) {
        throw 'Supply separate Scriblers Native and Scriblers Tauri release executables.'
    }
    if (![Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($TauriExe)).Contains($identifier)) {
        throw 'The Tauri executable must be built with native/bench/tauri.conf.json.'
    }
    $tauriHash = (Get-FileHash -LiteralPath $TauriExe).Hash
}
Add-Type -AssemblyName System.Windows.Forms
$drawingReferences = @(
    'System.Runtime.dll', 'System.Drawing.dll', 'System.Drawing.Common.dll', 'System.Drawing.Primitives.dll'
)
$drawingReferences += @(Get-ChildItem -LiteralPath $PSHOME -Filter 'System.Private.Windows.*.dll' |
    Select-Object -ExpandProperty FullName)
if (!('ScriblersBench' -as [type])) {
    Add-Type -Path (Join-Path $PSScriptRoot 'Windows.cs') -ReferencedAssemblies $drawingReferences
}

$profileMutex = $null
if (![Threading.Mutex]::TryOpenExisting('scriblers-benchmark-harness', [ref] $profileMutex)) {
    $profileMutex = [Threading.Mutex]::new($false, 'scriblers-benchmark-harness')
}
try { $exclusive = $profileMutex.WaitOne(0) }
catch [Threading.AbandonedMutexException] { $exclusive = $true }
if (!$exclusive) { $profileMutex.Dispose(); throw 'Another benchmark run is active.' }

function Assert-TestInstanceStopped {
    $instanceMutex = $null
    if ([Threading.Mutex]::TryOpenExisting("$identifier-sim", [ref] $instanceMutex)) {
        $instanceMutex.Dispose()
        throw 'A Tauri benchmark instance is already running. Close it before benchmarking.'
    }
}

function New-Fixtures([string] $Directory) {
    $null = New-Item -ItemType Directory -Path $Directory
    $paths = @('alpha.txt', 'beta.txt', 'large.txt') | ForEach-Object { Join-Path $Directory $_ }
    $lines = @(
        ('0123456789 + = ' * 8) + "`n"
        ('quick dog | / ' * 8) + "`n"
        ('bench 0123 + = ' * 8) + "`n"
    )
    [IO.File]::WriteAllText($paths[0], $lines[0] * 120)
    [IO.File]::WriteAllText($paths[1], $lines[1] * 120)
    $stream = [IO.File]::Create($paths[2])
    try {
        $block = [Text.Encoding]::ASCII.GetBytes($lines[2] * 4096)
        $remaining = $LargeMiB * 1MB
        while ($remaining -gt 0) {
            $count = [Math]::Min($block.Length, $remaining)
            $stream.Write($block, 0, $count)
            $remaining -= $count
        }
    } finally { $stream.Dispose() }
    return $paths
}

function Start-Editor($Executable, $Document, $Profile, $Variant) {
    $start = [Diagnostics.ProcessStartInfo]::new($Executable)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $Profile
    $start.ArgumentList.Add($Document)
    if ($Variant -eq 'Native') { $start.Environment['SCRIBLERS_NATIVE_HOME'] = $Profile }
    else { $start.Environment['WEBVIEW2_USER_DATA_FOLDER'] = Join-Path $Profile 'webview' }
    return [Diagnostics.Process]::Start($start)
}

function Wait-Until([string] $Description, [scriptblock] $Predicate, [int] $TimeoutSeconds = 30) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        $value = & $Predicate
        if ($value) { return $value }
        Start-Sleep -Milliseconds 8
    } while ($timer.Elapsed.TotalSeconds -lt $TimeoutSeconds)
    throw "Timed out waiting for $Description."
}

function Assert-EditorFocus([IntPtr] $Window) {
    if ([ScriblersBench]::GetForegroundWindow() -ne $Window) {
        throw 'The benchmark editor lost focus. Keep the desktop unlocked and leave input idle.'
    }
}

function Set-EditorFocus([IntPtr] $Window, [switch] $Startup) {
    if ($Startup) {
        $null = Wait-Until 'the startup editor foreground window' {
            $foreground = [ScriblersBench]::GetForegroundWindow()
            if ($foreground -eq $Window) { return $true }
            if ($foreground -eq [IntPtr]::Zero) {
                $null = [ScriblersBench]::SetForegroundWindow($Window)
            }
            return [ScriblersBench]::GetForegroundWindow() -eq $Window
        } 5
        return
    }
    $null = [ScriblersBench]::ShowWindowAsync($Window, 9)
    $null = [ScriblersBench]::SetForegroundWindow($Window)
    $null = Wait-Until "the editor foreground window $Window (initial foreground $([ScriblersBench]::GetForegroundWindow()))" {
        [ScriblersBench]::GetForegroundWindow() -eq $Window
    } 3
}

function Send-Key([IntPtr] $Window, [uint16] $Key, [switch] $Control) {
    if ($Control) { [ScriblersBench]::Key($Window, 0x11, $false) }
    try {
        [ScriblersBench]::Key($Window, $Key, $false)
        [ScriblersBench]::Key($Window, $Key, $true)
        if ($Key -eq 0x09 -and $Control) { Start-Sleep -Milliseconds 25 }
    } finally {
        if ($Control) { [ScriblersBench]::Key($Window, 0x11, $true) }
    }
}

function Wait-Frame([IntPtr] $Window, [string] $Description, [scriptblock] $Matches) {
    $result = Wait-Until $Description {
        Assert-EditorFocus $Window
        $frame = [ScriblersBench]::Capture($Window)
        if (& $Matches $frame) { return @{ Pixels = $frame } }
    }
    return $result
}

function Get-Tree([int] $Root, [switch] $Memory) {
    $inventory = @(Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId)
    $ids = [Collections.Generic.HashSet[int]]::new()
    $null = $ids.Add($Root)
    do {
        $added = $false
        foreach ($item in $inventory) {
            if ($ids.Contains([int] $item.ParentProcessId) -and $ids.Add([int] $item.ProcessId)) {
                $added = $true
            }
        }
    } while ($added)
    $times = @{}
    $commit = 0L
    foreach ($process in @(Get-Process -Id @($ids) -ErrorAction SilentlyContinue)) {
        try {
            $times["$($process.Id):$($process.StartTime.Ticks)"] = $process.TotalProcessorTime.TotalMilliseconds
            $commit += $process.PrivateMemorySize64
        } catch [InvalidOperationException] {} finally { $process.Dispose() }
    }
    $workingSet = 0L
    $memoryCounters = 0
    if ($Memory) {
        foreach ($counter in Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Property IDProcess,WorkingSetPrivate) {
            if ($ids.Contains([int] $counter.IDProcess)) {
                $workingSet += [long] $counter.WorkingSetPrivate
                $memoryCounters++
            }
        }
    }
    return @{ Times = $times; Commit = $commit; WorkingSet = $workingSet; MemoryCounters = $memoryCounters }
}

function Measure-Idle([int] $Root, [string] $State, [scriptblock] $Verify) {
    Start-Sleep -Milliseconds 1500
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $previousTime = $null
    $previous = $null
    while ($clock.Elapsed.TotalSeconds -lt $IdleSeconds -or $null -eq $previousTime) {
        & $Verify
        $sample = Get-Tree $Root -Memory
        $timestamp = $clock.Elapsed.TotalMilliseconds
        $cpu = $null
        if ($null -ne $previous) {
            $cpuMs = 0.0
            foreach ($key in $sample.Times.Keys) {
                if ($previous.Times.ContainsKey($key)) {
                    $cpuMs += [Math]::Max(0, $sample.Times[$key] - $previous.Times[$key])
                }
            }
            $cpu = [Math]::Round(100 * $cpuMs / ($timestamp - $previousTime), 4)
        }
        if ($sample.Times.Count -eq 0 -or $sample.MemoryCounters -eq 0) {
            throw "No Windows process counters available for $State."
        }
        $idle.Add([pscustomobject] @{
            Variant = $variant; Trial = $trial; State = $State; ElapsedMs = $timestamp
            Processes = $sample.Times.Count; MemoryCounters = $sample.MemoryCounters
            PrivateWorkingSetMiB = [Math]::Round($sample.WorkingSet / 1MB, 3)
            PrivateCommitMiB = [Math]::Round($sample.Commit / 1MB, 3)
            CpuPercentOfOneLogicalProcessor = $cpu
        })
        $previous = $sample
        $previousTime = $timestamp
        Start-Sleep -Milliseconds 650
    }
}

function Add-Latency([string] $Metric, [int] $Action, [double] $Milliseconds) {
    $latency.Add([pscustomobject] @{
        Variant = $variant; Trial = $trial; Metric = $Metric; Action = $Action
        Milliseconds = [Math]::Round($Milliseconds, 3)
    })
}

function Open-Next($Executable, $Document, $Profile, $Variant) {
    $forward = Start-Editor $Executable $Document $Profile $Variant
    try {
        if (!$forward.WaitForExit(12000) -or $forward.ExitCode -ne 0) {
            if (!$forward.HasExited) { $forward.Kill($true) }
            throw "The secondary launch failed to forward $Document."
        }
    } finally { $forward.Dispose() }
}

function Measure-Variant($Executable, $Variant, $Trial, $RunDirectory, $WorkingArea) {
    $directory = Join-Path $RunDirectory "$Trial-$Variant"
    $profile = Join-Path $directory 'profile'
    $null = New-Item -ItemType Directory -Path $profile
    $documents = New-Fixtures (Join-Path $directory 'documents')
    $process = $null
    $focusWindow = $null
    Write-Host "$Variant trial $Trial"
    try {
        if ($Variant -eq 'Tauri') { Assert-TestInstanceStopped }
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $process = Start-Editor $Executable $documents[0] $profile $Variant
        $window = Wait-Until 'the first visible editor window' {
            $process.Refresh()
            if ($process.HasExited) { throw "Editor exited during startup ($($process.ExitCode))." }
            $handle = $process.MainWindowHandle
            if ($handle -ne [IntPtr]::Zero -and [ScriblersBench]::IsWindowVisible($handle) -and $process.MainWindowTitle -like '*Scriblers*') { $handle }
        }
        Add-Latency 'StartupWindowVisible' 1 $timer.Elapsed.TotalMilliseconds
        Set-EditorFocus $window -Startup
        $null = Wait-Frame $window 'the first document to paint' {
            param($frame)
            [ScriblersBench]::Ink($frame) -ge 1500
        }
        Add-Latency 'StartupDocumentVisible' 1 $timer.Elapsed.TotalMilliseconds

        $width = [Math]::Min(1180, $WorkingArea.Width - 28)
        $height = [Math]::Min(760, $WorkingArea.Height - 115)
        if (![ScriblersBench]::MoveWindow($window, $WorkingArea.Left + 12, $WorkingArea.Top + 12,
                                        $width, $height, $true)) {
            throw 'Could not resize the benchmark editor.'
        }
        Start-Sleep -Milliseconds 300
        $alpha = [ScriblersBench]::Capture($window)
        Open-Next $Executable $documents[1] $profile $Variant
        $beta = (Wait-Frame $window 'the second document to paint' {
            param($frame)
            [ScriblersBench]::Ink($frame) -ge 1500 -and [ScriblersBench]::Differences($alpha, $frame) -ge 1500
        }).Pixels
        Start-Sleep -Milliseconds 350

        # Remove a default blank tab if a build opened it before the CLI document arrived.
        Send-Key $window 0x09 -Control
        Start-Sleep -Milliseconds 200
        $next = (Wait-Frame $window 'the first tab switch' {
            param($frame)
            [ScriblersBench]::Differences($beta, $frame) -ge 1500
        }).Pixels
        if ([ScriblersBench]::Ink($next) -lt 400) {
            Send-Key $window 0x57 -Control
            $next = (Wait-Frame $window 'a document after closing the blank startup tab' {
                param($frame)
                [ScriblersBench]::Ink($frame) -ge 1500
            }).Pixels
        }
        $onAlpha = [ScriblersBench]::Differences($alpha, $next) -lt 250
        if (!$onAlpha -and [ScriblersBench]::Differences($beta, $next) -ge 250) {
            throw 'The active tab did not match either benchmark document.'
        }

        Measure-Idle $process.Id 'Focused' { Assert-EditorFocus $window }
        $focusWindow = [Windows.Forms.Form]::new()
        $focusWindow.Text = 'Scriblers benchmark focus window'
        $focusWindow.StartPosition = [Windows.Forms.FormStartPosition]::Manual
        $focusWindow.SetBounds($WorkingArea.Left + 12, $WorkingArea.Bottom - 89, 370, 79)
        $focusWindow.Show()
        $focusWindow.Activate()
        [Windows.Forms.Application]::DoEvents()
        Measure-Idle $process.Id 'Unfocused' {
            if ([ScriblersBench]::GetForegroundWindow() -ne $focusWindow.Handle -or
                [ScriblersBench]::IsIconic($window)) {
                throw 'Could not verify the unfocused, visible test state.'
            }
        }
        $null = [ScriblersBench]::ShowWindowAsync($window, 6)
        Measure-Idle $process.Id 'Minimized' {
            if (![ScriblersBench]::IsIconic($window)) { throw 'The editor did not stay minimized.' }
        }
        Set-EditorFocus $window
        $focusWindow.Close()

        for ($action = 1; $action -le $Actions; $action++) {
            [byte[]] $expected = if ($onAlpha) { $beta } else { $alpha }
            $timer.Restart()
            Send-Key $window 0x09 -Control
            $null = Wait-Frame $window 'the expected document after Ctrl+Tab' {
                param($frame)
                [ScriblersBench]::Differences($expected, $frame) -lt 250
            }
            Add-Latency 'TabSwitchVisible' $action $timer.Elapsed.TotalMilliseconds
            $onAlpha = !$onAlpha
            Start-Sleep -Milliseconds 150
        }

        $before = [ScriblersBench]::Capture($window)
        Open-Next $Executable $documents[2] $profile $Variant
        $null = Wait-Frame $window 'the large document to paint' {
            param($frame)
            [ScriblersBench]::Ink($frame) -ge 1500 -and [ScriblersBench]::Differences($before, $frame) -ge 1500
        }
        Start-Sleep -Milliseconds 450
        Measure-Idle $process.Id 'FocusedLarge' { Assert-EditorFocus $window }

        Send-Key $window 0x24 -Control
        for ($line = 0; $line -lt 9; $line++) { Send-Key $window 0x28 }
        Start-Sleep -Milliseconds 250
        $beforeEdit = [ScriblersBench]::Capture($window)
        for ($action = 1; $action -le $Actions; $action++) {
            $timer.Restart()
            Send-Key $window 0x57
            $null = Wait-Frame $window 'a visible edit in the large document' {
                param($frame)
                [ScriblersBench]::Differences($beforeEdit, $frame) -ge 90
            }
            Add-Latency 'LargeEditVisible' $action $timer.Elapsed.TotalMilliseconds
            if ($action -lt $Actions) {
                Send-Key $window 0x5a -Control
                $null = Wait-Frame $window 'undo to restore the large-document pixels' {
                    param($frame)
                    [ScriblersBench]::Differences($beforeEdit, $frame) -lt 85
                }
                Start-Sleep -Milliseconds 150
            }
        }
        Send-Key $window 0x53 -Control
        $null = Wait-Until 'the one-character edit to be saved to the large fixture' {
            ([IO.FileInfo]::new($documents[2])).Length -eq ($LargeMiB * 1MB + 1)
        }
    } finally {
        if ($null -ne $focusWindow) { $focusWindow.Dispose() }
        if ($null -ne $process) {
            if (!$process.HasExited) {
                $null = $process.CloseMainWindow()
                if (!$process.WaitForExit(5000)) {
                    $process.Kill($true)
                    $process.WaitForExit()
                }
            }
            $process.Dispose()
        }
        if ($Variant -eq 'Tauri') {
            Assert-TestInstanceStopped
            if (Test-Path -LiteralPath $testData) {
                $archived = Join-Path ([IO.Path]::GetDirectoryName($testData)) "$identifier.$runId.$Trial"
                $testProfile = Get-Item -LiteralPath $testData -Force
                if (!$testProfile.PSIsContainer -or $testProfile.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint) -or
                    $testProfile.FullName -ne [IO.Path]::Combine($roamingData, $identifier) -or
                    (Test-Path -LiteralPath $archived)) {
                    throw 'The Tauri benchmark profile could not be safely archived.'
                }
                Move-Item -LiteralPath $testProfile.FullName -Destination $archived
                Write-Host "Archived the Tauri test profile at $archived"
            }
        }
    }
}

try {
    if ($Variant -ne 'Native') { Assert-TestInstanceStopped }
    $roamingData = [Environment]::GetFolderPath('ApplicationData')
    if (![IO.Path]::IsPathFullyQualified($roamingData)) { throw 'Could not resolve Windows roaming application data.' }
    $testData = [IO.Path]::GetFullPath((Join-Path $roamingData $identifier))
    if ($Variant -ne 'Native' -and (Test-Path -LiteralPath $testData)) {
        throw "An existing test-only Tauri profile is at $testData. Move it aside before starting a fresh-profile trial."
    }
    $runId = [Guid]::NewGuid().ToString('N')
    $runDirectory = Join-Path (Resolve-Path -LiteralPath $OutputDirectory).ProviderPath "scriblers-bench-$runId"
    $null = New-Item -ItemType Directory -Path $runDirectory
    $idle = [Collections.Generic.List[object]]::new()
    $latency = [Collections.Generic.List[object]]::new()
    $area = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
    if ($area.Width -lt 1000 -or $area.Height -lt 720) {
        throw 'The benchmark needs a primary desktop working area of at least 1000 by 720.'
    }
    @{
        CreatedUtc = [DateTime]::UtcNow.ToString('o'); Trials = $Trials; Variant = $Variant; LargeMiB = $LargeMiB
        Actions = $Actions; IdleSeconds = $IdleSeconds; OS = [Environment]::OSVersion.VersionString
        LogicalProcessors = [Environment]::ProcessorCount; WorkingArea = "$area"
        NativeExe = $NativeExe; NativeSHA256 = $nativeHash
        TauriExe = $TauriExe; TauriSHA256 = $tauriHash
    } | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $runDirectory 'run.json')
    for ($trial = 1; $trial -le $Trials; $trial++) {
        if ($Variant -eq 'Native') {
            Measure-Variant $NativeExe 'Native' $trial $runDirectory $area
        } elseif ($Variant -eq 'Tauri') {
            Measure-Variant $TauriExe 'Tauri' $trial $runDirectory $area
        } elseif ($trial % 2 -eq 0) {
            Measure-Variant $TauriExe 'Tauri' $trial $runDirectory $area
            Measure-Variant $NativeExe 'Native' $trial $runDirectory $area
        } else {
            Measure-Variant $NativeExe 'Native' $trial $runDirectory $area
            Measure-Variant $TauriExe 'Tauri' $trial $runDirectory $area
        }
    }
} finally {
    if ((Test-Path variable:runDirectory) -and (Test-Path variable:idle)) {
        if ($idle.Count) { $idle | Export-Csv -LiteralPath (Join-Path $runDirectory 'idle.csv') }
        if ($latency.Count) { $latency | Export-Csv -LiteralPath (Join-Path $runDirectory 'latency.csv') }
        Write-Host "Results: $runDirectory"
    }
    $profileMutex.ReleaseMutex()
    $profileMutex.Dispose()
}
