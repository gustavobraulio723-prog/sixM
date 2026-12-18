-- multiSIX: idiomas nos recursos. Inglês é o padrão; português (pt) e francês (fr) são opções.
-- Cópia oficial: docs/dev/locale.lua (scripts/i18n-check.py confere se as cópias dos recursos estão iguais).
--
-- Como usar num recurso (fxmanifest.lua), nesta ordem:
--   shared_script 'locale.lua'
--   shared_script 'locales/en.lua'
--   shared_script 'locales/pt.lua'
--   shared_script 'locales/fr.lua'
-- Em locales/en.lua:   Locales.en = { welcome = "Welcome back, {1}." }
--
--   T('welcome', nome)       -> no cliente: idioma do jogador; no servidor: idioma padrão do servidor
--   TP(src, 'welcome', nome) -> servidor: no idioma do jogador src (ele manda o idioma ao entrar)
--   LangOf(src) -> 'en' | 'pt' | 'fr'      Lang() -> idioma deste lado (cliente: o do jogador)
-- Texto que falta no idioma: usa o inglês; falta no inglês: mostra a própria chave.
-- {1}, {2}... são os parâmetros (podem mudar de ordem na tradução). Detalhes: docs/IDIOMAS.md.

Locales = Locales or {}
Locales.en = Locales.en or {}

local LANGS = { en = true, pt = true, fr = true }
local function norm(c)
    c = tostring(c or ''):lower():sub(1, 2)
    if LANGS[c] then return c end
    return nil
end

local SERVER = TriggerClientEvent ~= nil and TriggerServerEvent == nil

-- idioma deste lado: cliente = o que o jogador escolheu no launcher (sixm.ini idioma = en|pt|fr);
-- servidor = convar "idioma" do server.json (padrão en)
local function ladoLang()
    if SERVER then
        return norm(GetConvar and GetConvar('idioma', 'en')) or 'en'
    end
    return norm(__idioma and __idioma()) or 'en'
end

local function fmt(s, ...)
    if select('#', ...) == 0 then return s end
    local a = { ... }
    return (s:gsub('{(%d)}', function(n)
        local v = a[tonumber(n)]
        if v == nil then return '' end
        return tostring(v)
    end))
end

function TL(lang, key, ...)
    local t = Locales[norm(lang) or 'en']
    local s = (t and t[key]) or Locales.en[key] or key
    return fmt(s, ...)
end

function Lang() return ladoLang() end
function T(key, ...) return TL(ladoLang(), key, ...) end

if SERVER then
    -- idioma de cada jogador: o cliente manda ao entrar (evento multisix:idioma). Até chegar: o padrão do servidor.
    local porJogador = {}
    function LangOf(src)
        return porJogador[tonumber(src)] or ladoLang()
    end
    function TP(src, key, ...)
        if tonumber(src) == 0 then return TL(ladoLang(), key, ...) end
        return TL(LangOf(src), key, ...)
    end
    if RegisterNetEvent then
        RegisterNetEvent('multisix:idioma', function(code)
            local s, c = tonumber(source), norm(code)
            if s and s > 0 and c then porJogador[s] = c end
        end)
    end
    if AddEventHandler then
        AddEventHandler('playerDropped', function() porJogador[tonumber(source)] = nil end)
    end
else
    function LangOf() return ladoLang() end
    function TP(_, key, ...) return T(key, ...) end
    -- avisa o servidor do idioma do jogador (cada recurso com locale.lua manda uma vez ao começar)
    if TriggerServerEvent and __idioma then
        TriggerServerEvent('multisix:idioma', ladoLang())
    end
end
