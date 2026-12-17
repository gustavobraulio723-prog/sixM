-- último arquivo: confere o config e mostra um resumo no console
local function contar(t) local n = 0; for _ in pairs(t) do n = n + 1 end; return n end
for _, t in ipairs(DB.TABELAS) do DB.tabela(t) end
if not Regras.posicaoBoa(Config.spawn, Config.limboZ) then print('rp-base: ERRO no config.lua: Config.spawn inválido') end
print(('rp-base carregado: %d grupos, %d itens, %d bancos, %d contas, %d personagens, whitelist %s')
    :format(contar(Config.grupos), contar(Config.itens), #Config.bancos, contar(DB.todos('contas')),
        contar(DB.todos('personagens')), Config.whitelist and 'ligada' or 'desligada'))
