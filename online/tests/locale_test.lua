-- Testes do docs/dev/locale.lua (idiomas dos recursos) com os locales do base-6m. Rodado pelo base6m_tests.
-- Antes deste arquivo o teste carrega: locale.lua, locales/en.lua, pt.lua, fr.lua (Lua sozinho, como no cliente).
local falhas = {}
local function ok(c, msg) if not c then falhas[#falhas + 1] = msg end end

-- cliente sem __idioma (cliente antigo): inglês
ok(Lang() == 'en', 'sem __idioma o padrão é inglês')
ok(T('no_char') == 'No character.', 'texto em inglês')
ok(T('balance', 10, 20) == 'Wallet: $10 | Bank: $20', 'parâmetros {1} {2}')
ok(T('chave_que_nao_existe') == 'chave_que_nao_existe', 'sem texto: mostra a chave')
-- cliente com o idioma do launcher
__idioma = function() return 'fr' end
ok(Lang() == 'fr' and T('no_char') == 'Aucun personnage.', 'francês')
ok(T('fined_other', 7, 150) == 'Amende de 150 $ infligée à n°7.', 'francês troca a ordem dos parâmetros')
__idioma = function() return 'pt-BR' end
ok(T('no_char') == 'Sem personagem.', 'pt-BR vira pt')
__idioma = function() return 'de' end
ok(T('no_char') == 'No character.', 'idioma desconhecido: inglês')
Locales.fr.so_en = nil
Locales.en.so_en = 'only english'
__idioma = function() return 'fr' end
ok(T('so_en') == 'only english', 'falta no francês: usa o inglês')
ok(TL('pt', 'balance', '1%', '2') == 'Carteira: $1% | Banco: $2', 'parâmetro com % não quebra')
ok(TP(5, 'no_char') == 'Aucun personnage.', 'TP no cliente = idioma do jogador')
-- mesmas chaves e os mesmos {n} nos três idiomas
local function marcas(s) local m = {} for n in s:gmatch('{(%d)}') do m[#m + 1] = n end table.sort(m) return table.concat(m, ',') end
for k, v in pairs(Locales.en) do
    if k ~= 'so_en' then
        for _, l in ipairs({ 'pt', 'fr' }) do
            local x = Locales[l][k]
            ok(x ~= nil, l .. ' sem a chave ' .. k)
            ok(x == nil or marcas(x) == marcas(v), l .. '.' .. k .. ' com parâmetros diferentes')
        end
    end
end
return table.concat(falhas, '; ')
