-- ouro-ui: telas padrão do multiSIX no sistema Ouro (docs/design/SISTEMA.md).
--   loadscreen: html/carregando.html (recebe loadProgress do cliente)
--   ui_page:    html/avisos.html (avisos no canto da tela)
-- Aviso de qualquer recurso:  TriggerClientEvent('ouro:aviso', src, { titulo = 'Banco', texto = 'Depósito feito', tipo = 'ok' })
-- tipo: 'info' (padrão, ouro) | 'ok' | 'aviso' | 'erro'.  Duração opcional em ms: tempo = 5000
fx_version 'cerulean'
game 'leonida'
author '6M'
description 'Telas padrão no sistema Ouro: carregamento e avisos'
version '1.0.0'

loadscreen 'html/carregando.html'
ui_page 'html/avisos.html'
client_script 'client.lua'
files {
    'html/carregando.html', 'html/avisos.html', 'html/ouro/ouro.css', 'html/ouro/logo/multisix-logo.svg',
    'html/ouro/fonts/InstrumentSerif-Regular.ttf', 'html/ouro/fonts/InstrumentSerif-Italic.ttf',
    'html/ouro/fonts/BarlowCondensed-SemiBold.ttf', 'html/ouro/fonts/BarlowCondensed-Bold.ttf',
    'html/ouro/fonts/Inter-Regular.ttf', 'html/ouro/fonts/Inter-SemiBold.ttf',
}
