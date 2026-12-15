local meuSaldo = nil

RegisterNetEvent('banco:saldo', function(valor)
    meuSaldo = valor
    TriggerEvent('chat:addMessage', { color = { 255, 95, 162 }, args = { 'Banco', ('Saldo: $%d'):format(valor) } })
end)

-- outros recursos do cliente podem ler: exports.banco:MeuSaldo()
exports('MeuSaldo', function() return meuSaldo end)

AddEventHandler('onClientResourceStart', function(nome)
    if nome == GetCurrentResourceName() then TriggerServerEvent('banco:pedirSaldo') end
end)
