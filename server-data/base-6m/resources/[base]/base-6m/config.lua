Config = {}

-- Ponto onde o jogador nasce (quem já jogou volta para a última posição salva).
-- Medido no jogo em 2026-12-15 (build 1.0.2.1): posição do jogador local no sixm-client.log,
-- parado numa calçada perto de onde o save carrega. heading em graus.
-- Para trocar: fique no lugar desejado, leia a linha "pos x=... y=... z=... heading=..." do sixm-client.log e cole aqui.
-- nil = o servidor não teleporta ninguém.
Config.spawn = { x = -2403.33, y = -3507.56, z = 9.24, heading = 246.0 }

-- Conta do jogador: a licença do launcher 6M (vem sozinha quando ele entra pelo launcher).
Config.exigirLicenca = false -- true = quem entrar sem licença (cliente antigo/sem launcher) é recusado
Config.migrarPorNome = true  -- personagem antigo guardado pelo nome passa para a licença na 1ª entrada com licença

Config.dinheiroInicial = { carteira = 500, banco = 5000 }
Config.salarioMinutos = 15 -- de quanto em quanto tempo cai o salário do grupo
Config.idadeMin, Config.idadeMax = 18, 90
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
