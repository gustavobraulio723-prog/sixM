-- Exemplo de "add-on" de veículo no formato do FiveM: modelo em stream/ e metadados em data/.
-- O servidor envia esses arquivos para todos os jogadores (com conferência de SHA-256).
-- Quem carrega o modelo 3D dentro do jogo é a integração com o GTA VI (veja docs/SCRIPTS.md).
fx_version 'cerulean'
game 'leonida'

author 'Leonida VI Online'
description 'Carro add-on de exemplo (vicecruiser)'
version '1.0.0'

files {
    'data/vehicles.meta',
    'data/carvariations.meta',
}
data_file 'VEHICLE_METADATA_FILE' 'data/vehicles.meta'
data_file 'VEHICLE_VARIATION_FILE' 'data/carvariations.meta'

server_script 'server.lua'
