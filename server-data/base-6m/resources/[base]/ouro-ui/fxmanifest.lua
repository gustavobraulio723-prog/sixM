-- ouro-ui: telas padrão do multiSIX na linguagem "plus A" (design/plus-a/plus-a-jogo.css).
--   loadscreen: html/carregando.html (recebe loadProgress do cliente)
--   ui_page:    html/avisos.html (avisos no canto da tela)
-- Aviso de qualquer recurso:  TriggerClientEvent('ouro:aviso', src, { titulo = 'Banco', texto = 'Depósito feito', tipo = 'ok' })
-- tipo: 'info' (padrão, ouro) | 'ok' | 'aviso' | 'erro'.  Duração opcional em ms: tempo = 5000
fx_version 'cerulean'
game 'leonida'
author '6M'
description 'Telas padrão do multiSIX: carregamento e avisos'
version '1.0.0'

loadscreen 'html/carregando.html'
ui_page 'html/avisos.html'
client_script 'client.lua'
files {
    'html/carregando.html', 'html/avisos.html', 'html/plus-a/plus-a-jogo.css', 'html/plus-a/logo/multisix-logo.svg',
    'html/plus-a/fonts/Archivo.woff', 'html/plus-a/fonts/Archivo-Italic.woff', 'html/plus-a/img/costa-wide.jpg',
}
