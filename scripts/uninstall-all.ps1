#Requires -RunAsAdministrator
param(
    [switch]$RemoveConfig,
    [switch]$DisableTestSigning,
    [switch]$KeepFiles
)

$ErrorActionPreference = "Continue"
$InstallBinDir = Join-Path $env:ProgramFiles "SonicCore"
$SvcExe = Join-Path $InstallBinDir "soniccore-service.exe"

Write-Host "[SonicCore] Closing SonicCore UI..."
Get-Process -Name "soniccore-ui" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

Write-Host "[SonicCore] Stopping and removing SonicCoreSvc..."
if (Test-Path $SvcExe) {
    & $SvcExe --uninstall | Out-Host
} else {
    Stop-Service -Name "SonicCoreSvc" -Force -ErrorAction SilentlyContinue
    sc.exe delete SonicCoreSvc | Out-Null
}
for ($i = 0; $i -lt 25; $i++) {
    if (-not (Get-Process -Name "soniccore-service" -ErrorAction SilentlyContinue)) { break }
    Start-Sleep -Milliseconds 200
}

Write-Host "[SonicCore] Removing ROOT\SonicCoreVad virtual device..."
if (Test-Path $SvcExe) {
    & $SvcExe --uninstall-driver | Out-Host
}

Write-Host "[SonicCore] Removing SonicCoreVad.inf driver packages from Driver Store..."
$drvEnum = pnputil /enum-drivers | Out-String
foreach ($blk in ($drvEnum -split "(\r?\n){2,}")) {
    if ($blk -match 'soniccorevad\.inf' -and $blk -match '(oem\d+\.inf)') {
        $oldOem = $Matches[1]
        Write-Host "  Removing $oldOem..."
        pnputil /delete-driver $oldOem /uninstall /force | Out-Host
    }
}

Write-Host "[SonicCore] Cleaning MMDevices endpoint entries & UI autostart..."
foreach ($flow in @("Render", "Capture")) {
    $mmBase = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\$flow"
    if (Test-Path $mmBase) {
        Get-ChildItem $mmBase -ErrorAction SilentlyContinue | ForEach-Object {
            $propsPath = Join-Path $_.PSPath "Properties"
            $p = Get-ItemProperty $propsPath -ErrorAction SilentlyContinue
            if ($p -and $p.'{b3f8fa53-0004-438e-9003-51a46e139bfc},6' -eq "SonicCore Virtual Audio Device") {
                Remove-Item -Path $_.PSPath -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
    }
}
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "SonicCoreUI" -ErrorAction SilentlyContinue

if ($RemoveConfig) {
    Write-Host "[SonicCore] Removing ProgramData\SonicCore configuration and presets..."
    Remove-Item -Path (Join-Path $env:ProgramData "SonicCore") -Recurse -Force -ErrorAction SilentlyContinue
}

if ($DisableTestSigning) {
    Write-Host "[SonicCore] Disabling Windows Test Signing (takes effect after reboot)..."
    bcdedit /set testsigning off | Out-Host
}

if (-not $KeepFiles -and (Test-Path $InstallBinDir)) {
    # Note: if running from inside $InstallBinDir, script leaves parent dir cleanup to Inno uninstaller or external caller
    $selfPath = $MyInvocation.MyCommand.Path
    if (-not $selfPath -or ($selfPath -notlike "$InstallBinDir*")) {
        Write-Host "[SonicCore] Removing $InstallBinDir..."
        Remove-Item -Path $InstallBinDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Write-Host "[SonicCore] Uninstall complete."
