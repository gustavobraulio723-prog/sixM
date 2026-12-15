-- Aparência dos bonecos (cliente Rust do 6M, multiplayer/crates/client/src/look.rs):
-- cada cliente manda o modelo e os itens de roupa do próprio personagem; o servidor repassa a todos
-- e entrega a quem chega a aparência de quem já está online.
-- cliente -> servidor '6m:aparencia' (modeloHex, itensHex)   itensHex = 16 dígitos hex por item
-- servidor -> clientes '6m:aparencia' (src, modeloHex, itensHex)
local MAX_ITENS = 96
local visto = {} -- [src] = {modelo, itens}

local function valido(modelo, itens)
    if type(modelo) ~= 'string' or type(itens) ~= 'string' then return false end
    if #modelo < 1 or #modelo > 16 or not modelo:match('^%x+$') or modelo:match('^0+$') then return false end
    if #itens % 16 ~= 0 or #itens > 16 * MAX_ITENS then return false end
    return #itens == 0 or itens:match('^%x+$') ~= nil
end

RegisterNetEvent('6m:aparencia', function(modelo, itens)
    local src = source
    if not valido(modelo, itens) then return end
    local novo = visto[src] == nil
    local antes = visto[src]
    visto[src] = {modelo, itens}
    if not antes or antes[1] ~= modelo or antes[2] ~= itens then
        TriggerClientEvent('6m:aparencia', -1, src, modelo, itens)
    end
    if novo then
        for outro, v in pairs(visto) do
            if outro ~= src then TriggerClientEvent('6m:aparencia', src, outro, v[1], v[2]) end
        end
    end
end)

AddEventHandler('playerDropped', function() visto[source] = nil end)
