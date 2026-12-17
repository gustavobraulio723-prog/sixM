Config = {}

-- Ponto onde o jogador nasce (quem já jogou volta para a última posição salva).
-- Medido no jogo em 2026-12-15 (build 1.0.2.1): posição do jogador local no sixm-client.log,
-- parado numa calçada perto de onde o save carrega. heading em graus.
-- Para trocar: fique no lugar desejado, leia a linha "pos x=... y=... z=... heading=..." do sixm-client.log e cole aqui.
-- nil = o servidor não teleporta ninguém.
Config.limboZ = -60.0 -- v109: abaixo disto caiu do mapa (não salva, não nasce lá); igual ao "voidZ" do sync no server.json
Config.spawn = { x = -2403.33, y = -3507.56, z = 9.24, heading = 246.0 }

-- Conta do jogador: a licença do launcher 6M (vem sozinha quando ele entra pelo launcher).
Config.exigirLicenca = false -- true = quem entrar sem licença (cliente antigo/sem launcher) é recusado
Config.migrarPorNome = true  -- personagem antigo guardado pelo nome passa para a licença na 1ª entrada com licença

Config.dinheiroInicial = { carteira = 500, banco = 5000 }
Config.salarioMinutos = 15 -- de quanto em quanto tempo cai o salário do grupo
Config.idadeMin, Config.idadeMax = 18, 90
Config.personagensMax = 3 -- personagens por conta (tela de escolha dentro do jogo)
-- 0 = a tela de escolha abre a cada conexão. N > 0 = se o mesmo jogador reconectar até N segundos depois de ter jogado
-- (reload do cliente, auto-update, queda), entra direto com o último personagem, sem a tela. Memória do servidor: some ao reiniciar.
Config.reentrarSegundos = 0
Config.salvarSegundos = 60 -- salva o banco local a cada X segundos (e quando alguém sai)

-- Grupos/empregos. Permissões são textos livres; use Base.temPermissao(id, 'policia.algemar').
Config.grupos = {
    civil   = { nome = 'Civil',   salario = 100, permissoes = {} },
    policia = { nome = 'Polícia', salario = 800, permissoes = { 'policia.servico', 'policia.algemar', 'policia.multar' } },
    medico  = { nome = 'Médico',  salario = 700, permissoes = { 'medico.servico', 'medico.reanimar' } },
    admin   = { nome = 'Admin',   salario = 0,   permissoes = { 'admin.*' } },
}
Config.grupoInicial = 'civil'

-- Itens do inventário. peso em kg.
Config.itens = {
    agua     = { nome = 'Água',      peso = 0.5 },
    sanduiche= { nome = 'Sanduíche', peso = 0.3 },
    celular  = { nome = 'Celular',   peso = 0.2 },
    algema   = { nome = 'Algema',    peso = 0.5 },
    kitmedico= { nome = 'Kit médico',peso = 1.0 },
}
Config.pesoMaximo = 30.0
Config.itensIniciais = { agua = 2, sanduiche = 2, celular = 1 }

Config.veiculoInicial = nil -- ex.: 'nome_do_modelo' para dar um carro na garagem no primeiro login
Config.distanciaChat = 20.0 -- /me e /do só aparecem para quem está perto (metros)

-- ===== Loja de roupas (server/roupas.lua, client_roupas.lua, regras em roupas.lua) =====
-- Ponto da loja: chegue perto (raio) e aperte E. A 1ª loja fica a ~8 m do Config.spawn; o lugar NÃO foi
-- conferido no jogo (pode cair dentro de parede). Para trocar: fique no lugar, leia "pos x=..." no sixm-client.log.
Config.lojasRoupa = {
    { nome = 'Loja de Roupas', x = -2398.0, y = -3503.0, z = 9.24, raio = 2.5 },
}
Config.roupaToleranciaServidor = 4.0 -- metros a mais que o servidor aceita (posição chega atrasada)

-- Partes à venda. tipo 'roupa' = componente (slot 0..11), 'acessorio' = prop (slot 0..7), igual ao
-- modelo do protocolo (proto/appearance.rs). O SIGNIFICADO de cada slot no GTA VI é DESCONHECIDO:
-- os números abaixo seguem o GTA V só como chute e precisam ser conferidos (multiplayer/docs/loja-roupas.md).
-- maxDrawable/maxTexture: limite do menu enquanto não existe native para perguntar ao jogo quantas há.
Config.roupaPartes = {
    { tipo = 'roupa',     slot = 11, nome = 'Jaqueta', preco = 120, maxDrawable = 60, maxTexture = 15 },
    { tipo = 'roupa',     slot = 8,  nome = 'Camiseta', preco = 60, maxDrawable = 60, maxTexture = 15 },
    { tipo = 'roupa',     slot = 4,  nome = 'Calça',   preco = 80,  maxDrawable = 60, maxTexture = 15 },
    { tipo = 'roupa',     slot = 6,  nome = 'Sapato',  preco = 70,  maxDrawable = 40, maxTexture = 15 },
    { tipo = 'acessorio', slot = 0,  nome = 'Chapéu',  preco = 40,  maxDrawable = 40, maxTexture = 10 },
    { tipo = 'acessorio', slot = 1,  nome = 'Óculos',  preco = 30,  maxDrawable = 30, maxTexture = 10 },
}

-- Natives do jogo que a loja precisa. nil = DESCONHECIDO no build 1.0.2.1 (não medido): a parte
-- correspondente fica desligada e o resto (menu, compra, salvar, sincronizar) funciona.
-- NUNCA preencher com hash de GTA V nem chute. Receita para medir: multiplayer/docs/loja-roupas.md.
Config.roupaNatives = {
    aplicarRoupa = nil,      -- (ped, slot, drawable, texture) — GTA V: SET_PED_COMPONENT_VARIATION, NÃO existe no catálogo do VI
    aplicarAcessorio = nil,  -- (ped, slot, drawable, texture) — GTA V: SET_PED_PROP_INDEX, idem
    contarDrawables = nil,   -- (ped, slot) -> n — GTA V: GET_NUMBER_OF_PED_DRAWABLE_VARIATIONS, idem
    contarTexturas = nil,    -- (ped, slot, drawable) -> n
}
-- Blip das lojas: o cliente usa AddBlipForCoord (cliente Lua) e o servidor manda __lv:blip (cliente do jogo,
-- multiplayer/docs/blips.md). icone = hash do SET_BLIP_SPRITE, cor = int do _BLIP_OVERRIDE_COLOUR: DESCONHECIDOS
-- no GTA VI (nil = não mexe). O blip só aparece no jogo com blips = 1 e blip_estilo medido no sixm.ini.
Config.roupaBlip = { icone = nil, cor = nil, idBase = 1000 }
-- Hora e clima iguais para todos (server/clima.lua). msPorMinuto 5000 = velocidade normal do jogo, 0 = parada.
-- clima.inicial: nome ou '0xHASH' do clima; nil = o jogo decide. Nomes do GTA VI ainda não conhecidos (ver log do cliente).
Config.hora = { inicio = 12, msPorMinuto = 5000 }
Config.clima = { inicial = nil }
