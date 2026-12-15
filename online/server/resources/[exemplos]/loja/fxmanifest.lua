-- Recurso de exemplo: loja que cobra pelo banco (exports entre recursos) e entrega um veículo.
fx_version 'cerulean'
game 'leonida'

description 'Loja: /comprar <item>, usa exports do banco'
version '1.0.0'

dependency 'banco' -- inicia o banco antes (start loja já inicia o banco)

shared_script 'config.lua'
server_script 'server.lua'
client_script 'client.lua'
