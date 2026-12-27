param(
    [Parameter(Mandatory)] [ValidatePattern('^\d+\.\d+\.\d+$')] [string]$Version,
    [string]$WixBin
)

$ErrorActionPreference = 'Stop'
if (!$WixBin) {
    if ($env:WIX) {
        $WixBin = Join-Path $env:WIX bin
    } else {
        $candle = Get-Command candle.exe -CommandType Application -ErrorAction SilentlyContinue
        if ($candle) {
            $WixBin = Split-Path -Parent $candle.Path
        } else {
            $WixBin = "$env:LOCALAPPDATA\tauri\WixTools-3.14.1"
        }
    }
}
$WixBin = (Resolve-Path -LiteralPath $WixBin).ProviderPath

Push-Location $PSScriptRoot
try {
    $app = Get-Item -LiteralPath target/release/scriblers.exe
    if ($app.VersionInfo.ProductVersion -ne $Version) {
        throw 'The scriblers.exe release binary version does not match the MSI version.'
    }
    $staging = New-Item -ItemType Directory -Force -Path target/release/wix
    $include = Join-Path $staging.FullName associations.wxi
    $config = Get-Content -Raw ../src-tauri/tauri.conf.json | ConvertFrom-Json
    $writerSettings = [Xml.XmlWriterSettings]::new()
    $writerSettings.Indent = $true
    $writer = [Xml.XmlWriter]::Create($include, $writerSettings)
    try {
        $writer.WriteStartElement('Include', 'http://schemas.microsoft.com/wix/2006/wi')
        foreach ($association in $config.bundle.fileAssociations) {
            foreach ($ext in $association.ext) {
                $writer.WriteStartElement('ProgId')
                $writer.WriteAttributeString('Id', "Scriblers.$ext")
                $writer.WriteAttributeString('Advertise', 'yes')
                $writer.WriteAttributeString('Description', $association.description)
                $writer.WriteStartElement('Extension')
                $writer.WriteAttributeString('Id', $ext)
                $writer.WriteAttributeString('Advertise', 'yes')
                $writer.WriteStartElement('Verb')
                $writer.WriteAttributeString('Id', 'open')
                $writer.WriteAttributeString('Command', 'Open with Scriblers')
                $writer.WriteAttributeString('Argument', '"%1"')
                $writer.WriteEndElement()
                $writer.WriteEndElement()
                $writer.WriteEndElement()
            }
        }
        $writer.WriteEndElement()
    } finally { $writer.Dispose() }

    $object = Join-Path $staging.FullName installer.wixobj
    & "$WixBin\candle.exe" -nologo -arch x64 "-dReleaseVersion=$Version" "-dAssociations=$include" -out $object installer.wxs
    if ($LASTEXITCODE) { throw 'WiX compilation failed.' }
    & "$WixBin\light.exe" -nologo -ext WixUIExtension -cultures:en-us -spdb -out "target/release/Scriblers_${Version}_x64_en-US.msi" $object
    if ($LASTEXITCODE) { throw 'WiX linking failed.' }
} finally { Pop-Location }
