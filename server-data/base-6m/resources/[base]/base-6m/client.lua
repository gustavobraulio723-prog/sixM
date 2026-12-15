-- Cliente mínimo. A tela de criação de personagem é do launcher (agente/personagem-tela):
-- ela deve escutar 'base6m:abrirCriacao' e responder com TriggerServerEvent('base6m:criarPersonagem', {nome, sobrenome, idade}).
RegisterNetEvent('base6m:abrirCriacao', function()
    TriggerEvent('chat:addMessage', { args = { 'Base', 'Crie seu personagem: /registrar Nome Sobrenome Idade' } })
end)
RegisterNetEvent('base6m:identidade', function(dados)
    -- ponto de ligação: HUD/aparência podem usar estes dados (id, nome, sobrenome, idade, registro, telefone, dinheiro)
    TriggerEvent('base6m:identidadeLocal', dados)
end)
