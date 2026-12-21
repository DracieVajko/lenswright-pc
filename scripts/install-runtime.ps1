#Requires -Version 5.1
<#
.SYNOPSIS
  Install optional Lenswright engine packages for this machine's hardware.

.DESCRIPTION
  The published app is bare: it bundles no inference engine. This script
  detects the GPU/NPU, reads data/runtime-catalog/catalog.json and downloads
  only the matching variants (llama.cpp, whisper.cpp, stable-diffusion.cpp,
  FFmpeg) after verifying HTTPS, size and SHA-256. Nothing is installed
  silently: use -DryRun to see the plan first.

.PARAMETER Package
  Runtime ids to consider (default: every package in the catalog).

.PARAMETER DataDir
  Where runtime-packages/<id>/ is written. Defaults to $env:LW_DATA_DIR or
  <repo>/data, matching the server's own data directory.

.PARAMETER ModelsDir
  Optional model cache to create/print. The server reads LENS_MODELS_DIR.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts/install.ps1 -DryRun
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts/install.ps1
#>
param(
    [string[]]$Package = @(),
    [string]$DataDir = "",
    [string]$ModelsDir = "",
    [switch]$DryRun,
    [switch]$Force
)

$ErrorActionPreference = "Stop"
$Repo = Split-Path $PSScriptRoot -Parent
$CatalogPath = Join-Path $Repo "data/runtime-catalog/catalog.json"
if (-not (Test-Path $CatalogPath)) { throw "missing catalog: $CatalogPath" }
if (-not $DataDir) {
    $DataDir = if ($env:LW_DATA_DIR) { $env:LW_DATA_DIR } else { Join-Path $Repo "data" }
}
$PackagesDir = Join-Path $DataDir "runtime-packages"

function Get-PlatformName {
    if ($IsMacOS) { return "macos" }
    if ($IsLinux) { return "linux" }
    return "windows"
}

function Get-ArchName {
    $a = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture
    switch ("$a") {
        "X64" { return "x86_64" }
        "Arm64" { return "arm64" }
        default { return "$a".ToLowerInvariant() }
    }
}

function Get-PreferredAccelerators {
    $platform = Get-PlatformName
    $prefs = [System.Collections.Generic.List[string]]::new()
    $notes = [System.Collections.Generic.List[string]]::new()
    if ($platform -eq "macos") {
        $prefs.Add("metal"); $prefs.Add("cpu"); return @{ Prefs = $prefs; Notes = $notes }
    }
    $gpus = @()
    if ($platform -eq "windows") {
        $gpus = @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | ForEach-Object { "$($_.Name)" })
    }
    $gpuText = ($gpus -join " ")
    $hasNvidia = ($gpuText -match "NVIDIA") -or [bool](Get-Command nvidia-smi -ErrorAction SilentlyContinue)
    $hasAmd = $gpuText -match "AMD|Radeon"
    $hasIntel = $gpuText -match "Intel"
    $hasVulkan = $false
    if ($platform -eq "windows") {
        $hasVulkan = Test-Path (Join-Path $env:SystemRoot "System32/vulkan-1.dll")
    }
    $hasVulkan = $hasVulkan -or [bool](Get-Command vulkaninfo -ErrorAction SilentlyContinue)
    $hasRocm = [bool](Get-Command rocminfo -ErrorAction SilentlyContinue) -or
               [bool](Get-Command hipInfo -ErrorAction SilentlyContinue)
    $hasOpenvino = [bool](Get-Command benchmark_app -ErrorAction SilentlyContinue) -or
                   (Test-Path "C:/Program Files (x86)/Intel/openvino*") -or
                   (Test-Path "C:/Program Files/Intel/openvino*")
    $hasNpu = (Test-Path "C:/Program Files/RyzenAI") -or (Test-Path "C:/Windows/System32/amd_npu*")

    if ($hasNpu) {
        $notes.Add("NPU detected; the catalog has no upstream NPU variant yet, so it falls through to GPU/CPU.")
    }
    if ($hasNvidia) { $prefs.Add("nvidia-cuda") }
    if ($hasAmd -and $hasRocm) { $prefs.Add("amd-rocm") }
    if ($hasIntel -and $hasOpenvino) { $prefs.Add("intel-openvino") }
    if ($hasVulkan) { $prefs.Add("vulkan") }
    if ($hasAmd -and -not $hasRocm) { $notes.Add("AMD GPU without ROCm: using Vulkan when available.") }
    if ($hasIntel -and -not $hasOpenvino) { $notes.Add("Intel GPU without OpenVINO toolkit: using Vulkan when available.") }
    if (-not ($hasNvidia -or $hasAmd -or $hasIntel -or $hasVulkan)) {
        $notes.Add("No GPU accelerator detected: CPU only.")
    }
    $prefs.Add("cpu")
    return @{ Prefs = $prefs; Notes = $notes }
}

function Test-SafeArchiveEntry([string]$name) {
    if ($name -match '^[/\\]' -or $name -match '^[A-Za-z]:') { return $false }
    return -not ($name -split '[/\\]' | Where-Object { $_ -eq '..' })
}

