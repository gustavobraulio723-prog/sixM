@echo off
REM multiSIX - liga o servidor base (porta 30120). Libere a porta 30120 UDP e TCP no roteador/firewall.
cd /d "%~dp0"
leonida-server.exe
pause
