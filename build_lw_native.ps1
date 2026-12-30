<#
.SYNOPSIS
Build script for Lenswright PC Native

.DESCRIPTION
This script sets up the build environment and compiles Lenswright PC Native
for 24/7 operation on Windows with minimal resource usage.

.PREREQUISITES
- Rust toolchain (stable)
- Either mingw-w64 (GNU) or Visual Studio Build Tools (MSVC)
- Windows 10/11

.USAGE
.\build_lw_native.ps1 [-Toolchain <GNU|MSVC>] [-Clean] [-RunTests]

.EXAMPLE
.\build_lw_native.ps1 -Toolchain MSVC
.\build_lw_native.ps1 -Toolchain GNU -Clean
.\build_lw_native.ps1 -RunTests
#>

param(
    [ValidateSet('GNU', 'MSVC')]
    [string]$Toolchain = 'MSVC',
    
    [switch]$Clean,
    
    [switch]$RunTests
)

$ErrorActionPreference = "Stop"

Write-Host "===========================================" -ForegroundColor Cyan
Write-Host "Lenswright PC Native - Build Script" -ForegroundColor Cyan
Write-Host "===========================================" -ForegroundColor Cyan
Write-Host ""

# Get repository root
$RepoRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
$RustDir = Join-Path $RepoRoot "rust"

Write-Host "Repository: $RepoRoot" -ForegroundColor Gray
Write-Host "Rust workspace: $RustDir" -ForegroundColor Gray
Write-Host "Toolchain: $Toolchain" -ForegroundColor Gray
Write-Host ""

# Another Rust earlier in PATH (Chocolatey installs a GNU one) has no MSVC
# libraries and must not be mixed with the one from rustup.
if ($Toolchain -eq 'MSVC' -and (Get-Command rustup -ErrorAction SilentlyContinue)) {
    $msvcRustc = rustup which rustc --toolchain stable-x86_64-pc-windows-msvc
    if ($LASTEXITCODE -eq 0 -and $msvcRustc) {
        $env:PATH = "$(Split-Path $msvcRustc);$env:PATH"
    }
}

# Check Rust installation
Write-Host "Checking Rust installation..." -ForegroundColor Yellow
$rustc = Get-Command rustc -ErrorAction SilentlyContinue
if (-not $rustc) {
    Write-Error "Rust not found! Install from https://rustup.rs/"
    exit 1
}
Write-Host "  rustc: $($rustc.Version)" -ForegroundColor Gray

$cargo = Get-Command cargo -ErrorAction SilentlyContinue
if (-not $cargo) {
    Write-Error "Cargo not found!"
    exit 1
}
Write-Host "  cargo: $($cargo.Version)" -ForegroundColor Gray

# Check toolchain
if ($Toolchain -eq 'MSVC') {
    Write-Host "Checking MSVC toolchain..." -ForegroundColor Yellow
    $target = "x86_64-pc-windows-msvc"
    $rustup = Get-Command rustup -ErrorAction SilentlyContinue
    if ($rustup) {
        $installed = rustup target list --installed | Select-String $target
        if (-not $installed) {
            Write-Host "  Installing MSVC target..." -ForegroundColor Yellow
            rustup target add $target
        } else {
            Write-Host "  MSVC target already installed" -ForegroundColor Gray
        }
    }
    
    # Check for Visual Studio Build Tools
    $vswhere = Get-Command vswhere, "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if (-not $vswhere) {
        Write-Warning "vswhere not found. Visual Studio Build Tools may not be installed."
        Write-Warning "Install from: https://visualstudio.microsoft.com/downloads/#build-tools-for-visual-studio-2022"
    } else {
        $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($vs) {
            Write-Host "  Visual Studio Build Tools found at: $vs" -ForegroundColor Gray
        } else {
            Write-Warning "Visual Studio Build Tools with C++ workload not found."
            Write-Warning "Install 'Desktop development with C++' workload."
        }
    }
} else {
    Write-Host "Checking GNU toolchain (mingw-w64)..." -ForegroundColor Yellow
    $dlltool = Get-Command dlltool -ErrorAction SilentlyContinue
    if (-not $dlltool) {
        Write-Warning "dlltool not found! mingw-w64 required for GNU toolchain."
        Write-Warning "Install with: choco install mingw  OR  scoop install mingw"
    } else {
        Write-Host "  dlltool found: $($dlltool.Source)" -ForegroundColor Gray
    }
}

