param([string]$MakeNsis = "$env:LOCALAPPDATA\tauri\NSIS\makensis.exe", [switch]$Sign)
$ErrorActionPreference = "Stop"
Push-Location $PSScriptRoot
try {
    cargo build --release --locked
    if ($LASTEXITCODE) {throw "Build failed"}
    $version = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).packages[0].version
    $config = Get-Content -Raw ../src-tauri/tauri.conf.json | ConvertFrom-Json
    $associations = @("!macro SupportedTypes")
    foreach ($ext in $config.bundle.fileAssociations.ext) {
        $associations += 'WriteRegStr HKCU "${APP}\SupportedTypes" ".' + $ext + '" ""'
    }
    $associations += "!macroend"
    $associations | Set-Content -Encoding ascii target/release/associations.nsh
    & $MakeNsis "/DVERSION=$version" setup.nsi
    if ($LASTEXITCODE) {throw "Packaging failed"}
    $hash = (Get-FileHash -Algorithm SHA256 target/release/ScriblersNativeSetup.exe).Hash
    $manifest = @{product="scriblers-native-windows-x86_64";version=$version;sha256=$hash} | ConvertTo-Json
    $manifest | Set-Content -Encoding ascii target/release/native.json
    if ($Sign) {
        & ../node_modules/.bin/tauri.cmd signer sign target/release/native.json
        if ($LASTEXITCODE) {throw "Signing failed"}
    }
} finally {Pop-Location}
