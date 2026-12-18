-- Avisos no sistema Ouro: evento 'ouro:aviso' (do servidor ou de outro recurso do cliente) e export Aviso.
local function aviso(a)
    if type(a) == 'string' then a = { texto = a } end
    SendNUIMessage({ tipo = 'aviso', titulo = a.titulo, texto = a.texto or '', estilo = a.tipo or 'info', tempo = a.tempo or 5000 })
end
RegisterNetEvent('ouro:aviso', aviso)
AddEventHandler('ouro:avisoLocal', aviso)
if exports then pcall(exports, 'Aviso', aviso) end

-- idioma do jogador (en padrão, pt, fr) para os títulos padrão dos avisos (html/avisos.html)
if SendNUIMessage then SendNUIMessage({ tipo = 'idioma', idioma = (__idioma and __idioma()) or 'en' }) end
