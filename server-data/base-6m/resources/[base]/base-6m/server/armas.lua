-- Armas pelo servidor (como GiveWeaponToPed / RemoveAllPedWeapons / SetPedAmmo do FiveM).
-- O cliente do jogo aplica com armas = 1 no sixm.ini (multiplayer/crates/client/src/armas.rs). Evento:
--   __lv:arma  'klose_k17' [, municao]          dá a arma (sem municao = 1 pente)
--   __lv:arma  'tirar'                           tira todas as armas
--   __lv:arma  'municao', 'klose_k17', n         muda a munição daquele tipo
--   __lv:arma  'listar'                          escreve no log do cliente as armas que ele tem
-- Nomes: o catálogo real do jogo (130 armas, do Kerosene, MIT): id 'klose_k17', nome 'Klose K17' ou '0xHASH'.
-- No jogo: "N armas todas" escreve o catálogo no sixm-client.log. Nomes do GTA V ('weapon_pistol') não existem.
-- No corpo cabem 2 longas, 2 curtas, 1 corpo a corpo e 1 de arremesso: o resto o cliente GUARDA (não equipa) e
-- nunca joga arma no chão. O que não cabe no corpo é bom ficar no inventário (mochila) do servidor.
Armas = {}
function Armas.dar(alvo, nome, municao) TriggerClientEvent('__lv:arma', alvo, nome, municao) end
function Armas.tirar(alvo) TriggerClientEvent('__lv:arma', alvo, 'tirar') end
function Armas.municao(alvo, nome, n) TriggerClientEvent('__lv:arma', alvo, 'municao', nome, n) end
function Armas.listar(alvo) TriggerClientEvent('__lv:arma', alvo, 'listar') end

local function alvoDe(src, arg)
    local id = tonumber(arg)
    if id and GetPlayerName(id) then return id end
    return src
end

-- /arma nome [municao] [idDoJogador]
RegisterCommand('arma', function(src, args)
    local nome = args[1]
    if not nome or not nome:match('^[%w_]+$') then return Base.avisar(src, 'Uso: /arma nome|0xHASH [municao] [id]') end
    local alvo = alvoDe(src, args[3])
    if alvo == 0 then return print('use no jogo ou passe o id') end
    Armas.dar(alvo, nome, tonumber(args[2]))
    Base.avisar(src, ('Arma %s pedida para #%d.'):format(nome, alvo))
end, true)

-- /tirararmas [idDoJogador]
RegisterCommand('tirararmas', function(src, args)
    local alvo = alvoDe(src, args[1])
    if alvo == 0 then return print('use no jogo ou passe o id') end
    Armas.tirar(alvo)
    Base.avisar(src, ('Armas tiradas de #%d.'):format(alvo))
end, true)
