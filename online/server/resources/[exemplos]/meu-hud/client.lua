local visivel = true

RegisterCommand('hud', function()
    visivel = not visivel
    ShowNotification(visivel and 'HUD ligado' or 'HUD desligado')
end)

-- Wait(0) = roda a cada frame (igual ao FiveM); DrawText2D precisa ser chamado todo frame
Citizen.CreateThread(function()
    local ultima, velocidade = nil, 0.0
    while true do
        Wait(0)
        if visivel then
            local ped = PlayerPedId()
            local pos = GetEntityCoords(ped)
            local agora = GetGameTimer()
            if ultima then
                local dt = (agora - ultima.t) / 1000
                if dt > 0.2 then
                    velocidade = #(pos - ultima.pos) / dt * 3.6
                    ultima = { pos = pos, t = agora }
                end
            else
                ultima = { pos = pos, t = agora }
            end
            DrawText2D(0.985, 0.80, ('%.0f km/h'):format(velocidade), 1.6, 255, 79, 216, 255)
            DrawText2D(0.985, 0.86, ('X %.0f  Y %.0f'):format(pos.x, pos.y), 1.0, 230, 230, 255, 220)
            DrawText2D(0.985, 0.90, ('%d veículos · %d props · %d peds por perto'):format(
                #GetGamePool('CVehicle'), #GetGamePool('CObject'), #GetGamePool('CPed')), 0.9, 0, 229, 255, 220)
        end
    end
end)
