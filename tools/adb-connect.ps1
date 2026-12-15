# adb-connect.ps1 - connect the Android phone to the Lenswright PC server.
#
# Over USB this uses `adb reverse` so the phone's 127.0.0.1:PORT reaches the PC.
#
#   .\tools\adb-connect.ps1                    # set up reverse + show status
#   .\tools\adb-connect.ps1 -Port 8101
#   .\tools\adb-connect.ps1 -Install           # also install an APK
#   .\tools\adb-connect.ps1 -Remove            # remove the reverse rule
#   .\tools\adb-connect.ps1 -Logs              # adb logcat filtered to the app
#
param(
    [int]$Port = 8101,
    [switch]$Install,
    [switch]$Remove,
    [switch]$Logs,
    [string]$Apk,
    [string]$Package = ""
)

$ErrorActionPreference = "Stop"

$adb = (Get-Command adb -ErrorAction SilentlyContinue).Source
if (-not $adb) {
    foreach ($candidate in @("C:\ffmpeg\ADB\adb.exe", "$env:LOCALAPPDATA\Android\Sdk\platform-tools\adb.exe")) {
        if (Test-Path $candidate) { $adb = $candidate; break }
    }
}
if (-not $adb) {
    throw "adb not found. Install Android platform-tools or set PATH."
}

Write-Host "adb: $adb" -ForegroundColor DarkGray

$devices = & $adb devices | Select-String -Pattern "device$"
if (-not $devices) {
    Write-Warning "No device connected. Plug in the phone, enable USB debugging and authorize it."
    & $adb devices
    exit 1
}

Write-Host "Connected devices:" -ForegroundColor Green
& $adb devices

$serial = (& $adb devices | Select-String -Pattern "device$" | Select-Object -First 1).ToString().Split("`t")[0].Trim()
Write-Host "Using device: $serial" -ForegroundColor DarkGray

if ($Remove) {
    & $adb -s $serial reverse --remove tcp:$Port
    Write-Host "Removed reverse rule for port $Port" -ForegroundColor Yellow
    exit 0
}

if ($Logs) {
    $filter = if ($Package) { "$Package:V *:S" } else { "*:V" }
    & $adb -s $serial logcat $filter
    exit 0
}

if ($Install) {
    if (-not $Apk) {
        Add-Type -AssemblyName System.Windows.Forms
        $dialog = New-Object System.Windows.Forms.OpenFileDialog
        $dialog.Filter = "Android package (*.apk)|*.apk"
        if ($dialog.ShowDialog() -ne [System.Windows.Forms.DialogResult]::OK) {
            throw "No APK selected."
        }
        $Apk = $dialog.FileName
    }
    & $adb -s $serial install -r $Apk
    if ($LASTEXITCODE -ne 0) { throw "APK install failed." }
    Write-Host "Installed $Apk" -ForegroundColor Green
}

# Make the PC server reachable from the phone as 127.0.0.1:$Port
& $adb -s $serial reverse tcp:$Port tcp:$Port
$reverses = & $adb -s $serial reverse --list
Write-Host ""
Write-Host "Reverse rules:" -ForegroundColor Cyan
$reverses
Write-Host ""
Write-Host "Point the Android app at: http://127.0.0.1:$Port" -ForegroundColor Green
Write-Host "(the PC server must be running, e.g. lw-native --headless --port $Port)" -ForegroundColor DarkGray
