@echo off
setlocal
title Guerra Mundial - Desligar servidor
cd /d "%~dp0"

set "SERVER_EXE=%~dp0.local\target-live\debug\server.exe"

powershell -NoProfile -Command "$exe=[IO.Path]::GetFullPath('%SERVER_EXE%'); $running=Get-Process server -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }; if($running){$running | Stop-Process -Force; Write-Host ('Servidor desligado. PID: ' + (($running.Id) -join ', ')); exit 0}else{Write-Host 'O servidor ja estava desligado.'; exit 0}"

if /I not "%~1"=="--sem-pausa" (
    echo.
    pause
)
exit /b 0
