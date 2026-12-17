-- Cliente da Base RP. v120c: todas as telas são NATIVAS do multiSIX (SetUi), desenhadas pelo próprio cliente
-- como o chat: aparecem sempre e o teclado funciona sempre. Aqui não tem regra de jogo: o servidor decide tudo.
-- (escolher/criar personagem fica no recurso rp-personagens)
--
-- Ordem das telas importa: o teclado vai para a ÚLTIMA tela criada. Por isso HUD, avisos e dica são criados
-- uma vez só, ao entrar, e nunca removidos (só atualizados); inventário e banco são criados depois, por cima.
local OURO, SUAVE, ERRO, VERDE = '#e2b95f', '#96938c', '#ff6a55', '#7fd18b'
local FUNDO, ESCURO, CAIXA = '#080706f2', '#1c1b19', '#080706c8'
local temUi = SetUi ~= nil

local jogando = false
local aberto = nil -- 'inventario' | 'banco'
local personagem = nil
local hudDados = nil
local notas = {} -- { tipo, texto, ate }
local anuncioAtual = nil -- { texto, por, ate }
local dicaAtual = nil -- { tecla, texto }
local inv = { dados = nil, sel = nil } -- sel = chave do item escolhido
local bancoDados = nil
local atalhos = {} -- [1..5] = chave do item

local function dinheiro(v)
    local s = tostring(math.floor(tonumber(v) or 0))
    local neg = s:sub(1, 1) == '-'
    if neg then s = s:sub(2) end
    s = s:reverse():gsub('(%d%d%d)', '%1.'):reverse():gsub('^%.', '')
    return (neg and '- $ ' or '$ ') .. s
end
local function kg(v)
    return (('%.1f'):format(tonumber(v) or 0)):gsub('%.', ',')
end

-- ---------- atalhos 1 a 5 (guardados neste PC, por personagem) ----------
local function carregarAtalhos()
    atalhos = {}
    if not personagem then return end
    local ok, t = pcall(json.decode, GetResourceKvpString('atalhos_' .. personagem) or '[]')
    if ok and type(t) == 'table' then
        for i = 1, 5 do if type(t[i]) == 'string' and t[i] ~= '' then atalhos[i] = t[i] end end
    end
end
local function salvarAtalhos()
    if not personagem then return end
    local t = {}
    for i = 1, 5 do t[i] = atalhos[i] or '' end
    SetResourceKvp('atalhos_' .. personagem, json.encode(t))
end
local function atalhoDe(item)
    for i = 1, 5 do if atalhos[i] == item then return i end end
end

