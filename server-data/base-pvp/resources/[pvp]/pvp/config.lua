Config = {}

-- Arenas: centro, raio da parede (quem sai volta para dentro) e pontos de nascer.
-- Medidos no GTA VI 1.0.2.1: porto (-2075.13, -548.85, 5.07) e o nascer da Base RP (-59.35, -1873.96, 5.0).
Config.arenas = {
    porto = { nome = 'Porto', centro = { x = -2075.13, y = -548.85, z = 5.07 }, raio = 60.0 },
    praia = { nome = 'Vice Beach', centro = { x = -59.35, y = -1873.96, z = 5.0 }, raio = 50.0 },
    -- ponto onde o jogo nasce o jogador sem servidor (medido no log: freemode -1146.4 -1452.9 9.2)
    cidade = { nome = 'Cidade', centro = { x = -1146.4, y = -1452.9, z = 9.2 }, raio = 55.0 },
}
-- cada partida sorteia uma arena desta lista do modo (se tiver); sem lista usa 'arena'
Config.rotacao = {
    matamata = { 'porto', 'praia', 'cidade' },
    royale = { 'praia', 'porto', 'cidade' },
    ressurgencia = { 'praia', 'porto', 'cidade' },
}
-- loot do Battle Royale: quantos pontos de arma aparecem na arena e a distancia para pegar (m)
Config.lootQuantidade = 12
Config.lootPegar = 2.5
-- pontos de nascer: em volta do centro, a esta distancia (metros)
Config.anelNascer = { 12.0, 22.0, 32.0 }

-- Armas (nomes do catalogo do GTA VI). Cada modo usa um kit.
Config.kits = {
    padrao = { { 'Klose K17', 120 }, { 'Vom Feuer VF5', 240 }, { 'Duke 556', 240 } },
    pistola = { { 'Klose K17', 999 } },
    royale = { { 'Klose K17', 60 } },
}
-- no Battle Royale, armas que aparecem ao matar alguem (loot)
Config.lootRoyale = { 'Vom Feuer VF5', 'Duke 556', 'Kozlov KZ-59', 'Girardi Super400', 'Fairview FF-SR' }

Config.modos = {
    treino       = { nome = 'TREINO',        arena = 'porto', kit = 'padrao', renasce = true,  alvo = 0,  tempo = 0,   minimo = 1 },
    matamata     = { nome = 'MATA-MATA',     arena = 'porto', kit = 'padrao', renasce = true,  alvo = 20, tempo = 600, minimo = 2 },
    royale       = { nome = 'BATTLE ROYALE', arena = 'praia', kit = 'royale', renasce = false, alvo = 0,  tempo = 600, minimo = 2, zona = true },
    ressurgencia = { nome = 'RESSURGENCIA',  arena = 'praia', kit = 'royale', renasce = true,  alvo = 0,  tempo = 480, minimo = 2, zona = true, renasceAte = 300 },
}

Config.contagem = 10          -- segundos antes de comecar
Config.zonaDano = 8           -- dano por segundo fora da zona
Config.zonaMinimo = 8.0       -- raio final da zona (metros)
Config.vidaKill = 50          -- vida devolvida a quem mata (mata-mata)
Config.adminAce = 'command'   -- quem pode /pvpadmin e /anuncio

-- teste: bots (Bot1, Bot2... do LIGAR-BOTS.bat) entram no mesmo modo que o jogador. false em servidor publico.
Config.botsSeguem = true
