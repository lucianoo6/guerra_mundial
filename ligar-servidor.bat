@echo off
setlocal
title Guerra Mundial - Ligar servidor
cd /d "%~dp0"

set "SERVER_EXE=%~dp0.local\target-live\debug\server.exe"

if not exist "%SERVER_EXE%" (
    echo [ERRO] O servidor ainda nao foi compilado.
    echo Execute primeiro: compilar-servidor.bat
    echo.
    pause
    exit /b 1
)

powershell -NoProfile -Command "$exe=[IO.Path]::GetFullPath('%SERVER_EXE%'); $running=Get-Process server -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }; if($running){exit 1}else{exit 0}"
if errorlevel 1 (
    echo [AVISO] O servidor ja esta ligado.
    echo Endereco: http://localhost:3000
    echo.
    pause
    exit /b 0
)

echo Abrindo o servidor em um terminal visivel...
echo Endereco: http://localhost:3000
start "Guerra Mundial - Servidor" cmd.exe /k ""%SERVER_EXE%""
exit /b 0
