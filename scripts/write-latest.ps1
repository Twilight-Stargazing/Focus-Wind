# Sau khi build: cap nhat latest.json (version + url + sha256), giu nguyen "notes".
param([Parameter(Mandatory=$true)][string]$Version)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$setup = Join-Path $root 'dist\FocusWind-Setup.exe'
if (-not (Test-Path $setup)) { Write-Error "Khong thay bo cai: $setup"; exit 1 }

$utf8 = New-Object System.Text.UTF8Encoding($false)
$latestPath = Join-Path $root 'latest.json'
$obj = [System.IO.File]::ReadAllText($latestPath, $utf8) | ConvertFrom-Json

$obj.version = $Version
$obj.url = 'https://github.com/Twilight-Stargazing/Focus-Wind/releases/download/v' + $Version + '/FocusWind-Setup.exe'
$obj.sha256 = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLower()

[System.IO.File]::WriteAllText($latestPath, ($obj | ConvertTo-Json -Compress), $utf8)
Write-Output ('latest.json -> version ' + $Version + ' sha256 ' + $obj.sha256)
