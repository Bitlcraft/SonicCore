#Requires -RunAsAdministrator
param(
    [switch]$SkipBuild,
    [switch]$SkipTestSigning,
    [switch]$ResetConfig,
    [string]$InstalledRoot = ""
)

$ErrorActionPreference = "Stop"
$Root = if ($InstalledRoot -and (Test-Path $InstalledRoot)) {
    $InstalledRoot
} else {
    Split-Path -Parent $PSScriptRoot
}

$StandaloneDriverDir = Join-Path $Root "driver"
$RepoPkgDir = Join-Path $Root "target\driver\x64\package"
$UseStandalonePkg = (Test-Path (Join-Path $StandaloneDriverDir "SonicCoreVad.inf")) -and -not (Test-Path (Join-Path $RepoPkgDir "SonicCoreVad.inf"))

$PkgDir = if ($UseStandalonePkg) { $StandaloneDriverDir } else { $RepoPkgDir }
$CerPath = if ($UseStandalonePkg) {
    Join-Path $StandaloneDriverDir "SonicCoreTestCert.cer"
} else {
    Join-Path $Root "target\driver\x64\SonicCoreTestCert.cer"
}
$InfPath = Join-Path $PkgDir "SonicCoreVad.inf"
$script:RebootNeeded = $false

if (-not $SkipBuild -and -not $UseStandalonePkg) {
    & (Join-Path $PSScriptRoot "build-driver.ps1")
    cargo build --manifest-path (Join-Path $Root "Cargo.toml") --release --bin soniccore-service --bin soniccore-ui
    if ($LASTEXITCODE -ne 0) { throw "Cargo release build failed" }
}

if (-not (Test-Path $InfPath)) {
    throw "Driver package INF not found at $InfPath"
}

