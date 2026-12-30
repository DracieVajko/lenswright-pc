@echo off
:: The same build as build_lw_native.ps1:  -gnu  -msvc  -clean  -test
setlocal
set "ARGS="
:next
if "%~1"=="" goto run
if /i "%~1"=="-gnu" set "ARGS=%ARGS% -Toolchain GNU" & shift & goto next
if /i "%~1"=="-msvc" set "ARGS=%ARGS% -Toolchain MSVC" & shift & goto next
if /i "%~1"=="-clean" set "ARGS=%ARGS% -Clean" & shift & goto next
if /i "%~1"=="-test" set "ARGS=%ARGS% -RunTests" & shift & goto next
echo Unknown argument: %~1
exit /b 1
:run
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0build_lw_native.ps1" %ARGS%
exit /b %ERRORLEVEL%
