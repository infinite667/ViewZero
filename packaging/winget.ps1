# Writes the three winget files for a published release and checks them.
# Run: powershell -ExecutionPolicy Bypass -File packaging\winget.ps1 -Version 0.4.5
param([Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version)
$ErrorActionPreference = 'Stop'
$id = 'infinite667.ViewZero'
$repo = 'https://github.com/infinite667/ViewZero'
$release = Invoke-RestMethod "https://api.github.com/repos/infinite667/ViewZero/releases/tags/v$Version" -UserAgent 'ViewZero'
$setup = $release.assets | Where-Object name -eq 'ViewZero-Setup.exe'
if (!$setup) { throw "Release v$Version has no ViewZero-Setup.exe" }
$hash = $setup.digest.Replace('sha256:', '').ToUpper()
$dir = Join-Path $PSScriptRoot "..\target\winget\$Version"
New-Item -ItemType Directory -Force $dir | Out-Null
$schema = '# yaml-language-server: $schema=https://aka.ms/winget-manifest'
function Save($name, $kind, $body) {
    $head = "$schema.$kind.1.10.0.schema.json`n`nPackageIdentifier: $id`nPackageVersion: $Version`n"
    $tail = "ManifestType: $kind`nManifestVersion: 1.10.0`n"
    [IO.File]::WriteAllText((Join-Path (Resolve-Path $dir) $name), ($head + $body.Trim() + "`n" + $tail).Replace("`r", ''))
}
Save "$id.yaml" 'version' 'DefaultLocale: en-US'
Save "$id.installer.yaml" 'installer' @"
InstallerType: exe
Scope: user
InstallModes:
- interactive
- silent
InstallerSwitches:
  Silent: --silent
  SilentWithProgress: --silent
UpgradeBehavior: install
ProductCode: ViewZero
Dependencies:
  PackageDependencies:
  - PackageIdentifier: Microsoft.EdgeWebView2Runtime
Installers:
- Architecture: x64
  InstallerUrl: $repo/releases/download/v$Version/ViewZero-Setup.exe
  InstallerSha256: $hash
"@
Save "$id.locale.en-US.yaml" 'defaultLocale' @"
PackageLocale: en-US
Publisher: Murat Mehmeti
PublisherUrl: https://github.com/infinite667
PublisherSupportUrl: $repo/issues
PackageName: ViewZero
PackageUrl: $repo
License: ViewZero Source Available License 1.0
LicenseUrl: $repo/blob/v$Version/LICENSE
Copyright: Copyright (c) 2026 Murat Mehmeti
ShortDescription: A lightweight web browser written in Rust, with ad and tracker blocking built in.
Moniker: viewzero
Tags:
- ad-blocker
- browser
- privacy
- rust
- web-browser
ReleaseNotesUrl: $repo/releases/tag/v$Version
"@
winget validate --manifest (Resolve-Path $dir).Path
Write-Host "Files: $((Resolve-Path $dir).Path)"
