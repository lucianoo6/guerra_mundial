@echo off
setlocal
cd /d "%~dp0"
set "MATCH_SERVER=%~dp0.local\target-live\debug\server.exe"

powershell -NoProfile -Command ^
  "$ErrorActionPreference = 'Stop';" ^
  "if ($env:DATABASE_URL -or $env:SAVES_DIR) { throw 'Este atalho limpa apenas data/saves/matches no armazenamento local padrao.' };" ^
  "$processes = Get-Process server -ErrorAction SilentlyContinue;" ^
  "foreach ($process in $processes) { if ($process.Path -ne $env:MATCH_SERVER) { throw 'Ha outro processo server ativo. Encerre-o antes de limpar as partidas.' } };" ^
  "foreach ($process in $processes) { Stop-Process -InputObject $process -Force; $process.WaitForExit() };" ^
  "if (!(Test-Path -LiteralPath 'data/saves/matches' -PathType Container)) { Write-Host 'Nenhuma partida local.'; exit 0 };" ^
  "$files = @(Get-ChildItem -LiteralPath 'data/saves/matches' -File | Where-Object { $_.Name -match '\.json(\.[a-f0-9]+\.tmp)?$' });" ^
  "foreach ($file in $files) { Remove-Item -LiteralPath $file.FullName };" ^
  "Write-Host ('Arquivos de partidas removidos: ' + $files.Count);"
set "RESULT=%errorlevel%"
if /i not "%~1"=="--sem-pausa" pause
exit /b %RESULT%
