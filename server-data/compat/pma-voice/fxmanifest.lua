-- multiSIX: "pma-voice" de compatibilidade. A voz do multiSIX é outra (proximidade no servidor + sixm_voice.dll);
-- aqui só o RÁDIO e os exports que as bases do FiveM chamam (setRadioChannel, removePlayerFromRadio, ...).
-- Rádio: quem tem canal e segura a tecla (Alt esquerdo, como o pma-voice) é ouvido por todo o canal, de qualquer distância.
fx_version 'cerulean'
game 'gta5'
name 'pma-voice'
description 'multiSIX: compat do pma-voice (radio por canal)'
client_script 'client.lua'
server_script 'server.lua'
