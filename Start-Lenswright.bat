@echo off
setlocal
set "ROOT=%~dp0"
set "APP="
if exist "%ROOT%rust\target\x86_64-pc-windows-msvc\release\lenswright.exe" set "APP=%ROOT%rust\target\x86_64-pc-windows-msvc\release\lenswright.exe"
if not defined APP if exist "%ROOT%rust\target\release\lenswright.exe" set "APP=%ROOT%rust\target\release\lenswright.exe"
if not defined APP (
  echo Lenswright is not built yet.
  echo Run  .\build_lw_native.ps1  to build lw-native.exe and lenswright.exe.
  echo The legacy Python server starts from pc\scripts\Start-Lenswright.ps1.
  pause
  exit /b 1
)
start "" "%APP%" --models "%ROOT%models" %*
endlocal
