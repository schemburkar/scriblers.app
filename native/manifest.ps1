param(
    [Parameter(Mandatory)][string]$Installer,
    [Parameter(Mandatory)][string]$MsiInstaller,
    [Parameter(Mandatory)][string]$Version,
    [string]$Notes = ""
)

$ErrorActionPreference = "Stop"
$tauri = Join-Path $PSScriptRoot "../node_modules/.bin/tauri.cmd"
$tag = [Uri]::EscapeDataString("v$Version")

function New-UpdateEntry($Setup) {
    & $tauri signer sign --app-version $Version $Setup.FullName | Out-Host
    if ($LASTEXITCODE) { throw "Could not sign $($Setup.Name)." }

    $asset = [Uri]::EscapeDataString($Setup.Name)
    @{
        signature = (Get-Content -LiteralPath "$($Setup.FullName).sig" -Raw).Trim()
        url = "https://github.com/schemburkar/scriblers.app/releases/download/$tag/$asset"
    }
}

$setup = Get-Item -LiteralPath $Installer
$msi = Get-Item -LiteralPath $MsiInstaller
$nsisEntry = New-UpdateEntry $setup
$msiEntry = New-UpdateEntry $msi
$manifest = [ordered]@{
    version = $Version
    notes = $Notes
    pub_date = [DateTimeOffset]::UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = @{
        "windows-x86_64" = $msiEntry
        "windows-x86_64-msi" = $msiEntry
        "windows-x86_64-nsis" = $nsisEntry
    }
}

$destination = Join-Path $setup.DirectoryName "latest.json"
[IO.File]::WriteAllText($destination, ($manifest | ConvertTo-Json -Depth 5) + [Environment]::NewLine)
Write-Output "Wrote $destination"
