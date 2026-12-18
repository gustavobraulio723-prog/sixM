-- /e <nome> toca uma animação do jogo; /e (sem nome) lista; /e parar ou a tecla X para.
-- No GTA VI as animações de pessoa são CENÁRIOS (como no RDR2). Os números abaixo são os cenários do jogo
-- (build 1.0.2.1, data/scenario), da lista do ViceHook (github.com/0x000NULL/vicehook, MIT, menu/scenariolist.h).
-- Cada nome pode ter mais de um cenário: o cliente tenta na ordem e fica com o primeiro que o jogo aceitar
-- (ex.: a versão feminina e a masculina). Quase todos são "male average" no jogo: na Lucia pode não pegar.
local E = {
    bracos      = { 0x03F4C5C7, 0x240964F6 },            -- braços cruzados
    esperar     = { 0x27800188, 0xC6315488 },            -- esperando
    celular     = { 0xA98783F1 },                        -- mexendo no celular
    foto        = { 0xF7356024 },                        -- tirando foto com o celular
    selfie      = { 0x966B6182 },
    beber       = { 0x68AA60CB },
    bebado      = { 0x3F43F172 },
    fumar       = { 0x53C5566F },
    comer       = { 0xA399EA23 },                        -- sanduíche
    comemorar   = { 0x739EC644 },
    cansado     = { 0xCFC20DF1 },
    mapa        = { 0xE7FE060B },
    binoculo    = { 0x9DFF1839 },
    guarda      = { 0xAD5C9085 },                        -- segurança parado
    prancheta   = { 0xD5BA327D },
    agachar     = { 0x42ABB12B },
    flexao      = { 0x3C488CD6 },
    abdominal   = { 0x30CF8238 },
    agachamento = { 0x72CD03E6 },
    burpee      = { 0x281E9F1E },
    dancar      = { 0x2D4B22B4 },                        -- hip-hop
    dancar2     = { 0x562CB17D, 0x77B9DB1C },            -- latina (feminina / masculina)
    dancar3     = { 0x7785B0CE },                        -- techno
    dancar4     = { 0x6BDDE801 },                        -- rock
    sentar      = { 0xA1D77BBF },                        -- sentar no chão
    sentarfumar = { 0x6DD7B1BD },
    sentarcel   = { 0x14B8208E },
    parede      = { 0xCEFCE586, 0x4226A092 },            -- encostado na parede fumando
    paredecel   = { 0x289A69E5, 0x21E44859 },            -- encostado na parede no celular (feminina / masculina)
}

local function aviso(t) TriggerEvent('chat:addMessage', { args = { 'Animações', t } }) end

local function lista()
    local n = {}
    for k in pairs(E) do n[#n + 1] = k end
    table.sort(n)
    aviso('/e ' .. table.concat(n, ', /e ') .. '  |  /e parar ou X para parar')
end

local tem = SixmPlayScenario ~= nil and (SixmScenarioAvailable == nil or SixmScenarioAvailable())

RegisterCommand('e', function(_, args)
    local nome = args and args[1] and tostring(args[1]):lower() or nil
    if not nome then return lista() end
    if not tem then return aviso('Este cliente não tem animações; atualize o multiSIX.') end
    if nome == 'parar' or nome == 'p' then SixmStopScenario() return end
    local l = E[nome]
    if not l then return aviso(('"%s" não existe. Digite /e para ver a lista.'):format(nome)) end
    if not SixmPlayScenario(table.unpack(l)) then aviso('Não deu para pedir a animação agora.') end
end)

RegisterCommand('e_parar', function() if tem then SixmStopScenario() end end)
RegisterKeyMapping('e_parar', 'Parar a animação', 'keyboard', 'X')
