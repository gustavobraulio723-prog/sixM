-- rp-base: base de roleplay do multiSIX (fase 1). Código e telas próprios, escritos do zero.
fx_version 'cerulean'
game 'gta6'
author 'multiSIX'
description 'Base RP: contas, personagens, whitelist, HUD, inventário, banco, admin e chat'
version '0.1.0'

shared_script 'config.lua'
shared_script 'shared/regras.lua'
server_script 'server/db.lua'
server_script 'server/core.lua'
server_script 'server/conexao.lua'
server_script 'server/personagens.lua'
server_script 'server/status.lua'
server_script 'server/inventario.lua'
server_script 'server/banco.lua'
server_script 'server/admin.lua'
server_script 'server/chat.lua'
server_script 'server/inicio.lua'
client_script 'client/main.lua'

ui_page 'html/index.html'
files {
    'html/index.html', 'html/app.css', 'html/app.js', 'html/ouro/ouro.css', 'html/ouro/logo/multisix-logo.svg',
    'html/ouro/fonts/InstrumentSerif-Regular.ttf', 'html/ouro/fonts/InstrumentSerif-Italic.ttf',
    'html/ouro/fonts/BarlowCondensed-SemiBold.ttf', 'html/ouro/fonts/BarlowCondensed-Bold.ttf',
    'html/ouro/fonts/Inter-Regular.ttf', 'html/ouro/fonts/Inter-SemiBold.ttf',
}
