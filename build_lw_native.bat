@echo off
setlocal enabledelayedexpansion

echo ===========================================
echo Lenswright PC Native - Build Script (Batch)
echo ===========================================
echo.

set TOOLCHAIN=MSVC
set CLEAN=false
set RUN_TESTS=false

:: Parse arguments
:parse_args
if "%~1"=="" goto :build
if "%~1"=="-gnu" set TOOLCHAIN=GNU & shift & goto :parse_args
if "%~1"=="-msvc" set TOOLCHAIN=MSVC & shift & goto :parse_args
if "%~1"=="-clean" set CLEAN=true & shift & goto :parse_args
if "%~1"=="-test" set RUN_TESTS=true & shift & goto :parse_args
echo Unknown argument: %~1
exit /b 1

:build
echo Repository: %CD%
echo Toolchain: %TOOLCHAIN%
echo.

:: Check Rust
where rustc >nul 2>nul
if errorlevel 1 (
    echo ERROR: Rust not found! Install from https://rustup.rs/
    exit /b 1
)
for /f "tokens=2" %%a in ('rustc --version') do set RUSTC_VERSION=%%a
echo Rust: %RUSTC_VERSION%

where cargo >nul 2>nul
if errorlevel 1 (
    echo ERROR: Cargo not found!
    exit /b 1
)
for /f "tokens=2" %%a in ('cargo --version') do set CARGO_VERSION=%%a
echo Cargo: %CARGO_VERSION%

:: Check toolchain
if "%TOOLCHAIN%"=="MSVC" (
    echo Checking MSVC toolchain...
    rustup target list --installed | findstr /c:"x86_64-pc-windows-msvc" >nul
    if errorlevel 1 (
        echo Installing MSVC target...
        rustup target add x86_64-pc-windows-msvc
    )
    
    where vswhere >nul 2>nul
    if errorlevel 1 (
        echo WARNING: vswhere not found. Visual Studio Build Tools may not be installed.
        echo Install from: https://visualstudio.microsoft.com/downloads/#build-tools-for-visual-studio-2022
    ) else (
        for /f "delims=" %%a in ('vswhere -latest -products ^* -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath') do set VS_PATH=%%a
        if defined VS_PATH (
            echo Visual Studio Build Tools found at: %VS_PATH%
        ) else (
            echo WARNING: Visual Studio Build Tools with C++ workload not found.
            echo Install 'Desktop development with C++' workload.
        )
    )
) else (
    echo Checking GNU toolchain (mingw-w64)...
    where dlltool >nul 2>nul
    if errorlevel 1 (
        echo WARNING: dlltool not found! mingw-w64 required for GNU toolchain.
        echo Install with: choco install mingw  OR  scoop install mingw
    ) else (
        for /f "delims=" %%a in ('where dlltool') do set DLLTOOL_PATH=%%a
        echo dlltool found: %DLLTOOL_PATH%
    )
)

echo.

:: Clean if requested
if "%CLEAN%"=="true" (
    echo Cleaning previous builds...
    cargo clean -p lw-native
    cargo clean -p lw-server
    cargo clean -p lw-engine
    echo Done
    echo.
)

:: Build
echo Building Lenswright Native...
set CARGO_ARGS=build --release -p lw-native -p lw-gui
if "%TOOLCHAIN%"=="MSVC" (
    set CARGO_ARGS=%CARGO_ARGS% --target x86_64-pc-windows-msvc
)

cargo %CARGO_ARGS%
if errorlevel 1 (
    echo.
    echo Build failed!
    echo Common issues:
    echo   1. Missing mingw-w64 (GNU) or Visual Studio Build Tools (MSVC)
    echo   2. Run: rustup target add x86_64-pc-windows-msvc
    echo   3. Install Visual Studio Build Tools with C++ workload
    exit /b 1
)

echo.
echo Build successful!

:: Find output binary
set BINARY_NAME=lw-native.exe
if "%TOOLCHAIN%"=="MSVC" (
    set BINARY_PATH=%CD%\rust\target\x86_64-pc-windows-msvc\release\%BINARY_NAME%
) else (
    set BINARY_PATH=%CD%\rust\target\release\%BINARY_NAME%
)

if exist "%BINARY_PATH%" (
    echo Binary: %BINARY_PATH%
    for %%a in ("%BINARY_PATH%") do set SIZE=%%~za
    set /a SIZE_MB=%SIZE% / 1048576
    echo Size: %SIZE_MB% MB
) else (
    echo WARNING: Binary not found at expected path: %BINARY_PATH%
)

:: Run tests if requested
if "%RUN_TESTS%"=="true" (
    echo.
    echo Running tests...
    set TEST_ARGS=test -p lw-native
    if "%TOOLCHAIN%"=="MSVC" (
        set TEST_ARGS=%TEST_ARGS% --target x86_64-pc-windows-msvc
    )
    cargo %TEST_ARGS%
)

echo.
echo ===========================================
echo Next Steps:
echo ===========================================
echo 1. Copy engine binaries to models/ or set paths:
echo    - stable-diffusion.cpp (sd-cli)
echo    - llama.cpp-omni (les-cli)
echo    - whisper.cpp (whisper-cli)
echo    - ffmpeg / ffprobe
echo.
echo 2. Run headless server:
echo    %BINARY_PATH% --headless
echo.
echo 3. Install as Windows service (24/7 operation):
echo    %BINARY_PATH% --install-service
echo    sc start Lenswright
echo.
echo 4. Enable auto-start at login:
echo    %BINARY_PATH% --enable-autostart
echo.
echo 5. Access WebUI at: http://localhost:8101/webui
echo.
echo Done!