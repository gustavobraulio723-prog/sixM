-- Exemplo de NUI (HTML/CSS/JS por cima do jogo), no formato do FiveM.
-- /garagem abre o menu; o HUD no canto fica sempre na tela (sem foco).
fx_version 'cerulean'
game 'leonida'

author 'Leonida VI Online'
description 'Garagem em HTML/CSS/JS: escolhe o carro e ele aparece na sua frente'
version '1.0.0'

ui_page 'html/index.html'
files {
    'html/style.css',
    'html/app.js',
    'html/img/*.svg',
    'html/plus-a/plus-a-jogo.css',
    'html/plus-a/fonts/*.woff',
}

shared_script 'config.lua'
server_script 'server.lua'
client_script 'client.lua'
