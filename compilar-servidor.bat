@echo off
setlocal
title Guerra Mundial - Compilar servidor
cd /d "%~dp0"

set "SERVER_SOURCE=%~dp0"
if exist "%~dp0.local\server-source.bat" call "%~dp0.local\server-source.bat"
if not exist "%SERVER_SOURCE%\Cargo.toml" (
    echo [ERRO] Projeto do servidor nao encontrado em "%SERVER_SOURCE%".
    pause
    exit /b 1
)
set "SERVER_EXE=%~dp0.local\target-live\debug\server.exe"
set "CARGO_HOME=%~dp0.local\cargo"
set "RUSTUP_HOME=%~dp0.local\rustup"
set "CARGO_TARGET_DIR=%TEMP%\guerra-mundial-target"
set "CARGO_PROFILE_DEV_DEBUG=0"
set "CARGO_INCREMENTAL=0"
set "CARGO_EXE=%CARGO_HOME%\bin\cargo.exe"

if not exist "%CARGO_EXE%" (
    echo [ERRO] Cargo nao encontrado em:
    echo %CARGO_EXE%
    echo.
    pause
    exit /b 1
)

echo O servidor sera desligado para liberar o executavel.
call "%~dp0desligar-servidor.bat" --sem-pausa
if errorlevel 1 exit /b 1
echo.
echo Compilando o servidor no modo de desenvolvimento...
echo.
call "%CARGO_EXE%" build --manifest-path "%SERVER_SOURCE%\Cargo.toml" -p server --bin server --bin bot_sim --target x86_64-pc-windows-msvc
if errorlevel 1 goto build_failed
if not exist "%~dp0.local\target-live\debug" mkdir "%~dp0.local\target-live\debug"
copy /y "%CARGO_TARGET_DIR%\x86_64-pc-windows-msvc\debug\server.exe" "%SERVER_EXE%" >nul
if errorlevel 1 goto build_failed
copy /y "%CARGO_TARGET_DIR%\x86_64-pc-windows-msvc\debug\bot_sim.exe" "%~dp0.local\target-live\debug\bot_sim.exe" >nul
if errorlevel 1 goto build_failed
echo [OK] Compilacao concluida com sucesso.
echo Para iniciar, execute: ligar-servidor.bat
if /I not "%~1"=="--sem-pausa" pause
exit /b 0

:build_failed

echo.
echo [ERRO] A compilacao ou a atualizacao do executavel falhou.
if /I not "%~1"=="--sem-pausa" pause
exit /b 1
