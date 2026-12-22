# Builds the browser, the uninstaller and the setup, then checks size, start time and memory.
param(
    # Keep these low. They catch a change that makes ViewZero heavier.
    [int]$MaxSetupBytes = 15000000,
    [int]$MaxHomeMegabytes = 15,
    [int]$MaxStartMilliseconds = 2000
)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PWD 'target' }
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }
    New-Item -ItemType Directory -Path dist -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $target 'release\viewzero.exe') -Destination dist\ViewZero.exe

    # The torrent downloader is a program of its own, so the browser stays small in memory.
    $torrentTarget = Join-Path $target 'torrent'
    Push-Location torrent
    try {
        cargo build --release --locked --target-dir $torrentTarget
        if ($LASTEXITCODE -ne 0) { throw 'Torrent downloader build failed.' }
    } finally { Pop-Location }
    Copy-Item -LiteralPath (Join-Path $torrentTarget 'release\viewzero-torrent.exe') -Destination dist\ViewZero-Torrent.exe

    # The setup crate is built twice: first as the uninstaller, then as the setup that carries it.
    $setupTarget = Join-Path $target 'setup'
    $built = Join-Path $setupTarget 'release\viewzero-setup.exe'
    $remover = Join-Path $setupTarget 'Uninstall.exe'
    Push-Location setup
    try {
        cargo build --release --locked --features remover --target-dir $setupTarget
        if ($LASTEXITCODE -ne 0) { throw 'Uninstaller build failed.' }
        Copy-Item -LiteralPath $built -Destination $remover
        $env:VZ_APP = (Resolve-Path ..\dist\ViewZero.exe).Path
        $env:VZ_REMOVER = $remover
        $env:VZ_TORRENT = (Resolve-Path ..\dist\ViewZero-Torrent.exe).Path
        cargo build --release --locked --target-dir $setupTarget
        if ($LASTEXITCODE -ne 0) { throw 'Setup build failed.' }
    } finally { Pop-Location; Remove-Item Env:VZ_APP, Env:VZ_REMOVER, Env:VZ_TORRENT -ErrorAction SilentlyContinue }
    Copy-Item -LiteralPath $built -Destination dist\ViewZero-Setup.exe

    $size = (Get-Item dist\ViewZero-Setup.exe).Length
    if ($size -gt $MaxSetupBytes) { throw "Setup is $size bytes. The limit is $MaxSetupBytes." }

    # Start with an empty profile so the check never touches real browsing data.
    $profileFolder = Join-Path ([IO.Path]::GetTempPath()) ("ViewZero-check-" + [guid]::NewGuid())
    New-Item -ItemType Directory -Path $profileFolder | Out-Null
    $saved = $env:LOCALAPPDATA
    $app = $null
    try {
        $env:LOCALAPPDATA = $profileFolder
        $watch = [Diagnostics.Stopwatch]::StartNew()
        $app = Start-Process dist\ViewZero.exe -ArgumentList '--new' -PassThru
        while ($app.MainWindowHandle -eq 0 -and $watch.ElapsedMilliseconds -lt 10000) { Start-Sleep -Milliseconds 10; $app.Refresh() }
        $start = $watch.ElapsedMilliseconds
        Start-Sleep -Seconds 2
        $app.Refresh()
        $memory = [math]::Round($app.PrivateMemorySize64 / 1MB, 1)
    } finally {
        $env:LOCALAPPDATA = $saved
        if ($app -and -not $app.HasExited) { $null = $app.CloseMainWindow(); if (-not $app.WaitForExit(4000)) { $app.Kill() } }
        Remove-Item -LiteralPath $profileFolder -Recurse -Force -ErrorAction SilentlyContinue
    }
    '{0:N1} MB setup, {1} ms to the first window, {2} MB on the home screen' -f ($size / 1MB), $start, $memory
    if ($memory -gt $MaxHomeMegabytes) { throw "The home screen uses $memory MB. The limit is $MaxHomeMegabytes." }
    if ($start -gt $MaxStartMilliseconds) { throw "The window took $start ms. The limit is $MaxStartMilliseconds." }

    Get-FileHash -Algorithm SHA256 -LiteralPath 'dist\ViewZero-Setup.exe','dist\ViewZero.exe' |
        ForEach-Object { '{0}  {1}' -f $_.Hash.ToLowerInvariant(),(Split-Path $_.Path -Leaf) } |
        Set-Content -Encoding Ascii -LiteralPath dist\SHA256SUMS.txt
} finally { Pop-Location }
