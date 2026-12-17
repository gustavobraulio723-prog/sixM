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

loadscreen 'html/carregando.html'
-- v120c: sem ui_page; HUD, avisos, inventário e banco são telas nativas (client/main.lua), como o chat
files {
    'html/index.html', 'html/app.css', 'html/app.js',
    'html/carregando.html', 'html/plus-a/img/costa-wide.jpg',
    'html/plus-a/plus-a-jogo.css', 'html/plus-a/logo/multisix-logo.svg',
    'html/plus-a/fonts/Archivo.woff', 'html/plus-a/fonts/Archivo-Italic.woff',
    -- arte dos itens: um SVG por item do Config.itens (mesmo nome do item). Item sem arte usa generico.svg.
    'html/plus-a/itens/*.svg',
}
