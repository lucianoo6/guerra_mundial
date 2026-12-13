@echo off
setlocal
title Guerra Mundial - Desligar servidor
cd /d "%~dp0"

set "SERVER_EXE=%~dp0.local\target-live\debug\server.exe"

powershell -NoProfile -Command "$ErrorActionPreference = 'Stop'; $build = Join-Path $env:TEMP 'guerra-mundial-target/x86_64-pc-windows-msvc/debug/server.exe'; $running = Get-Process server -ErrorAction SilentlyContinue | Where-Object { $_.Path -in $env:SERVER_EXE, $build }; foreach ($process in $running) { Stop-Process -InputObject $process; if (!$process.WaitForExit(5000)) { throw 'O servidor ainda esta ligado.' } }; Write-Host 'Servidor desligado.'"
set "STOP_RESULT=%errorlevel%"

if /I not "%~1"=="--sem-pausa" (
    echo.
    pause
)
exit /b %STOP_RESULT%
