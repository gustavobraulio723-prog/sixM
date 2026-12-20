@echo off
REM multiSIX PvP - liga 3 bots de teste no servidor deste PC (porta 30120), na arena do porto.
REM A versao que o servidor exige e lida do server.json desta pasta.
cd /d "%~dp0"
for /f "usebackq delims=" %%v in (`powershell -NoProfile -Command "(Get-Content server.json -Raw | ConvertFrom-Json).requiredClient"`) do set "BUILD=%%v"
echo multiSIX: ligando 3 bots (versao %BUILD%)
leonida-bots-v179.exe --host 127.0.0.1 --port 30120 --count 3 --walk --build %BUILD% --seconds 7200 --center -2075 -548
pause
