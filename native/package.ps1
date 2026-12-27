param([string]$MakeNsis = "$env:LOCALAPPDATA\tauri\NSIS\makensis.exe", [switch]$Sign)

$ErrorActionPreference = 'Stop'
$MakeNsis = (Get-Command $MakeNsis -CommandType Application).Source
Push-Location $PSScriptRoot
try {
    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Could not read the native package version.' }
    $version = ($metadata.packages | Where-Object name -eq 'scriblers-native').version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Packaging requires a numeric release version.' }

    cargo build --release --locked --bin scriblers --target-dir target
    if ($LASTEXITCODE) { throw 'Build failed.' }

    $binary = [IO.BinaryReader]::new([IO.File]::OpenRead("$PSScriptRoot\target\release\scriblers.exe"))
    try {
        $binary.BaseStream.Position = 0x3c
        $binary.BaseStream.Position = $binary.ReadInt32()
        if ($binary.ReadUInt32() -ne 0x4550 -or $binary.ReadUInt16() -ne 0x8664) {
            throw 'The installer requires the Windows x64 release binary.'
        }
    } finally { $binary.Dispose() }

    $config = Get-Content -Raw ../src-tauri/tauri.conf.json | ConvertFrom-Json
    $associations = @('!macro SupportedTypes')
    foreach ($ext in $config.bundle.fileAssociations.ext) {
        $associations += 'WriteRegStr HKCU "${APP}\SupportedTypes" ".' + $ext + '" ""'
    }
    $associations += '!macroend'

    $unregister = @('!macro UnregisterTauriAssociations')
    $index = 0
    foreach ($association in $config.bundle.fileAssociations) {
        $index++
        $macro = "RestoreAssociationGroup$index"
        $associations += "!macro $macro"
        foreach ($ext in $association.ext) {
            $associations += '!insertmacro RestoreAssociation "' + $ext + '" "' + $association.name + '"'
        }
        $associations += '!macroend'
        $unregister += '!insertmacro UnregisterTauriAssociation "' + $association.name + '" "' + $macro + '"'
    }
    $unregister += '!macroend'
    $associations + $unregister | Set-Content -Encoding ascii target/release/associations.nsh

    & $MakeNsis "/DVERSION=$version" setup.nsi
    if ($LASTEXITCODE) { throw 'Packaging failed.' }
    & ./msi.ps1 -Version $version
    if ($Sign) {
        & ./manifest.ps1 -Installer "target/release/Scriblers_${version}_x64-setup.exe" -MsiInstaller "target/release/Scriblers_${version}_x64_en-US.msi" -Version $version
    }
} finally { Pop-Location }
