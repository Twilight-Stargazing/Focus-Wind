# Đồng bộ version từ VERSION -> tauri.conf.json + Cargo.toml
# (VERSION là nguồn phiên bản DUY NHẤT; build.bat đọc VERSION rồi gọi script này.)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$version = (Get-Content -Raw (Join-Path $root 'VERSION')).Trim()
if (-not $version) { Write-Error 'VERSION rong'; exit 1 }

$confPath = Join-Path $root 'src-tauri\tauri.conf.json'
$conf = Get-Content -Raw $confPath
$conf = [regex]::Replace($conf, '"version":\s*"[^"]*"', '"version": "' + $version + '"', 1)
[System.IO.File]::WriteAllText($confPath, $conf)

$cargoPath = Join-Path $root 'src-tauri\Cargo.toml'
$cargo = Get-Content -Raw $cargoPath
$cargo = [regex]::Replace($cargo, '(?m)^version = ".*"', 'version = "' + $version + '"', 1)
[System.IO.File]::WriteAllText($cargoPath, $cargo)

Write-Output $version
