-- Camada de dados: uma "tabela" = um arquivo JSON em dados/<tabela>.json deste recurso.
-- Gravação ATÔMICA: SaveResourceFile do multiSIX grava num .tmp e troca de uma vez (rename); se o servidor cair
-- no meio, o arquivo antigo continua inteiro. Só tabelas que mudaram são gravadas.
-- Regra fixa: posição abaixo de Config.limboZ (caiu do mapa) NUNCA é gravada (DB.set guarda a anterior).
--
-- Tabelas:
--   contas      [licença]   = { id, licenca, nome, criado }
--   personagens [id]        = { id, usuario, nome, sobrenome, idade, sexo, criado, posicao, fome, sede, vida }
--   inventarios [id]        = { item = quantidade }
--   bancos      [id]        = { carteira, banco, extrato = { {tipo, valor, detalhe, quando} } }
--   veiculos    [id]        = { { modelo, placa } }
--   grupos      [id]        = { grupo = true }
--   bans        [licença]   = { usuario, motivo, por, quando, ate (0 = para sempre) }
--   whitelist   [licença]   = { codigo, nome, status ('pendente' | 'aprovado'), quando }
--   meta        [sequência] = último número usado
DB = {}
DB.TABELAS = { 'contas', 'personagens', 'inventarios', 'bancos', 'veiculos', 'grupos', 'bans', 'whitelist', 'meta' }
local recurso = GetCurrentResourceName()
local tabelas, sujas = {}, {}
local validas = {}
for _, n in ipairs(DB.TABELAS) do validas[n] = true end

local function checar(t)
    if not validas[t] then error('DB: tabela desconhecida "' .. tostring(t) .. '"', 3) end
end

function DB.tabela(t)
    checar(t)
    if tabelas[t] then return tabelas[t] end
    local function ler(nome)
        local txt = LoadResourceFile(recurso, nome)
        local ok, dados = pcall(function() return txt and txt ~= '' and json.decode(txt) or nil end)
        return txt, ok and type(dados) == 'table' and dados or nil
    end
    local txt, dados = ler('dados/' .. t .. '.json')
    if txt and txt ~= '' and not dados then
        -- v122c: estragado (ex.: só zeros depois do PC travar): usa a última cópia boa (.bak, gravada pelo servidor)
        local _, bak = ler('dados/' .. t .. '.json.bak')
        if bak then
            print(('rp-base: dados/%s.json estava estragado; usei dados/%s.json.bak (a última cópia boa)'):format(t, t))
            tabelas[t] = bak
            sujas[t] = true -- regrava o arquivo bom
            return tabelas[t]
        end
    end
    local ok = dados ~= nil
    if txt and txt ~= '' and not ok then
        -- arquivo estragado: não sobrescreve (o dono pode recuperar); começa vazio só na memória
        print(('rp-base: ERRO lendo dados/%s.json; a tabela fica só na memória até ser consertada'):format(t))
        tabelas[t] = {}
        DB.travadas = DB.travadas or {}
        DB.travadas[t] = true
        return tabelas[t]
    end
    tabelas[t] = dados or {}
    return tabelas[t]
end

function DB.get(t, k) return DB.tabela(t)[tostring(k)] end

function DB.set(t, k, v)
    local tab = DB.tabela(t)
    k = tostring(k)
    if t == 'personagens' and type(v) == 'table' and v.posicao ~= nil and not Regras.posicaoBoa(v.posicao, Config.limboZ) then
        local antigo = tab[k]
        v.posicao = antigo and antigo ~= v and Regras.posicaoBoa(antigo.posicao, Config.limboZ) and antigo.posicao or nil
    end
    tab[k] = v
    sujas[t] = true
end

-- marca como mudada (quando alterou a tabela devolvida por DB.get direto)
function DB.marcar(t) checar(t); sujas[t] = true end

function DB.del(t, k)
    DB.tabela(t)[tostring(k)] = nil
    sujas[t] = true
end

function DB.todos(t) return DB.tabela(t) end

function DB.proximo(seq)
    local m = DB.tabela('meta')
    m[seq] = (tonumber(m[seq]) or 0) + 1
    sujas.meta = true
    return m[seq]
end

-- grava o que mudou; devolve quantas tabelas gravou
function DB.salvar()
    local n = 0
    for t in pairs(sujas) do
        if DB.travadas and DB.travadas[t] then
            print(('rp-base: dados/%s.json não foi gravado (arquivo estava estragado ao ligar)'):format(t))
        else
            -- personagens: confere de novo as posições antes de gravar (ninguém grava limbo)
            if t == 'personagens' then
                for _, p in pairs(tabelas[t]) do
                    if p.posicao ~= nil and not Regras.posicaoBoa(p.posicao, Config.limboZ) then p.posicao = nil end
                end
            end
            local txt = json.encode(tabelas[t])
            if SaveResourceFile(recurso, 'dados/' .. t .. '.json', txt, -1) then
                n = n + 1
                sujas[t] = nil
            else
                print(('rp-base: ERRO gravando dados/%s.json (tenta de novo no próximo salvamento)'):format(t))
            end
        end
    end
    return n
end
