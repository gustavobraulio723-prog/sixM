@echo off
REM multiSIX - liga a Base PvP (porta 30120). Libere a porta 30120 UDP e TCP no roteador/firewall.
cd /d "%~dp0"
if exist leonida-server.exe (
  leonida-server.exe --config server.json
) else (
  "..\base-6m\leonida-server.exe" --config server.json
)
pause
