# Install, upgrade and remove the Windows release file on a throw-away PC (CI).
# It changes the system, so it refuses to run on a normal computer.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for CI: this installs and removes Lenswright.' }
$root = Split-Path $PSScriptRoot
$version = (Get-Content "$root\VERSION" -Raw).Trim()
$out = "$root\dist\out"
$setup = "$out\Lenswright-$version-windows-x64-setup.exe"
$appId = '{7C2E5A44-9B1D-4B8E-A6F3-2D9C4E1B8A57}_is1'
$uninstallKey = "Software\Microsoft\Windows\CurrentVersion\Uninstall\$appId"

function Assert($condition, $message) { if (-not $condition) { throw "FAILED: $message" } else { "ok   $message" } }
function Invoke-Setup($file, $arguments) {
  $p = Start-Process $file -ArgumentList $arguments -PassThru
  if (-not $p.WaitForExit(180000)) { $p.Kill(); throw "$file did not finish" }
  Assert ($p.ExitCode -eq 0) "$(Split-Path $file -Leaf) $arguments"
}
function Wait-Health($port) {
  foreach ($i in 1..60) {
    try { if ((Invoke-RestMethod "http://127.0.0.1:$port/health" -TimeoutSec 2).status -eq 'ok') { return $true } } catch {}
    Start-Sleep -Milliseconds 500
  }
  return $false
}
function Test-Program($exe) {
  $data = Join-Path $env:RUNNER_TEMP ([guid]::NewGuid())
  $p = Start-Process $exe -ArgumentList '--headless', '--port', '18231', '--models', "$data\models", '--data-dir', $data -PassThru -WindowStyle Hidden
  try {
    Assert (Wait-Health 18231) "$exe serves"
    Assert ((Invoke-RestMethod http://127.0.0.1:18231/v1/settings).version -eq $version) "$exe reports $version"
  } finally { $p.Kill(); $p.WaitForExit() }
}

Get-ChildItem "$out\*.sha256" | ForEach-Object {
  $want, $name = (Get-Content $_ -Raw).Trim() -split '\s+', 2
  Assert ((Get-FileHash "$out\$name").Hash -eq $want) "checksum of $name"
}

# Portable
$portable = Join-Path $env:RUNNER_TEMP 'portable'
Expand-Archive "$out\Lenswright-$version-windows-x64-portable.zip" $portable
foreach ($exe in 'lenswright.exe', 'lw-native.exe') {
  $info = (Get-Item "$portable\Lenswright\$exe").VersionInfo
  Assert ($info.ProductVersion -eq $version -and $info.ProductName -eq 'Lenswright') "$exe has version details"
  Test-Program "$portable\Lenswright\$exe"
}

# A copy for one user is upgraded in place and never doubled.
Invoke-Setup $setup '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER'
$user = Get-ItemProperty "HKCU:\$uninstallKey"
Assert ($user.DisplayName -eq 'Lenswright' -and $user.DisplayVersion -eq $version) 'one entry in Settings > Apps (this user)'
Invoke-Setup $setup '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
Assert (-not (Test-Path "HKLM:\$uninstallKey")) 'the upgrade keeps the per-user copy'
New-Item -ItemType Directory "$($user.InstallLocation)\models" | Out-Null
Set-Content "$($user.InstallLocation)\models\mine.txt" 'keep'
Invoke-Setup ($user.UninstallString.Trim('"')) '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
Start-Sleep 3
Assert (-not (Test-Path "$($user.InstallLocation)\lenswright.exe")) 'uninstall removes the program'
Assert (Test-Path "$($user.InstallLocation)\models\mine.txt") 'uninstall keeps files of the user'

# All users, with the background service.
Invoke-Setup $setup '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /ALLUSERS /TASKS=serviceicon'
$all = Get-ItemProperty "HKLM:\$uninstallKey"
Assert ($all.DisplayVersion -eq $version) 'one entry in Settings > Apps (all users)'
Assert (Test-Path "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\Lenswright\Lenswright.lnk") 'Start menu entry'
$service = Get-CimInstance Win32_Service -Filter "Name='Lenswright'"
Assert ($service.State -eq 'Running') 'the service is running'
Assert ($service.StartName -notmatch 'LocalSystem') "the service does not run as SYSTEM ($($service.StartName))"
Assert (Wait-Health 8101) 'the service answers'
Restart-Service Lenswright
Assert (Wait-Health 8101) 'the service answers after a restart'
Invoke-Setup $setup '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
Assert (Wait-Health 8101) 'the service answers after an upgrade'
Invoke-Setup ($all.UninstallString.Trim('"')) '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
Start-Sleep 3
Assert (-not (Get-Service Lenswright -ErrorAction SilentlyContinue)) 'uninstall removes the service'
Assert (-not (Test-Path "HKLM:\$uninstallKey")) 'uninstall removes the entry'
