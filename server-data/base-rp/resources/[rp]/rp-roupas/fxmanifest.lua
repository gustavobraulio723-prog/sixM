-- rp-roupas: loja de roupas da Base RP por HASH DE ITEM (o GTA VI não tem drawable/texture).
-- Precisa do cliente multiSIX v140+ (SixmWearItem / SixmRemoveItem). O servidor guarda a roupa de cada personagem
-- e repassa a roupa de todos para os bonecos dos outros (evento 6m:aparencia, como o base-6m).
-- Catálogo: catalogo.lua, gerado do Kerosene (MIT; licença no topo do arquivo).
fx_version 'cerulean'
game 'gta6'
author 'multiSIX'
description 'Base RP: loja de roupas (itens do GTA VI) e roupas salvas por personagem'
version '0.1.0'

shared_script 'config.lua'
shared_script 'catalogo.lua'
shared_script 'shared.lua'
server_script 'server.lua'
client_script 'client.lua'
