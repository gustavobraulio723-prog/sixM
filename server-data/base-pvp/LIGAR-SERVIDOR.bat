@echo off
REM multiSIX - Base PvP (porta 30120). Desligue outras bases antes. Libere a porta 30120 UDP e TCP no roteador/firewall.
REM Liga de novo sozinho quando o servidor fecha (reiniciar.txt / atualizacao), sempre com o leonida-server mais novo.
cd /d "%~dp0"
:liga
set "EXE="
for /f "delims=" %%f in ('dir /b /o-d "..\base-6m\leonida-server-v*.exe"') do if not defined EXE set "EXE=..\base-6m\%%f"
echo multiSIX: ligando %EXE%
"%EXE%" --config server.json
echo Servidor fechou. Ligando de novo em 3 s (feche esta janela para parar).
timeout /t 3 /nobreak >nul
goto liga
