# Optional script to download ONNX Runtime DLL (for optional OnnxNeural denoiser backend alongside built-in RNNoise)
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$Root = Split-Path -Parent $PSScriptRoot
$ModelsDir = Join-Path $Root "assets\models"
New-Item -ItemType Directory -Force -Path $ModelsDir | Out-Null

$OrtUrl = "https://github.com/microsoft/onnxruntime/releases/download/v1.22.0/onnxruntime-win-x64-1.22.0.zip"
$ZipPath = Join-Path $env:TEMP "ort-win-x64.zip"
$ExtractDir = Join-Path $env:TEMP "ort-win-x64"

Write-Host "[SonicCore] Downloading ONNX Runtime 1.22.0 (native C++ DLL, zero Python)..."
curl.exe -L --fail --silent --show-error -o $ZipPath $OrtUrl
if ($LASTEXITCODE -ne 0) { throw "curl.exe failed downloading ONNX Runtime" }
if (Test-Path $ExtractDir) { Remove-Item -Recurse -Force $ExtractDir }
Expand-Archive -Path $ZipPath -DestinationPath $ExtractDir -Force

$Dll = Get-ChildItem $ExtractDir -Recurse -Filter "onnxruntime.dll" | Select-Object -First 1
if ($Dll) {
    Copy-Item -Force $Dll.FullName (Join-Path $ModelsDir "onnxruntime.dll")
    Write-Host "[SonicCore] Copied onnxruntime.dll to $ModelsDir"
}

Remove-Item -Force $ZipPath -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force $ExtractDir -ErrorAction SilentlyContinue
Write-Host "[SonicCore] Place a 48kHz [1, 480] streaming denoiser.onnx model in $ModelsDir (built-in RNNoise works automatically even without it)."
