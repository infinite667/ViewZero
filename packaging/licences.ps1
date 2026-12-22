# Writes torrent\LICENSES.txt, the licences of everything inside ViewZero-Torrent.exe.
# Run it after a change to torrent\Cargo.lock: powershell -ExecutionPolicy Bypass -File packaging\licences.ps1
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path (Split-Path $PSScriptRoot -Parent) 'torrent')
try {
    $meta = cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc | Out-String | ConvertFrom-Json
    $used = cargo tree --locked --target x86_64-pc-windows-msvc -e normal,no-proc-macro --prefix none -f '{p}' |
        ForEach-Object { ($_ -split ' ')[0..1] -join ' ' } | Sort-Object -Unique
    $texts = [ordered]@{}
    $list = @()
    foreach ($p in $meta.packages | Sort-Object name, version) {
        if ("$($p.name) v$($p.version)" -notin $used -or $p.name -like 'viewzero*') { continue }
        $list += "$($p.name) $($p.version)  -  $($p.license)  -  https://crates.io/crates/$($p.name)/$($p.version)"
        Get-ChildItem (Split-Path $p.manifest_path) -File | Where-Object { $_.Name -match '^(LICEN[SC]E|COPYING|NOTICE|UNLICENSE)' } | ForEach-Object {
            $t = ((Get-Content $_.FullName -Raw -Encoding UTF8) -replace "`r", '').Trim()
            if (-not $texts.Contains($t)) { $texts[$t] = @() }
            $texts[$t] += $p.name
        }
    }
    $out = @('ViewZero-Torrent.exe contains these open source components, all unmodified:', '') + $list
    foreach ($t in $texts.Keys) { $out += '', ('-' * 78), (($texts[$t] | Sort-Object -Unique) -join ', '), '', $t }
    [IO.File]::WriteAllText((Join-Path $PWD 'LICENSES.txt'), (($out -join "`n") + "`n"))
    "$($list.Count) components, $($texts.Count) licence texts"
} finally { Pop-Location }
