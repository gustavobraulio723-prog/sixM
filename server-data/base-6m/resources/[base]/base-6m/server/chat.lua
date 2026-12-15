-- /me /do /ooc.
-- PONTO DE LIGAÇÃO (agente/chat): toda fala dispara 'base6m:chatRP' (src, tipo, texto, listaDeQuemEstaPerto).
-- Para outro recurso desenhar o chat do jeito dele, ponha "base6m_chat_externo": "1" nos convars do server.json:
-- aí este recurso só dispara o evento e não manda 'chat:addMessage'.
local function nomeRP(src)
    local p = Base.personagem(src)
    return p and (p.nome .. ' ' .. p.sobrenome) or GetPlayerName(src)
end
local function perto(src)
    local lista, c = {}, GetEntityCoords(GetPlayerPed(src))
    for _, id in ipairs(GetPlayers()) do
        local o = GetEntityCoords(GetPlayerPed(id))
        if #(o - c) <= Config.distanciaChat then lista[#lista + 1] = tonumber(id) end
    end
    return lista
end
local function rp(src, tipo, texto, cor, global)
    if src == 0 or texto == '' then return end
    local quem = global and {} or perto(src)
    TriggerEvent('base6m:chatRP', src, tipo, texto, quem)
    if GetConvar('base6m_chat_externo', '0') == '1' then return end
    local msg = { color = cor, args = { tipo .. ' ' .. nomeRP(src), texto } }
    if global then TriggerClientEvent('chat:addMessage', -1, msg)
    else for _, id in ipairs(quem) do TriggerClientEvent('chat:addMessage', id, msg) end end
end
local function resto(raw) return (raw:match('^%S+%s+(.*)$') or '') end

RegisterCommand('me',  function(src, _, raw) rp(src, '*',     resto(raw), { 194, 140, 255 }, false) end)
RegisterCommand('do',  function(src, _, raw) rp(src, '**',    resto(raw), { 140, 200, 255 }, false) end)
RegisterCommand('ooc', function(src, _, raw) rp(src, '[OOC]', resto(raw), { 180, 180, 180 }, true) end)
