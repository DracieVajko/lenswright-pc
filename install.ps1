# install.ps1 - Build the Lenswright PC Rust product (lw-native + lenswright).
#
# Prerequisites: Rust toolchain and Visual Studio Build Tools (C++ workload).
# Linux/macOS, Android clients and the legacy Python server are documented in
# docs/DEPLOY.md; the Python installer lives in pc/scripts/install-legacy.ps1.
param(
  [ValidateSet('MSVC', 'GNU')]
  [string]$Toolchain = 'MSVC',
  # Engine binaries are optional downloads: only the matching GPU/CPU variant.
  [switch]$SkipRuntime,
  [switch]$DryRun,
  [string]$DataDir = '',
  [string]$ModelsDir = ''
)
$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
& (Join-Path $RepoRoot "build_lw_native.ps1") -Toolchain $Toolchain
if ($LASTEXITCODE -ne 0) { throw "build_lw_native.ps1 failed" }
if (-not $SkipRuntime) {
  $runtimeArgs = @{ DryRun = $DryRun }
  if ($DataDir) { $runtimeArgs.DataDir = $DataDir }
  if ($ModelsDir) { $runtimeArgs.ModelsDir = $ModelsDir }
  & (Join-Path $RepoRoot "scripts/install-runtime.ps1") @runtimeArgs
}
Write-Host ""
Write-Host "Done." -ForegroundColor Green
Write-Host "Start the desktop app: .\Start-Lenswright.bat"
Write-Host "Or run headless:        rust\target\x86_64-pc-windows-msvc\release\lw-native.exe --headless --models models"
Write-Host "WebUI:                  http://127.0.0.1:8101/webui"
