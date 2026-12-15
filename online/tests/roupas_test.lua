-- Testes das regras puras da loja de roupas (server-data/base-6m/.../roupas.lua). Rodado pelo base6m_tests.
local falhas = {}
local function ok(c, msg) if not c then falhas[#falhas + 1] = msg end end

-- validar
local r, err = Roupas.validar({ roupas = { { slot = 11, drawable = 3, texture = 2 } } })
ok(r and Roupas.pegar(r, 'roupa', 11).drawable == 3, 'validar aceita item normal')
ok(not Roupas.validar({ roupas = { { slot = 2, drawable = 0, texture = 0 } } }), 'slot fora da venda recusado')
ok(not Roupas.validar({ roupas = { { slot = 11, drawable = 61, texture = 0 } } }), 'drawable acima do limite')
ok(not Roupas.validar({ roupas = { { slot = 11, drawable = 1.5, texture = 0 } } }), 'drawable não inteiro')
ok(not Roupas.validar({ roupas = { { slot = 11, drawable = -1, texture = 0 } } }), 'drawable negativo')
ok(not Roupas.validar({ roupas = { { slot = 11, drawable = 1, texture = 0 }, { slot = 11, drawable = 2, texture = 0 } } }), 'slot repetido')
ok(not Roupas.validar({ acessorios = { { slot = 11, drawable = 1, texture = 0 } } }), 'slot de roupa como acessório')
ok(not Roupas.validar('x') and not Roupas.validar({ roupas = 5 }), 'lixo recusado')
ok(Roupas.validar({ acessorios = { { slot = 0, drawable = 4, texture = 1 } } }), 'acessório aceito')

-- preço: só o que mudou
local atual = Roupas.validar({ roupas = { { slot = 11, drawable = 3, texture = 2 }, { slot = 4, drawable = 1, texture = 0 } } })
local nova = Roupas.copiar(atual)
ok(Roupas.preco(atual, nova) == 0, 'igual custa 0')
Roupas.por(nova, 'roupa', 11, 3, 3)
ok(Roupas.preco(atual, nova) == 120, 'troca de cor cobra a parte')
Roupas.por(nova, 'acessorio', 0, 1, 0)
ok(Roupas.preco(atual, nova) == 160, 'parte nova soma')
ok(Roupas.preco(nil, atual) == 200, 'sem roupa antes')

-- distância da loja
local l = Config.lojasRoupa[1]
ok(Roupas.lojaPerto(l.x + 1, l.y, l.z) == 1, 'perto')
ok(Roupas.lojaPerto(l.x + 5, l.y, l.z) == nil, 'longe')
ok(Roupas.lojaPerto(l.x + 5, l.y, l.z, 4) == 1, 'folga')

-- menu
local m = Roupas.menuNovo(atual)
ok(Roupas.menuTecla(m, 'dir') == 'mudou' and Roupas.pegar(m.roupa, 'roupa', 11).drawable == 4, 'dir troca modelo')
ok(Roupas.pegar(m.roupa, 'roupa', 11).texture == 0, 'novo modelo zera a cor')
ok(Roupas.menuTecla(m, 'mais') == 'mudou' and Roupas.pegar(m.roupa, 'roupa', 11).texture == 1, 'mais troca cor')
ok(Roupas.pegar(atual, 'roupa', 11).drawable == 3, 'prévia não mexe na roupa salva')
Roupas.menuTecla(m, 'cima')
ok(m.linha == #Config.roupaPartes + 1, 'cima na 1ª vai para Comprar')
ok(Roupas.menuTecla(m, 'enter') == 'comprar', 'enter em Comprar')
ok(Roupas.menuTecla(m, 'dir') == nil, 'dir em Comprar não faz nada')
Roupas.menuTecla(m, 'baixo')
ok(m.linha == 1, 'baixo dá a volta')
ok(Roupas.menuTecla(m, 'esq') == 'mudou' and Roupas.pegar(m.roupa, 'roupa', 11).drawable == 3, 'esq volta')
local m2 = Roupas.menuNovo(nil)
Roupas.menuTecla(m2, 'esq')
ok(Roupas.pegar(m2.roupa, 'roupa', 11).drawable == Config.roupaPartes[1].maxDrawable, 'esq no 0 dá a volta')
ok(Roupas.menuTecla(m2, 'esc') == 'cancelar', 'esc cancela')
ok(Roupas.menuLinhas(m)[#Config.roupaPartes + 1]:find('Comprar %(%$120%)'), 'linha de comprar mostra preço')
ok(Roupas.validar(m.roupa), 'roupa do menu passa na validação')

return table.concat(falhas, '; ')
