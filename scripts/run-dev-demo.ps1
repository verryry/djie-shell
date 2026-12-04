# Jalankan build dev (Debug) dengan data dummy: vault contoh (tanpa password) + DB SQLite "Toko Lokal".
# Data disimpan terpisah dari vault dev & prod. -Reset = mulai dari data contoh yang bersih.
param([switch]$Reset, [string]$Arch = "x64")

$exe = Join-Path $PSScriptRoot "..\dist\Djie-Shell-Dev-$Arch\DjieShell.exe"
if (-not (Test-Path $exe)) { throw "Build dev belum ada: jalankan dulu scripts\build-windows-installer.ps1 -Arch $Arch -Dev" }

$data = Join-Path $env:LOCALAPPDATA "Djie Shell Dev\demo-data"
if ($Reset -and (Test-Path $data)) { Remove-Item -Recurse -Force $data }
New-Item -ItemType Directory -Force $data | Out-Null

$env:DJIE_DEMO = "1"
$env:DJIE_DATA_DIR = $data
$env:DJIE_DEMO_DB = "1"
Start-Process $exe
