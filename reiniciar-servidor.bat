@echo off
setlocal
title Guerra Mundial - Reiniciar servidor
cd /d "%~dp0"

echo Desligando o servidor atual...
call "%~dp0desligar-servidor.bat" --sem-pausa
ping 127.0.0.1 -n 2 >nul

echo Ligando novamente em um terminal visivel...
call "%~dp0ligar-servidor.bat"
exit /b %errorlevel%
