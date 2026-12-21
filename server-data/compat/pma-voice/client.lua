-- multiSIX: exports de cliente do pma-voice que as bases chamam. A voz de proximidade continua a do multiSIX.
local canal, ligado, falando = 0, true, false
local volume = 50

local function mandarCanal()
    TriggerServerEvent('sixm-radio:canal', (ligado and canal) or 0)
end

exports('setRadioChannel', function(c)
    canal = math.floor(tonumber(c) or 0)
    mandarCanal()
end)
exports('SetRadioChannel', function(c) canal = math.floor(tonumber(c) or 0) mandarCanal() end)
exports('addPlayerToRadio', function(c) canal = math.floor(tonumber(c) or 0) mandarCanal() end)
exports('removePlayerFromRadio', function() canal = 0 mandarCanal() end)
exports('setVoiceProperty', function(k, v)
    if k == 'radioEnabled' then ligado = v == true mandarCanal() end
end)
exports('setRadioVolume', function(v) volume = tonumber(v) or volume end)
exports('getRadioVolume', function() return volume end)
-- proximidade/chamada: a voz do multiSIX cuida (sem efeito aqui)
exports('setCallChannel', function() end)
exports('addPlayerToCall', function() end)
exports('removePlayerFromCall', function() end)
exports('setOverrideCoords', function() end)

local function falar(on)
    if on and (canal <= 0 or not ligado) then return end
    if falando == on then return end
    falando = on
    TriggerServerEvent('sixm-radio:fala', on)
    TriggerEvent('pma-voice:radioActive', on)
    TriggerEvent('pma-voice:setTalkingOnRadio', on)
end

RegisterCommand('+radiotalk', function() falar(true) end, false)
RegisterCommand('-radiotalk', function() falar(false) end, false)
RegisterKeyMapping('+radiotalk', 'Falar no radio', 'keyboard', 'LMENU')
