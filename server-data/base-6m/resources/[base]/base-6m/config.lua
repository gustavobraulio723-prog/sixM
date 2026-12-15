Config = {}

-- Ponto onde o jogador nasce.
-- DEFINIR: medir no jogo com o comando de posição do cliente (/pos) e colar aqui, ex.: { x = 0.0, y = 0.0, z = 0.0, heading = 0.0 }.
-- Enquanto for nil o servidor NÃO teleporta ninguém (o jogador fica onde o jogo colocar).
-- Não há coordenada medida e confiável do GTA VI no repositório ainda.
Config.spawn = nil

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
