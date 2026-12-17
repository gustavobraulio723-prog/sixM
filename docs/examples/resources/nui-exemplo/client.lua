-- No jogo a "página" é a tela declarativa (SetUi). SendNUIMessage entrega a mensagem para
-- AddNuiMessageHandler deste recurso, que redesenha a tela.
local function tela(texto)
    SetUi('painel', {
        tipo = 'coluna', posicao = 'centro', largura = 420, padding = 20, espaco = 10,
        fundo = '#100c1ee6', raio = 10, esc = 'fechar',
        { tipo = 'texto', texto = texto, fonte = 'titulo', tamanho = 28 },
        { tipo = 'botao', texto = 'Fechar', acao = 'fechar' },
    })
end
AddNuiMessageHandler(function(msg)
    if msg.tipo == 'abrir' then tela(msg.texto) SetNuiFocus(true, true) end
end)
RegisterNUICallback('fechar', function(data, cb)
    RemoveUi('painel')
    SetNuiFocus(false, false)
    if cb then cb('ok') end
end)
RegisterCommand('painel', function()
    SendNUIMessage({ tipo = 'abrir', texto = 'Olá do multiSIX' })
end)
