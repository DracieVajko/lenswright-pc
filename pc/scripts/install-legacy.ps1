# install-legacy.ps1 - Legacy Python server install for Lenswright PC on Windows.
# The Rust product is installed by the repository-root install.ps1 instead.
# install.ps1 - clean install for Lenswright PC on Windows.
#
# Detects the GPU, creates pc/.venv, installs the matching PyTorch wheel
# (NVIDIA CUDA / AMD / Intel / CPU) and the server requirements.
#
#   .\install.ps1              # auto-detect
#   .\install.ps1 -Cpu         # force the CPU wheel
#   .\install.ps1 -Cuda        # force the NVIDIA CUDA wheel
#   .\install.ps1 -SkipAudio   # do not install faster-whisper
#
# AMD on Windows: there is no ROCm PyTorch build for Windows. The CPU wheel is
# installed and the script explains which GPU paths do work (DirectML for ONNX,
# Vulkan for whisper.cpp). ROCm is used on Linux by install.sh.
param(
  [switch]$Cpu,
  [switch]$Cuda,
  [switch]$SkipAudio,
  [string]$TorchIndex = ""
)

$ErrorActionPreference = "Stop"
$PcDir = Split-Path -Parent $PSScriptRoot
$RepoRoot = Split-Path -Parent $PcDir
$VenvDir = Join-Path $PcDir ".venv"
$VenvPython = Join-Path $VenvDir "Scripts\python.exe"

function Write-Step($text) { Write-Host "==> $text" -ForegroundColor Cyan }

function Find-Python {
  $candidates = @()
  $py = Get-Command py -ErrorAction SilentlyContinue
  if ($py) {
    foreach ($v in @("3.12", "3.13", "3.11", "3.10")) {
      $out = & py -$v -c "import sys; print(sys.executable)" 2>$null
      if ($LASTEXITCODE -eq 0 -and $out) { $candidates += $out.Trim() }
    }
  }
  $cmd = Get-Command python -ErrorAction SilentlyContinue
  if ($cmd) { $candidates += $cmd.Source }
  foreach ($c in $candidates) {
    if (-not (Test-Path $c)) { continue }
    $ver = & $c -c "import sys; print('%d.%d' % sys.version_info[:2])" 2>$null
    if ($LASTEXITCODE -eq 0 -and $ver) {
      $parts = $ver.Split(".")
      if ([int]$parts[0] -eq 3 -and [int]$parts[1] -ge 10) { return $c }
    }
  }
  throw "Python 3.10+ was not found. Install it from https://www.python.org/downloads/ and re-run."
}

function Get-GpuInfo {
  $names = @()
  try {
    $names = @(Get-CimInstance Win32_VideoController -ErrorAction Stop |
      ForEach-Object { $_.Name })
  } catch { }
  $hasNvidia = [bool](Get-Command nvidia-smi -ErrorAction SilentlyContinue)
  $hasAmd = [bool]($names | Where-Object { $_ -match "AMD|Radeon|ATI" })
  $hasIntel = [bool]($names | Where-Object { $_ -match "Intel" })
  return [pscustomobject]@{
    Names = $names; Nvidia = $hasNvidia; Amd = $hasAmd; Intel = $hasIntel
  }
}

Write-Step "Lenswright PC installer"
$python = Find-Python
Write-Host "    python: $python"
$gpu = Get-GpuInfo
Write-Host "    GPUs  : $($gpu.Names -join ', ')"

$index = $TorchIndex
$label = "CPU"
if ($Cpu) {
  $index = "https://download.pytorch.org/whl/cpu"; $label = "CPU (forced)"
} elseif ($Cuda -or $gpu.Nvidia) {
  $index = "https://download.pytorch.org/whl/cu130"; $label = "NVIDIA CUDA 13.0"
} elseif ($gpu.Amd) {
  $index = "https://download.pytorch.org/whl/cpu"
  $label = "AMD on Windows -> CPU wheel (no ROCm for Windows)"
} elseif ($gpu.Intel) {
  $index = "https://download.pytorch.org/whl/cpu"
  $label = "Intel -> CPU wheel"
} elseif (-not $index) {
  $index = "https://download.pytorch.org/whl/cpu"
}

if ((!$Cpu) -and $gpu.Amd -and $gpu.Nvidia) {
  Write-Host "    Both NVIDIA and AMD were found; using the NVIDIA CUDA wheel." -ForegroundColor Yellow
  $index = "https://download.pytorch.org/whl/cu130"; $label = "NVIDIA CUDA 13.0"
}
Write-Host "    torch : $label" -ForegroundColor Green

if (-not (Test-Path $VenvPython)) {
  Write-Step "Creating virtual environment in pc\.venv"
  & $python -m venv $VenvDir
  if ($LASTEXITCODE -ne 0) { throw "python -m venv failed" }
} else {
  Write-Step "Reusing pc\.venv"
}

Write-Step "Upgrading pip"
& $VenvPython -m pip install --upgrade pip --quiet
if ($LASTEXITCODE -ne 0) { throw "pip upgrade failed" }

Write-Step "Installing PyTorch ($label)"
& $VenvPython -m pip install torch torchvision --index-url $index
if ($LASTEXITCODE -ne 0) {
  Write-Host "    torch install failed; retrying on the CPU index" -ForegroundColor Yellow
  & $VenvPython -m pip install torch torchvision --index-url https://download.pytorch.org/whl/cpu
  if ($LASTEXITCODE -ne 0) { throw "torch install failed" }
}

Write-Step "Installing server requirements"
& $VenvPython -m pip install -r (Join-Path $PcDir "requirements.txt")
if ($LASTEXITCODE -ne 0) { throw "requirements install failed" }

if (-not $SkipAudio) {
  Write-Step "Installing local ASR (faster-whisper)"
  & $VenvPython -m pip install faster-whisper
  if ($LASTEXITCODE -ne 0) {
    Write-Host "    faster-whisper failed to install; the server still starts but local ASR is unavailable." -ForegroundColor Yellow
  }
}

Write-Host ""
Write-Host "Done." -ForegroundColor Green
Write-Host "Start the server:  .\Start-Lenswright.bat"
Write-Host "WebUI:             http://127.0.0.1:8101/webui"
if ($gpu.Amd) {
  Write-Host ""
  Write-Host "AMD notes:" -ForegroundColor Yellow
  Write-Host "  * PyTorch on Windows uses the CPU wheel; ROCm exists only on Linux."
  Write-Host "  * GPU ASR works through whisper.cpp with the Vulkan backend"
  Write-Host "    (build it with tools\build_whisper_vulkan.ps1 once available)."
  Write-Host "  * ONNX models can use DirectML: pip install onnxruntime-directml"
}
