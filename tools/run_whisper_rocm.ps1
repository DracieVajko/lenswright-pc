# run_whisper_rocm.ps1 - run a ROCm/HIP whisper.cpp build on an AMD GPU on Windows.
#
# Why: the HIP build of whisper.cpp detects the Radeon iGPU/dGPU, but rocBLAS
# aborts with "Cannot read ...\rocblas\library\TensileLibrary.dat ... for GPU
# arch : gfx11xx" when the Tensile kernels for that exact gfx target are not
# next to rocblas.dll. A llama.cpp ROCm install usually ships them for several
# gfx targets, so pointing ROCBLAS_TENSILE_LIBPATH at its rocblas\library
# directory is enough - measured on a Radeon 780M (gfx1103): whisper base q8
# went from 1.25 s (CPU) to 0.39 s for 11 s of audio, and 5.36 s -> 1.75 s for
# 60 s.
#
# Usage:
#   .\tools\run_whisper_rocm.ps1 -Model C:\models\ggml-base-q8_0.bin
#   .\tools\run_whisper_rocm.ps1 -Model ... -Port 8199 -RocblasLib <dir>
param(
  [Parameter(Mandatory = $true)][string]$Model,
  [string]$WhisperBin = "C:\Users\$env:USERNAME\.unsloth\whisper.cpp\build\bin\Release",
  [string]$RocblasLib = "C:\Users\$env:USERNAME\.unsloth\llama.cpp\build\bin\Release\rocblas\library",
  [int]$Port = 8199,
  [int]$Threads = 8
)

$ErrorActionPreference = "Stop"
if (-not (Test-Path (Join-Path $WhisperBin "whisper-server.exe"))) {
  throw "whisper-server.exe not found in $WhisperBin - pass -WhisperBin <dir> of a ROCm whisper.cpp build."
}
if (-not (Test-Path (Join-Path $RocblasLib "TensileLibrary.dat"))) {
  $hasDat = Get-ChildItem -Path $RocblasLib -Filter "TensileLibrary*" -ErrorAction SilentlyContinue
  if (-not $hasDat) {
    throw "No Tensile libraries in $RocblasLib - pass -RocblasLib <rocblas\library dir> from a ROCm install."
  }
}

$env:ROCBLAS_TENSILE_LIBPATH = $RocblasLib
Write-Host "ROCBLAS_TENSILE_LIBPATH=$RocblasLib"
Write-Host "Model: $Model"
Write-Host "Server: http://127.0.0.1:$Port/inference"

& (Join-Path $WhisperBin "whisper-server.exe") -m $Model --port $Port -t $Threads
