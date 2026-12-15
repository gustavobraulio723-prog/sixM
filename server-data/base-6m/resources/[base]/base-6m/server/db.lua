-- Banco local simples: um arquivo JSON por tabela dentro de dados/ deste recurso
-- (dados/personagens.json e dados/meta.json). Lê com LoadResourceFile e grava com SaveResourceFile.
-- PONTO DE LIGAÇÃO (agente/contas): toda gravação dispara 'base6m:salvarTabela' (nome, textoJson).
-- Para usar outro banco, escute esse evento e ponha "base6m_db_externo": "1" nos convars do server.json:
-- aí o arquivo local deixa de ser gravado.
DB = { tabelas = {}, sujo = {} }
local recurso = GetCurrentResourceName()
local avisou = false

function DB.carregar(nome)
    if DB.tabelas[nome] then return DB.tabelas[nome] end
    local txt = LoadResourceFile(recurso, 'dados/' .. nome .. '.json')
    local t = txt and json.decode(txt) or nil
    DB.tabelas[nome] = type(t) == 'table' and t or {}
    return DB.tabelas[nome]
end

function DB.marcar(nome) DB.sujo[nome] = true end

function DB.salvarTudo()
    for nome in pairs(DB.sujo) do
        local txt = json.encode(DB.tabelas[nome])
        TriggerEvent('base6m:salvarTabela', nome, txt)
        if GetConvar('base6m_db_externo', '0') ~= '1' then
            if not SaveResourceFile then
                if not avisou then print('aviso: este servidor não tem SaveResourceFile; os dados ficam só na memória'); avisou = true end
            elseif not SaveResourceFile(recurso, 'dados/' .. nome .. '.json', txt, -1) then
                print('ERRO: não consegui gravar dados/' .. nome .. '.json')
            end
        end
    end
    DB.sujo = {}
end
