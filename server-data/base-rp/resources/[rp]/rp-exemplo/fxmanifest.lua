-- Exemplo de como outro recurso usa a base: exports['rp-base'].
fx_version 'cerulean'
game 'gta6'
description 'Exemplo de uso dos exports do rp-base'
dependency 'rp-base'
-- idiomas (en padrão, pt, fr): docs/IDIOMAS.md
shared_script 'locale.lua'
shared_script 'locales/en.lua'
shared_script 'locales/pt.lua'
shared_script 'locales/fr.lua'
server_script 'server.lua'
