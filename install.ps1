# Builds InfoBar, copies it to %LOCALAPPDATA%\Programs\InfoBar and (re)starts it.
# Run from the project folder:  powershell -ExecutionPolicy Bypass -File .\install.ps1
# Also used by "Check for updates" in the settings window.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$dest = Join-Path $env:LOCALAPPDATA 'Programs\InfoBar'

# Build into its own folder, so a running copy can't lock the file. InfoBar keeps running
# during the build; if the build fails, nothing is changed.
cargo build --release --target-dir target\install
if ($LASTEXITCODE -ne 0) { throw 'Build failed' }

Get-Process infobar -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 500
New-Item -ItemType Directory -Force $dest | Out-Null
Copy-Item .\target\install\release\infobar.exe (Join-Path $dest 'infobar.exe') -Force

# If "Start with Windows" is on, make sure it points here.
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if (Get-ItemProperty $run -Name InfoBar -ErrorAction SilentlyContinue) {
    Set-ItemProperty $run -Name InfoBar -Value ('"' + (Join-Path $dest 'infobar.exe') + '"')
}

Start-Process (Join-Path $dest 'infobar.exe')
Write-Host "InfoBar installed to $dest and started."
