-- Cliente: liga o servidor à tela (html/). Aqui não tem regra de jogo: o servidor decide tudo.
local jogando = false
local aberto = nil -- 'personagens' | 'inventario' | 'banco'

-- tela de personagem do 6M (v116c): fundo escuro por baixo das páginas até escolher; a câmera do jogo
-- (atrás de um personagem que ainda não existe) não aparece. Clientes antigos não têm: só pula.
local function selecao(on)
    if SetCharacterSelect then SetCharacterSelect(on) end
end

local function abrir(tela, dados)
    if aberto == tela then
        -- já aberta: só atualiza (sem reabrir, sem pedir o foco de novo, sem reanimar)
        SendNUIMessage({ tipo = tela, dados = dados })
        return
    end
    aberto = tela
    if tela == 'personagens' then selecao(true) end
    SendNUIMessage({ tipo = tela, dados = dados })
    SetNuiFocus(true, true)
end
local function fechar()
    if aberto then SendNUIMessage({ tipo = 'fechar', tela = aberto }) end
    aberto = nil
    SetNuiFocus(false, false)
end

-- ---------- servidor -> tela ----------
RegisterNetEvent('rp:personagens', function(d) if not jogando then abrir('personagens', d) end end)
RegisterNetEvent('rp:entrou', function(d)
    jogando = true
    fechar()
    selecao(false)
    SendNUIMessage({ tipo = 'identidade', dados = d })
end)
RegisterNetEvent('rp:hud', function(d) SendNUIMessage({ tipo = 'hud', dados = d }) end)
RegisterNetEvent('rp:notify', function(d) SendNUIMessage({ tipo = 'notify', dados = d }) end)
RegisterNetEvent('rp:anuncio', function(d) SendNUIMessage({ tipo = 'anuncio', dados = d }) end)
RegisterNetEvent('rp:inv', function(d)
    if d.abrir then abrir('inventario', d)
    elseif aberto == 'inventario' then SendNUIMessage({ tipo = 'inventario', dados = d }) end
end)
RegisterNetEvent('rp:banco', function(d)
    if d.fechar then if aberto == 'banco' then fechar() end return end
    if d.abrir then abrir('banco', d)
    elseif aberto == 'banco' then SendNUIMessage({ tipo = 'banco', dados = d }) end
end)

-- ---------- tela -> servidor ----------
local function cb(nome, fn)
    RegisterNUICallback(nome, function(data, responder)
        fn(type(data) == 'table' and data or {})
        responder({ ok = true })
    end)
end
cb('fechar', function() if aberto ~= 'personagens' then fechar() end end)
cb('criar', function(d) TriggerServerEvent('rp:criarPersonagem', { nome = d.nome, sobrenome = d.sobrenome, idade = tonumber(d.idade), sexo = d.sexo }) end)
cb('escolher', function(d) TriggerServerEvent('rp:escolherPersonagem', tonumber(d.id)) end)
cb('inv_usar', function(d) TriggerServerEvent('rp:inv:usar', d.item) end)
cb('inv_largar', function(d) TriggerServerEvent('rp:inv:largar', d.item, tonumber(d.qtd)) end)
cb('inv_dar', function(d) TriggerServerEvent('rp:inv:dar', d.item, tonumber(d.qtd), tonumber(d.alvo)) end)
cb('inv_pegar', function(d) TriggerServerEvent('rp:inv:pegar', tonumber(d.id)) end)
-- acesso rápido (teclas 1 a 5): a tela conta que item está em cada tecla; apertar usa o item (o servidor confere)
local atalhos = {}
cb('inv_atalhos', function(d)
    atalhos = {}
    if type(d.itens) ~= 'table' then return end
    for i = 1, 5 do
        if type(d.itens[i]) == 'string' then atalhos[i] = d.itens[i] end
    end
end)
cb('banco_depositar', function(d) TriggerServerEvent('rp:banco:depositar', tonumber(d.valor)) end)
cb('banco_sacar', function(d) TriggerServerEvent('rp:banco:sacar', tonumber(d.valor)) end)
cb('banco_transferir', function(d) TriggerServerEvent('rp:banco:transferir', tonumber(d.conta), tonumber(d.valor)) end)

-- ---------- teclas ----------
RegisterCommand('inventario', function()
    if jogando and not aberto then TriggerServerEvent('rp:inv:abrir') end
end)
RegisterKeyMapping('inventario', 'Abrir o inventário', 'keyboard', 'I')

for i = 1, 5 do
    RegisterCommand('atalho' .. i, function()
        if jogando and not aberto and atalhos[i] then
            TriggerServerEvent('rp:inv:usar', atalhos[i])
            SendNUIMessage({ tipo = 'atalho', dados = { slot = i } })
        end
    end)
    RegisterKeyMapping('atalho' .. i, 'Acesso rápido ' .. i, 'keyboard', tostring(i))
end

local bancoPerto = nil
RegisterCommand('usarbanco', function()
    if jogando and not aberto and bancoPerto then TriggerServerEvent('rp:banco:abrir') end
end)
RegisterKeyMapping('usarbanco', 'Usar o banco', 'keyboard', 'E')

-- dica "E  Banco" quando chega perto de um ponto de Config.bancos
CreateThread(function()
    while true do
        Wait(400)
        if jogando then
            local c = GetEntityCoords(PlayerPedId())
            local i, b = Regras.bancoPerto({ x = c.x, y = c.y, z = c.z }, Config.bancos, Config.distanciaBanco)
            if i ~= bancoPerto then
                bancoPerto = i
                SendNUIMessage({ tipo = 'dica', dados = b and { tecla = 'E', texto = b.nome } or nil })
            end
        end
    end
end)

-- pede a lista de personagens se a tela abriu antes do servidor mandar
-- (o primeiro aviso do servidor pode chegar antes deste script baixar): tenta de novo até a tela abrir
CreateThread(function()
    for _ = 1, 20 do
        Wait(3000)
        if jogando or aberto == 'personagens' then return end
        TriggerServerEvent('rp:pedirPersonagens')
    end
end)
