@echo off
setlocal
title Guerra Mundial - Compilar servidor
cd /d "%~dp0"

set "CARGO_HOME=%~dp0.local\cargo"
set "RUSTUP_HOME=%~dp0.local\rustup"
set "CARGO_TARGET_DIR=%~dp0.local\target-live"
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
echo.
echo Compilando o servidor no modo de desenvolvimento...
echo.
call "%CARGO_EXE%" build -p server
set "BUILD_RESULT=%errorlevel%"

echo.
if "%BUILD_RESULT%"=="0" (
    echo [OK] Compilacao concluida com sucesso.
    echo Para iniciar, execute: ligar-servidor.bat
) else (
    echo [ERRO] A compilacao falhou. Confira as mensagens acima.
)
echo.
pause
exit /b %BUILD_RESULT%
