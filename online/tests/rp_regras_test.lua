-- Regras puras da base RP (server-data/base-rp): roda depois de config.lua, shared/regras.lua e server/db.lua
-- num Lua sozinho (baserp_tests.cpp põe os stubs de arquivo). Devolve '' se tudo passou, senão o erro.
local falhas = {}
local function ok(c, msg) if not c then falhas[#falhas + 1] = msg end end

-- inteiros
ok(Regras.inteiroPositivo('10') == 10, 'inteiro de texto')
ok(Regras.inteiroPositivo(0) == nil and Regras.inteiroPositivo(-3) == nil, 'zero/negativo recusados')
ok(Regras.inteiroPositivo(0/0) == nil and Regras.inteiroPositivo(math.huge) == nil, 'nan/inf recusados')
ok(Regras.inteiroPositivo(2.9) == 2, 'arredonda para baixo')

-- posição
ok(Regras.posicaoBoa({ x = -59.35, y = -1873.96, z = 5.0 }, -60), 'chão bom')
ok(not Regras.posicaoBoa({ x = 1, y = 2, z = -309.5 }, -60), 'limbo recusado')
ok(not Regras.posicaoBoa({ x = 1, y = 2, z = 0/0 }, -60), 'nan recusado')
ok(not Regras.posicaoBoa(nil, -60), 'nil recusado')

-- personagem
local v, e = Regras.validarPersonagem({ nome = 'Ana', sobrenome = 'Silva', idade = 30, sexo = 'F' }, Config)
ok(v and v.nome == 'Ana' and v.idade == 30, 'personagem válido: ' .. tostring(e))
ok(Regras.validarPersonagem({ nome = 'João', sobrenome = 'Araújo', idade = 25, sexo = 'M' }, Config) ~= nil, 'acentos aceitos')
ok(select(2, Regras.validarPersonagem({ nome = 'An4', sobrenome = 'Silva', idade = 30, sexo = 'F' }, Config)) == 'First and last name with letters only.', 'número no nome')
ok(select(2, Regras.validarPersonagem({ nome = 'Ana', sobrenome = 'Silva', idade = 12, sexo = 'F' }, Config)) == 'Age between 18 and 90.', 'idade baixa')
ok(select(2, Regras.validarPersonagem({ nome = 'Ana', sobrenome = 'Silva', idade = 30, sexo = 'X' }, Config)) == 'Choose a body (Jason, Lucia or Other).', 'sexo')
-- v157: corpo OTHER (ped comum do catálogo do multiSIX): o sexo vem do nome do modelo
local n = Regras.validarPersonagem({ nome = 'Ana', sobrenome = 'Silva', idade = 30, sexo = 'M', modelo = 'a_f_x_aa_swampfolk_casual_mixed_low_00' }, Config)
ok(n and n.modelo == 'a_f_x_aa_swampfolk_casual_mixed_low_00' and n.sexo == 'F', 'modelo OTHER feminino')
n = Regras.validarPersonagem({ nome = 'Rui', sobrenome = 'Silva', idade = 30, modelo = 'a_m_m_myways_00' }, Config)
ok(n and n.sexo == 'M', 'modelo OTHER masculino sem sexo')
ok(select(2, Regras.validarPersonagem({ nome = 'Ana', sobrenome = 'Silva', idade = 30, sexo = 'F', modelo = 'player_story000_00' }, Config)) == 'Invalid body.', 'protagonista/estranho recusado')
ok(select(2, Regras.validarPersonagem({ nome = 'Ana', sobrenome = 'Silva', idade = 30, sexo = 'F', modelo = 'a_f_../x' }, Config)) == 'Invalid body.', 'caminho recusado')
ok(Regras.validarPersonagem({ nome = 'Ana', sobrenome = 'Silva', idade = 30, sexo = 'F' }, Config).modelo == nil, 'sem modelo = Jason/Lucia')
ok(Regras.validarPersonagem({ nome = 'Ana Maria', sobrenome = 'Silva', idade = 30, sexo = 'F' }, Config) == nil, 'espaço no nome')

-- inventário
local itens = Config.itens
ok(Regras.peso({ agua = 2, sanduiche = 1 }, itens) == 1.3, 'peso')
ok(Regras.cabe({}, 'agua', 60, itens, 30) == true, 'cabe 30 kg')
ok(Regras.cabe({}, 'agua', 61, itens, 30) == false, 'não cabe 30.5 kg')
ok(Regras.cabe({}, 'nada', 1, itens, 30) == false, 'item desconhecido')
local s = Regras.consumir({ fome = 90, sede = 10 }, { sede = 40, fome = 50 })
ok(s.fome == 100 and s.sede == 50, 'consumir limita em 100')
local c, dano = Regras.cairStatus({ fome = 1, sede = 50 }, Config.status)
ok(c.fome == 0 and c.sede == 48 and dano, 'queda e dano no zero')

-- banco e dinheiro
ok(Regras.bancoPerto({ x = -37.0, y = -1852.0, z = 4.8 }, Config.bancos, 3) == 1, 'perto do banco 1')
ok(Regras.bancoPerto({ x = 0, y = 0, z = 0 }, Config.bancos, 3) == nil, 'longe dos bancos')
ok(Regras.dinheiro(1250000) == '$ 1,250,000' and Regras.dinheiro(-50) == '-$ 50' and Regras.dinheiro(999) == '$ 999', 'formato de dinheiro')

-- config: todas as coordenadas são do chão medido e nada no lugar sem colisão
ok(Regras.posicaoBoa(Config.spawn, Config.limboZ), 'spawn bom')
for _, b in ipairs(Config.bancos) do
    ok(Regras.distancia(b, { x = -490.7, y = -1813.4, z = b.z }) > 50, 'banco longe do lugar sem colisão')
end

-- DB: grava atômico pelo SaveResourceFile, só o que mudou, e nunca grava posição de limbo
DB.set('personagens', 1, { id = 1, nome = 'Ana', posicao = { x = 1, y = 2, z = 5 } })
DB.set('personagens', 1, { id = 1, nome = 'Ana', posicao = { x = 9, y = 9, z = -300 } })
ok(DB.get('personagens', 1).posicao.z == 5, 'limbo mantém a posição anterior')
DB.set('personagens', 2, { id = 2, nome = 'Bia', posicao = { x = 9, y = 9, z = -300 } })
ok(DB.get('personagens', 2).posicao == nil, 'limbo sem anterior fica sem posição')
ok(DB.proximo('personagem') == 1 and DB.proximo('personagem') == 2, 'sequência')
local n = DB.salvar()
ok(n == 2, 'grava 2 tabelas (personagens, meta): ' .. n)
ok(ARQUIVOS['dados/personagens.json'] and ARQUIVOS['dados/personagens.json']:find('"z":5') ~= nil, 'arquivo gravado')
ok(not ARQUIVOS['dados/personagens.json']:find('-300'), 'limbo nunca no arquivo')
ok(DB.salvar() == 0, 'nada mudou, nada grava')
local p = DB.get('personagens', 1)
p.posicao = { x = 0, y = 0, z = -61 } -- mexeu direto na tabela
DB.marcar('personagens')
DB.salvar()
ok(not ARQUIVOS['dados/personagens.json']:find('-61'), 'limbo limpo ao gravar')
FALHA_GRAVAR = true
DB.set('bans', 'x', { motivo = 'teste' })
ok(DB.salvar() == 0, 'falha ao gravar não perde a marca')
FALHA_GRAVAR = false
ok(DB.salvar() == 1, 'grava na próxima')
ok(not pcall(DB.get, 'naoexiste', 1), 'tabela desconhecida dá erro')

return table.concat(falhas, '; ')
