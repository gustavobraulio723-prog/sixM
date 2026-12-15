-- Recurso de exemplo: carteira de dinheiro em memória, usada por outros recursos via exports.
fx_version 'cerulean'
game 'leonida'

description 'Banco simples: saldo por jogador, exports GetSaldo/AddSaldo/RemoveSaldo e /saldo'
version '1.0.0'

server_script 'server.lua'
client_script 'client.lua'

-- jeito antigo do FiveM: a função global de mesmo nome vira export
server_export 'GetSaldo'
