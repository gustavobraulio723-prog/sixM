-- multiSIX: canal e "falando no rádio" vão para a voz do servidor (SixmSetRadio)
local function setRadio(src, canal, falando)
    if type(SixmSetRadio) ~= 'function' then return false end
    return SixmSetRadio(src, canal, falando)
end

RegisterNetEvent('sixm-radio:canal', function(canal)
    local src = source
    canal = math.floor(tonumber(canal) or 0)
    if canal < 0 or canal > 100000 then canal = 0 end
    setRadio(src, canal)
    Player(src).state:set('radioChannel', canal, true)
end)

RegisterNetEvent('sixm-radio:fala', function(on)
    local src = source
    setRadio(src, type(SixmGetRadio) == 'function' and SixmGetRadio(src) or 0, on == true)
end)

-- exports de servidor do pma-voice que bases usam
exports('setPlayerRadio', function(src, canal)
    canal = math.floor(tonumber(canal) or 0)
    setRadio(tonumber(src), canal)
    Player(tonumber(src)).state:set('radioChannel', canal, true)
end)
exports('getPlayersInRadioChannel', function(canal)
    local t = {}
    for _, s in ipairs(GetPlayers()) do
        local id = tonumber(s)
        if type(SixmGetRadio) == 'function' and SixmGetRadio(id) == tonumber(canal) then t[id] = false end
    end
    return t
end)
