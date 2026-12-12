# build_whisper_vulkan.ps1 - build whisper.cpp with the Vulkan backend.
#
# Vulkan is the only GPU path for AMD on Windows that works without ROCm:
# PyTorch has no ROCm build for Windows and CTranslate2 has no AMD backend.
# The resulting whisper-cli is used by the Rust server (LW_WHISPER_CLI) and
# can transcribe on a Radeon iGPU or dGPU.
#
# Requires: git, CMake 3.20+, a C++ compiler (Visual Studio Build Tools or
# MinGW) and the Vulkan SDK (https://vulkan.lunarg.com/sdk/home).
#
#   .\tools\build_whisper_vulkan.ps1
#   .\tools\build_whisper_vulkan.ps1 -DownloadModel
#   .\tools\build_whisper_vulkan.ps1 -Cpu     # no Vulkan, plain CPU build
param(
  [string]$Dir = "",
  [switch]$Cpu,
  [switch]$DownloadModel,
  [string]$Model = "ggml-large-v3-turbo-q5_0.bin"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
if (-not $Dir) { $Dir = Join-Path $RepoRoot ".tools\whisper.cpp" }
$ModelDir = Join-Path $RepoRoot ".tools\whisper-models"

function Require($name, $hint) {
  if (-not (Get-Command $name -ErrorAction SilentlyContinue)) {
    throw "$name not found. $hint"
  }
}

Require git "Install Git for Windows."
Require cmake "Install CMake (winget install Kitware.CMake)."

$compiler = @("cl", "g++", "clang++") | Where-Object {
  Get-Command $_ -ErrorAction SilentlyContinue
} | Select-Object -First 1
if (-not $compiler) {
  throw "No C++ compiler found. Install Visual Studio Build Tools (C++ workload) or MinGW."
}

$vulkan = $false
if (-not $Cpu) {
  if (-not $env:VULKAN_SDK -and -not (Test-Path "C:\VulkanSDK")) {
    throw "Vulkan SDK not found. Install it from https://vulkan.lunarg.com/sdk/home, or run with -Cpu."
  }
  $vulkan = $true
}

if (-not (Test-Path (Join-Path $Dir ".git"))) {
  Write-Host "==> Cloning whisper.cpp into $Dir"
  git clone --depth 1 https://github.com/ggml-org/whisper.cpp $Dir
  if ($LASTEXITCODE -ne 0) { throw "git clone failed" }
} else {
  Write-Host "==> Reusing $Dir"
}

$build = Join-Path $Dir "build"
$cmakeArgs = @("-S", $Dir, "-B", $build, "-DCMAKE_BUILD_TYPE=Release")
if ($vulkan) {
  $cmakeArgs += "-DGGML_VULKAN=ON"
  Write-Host "==> Configuring with Vulkan"
} else {
  Write-Host "==> Configuring CPU only"
}
cmake @cmakeArgs
if ($LASTEXITCODE -ne 0) { throw "cmake configure failed" }

cmake --build $build --config Release --parallel
if ($LASTEXITCODE -ne 0) { throw "cmake build failed" }

$candidates = @(
  (Join-Path $build "bin\Release\whisper-cli.exe"),
  (Join-Path $build "bin\whisper-cli.exe"),
  (Join-Path $build "bin\Release\main.exe"),
  (Join-Path $build "bin\main.exe")
)
$cli = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $cli) { throw "whisper-cli was built but not found in $build\bin" }
Write-Host "==> whisper-cli: $cli" -ForegroundColor Green

if ($DownloadModel) {
  New-Item -ItemType Directory -Force -Path $ModelDir | Out-Null
  $target = Join-Path $ModelDir $Model
  if (Test-Path $target) {
    Write-Host "==> Model already present: $target"
  } else {
    Write-Host "==> Downloading $Model (Hugging Face)"
    Invoke-WebRequest -Uri "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/$Model" -OutFile $target -UseBasicParsing
  }
  Write-Host "==> Model: $target" -ForegroundColor Green
}

Write-Host ""
Write-Host "Use it with the Rust server:"
Write-Host "  `$env:LW_WHISPER_CLI = '$cli'"
Write-Host "  `$env:LW_MODELS = '$(Join-Path $RepoRoot '.tools\whisper-models')'"
if ($vulkan) {
  Write-Host "Vulkan backend: the GPU is used automatically; check the whisper-cli startup log."
}
