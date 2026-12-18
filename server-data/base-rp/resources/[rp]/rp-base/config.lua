-- =====================================================================================
-- rp-base: configuração do DONO do servidor. Tudo que muda de servidor para servidor fica aqui.
-- Coordenadas: x, y, z em metros e heading em graus. Para medir um lugar novo, fique nele no jogo e use
-- /coords (admin) ou leia a linha "pos x=... y=... z=..." do sixm-client.log.
-- =====================================================================================
Config = {}

-- ---------- Nascer ----------
-- Chão bom conferido nos logs (sixm-client.log, 54 vezes parado aqui). NÃO usar -490.7,-1813.4: lá faltou colisão.
Config.spawn = { x = -59.35, y = -1873.96, z = 5.0, heading = 0.0 }
-- Abaixo deste z o jogador caiu do mapa: essa posição nunca é salva e nunca é usada para nascer.
Config.limboZ = -60.0
Config.salvarPosicaoSegundos = 30 -- de quanto em quanto tempo guarda a posição de quem está jogando

-- ---------- Câmera da entrada (o cliente precisa de "camera": "1" no "game" do server.json) ----------
-- Na tela de personagem: câmera de cinema girando devagar em volta de "centro", olhando para ele.
-- raio/altura em metros, fov em graus, giro em graus por segundo. Para achar um lugar bonito: fique nele
-- no jogo e use /coords. Se a câmera não der certo no PC de alguém, a tela continua normal (fundo escuro).
Config.cameraEntrada = {
    ligada = true,
    centro = { x = -59.35, y = -1873.96, z = 5.0 }, -- padrão: o ponto de nascer
    raio = 320.0, altura = 170.0, fov = 45.0, giro = 1.2, angulo = 225.0,
}
-- Ao escolher/criar o personagem: a câmera desce do céu até onde ele nasce, em cortes (como a troca de
-- personagem do GTA V) e volta para a câmera do jogo. alturas em metros acima do personagem, do alto para baixo;
-- primeiro/passo = quanto tempo cada plano fica (ms); suave = transição final para a câmera do jogo (ms).
Config.cameraDescida = {
    ligada = true,
    alturas = { 900, 320, 110, 35 }, primeiro = 1200, passo = 700, suave = 1100, fov = 50.0,
}

-- v156: PALCO da tela de personagem: o seu personagem fica parado num lugar e a câmera olha para ele (ele aparece do
-- lado direito da tela, a lista do lado esquerdo). Escolher outro personagem na lista troca Jason/Lucia e a roupa salva
-- dele ali mesmo. SEM as coordenadas (nil) a tela usa a câmera de cinema de cima (cameraEntrada), como antes.
-- personagem = { x, y, z, heading } onde ele fica (meça com /coords parado no lugar);
-- camera = { x, y, z } de onde a câmera olha (opcional: sem ela fica `distancia` m na frente dele, `altura` m acima do
-- ponto dele, mirando `lado` m ao lado dele para ele ficar na direita da tela); olhar = { x, y, z } para onde mira (opcional).
-- heading = o do /coords (anti-horário a partir do leste: frente = cos, sen). A câmera calculada vai para o
-- sixm-client.log ("rp-personagens: palco camera ..."): para ajustar, copie de lá para `camera`/`olhar` e mexa.
Config.palco = {
    ligado = true,
    -- medido pelo Ian com /coords (18/12)
    personagem = { x = -1160.30, y = -2002.82, z = 6.88, heading = 45.0 },
    camera = nil,
    olhar = nil,
    fov = 40.0, distancia = 3.2, altura = 0.45, lado = 0.85,
    -- v157: câmera da foto do rosto dos corpos OTHER (multiSIX tira a foto no jogo, uma vez por modelo): `distancia` da
    -- câmera ao rosto (m), `fov`. v159b: a câmera mira a CABEÇA do ped (o multiSIX acha onde ela está) e a foto é recortada
    -- em volta dela (0,46 m de lado); `altura` (acima do ponto do personagem) só vale se o multiSIX não achar a cabeça.
    -- A 0,9 m e fov 28 a cabeça enchia a tela e o recorte cortava o rosto; a 1,3 m e fov 30 sobra espaço em volta.
    -- Fotos velhas: as do v159 (mods\sixm-cache\rostos\*.png) e as do v159b (rostos\v2) são apagadas e tiradas de novo (rostos\v3).
    rosto = { altura = 0.62, distancia = 1.3, fov = 30.0 },
}

