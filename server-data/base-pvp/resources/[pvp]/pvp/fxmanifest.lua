-- multiSIX PvP: modos Treino, Mata-mata, Battle Royale e Ressurgencia. Escrito do zero para o multiSIX.
fx_version 'cerulean'
game 'leonida'
lua54 'yes'
dependency 'oxmysql'
ui_page 'html/index.html'
shared_script 'config.lua'
server_scripts { '@oxmysql/lib/MySQL.lua', 'server.lua' }
client_script 'client.lua'
files { 'pvp.sql', 'html/index.html' }
