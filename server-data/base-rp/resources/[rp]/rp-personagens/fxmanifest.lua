-- rp-personagens: escolher e criar personagem com a tela NATIVA do multiSIX (SetUi), desenhada pelo próprio
-- cliente como o chat: aparece sempre e o teclado funciona sempre. Fica num recurso sem ui_page de propósito,
-- para o foco do teclado não ir para a página HTML do rp-base. O servidor continua sendo o rp-base.
fx_version 'cerulean'
game 'gta6'
author 'multiSIX'
description 'Base RP: tela de personagens (nativa)'
version '0.1.0'

client_script 'client.lua'

-- v164: fotos dos rostos dos corpos OTHER (nome = id do modelo). O cliente baixa só as que faltam na pasta
-- de fotos do jogador; as que ele mesmo tirou continuam valendo.
files { 'rostos/*.png' }
