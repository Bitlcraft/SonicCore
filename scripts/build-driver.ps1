param(
    [switch]$Sign = $true
)

$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$DriverDir = Join-Path $Root "driver"
$SysSrc = Join-Path $DriverDir "sys"
$OutDir = Join-Path $Root "target\driver\x64"
$ObjDir = Join-Path $OutDir "obj"

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
New-Item -ItemType Directory -Force -Path $ObjDir | Out-Null

# Locate newest MSVC toolset in VS 18 Community (or standard VS paths)
$MsvcBase = "D:\Dev\Microsoft Visual Studio 18 Community\VC\Tools\MSVC"
if (-not (Test-Path $MsvcBase)) {
    throw "MSVC base path not found: $MsvcBase"
}
$MsvcVer = Get-ChildItem $MsvcBase -Directory | Sort-Object Name -Descending | Select-Object -First 1
if (-not $MsvcVer) {
    throw "No MSVC version found in $MsvcBase"
}
$VcTools = $MsvcVer.FullName
$ClExe = Join-Path $VcTools "bin\Hostx64\x64\cl.exe"
$LinkExe = Join-Path $VcTools "bin\Hostx64\x64\link.exe"

$KitVer = "10.0.26100.0"
$KitRoot = "C:\Program Files (x86)\Windows Kits\10"
$IncKm = Join-Path $KitRoot "Include\$KitVer\km"
$IncKmCrt = Join-Path $KitRoot "Include\$KitVer\km\crt"
$IncShared = Join-Path $KitRoot "Include\$KitVer\shared"
$IncUm = Join-Path $KitRoot "Include\$KitVer\um"
$LibKm = Join-Path $KitRoot "Lib\$KitVer\km\x64"
$RcExe = Join-Path $KitRoot "bin\$KitVer\x64\rc.exe"
$Inf2CatExe = Join-Path $KitRoot "bin\$KitVer\x86\Inf2Cat.exe"
$SignToolExe = Join-Path $KitRoot "bin\$KitVer\x64\signtool.exe"

if (-not (Test-Path "$IncKm\portcls.h")) {
    throw "WDK kernel headers not found at $IncKm"
}

Write-Host "[SonicCoreVad] Compiling kernel driver using MSVC $($MsvcVer.Name) + WDK $KitVer..."

$CppFiles = @(
    (Join-Path $SysSrc "SharedBridge.cpp"),
    (Join-Path $SysSrc "Mintopo.cpp"),
    (Join-Path $SysSrc "Minwavert.cpp"),
    (Join-Path $SysSrc "Adapter.cpp")
)

$CFlags = @(
    "/c", "/kernel", "/Gz", "/W4", "/WX-", "/O2", "/Oi",
    "/D_WIN64", "/D_AMD64_", "/DAMD64",
    "/DNTDDI_VERSION=0x0A000010", "/D_WIN32_WINNT=0x0A00",
    "/DUNICODE", "/D_UNICODE",
    "/DPOOL_NX_OPTIN=1", "/DPOOL_ZERO_DOWN_LEVEL_SUPPORT=1",
    "/EHs-c-", "/GR-", "/GS", "/Zp8", "/Zc:wchar_t-",
    "/I$IncKmCrt", "/I$IncKm", "/I$IncShared", "/I$($VcTools)\include",
    "/I$(Join-Path $DriverDir 'common')",
    "/Fo$ObjDir\"
)

$ObjFiles = @()
foreach ($src in $CppFiles) {
    Write-Host "  CC $(Split-Path -Leaf $src)"
    & $ClExe @CFlags $src
    if ($LASTEXITCODE -ne 0) {
        throw "cl.exe failed compiling $src (exit $LASTEXITCODE)"
    }
    $objName = [System.IO.Path]::ChangeExtension((Split-Path -Leaf $src), ".obj")
    $ObjFiles += (Join-Path $ObjDir $objName)
}

