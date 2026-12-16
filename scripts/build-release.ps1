param(
    [string]$Version = "0.1.0",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$DistDir = Join-Path $Root "dist"
$StageZipDir = Join-Path $DistDir "SonicCore-v$Version-win64"

if (-not $SkipBuild) {
    Write-Host "[SonicCore Release] Building kernel driver..."
    & (Join-Path $Root "scripts\build-driver.ps1")
    if ($LASTEXITCODE -ne 0) { throw "Driver build failed" }

    Write-Host "[SonicCore Release] Running workspace tests & release build..."
    $vcvars = "D:\Dev\Microsoft Visual Studio 18 Community\VC\Auxiliary\Build\vcvars64.bat"
    if (Test-Path $vcvars) {
        cmd /c "call `"$vcvars`" >nul && cd /d `"$Root`" && cargo test --workspace && cargo build --release --workspace"
    } else {
        Push-Location $Root
        cargo test --workspace
        if ($LASTEXITCODE -eq 0) { cargo build --release --workspace }
        Pop-Location
    }
    if ($LASTEXITCODE -ne 0) { throw "Cargo build/test failed" }
}

if (Test-Path $DistDir) { Remove-Item -Recurse -Force $DistDir }
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null

# 1. Build Inno Setup GUI Installer + Windows Uninstaller (.exe)
$Iscc = "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
if (-not (Test-Path $Iscc)) {
    throw "Inno Setup 6 ISCC.exe not found at $Iscc"
}
Write-Host "[SonicCore Release] Compiling Inno Setup installer..."
& $Iscc "/DAppVersion=$Version" (Join-Path $Root "installer\SonicCore.iss")
if ($LASTEXITCODE -ne 0) { throw "ISCC.exe failed with exit code $LASTEXITCODE" }

# 2. Build Portable / Manual ZIP Archive (zero WDK devcon dependency)
Write-Host "[SonicCore Release] Creating portable ZIP bundle..."
New-Item -ItemType Directory -Force -Path $StageZipDir | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $StageZipDir "driver") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $StageZipDir "scripts") | Out-Null

$RelBin = Join-Path $Root "target\x86_64-pc-windows-msvc\release"
Copy-Item -Force (Join-Path $RelBin "soniccore-ui.exe") $StageZipDir
Copy-Item -Force (Join-Path $RelBin "soniccore-service.exe") $StageZipDir
Copy-Item -Force (Join-Path $Root "target\driver\x64\package\*") (Join-Path $StageZipDir "driver")
Copy-Item -Force (Join-Path $Root "target\driver\x64\SonicCoreTestCert.cer") (Join-Path $StageZipDir "driver")
Copy-Item -Force (Join-Path $Root "scripts\install-all.ps1") (Join-Path $StageZipDir "scripts")
Copy-Item -Force (Join-Path $Root "scripts\uninstall-all.ps1") (Join-Path $StageZipDir "scripts")
Copy-Item -Force (Join-Path $Root "scripts\download-models.ps1") (Join-Path $StageZipDir "scripts")
Copy-Item -Force (Join-Path $Root "LICENSE") $StageZipDir
Copy-Item -Force (Join-Path $Root "README*.md") $StageZipDir

$OrtDll = Join-Path $Root "assets\models\onnxruntime.dll"
if (Test-Path $OrtDll) {
    New-Item -ItemType Directory -Force -Path (Join-Path $StageZipDir "models") | Out-Null
    Copy-Item -Force $OrtDll (Join-Path $StageZipDir "models")
}

$ZipOut = Join-Path $DistDir "SonicCore-v$Version-win64.zip"
Compress-Archive -Path "$StageZipDir\*" -DestinationPath $ZipOut -Force
Remove-Item -Recurse -Force $StageZipDir

Write-Host "[SonicCore Release] Release artifacts ready in ${DistDir}:"
Get-ChildItem $DistDir | ForEach-Object {
    $hash = (Get-FileHash $_.FullName -Algorithm SHA256).Hash
    Write-Host ("  {0} ({1:N2} MB)  SHA256: {2}" -f $_.Name, ($_.Length / 1MB), $hash)
}
