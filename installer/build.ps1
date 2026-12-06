# Builds InfoBar and its installer: dist\InfoBar-Setup-<version>.exe
# Needs Rust (MSVC) and Inno Setup 6:  winget install --id JRSoftware.InnoSetup -e
# Run from the project folder:  powershell -ExecutionPolicy Bypass -File .\installer\build.ps1
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)

$ver = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value

# Build both programs into their own folder (a running InfoBar can't lock them).
cargo build --release --target-dir target\pkg --bins
if ($LASTEXITCODE -ne 0) { throw 'Build failed' }

$iscc = @(
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
    (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
    (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe')
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 not found. Install it: winget install --id JRSoftware.InnoSetup -e' }

& $iscc /Q "/DAppVer=$ver" installer\InfoBar.iss
if ($LASTEXITCODE -ne 0) { throw 'Installer build failed' }
$out = "dist\InfoBar-Setup-$ver.exe"
Write-Host "Built $out ($([math]::Round((Get-Item $out).Length / 1KB)) KB)"