function Expand-SafeArchive([string]$file, [string]$destination) {
    New-Item -ItemType Directory -Force -Path $destination | Out-Null
    if ($file.ToLowerInvariant().EndsWith(".zip")) {
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $zip = [System.IO.Compression.ZipFile]::OpenRead($file)
        try {
            foreach ($entry in $zip.Entries) {
                if (-not (Test-SafeArchiveEntry $entry.FullName)) {
                    throw "unsafe archive entry: $($entry.FullName)"
                }
            }
        } finally { $zip.Dispose() }
        Expand-Archive -LiteralPath $file -DestinationPath $destination -Force
    } else {
        $entries = & tar -tf $file
        if ($LASTEXITCODE -ne 0) { throw "cannot list archive $file" }
        foreach ($entry in $entries) {
            if (-not (Test-SafeArchiveEntry $entry)) { throw "unsafe archive entry: $entry" }
        }
        & tar -xf $file -C $destination
        if ($LASTEXITCODE -ne 0) { throw "cannot extract $file" }
    }
}

$catalog = Get-Content -Raw -LiteralPath $CatalogPath | ConvertFrom-Json
$platform = Get-PlatformName
$arch = Get-ArchName
$detected = Get-PreferredAccelerators
$prefs = $detected.Prefs
Write-Host "Platform: $platform/$arch"
Write-Host "Accelerator preference: $($prefs -join ' -> ')"
foreach ($note in $detected.Notes) { Write-Host "  note: $note" }
if ($ModelsDir) {
    New-Item -ItemType Directory -Force -Path $ModelsDir | Out-Null
    Write-Host "Model cache: $ModelsDir (set LENS_MODELS_DIR to this path)"
}
Write-Host "Runtime packages: $PackagesDir"
if ($DryRun) { Write-Host "(dry run: nothing will be downloaded)" }

$wanted = if ($Package.Count -gt 0) { $Package } else { @($catalog.packages | ForEach-Object { $_.id }) }
$summary = @()
foreach ($pkg in $catalog.packages) {
    if ($wanted -notcontains $pkg.id) { continue }
    $candidates = @($pkg.variants | Where-Object { $_.platform -eq $platform -and $_.arch -eq $arch })
    if ($candidates.Count -eq 0) {
        $summary += "$($pkg.id): no $platform/$arch variant"
        continue
    }
    $chosen = $null
    foreach ($accelerator in $prefs) {
        $chosen = $candidates | Where-Object { $_.accelerator -eq $accelerator } | Select-Object -First 1
        if ($chosen) { break }
    }
    if (-not $chosen) { $chosen = $candidates | Select-Object -First 1 }
    $target = Join-Path $PackagesDir $pkg.id
    if ((Test-Path (Join-Path $target "record.json")) -and -not $Force) {
        Write-Host "[skip] $($pkg.id): already installed ($target); use -Force to reinstall"
        $summary += "$($pkg.id): already installed"
        continue
    }
    $sizeMb = [math]::Round((($chosen.downloads | Measure-Object -Property size_bytes -Sum).Sum) / 1MB, 1)
    Write-Host "[plan] $($pkg.id) -> $($chosen.id) ($($chosen.label), $sizeMb MB)"
    if ($DryRun) { $summary += "$($pkg.id): $($chosen.id) (dry run)"; continue }

    $staging = Join-Path $PackagesDir ".staging/$($pkg.id)"
    if (Test-Path $staging) { Remove-Item -Recurse -Force $staging }
    New-Item -ItemType Directory -Force -Path $staging | Out-Null
    try {
        $idx = 0
        foreach ($download in $chosen.downloads) {
            if (-not $download.url.StartsWith("https://")) { throw "non-HTTPS download: $($download.url)" }
            if (-not $download.sha256 -or $download.sha256.Length -ne 64) { throw "missing SHA-256 for $($download.url)" }
            $fileName = ([uri]$download.url).Segments[-1]
            $archive = Join-Path $staging ".downloads/$idx-$fileName"
            New-Item -ItemType Directory -Force -Path (Split-Path $archive -Parent) | Out-Null
            Write-Host "  downloading $fileName ..."
            Invoke-WebRequest -Uri $download.url -OutFile $archive -UseBasicParsing
            $actualSize = (Get-Item $archive).Length
            if ($download.size_bytes -gt 0 -and $actualSize -ne $download.size_bytes) {
                throw "size mismatch for $fileName (expected $($download.size_bytes), got $actualSize)"
            }
            $actualHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash.ToLowerInvariant()
            if ($actualHash -ne $download.sha256.ToLowerInvariant()) {
                throw "SHA-256 mismatch for $fileName"
            }
            Expand-SafeArchive $archive (Join-Path $staging "payload")
            Remove-Item -Force $archive
            $idx++
        }
        $record = [ordered]@{
            runtime_id = $pkg.id
            variant_id = $chosen.id
            label = $pkg.label
            version = $pkg.version
            accelerator = $chosen.accelerator
            downloads = @($chosen.downloads | ForEach-Object { [ordered]@{ url = $_.url; sha256 = $_.sha256; size_bytes = $_.size_bytes } })
            installed_at = (Get-Date).ToUniversalTime().ToString("o")
        }
        $recordJson = $record | ConvertTo-Json -Depth 8
        $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
        [System.IO.File]::WriteAllText((Join-Path $staging "payload/record.json"), $recordJson, $utf8NoBom)
        if (Test-Path $target) { Remove-Item -Recurse -Force $target }
        Move-Item -LiteralPath (Join-Path $staging "payload") -Destination $target
        Write-Host "  installed -> $target"
        $summary += "$($pkg.id): $($chosen.id) installed"
    } catch {
        if (Test-Path $staging) { Remove-Item -Recurse -Force $staging }
        throw
    }
}
Write-Host ""
Write-Host "Summary:"
$summary | ForEach-Object { Write-Host "  $_" }
