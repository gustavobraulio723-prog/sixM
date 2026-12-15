-- Armas pelo servidor (como GiveWeaponToPed / RemoveAllPedWeapons / SetPedAmmo do FiveM).
-- O cliente do jogo aplica com armas = 1 no sixm.ini (multiplayer/crates/client/src/armas.rs). Evento:
--   __lv:arma  'weapon_pistol' [, municao]      dá a arma (sem municao = 1 pente)
--   __lv:arma  'tirar'                           tira todas as armas
--   __lv:arma  'municao', 'weapon_pistol', n     muda a munição daquele tipo
-- Nomes também podem ir sem "weapon_" ou como '0xHASH'. Só armas da tabela do jogo funcionam
-- (no jogo: N armas todas mostra a tabela).
Armas = {}
function Armas.dar(alvo, nome, municao) TriggerClientEvent('__lv:arma', alvo, nome, municao) end
function Armas.tirar(alvo) TriggerClientEvent('__lv:arma', alvo, 'tirar') end
function Armas.municao(alvo, nome, n) TriggerClientEvent('__lv:arma', alvo, 'municao', nome, n) end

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
