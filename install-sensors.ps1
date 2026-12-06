# One-time setup for real temperatures (CPU, cores, motherboard chipset), CPU power and voltage.
#   1. Installs the PawnIO driver (official, signed) if it is missing.
#   2. Copies the small sensor helper to C:\Program Files\InfoBar (only admins can change it there).
#   3. Adds a Task Scheduler task that starts the helper with admin rights at sign-in (no prompt).
# Run from the project folder:  powershell -ExecutionPolicy Bypass -File .\install-sensors.ps1
# Undo:                          powershell -ExecutionPolicy Bypass -File .\install-sensors.ps1 -Remove
# The Setup.exe installer runs it with -Helper <path of its own infobar-sensors.exe>.
param([switch]$Remove, [string]$Helper = '')
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

# Needs admin: ask once (Windows shows its prompt) and run again elevated.
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    $args2 = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"")
    if ($Remove) { $args2 += '-Remove' }
    if ($Helper) { $args2 += @('-Helper', "`"$Helper`"") }
    $p = Start-Process powershell.exe -Verb RunAs -ArgumentList $args2 -Wait -PassThru
    exit $p.ExitCode
}

$task = 'InfoBar Sensors'
$dir = Join-Path $env:ProgramFiles 'InfoBar'
$exe = Join-Path $dir 'infobar-sensors.exe'
$log = Join-Path $env:TEMP 'infobar-sensors-setup.log'
Start-Transcript -Path $log -Force | Out-Null
try {
    if ($Remove) {
        Unregister-ScheduledTask -TaskName $task -Confirm:$false -ErrorAction SilentlyContinue
        Get-Process infobar-sensors -ErrorAction SilentlyContinue | Stop-Process -Force
        Start-Sleep -Milliseconds 300
        Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
        Write-Host 'Sensor helper removed. (PawnIO stays installed; remove it in Settings > Apps if you want.)'
        exit 0
    }

    # 1. PawnIO driver
    $installed = Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO'
    if (-not $installed) {
        $setup = Join-Path $env:TEMP 'PawnIO_setup.exe'
        Invoke-WebRequest 'https://github.com/namazso/PawnIO.Setup/releases/download/2.2.0/PawnIO_setup.exe' -OutFile $setup -UseBasicParsing
        $sig = Get-AuthenticodeSignature $setup
        if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'CN=namazso\.eu') {
            throw "PawnIO setup signature check failed: $($sig.Status) $($sig.SignerCertificate.Subject)"
        }
        $p = Start-Process $setup -ArgumentList '-install', '-silent' -Wait -PassThru
        if ($p.ExitCode -ne 0) { throw "PawnIO setup failed (exit code $($p.ExitCode))" }
        Write-Host 'PawnIO driver installed.'
    } else {
        Write-Host 'PawnIO driver already installed.'
    }

    # 2. Helper in a folder only admins can write to
    $src = if ($Helper) { $Helper } else { '.\target\install\release\infobar-sensors.exe' }
    if (-not (Test-Path $src)) { throw "Helper not found: $src (from source, build it first: cargo build --release --target-dir target\install)" }
    Get-Process infobar-sensors -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Milliseconds 300
    New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item $src $exe -Force

    # 3. Start at sign-in with admin rights, no prompt
    $me = [Security.Principal.WindowsIdentity]::GetCurrent().Name
    $action = New-ScheduledTaskAction -Execute $exe
    $trigger = New-ScheduledTaskTrigger -AtLogOn -User $me
    $principal = New-ScheduledTaskPrincipal -UserId $me -LogonType Interactive -RunLevel Highest
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -Priority 7
    Register-ScheduledTask -TaskName $task -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
    Start-ScheduledTask -TaskName $task
    Write-Host "Sensor helper installed to $dir and started."
} catch {
    Write-Host "ERROR: $_"
    exit 1
} finally {
    Stop-Transcript | Out-Null
}