-- ---------- HUD, avisos e dica (sempre na tela, sem foco) ----------
local function desenharHud()
    if not temUi or not jogando then return end
    local d = hudDados
    local t = { tipo = 'coluna', posicao = 'baixo-direita', x = -28, y = -28, padding = 16, espaco = 4, fundo = CAIXA, raio = 0, alinhar = 'direita' }
    if d then
        local vida = math.floor(math.max(0, math.min(100, (tonumber(d.vida) or 0) / (tonumber(d.vidaMax) or 200) * 100)) + 0.5)
        local fome, sede, colete = math.floor(tonumber(d.fome) or 0), math.floor(tonumber(d.sede) or 0), math.floor(tonumber(d.colete) or 0)
        local baixo = vida <= 20 or fome <= 20 or sede <= 20
        t[#t + 1] = { tipo = 'texto', texto = ('%s  carteira     %s  banco'):format(dinheiro(d.carteira), dinheiro(d.banco)), fonte = 'titulo', tamanho = 24, cor = OURO }
        t[#t + 1] = { tipo = 'texto', texto = ('Vida %d    Colete %d    Fome %d    Sede %d'):format(vida, colete, fome, sede), tamanho = 18, cor = baixo and ERRO or '#ffffff' }
        local linha = ('ID %s  -  Passaporte %s  -  %s'):format(tostring(d.id or '-'), tostring(d.personagem or '-'), d.hora or '--:--')
        if d.falando then linha = linha .. '  -  falando' end
        local atal = {}
        for i = 1, 5 do if atalhos[i] then atal[#atal + 1] = ('[%d] %s'):format(i, atalhos[i]) end end
        t[#t + 1] = { tipo = 'texto', texto = linha, tamanho = 16, cor = d.falando and VERDE or SUAVE }
        if #atal > 0 then t[#t + 1] = { tipo = 'texto', texto = table.concat(atal, '   '), tamanho = 15, cor = SUAVE } end
    end
    SetUi('rp_hud', t)
end

local titulos = { sucesso = 'Feito', erro = 'Não deu', aviso = 'Atenção', info = 'Aviso' }
local coresNota = { sucesso = VERDE, erro = ERRO, aviso = OURO, info = '#ffffff' }
local function desenharAvisos()
    if not temUi or not jogando then return end
    local t = { tipo = 'coluna', posicao = 'topo-direita', x = -28, y = 28, espaco = 8, largura = 420 }
    if anuncioAtual then
        t[#t + 1] = { tipo = 'coluna', padding = 16, espaco = 4, fundo = FUNDO,
            { tipo = 'texto', texto = 'ANÚNCIO  -  ' .. tostring(anuncioAtual.por or 'Servidor'), fonte = 'titulo', tamanho = 20, cor = OURO },
            { tipo = 'texto', texto = tostring(anuncioAtual.texto or ''), tamanho = 19 },
        }
    end
    for _, n in ipairs(notas) do
        t[#t + 1] = { tipo = 'coluna', padding = 14, espaco = 2, fundo = CAIXA,
            { tipo = 'texto', texto = titulos[n.tipo] or 'Aviso', fonte = 'titulo', tamanho = 18, cor = coresNota[n.tipo] or '#ffffff' },
            { tipo = 'texto', texto = n.texto, tamanho = 18 },
        }
    end
    SetUi('rp_avisos', t)
end

local function desenharDica()
    if not temUi or not jogando then return end
    local t = { tipo = 'linha', posicao = 'baixo', y = -140, espaco = 10 }
    if dicaAtual then
        t.padding, t.fundo = 12, CAIXA
        t[1] = { tipo = 'texto', texto = '[' .. tostring(dicaAtual.tecla) .. ']', fonte = 'titulo', tamanho = 22, cor = OURO }
        t[2] = { tipo = 'texto', texto = tostring(dicaAtual.texto), tamanho = 20 }
    end
    SetUi('rp_dica', t)
end

local function notificar(tipo, texto)
    if not jogando then
        -- ainda na tela de personagem: não cria tela nova por cima dela (roubaria o teclado); vai pelo chat
        TriggerEvent('chat:addMessage', { args = { titulos[tipo] or 'Aviso', tostring(texto or '') } })
        return
    end
    table.insert(notas, 1, { tipo = titulos[tipo] and tipo or 'info', texto = tostring(texto or ''), ate = GetGameTimer() + 4500 })
    while #notas > 4 do table.remove(notas) end
    desenharAvisos()
end

-- ---------- inventário ----------
local function itemSel()
    local d = inv.dados
    if not d or not inv.sel then return nil end
    for i, it in ipairs(d.itens or {}) do if it.item == inv.sel then return it, i end end
end

local function telaInventario()
    local d = inv.dados or {}
    local itens, chao, perto = d.itens or {}, d.chao or {}, d.perto or {}
    local linhas = {}
    for _, it in ipairs(itens) do
        local a = atalhoDe(it.item)
        linhas[#linhas + 1] = { texto = ('%s   x%d   (%s kg cada)%s'):format(it.nome, tonumber(it.qtd) or 0, kg(it.peso), a and ('   [' .. a .. ']') or ''), dados = { item = it.item } }
    end
    local it, idx = itemSel()
    local t = {
        tipo = 'coluna', posicao = 'centro', largura = 820, padding = 30, espaco = 12, fundo = FUNDO, raio = 0, esc = 'inv_fechar',
        { tipo = 'texto', texto = 'INVENTÁRIO', fonte = 'titulo', tamanho = 40, cor = OURO },
        { tipo = 'texto', texto = ('Peso %s / %s kg   -   setas e Enter escolhem um item, Esc fecha'):format(kg(d.peso), kg(d.max)), tamanho = 18, cor = SUAVE },
    }
    if #linhas > 0 then
        t[#t + 1] = { tipo = 'lista', itens = linhas, acao = 'inv_sel', selecionado = idx, linhas = math.min(7, #linhas) }
    else
        t[#t + 1] = { tipo = 'texto', texto = 'A mochila está vazia.', tamanho = 20 }
    end
    if it then
        t[#t + 1] = { tipo = 'texto', texto = ('%s  (%d)'):format(it.nome, tonumber(it.qtd) or 0), fonte = 'titulo', tamanho = 24, cor = OURO }
        t[#t + 1] = { tipo = 'linha', espaco = 10,
            { tipo = 'botao', texto = 'Usar', acao = 'inv_usar', desligado = not it.usavel },
            { tipo = 'texto', texto = 'Quantidade', tamanho = 18, cor = SUAVE },
            { tipo = 'entrada', id = 'qtd', valor = '1', largura = 90, max = 4, dica = 'Qtd' },
            { tipo = 'botao', texto = 'Largar no chão', acao = 'inv_largar', fundo = ESCURO },
        }
        local dar = { tipo = 'linha', espaco = 10 }
        if #perto > 0 then
            for i = 1, math.min(3, #perto) do
                dar[#dar + 1] = { tipo = 'botao', texto = 'Dar a ' .. tostring(perto[i].nome), acao = 'inv_dar', dados = { alvo = perto[i].id }, fundo = ESCURO }
            end
        else
            dar[1] = { tipo = 'texto', texto = 'Ninguém perto para dar.', tamanho = 17, cor = SUAVE }
        end
        t[#t + 1] = dar
        local at = { tipo = 'linha', espaco = 8, { tipo = 'texto', texto = 'Atalho no teclado:', tamanho = 18, cor = SUAVE } }
        for i = 1, 5 do
            at[#at + 1] = { tipo = 'botao', texto = tostring(i), acao = 'inv_atalho', dados = { slot = i }, largura = 52, fundo = atalhos[i] == it.item and '#b07f2c' or ESCURO }
        end
        t[#t + 1] = at
    end
    if #chao > 0 then
        local l = {}
        for _, c in ipairs(chao) do l[#l + 1] = { texto = ('Pegar: %s  x%d'):format(c.nome, tonumber(c.qtd) or 0), dados = { id = c.id } } end
        t[#t + 1] = { tipo = 'texto', texto = 'NO CHÃO, PERTO DE VOCÊ', fonte = 'titulo', tamanho = 20, cor = OURO }
        t[#t + 1] = { tipo = 'lista', itens = l, acao = 'inv_pegar', linhas = math.min(4, #l) }
    end
    t[#t + 1] = { tipo = 'botao', texto = 'Fechar', acao = 'inv_fechar', fundo = ESCURO }
    return t
end

-- ---------- banco ----------
local function telaBanco()
    local d = bancoDados or {}
    local t = {
        tipo = 'coluna', posicao = 'centro', largura = 660, padding = 30, espaco = 12, fundo = FUNDO, raio = 0, esc = 'banco_fechar',
        { tipo = 'texto', texto = 'BANCO', fonte = 'titulo', tamanho = 40, cor = OURO },
        { tipo = 'texto', texto = ('%s   -   Conta nº %s'):format(tostring(d.agencia or ''), tostring(d.conta or '')), tamanho = 18, cor = SUAVE },
        { tipo = 'texto', texto = ('Saldo %s        Carteira %s'):format(dinheiro(d.banco), dinheiro(d.carteira)), fonte = 'titulo', tamanho = 28 },
        { tipo = 'entrada', id = 'valor', dica = 'Valor', max = 10 },
        { tipo = 'entrada', id = 'conta', dica = 'Conta de destino (só para transferir)', max = 10 },
        { tipo = 'linha', espaco = 10,
            { tipo = 'botao', texto = 'Depositar', acao = 'banco_depositar' },
            { tipo = 'botao', texto = 'Sacar', acao = 'banco_sacar' },
            { tipo = 'botao', texto = 'Transferir', acao = 'banco_transferir', fundo = ESCURO },
        },
        { tipo = 'texto', texto = 'EXTRATO', fonte = 'titulo', tamanho = 20, cor = OURO },
    }
    local ex = d.extrato or {}
    if #ex == 0 then
        t[#t + 1] = { tipo = 'texto', texto = 'Sem movimentações ainda.', tamanho = 17, cor = SUAVE }
    end
    for i = 1, math.min(6, #ex) do
        local e = ex[i]
        local v = tonumber(e.valor) or 0
        t[#t + 1] = { tipo = 'texto', texto = ('%s   %s'):format(v > 0 and ('+ ' .. dinheiro(v)) or dinheiro(v), tostring(e.detalhe or '')), tamanho = 17, cor = v > 0 and VERDE or '#ffffff' }
    end
    t[#t + 1] = { tipo = 'botao', texto = 'Fechar', acao = 'banco_fechar', fundo = ESCURO }
    return t
end

-- ---------- abrir e fechar ----------
local function abrir(tela)
    if not temUi then return end
    SetUi('rp_' .. tela, tela == 'inventario' and telaInventario() or telaBanco())
    if aberto ~= tela then
        aberto = tela
        SetNuiFocus(true, true)
    end
end
local function fechar()
    if not aberto then return end
    RemoveUi('rp_' .. aberto)
    aberto = nil
    SetNuiFocus(false, false)
end

-- ---------- servidor -> telas ----------
RegisterNetEvent('rp:entrou', function(d)
    jogando = true
    personagem = type(d) == 'table' and d.id or personagem
    carregarAtalhos()
    -- as três telas fixas, nesta ordem, antes de qualquer menu
    desenharHud()
    desenharAvisos()
    desenharDica()
end)
RegisterNetEvent('rp:hud', function(d)
    hudDados = type(d) == 'table' and d or hudDados
    if hudDados and hudDados.personagem and hudDados.personagem ~= personagem then
        personagem = hudDados.personagem
        carregarAtalhos()
    end
    desenharHud()
end)
RegisterNetEvent('rp:notify', function(d)
    d = type(d) == 'table' and d or {}
    notificar(d.tipo, d.texto)
end)
RegisterNetEvent('rp:anuncio', function(d)
    d = type(d) == 'table' and d or {}
    if not jogando then
        TriggerEvent('chat:addMessage', { args = { 'Anúncio', tostring(d.texto or '') } })
        return
    end
    anuncioAtual = { texto = d.texto, por = d.por, ate = GetGameTimer() + 9000 }
    desenharAvisos()
end)
RegisterNetEvent('rp:inv', function(d)
    if not jogando or type(d) ~= 'table' then return end
    inv.dados = d
    if not itemSel() then inv.sel = nil end
    if d.abrir and not aberto then abrir('inventario')
    elseif aberto == 'inventario' then abrir('inventario') end
end)
RegisterNetEvent('rp:banco', function(d)
    if not jogando or type(d) ~= 'table' then return end
    if d.fechar then if aberto == 'banco' then fechar() end return end
    bancoDados = d
    if d.abrir and not aberto then abrir('banco')
    elseif aberto == 'banco' then abrir('banco') end
end)

-- os avisos somem sozinhos
CreateThread(function()
    while true do
        Wait(250)
        local agora, mudou = GetGameTimer(), false
        for i = #notas, 1, -1 do
            if notas[i].ate <= agora then table.remove(notas, i); mudou = true end
        end
        if anuncioAtual and anuncioAtual.ate <= agora then anuncioAtual = nil; mudou = true end
        if mudou then desenharAvisos() end
    end
end)

-- ---------- telas -> servidor ----------
local function qtdDe(d, maximo)
    local n = math.floor(tonumber(d.valores and d.valores.qtd) or 1)
    return math.max(1, math.min(maximo or n, n))
end

if RegisterNuiCallback then
    RegisterNuiCallback('inv_fechar', function() if aberto == 'inventario' then fechar() end end)
    RegisterNuiCallback('inv_sel', function(d)
        inv.sel = d.dados and d.dados.item or inv.sel
        abrir('inventario')
    end)
    RegisterNuiCallback('inv_usar', function()
        local it = itemSel()
        if it then TriggerServerEvent('rp:inv:usar', it.item) end
    end)
    RegisterNuiCallback('inv_largar', function(d)
        local it = itemSel()
        if it then TriggerServerEvent('rp:inv:largar', it.item, qtdDe(d, tonumber(it.qtd))) end
    end)
    RegisterNuiCallback('inv_dar', function(d)
        local it = itemSel()
        local alvo = d.dados and tonumber(d.dados.alvo)
        if it and alvo then TriggerServerEvent('rp:inv:dar', it.item, qtdDe(d, tonumber(it.qtd)), alvo) end
    end)
    RegisterNuiCallback('inv_pegar', function(d)
        local id = d.dados and tonumber(d.dados.id)
        if id then TriggerServerEvent('rp:inv:pegar', id) end
    end)
    RegisterNuiCallback('inv_atalho', function(d)
        local it, slot = itemSel(), d.dados and tonumber(d.dados.slot)
        if not it or not slot or slot < 1 or slot > 5 then return end
        if atalhos[slot] == it.item then
            atalhos[slot] = nil -- apertar de novo tira
        else
            for i = 1, 5 do if atalhos[i] == it.item then atalhos[i] = nil end end
            atalhos[slot] = it.item
        end
        salvarAtalhos()
        abrir('inventario')
        desenharHud()
    end)
    local function valor(d) return tonumber(d.valores and d.valores.valor) end
    RegisterNuiCallback('banco_fechar', function() if aberto == 'banco' then fechar() end end)
    RegisterNuiCallback('banco_depositar', function(d) TriggerServerEvent('rp:banco:depositar', valor(d)) end)
    RegisterNuiCallback('banco_sacar', function(d) TriggerServerEvent('rp:banco:sacar', valor(d)) end)
    RegisterNuiCallback('banco_transferir', function(d)
        TriggerServerEvent('rp:banco:transferir', tonumber(d.valores and d.valores.conta), valor(d))
    end)
end

-- ---------- teclas ----------
RegisterCommand('inventario', function()
    if jogando and not aberto then TriggerServerEvent('rp:inv:abrir') end
end)
RegisterKeyMapping('inventario', 'Abrir o inventário', 'keyboard', 'I')

for i = 1, 5 do
    RegisterCommand('atalho' .. i, function()
        if jogando and not aberto and atalhos[i] then TriggerServerEvent('rp:inv:usar', atalhos[i]) end
    end)
    RegisterKeyMapping('atalho' .. i, 'Acesso rápido ' .. i, 'keyboard', tostring(i))
end

local bancoPerto = nil
RegisterCommand('usarbanco', function()
    if jogando and not aberto and bancoPerto then TriggerServerEvent('rp:banco:abrir') end
end)
RegisterKeyMapping('usarbanco', 'Usar o banco', 'keyboard', 'E')

-- dica "[E] Banco" quando chega perto de um ponto de Config.bancos
CreateThread(function()
    while true do
        Wait(400)
        if jogando then
            local c = GetEntityCoords(PlayerPedId())
            local i, b = Regras.bancoPerto({ x = c.x, y = c.y, z = c.z }, Config.bancos, Config.distanciaBanco)
            if i ~= bancoPerto then
                bancoPerto = i
                dicaAtual = b and { tecla = 'E', texto = b.nome } or nil
                desenharDica()
            end
        end
    end
end)
