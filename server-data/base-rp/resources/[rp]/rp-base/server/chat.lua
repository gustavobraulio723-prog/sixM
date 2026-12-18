-- Chat RP: /me e /do (só quem está perto), /ooc (todos), /a (chat da staff).
local function perto(src)
    local l, c = {}, GetEntityCoords(GetPlayerPed(src))
    for _, id in ipairs(GetPlayers()) do
        id = tonumber(id)
        if #(GetEntityCoords(GetPlayerPed(id)) - c) <= Config.distanciaChat then l[#l + 1] = id end
    end
    return l
end
local function resto(raw) return raw:match('^%S+%s+(.+)$') end

local function falar(src, raw, prefixo, cor, alvos)
    if src == 0 then return end
    local texto = resto(raw)
    if not texto then return end
    local msg = { color = cor, args = { prefixo .. ' ' .. Core.nomeRP(src), texto } }
    for _, id in ipairs(alvos) do TriggerClientEvent('chat:addMessage', id, msg) end
end

RegisterCommand('me', function(src, _, raw) if src ~= 0 then falar(src, raw, '*', { 212, 175, 105 }, perto(src)) end end)
RegisterCommand('do', function(src, _, raw) if src ~= 0 then falar(src, raw, '**', { 160, 190, 220 }, perto(src)) end end)
RegisterCommand('ooc', function(src, _, raw)
    if src == 0 then return end
    local todos = {}
    for _, id in ipairs(GetPlayers()) do todos[#todos + 1] = tonumber(id) end
    falar(src, raw, '[OOC]', { 170, 170, 170 }, todos)
end)
RegisterCommand('a', function(src, _, raw)
    if not Core.ehAdmin(src) then return Core.notificar(src, 'erro', 'You do not have permission.') end
    local staff = {}
    for id in pairs(Core.online) do if Core.ehAdmin(id) then staff[#staff + 1] = id end end
    local texto = resto(raw)
    if not texto then return end
    local msg = { color = { 232, 87, 42 }, args = { '[STAFF] ' .. (src == 0 and 'Console' or GetPlayerName(src)), texto } }
    for _, id in ipairs(staff) do TriggerClientEvent('chat:addMessage', id, msg) end
    if src == 0 then print('[STAFF] Console: ' .. texto) end
end)
