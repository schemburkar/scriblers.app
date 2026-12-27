param(
    [Parameter(Mandatory)][string]$Installer,
    [Parameter(Mandatory)][string]$Version,
    [string]$Notes = ""
)

$ErrorActionPreference = "Stop"
$setup = Get-Item -LiteralPath $Installer
$tauri = Join-Path $PSScriptRoot "../node_modules/.bin/tauri.cmd"

# Sign the updater payload in the same format Tauri expects.
& $tauri signer sign --app-version $Version $setup.FullName
if ($LASTEXITCODE) { throw "Could not sign the updater payload." }

$signature = (Get-Content -LiteralPath "$($setup.FullName).sig" -Raw).Trim()
$asset = [Uri]::EscapeDataString($setup.Name)
$tag = [Uri]::EscapeDataString("v$Version")
$manifest = [ordered]@{
    version = $Version
    notes = $Notes
    pub_date = [DateTimeOffset]::UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = @{
        "windows-x86_64-nsis" = @{
            signature = $signature
            url = "https://github.com/schemburkar/scriblers.app/releases/download/$tag/$asset"
        }
    }
}

$destination = Join-Path $setup.DirectoryName "latest.json"
[IO.File]::WriteAllText($destination, ($manifest | ConvertTo-Json -Depth 5) + [Environment]::NewLine)
Write-Output "Wrote $destination"