-- ---------- Contas e entrada ----------
Config.exigirLicenca = false -- true = só entra quem vem pelo launcher (licença). false = sem licença usa o nome
Config.whitelist = true      -- true = quem é novo fica "pendente" até um admin usar /aprovar número
Config.personagensMax = 3
Config.idadeMin, Config.idadeMax = 18, 90

-- ---------- Dinheiro ----------
-- O dinheiro do RP fica SÓ no servidor (não é o dinheiro do jogo). A carteira do próprio jogo tem teto de 20.000
-- (acima disso as lojas do jogo recusam); o rp-base nunca escreve nela. Se um dia espelhar, use no máximo este valor.
Config.tetoCarteiraJogo = 20000
Config.dinheiroInicial = { carteira = 500, banco = 2000 }
Config.extratoMax = 15 -- quantas linhas o extrato do banco guarda

-- ---------- Grupos ----------
-- permissoes: textos livres. 'admin' libera os comandos de staff. Use exports['rp-base']:HasPermission(src, 'policia').
Config.grupos = {
    admin    = { nome = 'Administration', permissoes = { 'admin' } },
    policia  = { nome = 'Police',         permissoes = { 'policia' } },
    medico   = { nome = 'Medic',         permissoes = { 'medico' } },
    mecanico = { nome = 'Mechanic',      permissoes = { 'mecanico' } },
}

-- ---------- Fome e sede ----------
Config.status = {
    intervaloSegundos = 60, -- a cada quantos segundos cai
    quedaFome = 1,          -- pontos (de 100) que caem por intervalo
    quedaSede = 2,
    danoZerado = 5,         -- vida perdida por intervalo quando fome ou sede chega a 0
}

-- ---------- Inventário ----------
-- peso em kg. consumivel = quanto devolve de fome/sede (0 a 100) e de vida.
Config.itens = {
    agua        = { nome = 'Water',       peso = 0.5, consumivel = { sede = 40 } },
    refrigerante= { nome = 'Soda',        peso = 0.4, consumivel = { sede = 25, fome = 5 } },
    sanduiche   = { nome = 'Sandwich',    peso = 0.3, consumivel = { fome = 35 } },
    hamburguer  = { nome = 'Burger',      peso = 0.4, consumivel = { fome = 50, sede = -5 } },
    bandagem    = { nome = 'Bandage',     peso = 0.2, consumivel = { vida = 25 } },
    celular     = { nome = 'Phone',       peso = 0.2 },
    documento   = { nome = 'ID Card',     peso = 0.1 },
}
Config.pesoMaximo = 30.0
Config.itensIniciais = { agua = 2, sanduiche = 2, documento = 1 }
Config.distanciaDar = 3.0      -- metros para dar item a alguém
Config.distanciaChao = 3.0     -- metros para ver/pegar item largado no chão
Config.chaoMinutos = 10        -- item largado some depois disso

-- ---------- Banco ----------
-- Lugares MEDIDOS nos logs (o jogador ficou parado ali). Não são agências do mapa: são pontos de teste
-- perto do nascer. Troque pelos lugares que quiser (fique no lugar e use /coords).
Config.bancos = {
    { nome = 'Central Bank', x = -37.51, y = -1852.50, z = 4.82 },
    { nome = 'North Bank',    x = -51.55, y = -1765.47, z = 5.08 },
}
Config.distanciaBanco = 3.0

-- ---------- Chat ----------
Config.distanciaChat = 20.0 -- /me e /do só aparecem para quem está perto

-- ---------- Admin ----------
-- /car usa este modelo quando não passar nenhum. Nome de modelo do GTA VI (troque se não existir no seu jogo).
Config.carroPadrao = nil