# 1. Check Secure Boot & Test Signing
if (-not $SkipTestSigning) {
    $sb = 0
    try {
        $sb = (Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\State" -ErrorAction SilentlyContinue).UEFISecureBootEnabled
    } catch {}
    if ($sb -eq 1) {
        Write-Warning "Secure Boot is ENABLED. Windows may block test-signed kernel drivers until Secure Boot is disabled in UEFI/BIOS."
    }

    $bcd = bcdedit /enum "{current}" | Out-String
    if ($bcd -notmatch "testsigning\s+Yes") {
        Write-Host "[SonicCore] Enabling Windows Test Signing (requires 1 reboot for kernel driver)..."
        bcdedit /set testsigning on | Out-Host
        $script:RebootNeeded = $true
    }
}

# 2. Trust test signing public certificate (.cer, no private key) in LocalMachine\Root & TrustedPublisher
if (Test-Path $CerPath) {
    Write-Host "[SonicCore] Installing driver public certificate to LocalMachine Root & TrustedPublisher..."
    Import-Certificate -FilePath $CerPath -CertStoreLocation "Cert:\LocalMachine\Root" | Out-Null
    Import-Certificate -FilePath $CerPath -CertStoreLocation "Cert:\LocalMachine\TrustedPublisher" | Out-Null
}

# 3. Resolve source binaries & ensure C:\Program Files\SonicCore is up to date
$InstallBinDir = Join-Path $env:ProgramFiles "SonicCore"
New-Item -ItemType Directory -Force -Path $InstallBinDir | Out-Null

$CandidateDirs = @(
    $Root,
    (Join-Path $Root "bin"),
    (Join-Path $Root "target\x86_64-pc-windows-msvc\release"),
    (Join-Path $Root "target\release")
) | Where-Object { Test-Path (Join-Path $_ "soniccore-service.exe") }
$ReleaseDir = $CandidateDirs |
    Sort-Object { (Get-Item (Join-Path $_ "soniccore-service.exe")).LastWriteTimeUtc } -Descending |
    Select-Object -First 1
if (-not $ReleaseDir) {
    throw "soniccore-service.exe not found in $Root or release target directories"
}

# Stop running SonicCore UI & Service so handles and files unlock cleanly
Get-Process -Name "soniccore-ui" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$svc = Get-Service -Name "SonicCoreSvc" -ErrorAction SilentlyContinue
if ($svc) {
    Write-Host "[SonicCore] Stopping existing SonicCoreSvc..."
    Stop-Service -Name "SonicCoreSvc" -Force -ErrorAction SilentlyContinue
    sc.exe delete SonicCoreSvc | Out-Null
    for ($i = 0; $i -lt 25; $i++) {
        if (-not (Get-Process -Name "soniccore-service" -ErrorAction SilentlyContinue)) { break }
        Start-Sleep -Milliseconds 200
    }
}

Write-Host "[SonicCore] Copying binaries from: $ReleaseDir"
$SrcSvc = Join-Path $ReleaseDir "soniccore-service.exe"
$DstSvc = Join-Path $InstallBinDir "soniccore-service.exe"
if ((Resolve-Path $SrcSvc).Path -ne (Resolve-Path $DstSvc -ErrorAction SilentlyContinue).Path) {
    Copy-Item -Force $SrcSvc $DstSvc
}
$SrcUi = Join-Path $ReleaseDir "soniccore-ui.exe"
$DstUi = Join-Path $InstallBinDir "soniccore-ui.exe"
if ((Test-Path $SrcUi) -and ((Resolve-Path $SrcUi).Path -ne (Resolve-Path $DstUi -ErrorAction SilentlyContinue).Path)) {
    Copy-Item -Force $SrcUi $DstUi
}

# Copy driver & helper files into C:\Program Files\SonicCore\driver so standalone installs stay self-contained
$InstalledDrvDir = Join-Path $InstallBinDir "driver"
New-Item -ItemType Directory -Force -Path $InstalledDrvDir | Out-Null
if ((Resolve-Path $PkgDir).Path -ne (Resolve-Path $InstalledDrvDir).Path) {
    Copy-Item -Force "$PkgDir\*" $InstalledDrvDir -ErrorAction SilentlyContinue
}
if ((Test-Path $CerPath) -and ((Resolve-Path $CerPath).Path -ne (Resolve-Path (Join-Path $InstalledDrvDir "SonicCoreTestCert.cer") -ErrorAction SilentlyContinue).Path)) {
    Copy-Item -Force $CerPath (Join-Path $InstalledDrvDir "SonicCoreTestCert.cer")
}

$ModelsSrc = Join-Path $Root "assets\models"
if (-not (Test-Path $ModelsSrc)) {
    $ModelsSrc = Join-Path $Root "models"
}
if (Test-Path $ModelsSrc) {
    $ModelsDst = Join-Path $env:ProgramData "SonicCore\models"
    New-Item -ItemType Directory -Force -Path $ModelsDst | Out-Null
    Copy-Item -Force "$ModelsSrc\*" $ModelsDst -ErrorAction SilentlyContinue
}

if ($ResetConfig) {
    Remove-Item -Force (Join-Path $env:ProgramData "SonicCore\config.json") -ErrorAction SilentlyContinue
}

# 4. Cleanly replace previous virtual audio instance using built-in SetupAPI (--uninstall-driver / --install-driver, zero WDK devcon dependency)
Write-Host "[SonicCore] Removing previous ROOT\SonicCoreVad instances if present..."
& $DstSvc --uninstall-driver | Out-Host
Start-Sleep -Milliseconds 400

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

$drvState = (Get-CimInstance Win32_SystemDriver -Filter "Name='SonicCoreVad'" -ErrorAction SilentlyContinue).State
$restartedAudioSrv = $false
if ($drvState -eq "Running") {
    Write-Host "[SonicCore] Cycling AudioEndpointBuilder + Audiosrv to unload old driver image..."
    Stop-Service -Name "Audiosrv" -Force -ErrorAction SilentlyContinue
    Stop-Service -Name "AudioEndpointBuilder" -Force -ErrorAction SilentlyContinue
    Get-Process -Name "audiodg" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    $restartedAudioSrv = $true
    for ($i = 0; $i -lt 24; $i++) {
        $drvState = (Get-CimInstance Win32_SystemDriver -Filter "Name='SonicCoreVad'" -ErrorAction SilentlyContinue).State
        if ($drvState -ne "Running") { break }
        Start-Sleep -Milliseconds 250
    }
    if ($drvState -eq "Running") {
        $script:RebootNeeded = $true
        Write-Warning "[SonicCore] Previous SonicCoreVad.sys is still in kernel memory; a reboot is recommended to finish driver update."
    }
}

$drvEnum = pnputil /enum-drivers | Out-String
foreach ($blk in ($drvEnum -split "(\r?\n){2,}")) {
    if ($blk -match 'soniccorevad\.inf' -and $blk -match '(oem\d+\.inf)') {
        $oldOem = $Matches[1]
        Write-Host "[SonicCore] Removing previous driver package $oldOem..."
        pnputil /delete-driver $oldOem /uninstall /force | Out-Host
    }
}

$EffectiveInf = Join-Path $InstalledDrvDir "SonicCoreVad.inf"
Write-Host "[SonicCore] Staging driver package with pnputil..."
pnputil /add-driver $EffectiveInf /install | Out-Host
Write-Host "[SonicCore] Installing ROOT\SonicCoreVad virtual audio device..."
& $DstSvc --install-driver $EffectiveInf | Out-Host
if ($LASTEXITCODE -ne 0) {
    throw "SonicCore driver installation failed (exit $LASTEXITCODE)"
}

if ($restartedAudioSrv) {
    Start-Service -Name "AudioEndpointBuilder" -ErrorAction SilentlyContinue
    Start-Service -Name "Audiosrv" -ErrorAction SilentlyContinue
}

# 5. Register & Start SonicCoreSvc Windows Service
Write-Host "[SonicCore] Registering and starting SonicCoreSvc..."
& $DstSvc --install | Out-Host

if ($script:RebootNeeded) {
    Write-Warning "[SonicCore] Installation complete! Please REBOOT Windows once so Test Signing / driver activates cleanly."
    exit 3010
} else {
    Write-Host "[SonicCore] Driver + SonicCoreSvc installed and running!"
    exit 0
}