Write-Host "  RC SonicCoreVad.rc"
$ResFile = Join-Path $ObjDir "SonicCoreVad.res"
& $RcExe /nologo "/I$IncShared" "/I$IncUm" "/I$IncKm" /fo $ResFile (Join-Path $DriverDir "SonicCoreVad.rc")
if ($LASTEXITCODE -ne 0) {
    throw "rc.exe failed (exit $LASTEXITCODE)"
}

$SysPath = Join-Path $OutDir "SonicCoreVad.sys"
$PdbPath = Join-Path $OutDir "SonicCoreVad.pdb"

$LinkFlags = @(
    "/DRIVER",
    "/SUBSYSTEM:NATIVE,10.00",
    "/ENTRY:GsDriverEntry",
    "/NODEFAULTLIB",
    "/MACHINE:X64",
    "/INCREMENTAL:NO",
    "/OPT:REF",
    "/OPT:ICF",
    "/INTEGRITYCHECK",
    "/DEBUG",
    "/PDB:$PdbPath",
    "/OUT:$SysPath",
    "/LIBPATH:$LibKm",
    "ntoskrnl.lib",
    "hal.lib",
    "wmilib.lib",
    "portcls.lib",
    "stdunk.lib",
    "ksguid.lib",
    "ks.lib",
    "wdmsec.lib",
    "libcntpr.lib",
    "BufferOverflowFastFailK.lib"
)

Write-Host "  LINK SonicCoreVad.sys"
& $LinkExe @LinkFlags @ObjFiles $ResFile
if ($LASTEXITCODE -ne 0) {
    throw "link.exe failed (exit $LASTEXITCODE)"
}

# Stage INF + SYS into package folder
$PkgDir = Join-Path $OutDir "package"
New-Item -ItemType Directory -Force -Path $PkgDir | Out-Null
Copy-Item -Force $SysPath (Join-Path $PkgDir "SonicCoreVad.sys")
Copy-Item -Force (Join-Path $DriverDir "SonicCoreVad.inf") (Join-Path $PkgDir "SonicCoreVad.inf")

Write-Host "  CAT SonicCoreVad.cat"
& $Inf2CatExe "/driver:$PkgDir" "/os:10_X64,10_RS5_X64,Server10_X64,10_VB_X64"
if ($LASTEXITCODE -ne 0) {
    Write-Warning "Inf2Cat exited with code $LASTEXITCODE; retrying with /os:10_X64"
    & $Inf2CatExe "/driver:$PkgDir" "/os:10_X64"
    if ($LASTEXITCODE -ne 0) {
        throw "Inf2Cat failed (exit $LASTEXITCODE)"
    }
}

if ($Sign) {
    $CertSubject = "CN=SonicCore Test Driver Signing"
    $Cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Subject -eq $CertSubject } | Select-Object -First 1
    if (-not $Cert) {
        Write-Host "  Generating self-signed test code-signing certificate in CurrentUser\My..."
        $Cert = New-SelfSignedCertificate `
            -Type CodeSigningCert `
            -Subject $CertSubject `
            -CertStoreLocation "Cert:\CurrentUser\My" `
            -NotAfter (Get-Date).AddYears(5)
        $CerOut = Join-Path $OutDir "SonicCoreTestCert.cer"
        Export-Certificate -Cert $Cert -FilePath $CerOut | Out-Null
    } else {
        $CerOut = Join-Path $OutDir "SonicCoreTestCert.cer"
        if (-not (Test-Path $CerOut)) {
            Export-Certificate -Cert $Cert -FilePath $CerOut | Out-Null
        }
    }

    Write-Host "  SIGN SonicCoreVad.sys & SonicCoreVad.cat"
    & $SignToolExe sign /fd SHA256 /s My /n "SonicCore Test Driver Signing" (Join-Path $PkgDir "SonicCoreVad.sys")
    if ($LASTEXITCODE -ne 0) { throw "signtool failed signing .sys" }
    & $SignToolExe sign /fd SHA256 /s My /n "SonicCore Test Driver Signing" (Join-Path $PkgDir "SonicCoreVad.cat")
    if ($LASTEXITCODE -ne 0) { throw "signtool failed signing .cat" }
}

Write-Host "[SonicCoreVad] Driver package ready at: $PkgDir"