Write-Host ""

# The workspace is in rust\, wherever this script was started from.
Push-Location $RustDir
try {

# Clean if requested
if ($Clean) {
    Write-Host "Cleaning previous builds..." -ForegroundColor Yellow
    cargo clean -p lw-native
    cargo clean -p lw-server
    cargo clean -p lw-engine
    Write-Host "  Done" -ForegroundColor Gray
    Write-Host ""
}

# Build
Write-Host "Building Lenswright Native (lw-native) and Desktop (lenswright)..." -ForegroundColor Yellow

$triple = if ($Toolchain -eq 'MSVC') { "x86_64-pc-windows-msvc" } else { "x86_64-pc-windows-gnu" }
& cargo build --locked --release -p lw-native -p lw-gui --target $triple

if ($LASTEXITCODE -ne 0) {
    Write-Host ""
    Write-Host "Build failed. Common issues:" -ForegroundColor Red
    Write-Host "  1. Missing mingw-w64 (GNU) or Visual Studio Build Tools (MSVC)" -ForegroundColor Red
    Write-Host "  2. Run: rustup target add x86_64-pc-windows-msvc" -ForegroundColor Red
    Write-Host "  3. Install Visual Studio Build Tools with C++ workload" -ForegroundColor Red
    exit 1
}

Write-Host ""
Write-Host "Build successful!" -ForegroundColor Green

# The installer (windows\lenswright.iss) and Start-Lenswright.bat look in target\release.
$release = Join-Path $RustDir "target\release"
New-Item -ItemType Directory -Force $release | Out-Null
foreach ($name in "lw-native.exe", "lenswright.exe") {
    Copy-Item (Join-Path $RustDir "target\$triple\release\$name") $release -Force
    $file = Get-Item (Join-Path $release $name)
    Write-Host "Binary: $file ($([math]::Round($file.Length / 1MB, 2)) MB)" -ForegroundColor Cyan
}
$binaryPath = Join-Path $release "lw-native.exe"

# Run tests if requested
if ($RunTests) {
    Write-Host ""
    Write-Host "Running tests..." -ForegroundColor Yellow
    & cargo test --locked -p lw-native --target $triple
    if ($LASTEXITCODE -ne 0) { throw "Tests failed" }
}

} finally {
    Pop-Location
}

Write-Host ""
Write-Host "===========================================" -ForegroundColor Cyan
Write-Host "Next Steps:" -ForegroundColor Cyan
Write-Host "===========================================" -ForegroundColor Cyan
Write-Host "1. Copy engine binaries to models/ or set paths:" -ForegroundColor White
Write-Host "   - stable-diffusion.cpp (sd-cli)" -ForegroundColor Gray
Write-Host "   - llama.cpp-omni (les-cli)" -ForegroundColor Gray
Write-Host "   - whisper.cpp (whisper-cli)" -ForegroundColor Gray
Write-Host "   - ffmpeg / ffprobe" -ForegroundColor Gray
Write-Host ""
Write-Host "2. Run headless server:" -ForegroundColor White
Write-Host "   $binaryPath --headless" -ForegroundColor Gray
Write-Host ""
Write-Host "3. Install as Windows service (24/7 operation):" -ForegroundColor White
Write-Host "   $binaryPath --install-service" -ForegroundColor Gray
Write-Host "   sc start Lenswright" -ForegroundColor Gray
Write-Host ""
Write-Host "4. Enable auto-start at login:" -ForegroundColor White
Write-Host "   $binaryPath --enable-autostart" -ForegroundColor Gray
Write-Host ""
Write-Host "5. Access WebUI at: http://localhost:8101/webui" -ForegroundColor White
Write-Host ""

Write-Host "Done!" -ForegroundColor Green