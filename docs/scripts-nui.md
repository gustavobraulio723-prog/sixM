# Como fazer um script com tela dentro do jogo (6M)

> Estado: **esboço da API** (pode ganhar campos; o que está aqui não muda de nome).
> O cliente do 6M (`sixm-core.bin`) baixa os `client_script` do servidor ao conectar e roda cada
> recurso num Lua 5.4 próprio, isolado. As telas são desenhadas **dentro do jogo** pelo cliente
> (sem HTML): você descreve a tela como uma tabela Lua e o cliente desenha.
> Mudou a base no servidor? Basta reiniciar o recurso / reconectar. Não precisa trocar o cliente.

## 1. O mínimo

`fxmanifest.lua` do recurso:

```lua
fx_version 'cerulean'
game 'leonida'
client_script 'client.lua'
server_script 'server.lua'
```

`client.lua`:

```lua
RegisterCommand('menu', function()
    SetUi('meumenu', {
        tipo = 'coluna', posicao = 'centro', largura = 420, padding = 20, espaco = 10,
        fundo = '#100c1ee6', raio = 10, esc = 'fechar',
        { tipo = 'texto', texto = 'MEU MENU', fonte = 'titulo', tamanho = 34 },
        { tipo = 'entrada', id = 'nome', dica = 'Seu nome' },
        { tipo = 'botao', texto = 'Enviar', acao = 'enviar' },
        { tipo = 'botao', texto = 'Fechar', acao = 'fechar' },
    })
    SetNuiFocus(true, true)     -- teclado e mouse vão para a tela; o jogo para de receber
end)
RegisterKeyMapping('menu', 'Abrir meu menu', 'keyboard', 'F2')

RegisterNuiCallback('enviar', function(d)
    TriggerServerEvent('meurecurso:nome', d.valores.nome)
end)
RegisterNuiCallback('fechar', function()
    RemoveUi('meumenu')
    SetNuiFocus(false, false)
end)
```

## 2. Funções

| Função | O que faz |
|---|---|
| `SetUi(nome, tela)` | mostra (ou troca) a tela `nome` deste recurso. Chamar de novo com outra tabela atualiza. |
| `RemoveUi(nome)` | tira a tela. |
| `SetNuiFocus(teclado, mouse)` | `true` = teclado e mouse vão para as telas (cursor livre, jogo parado). `false` = volta ao jogo. |
| `IsNuiFocused()` | |
| `RegisterNuiCallback(acao, function(d) end)` | chamado ao clicar num botão / item de lista ou dar Enter numa entrada com essa `acao`. |
| `RegisterNetEvent(nome, fn)` / `AddEventHandler(nome, fn)` | eventos (do servidor com `TriggerClientEvent`, ou locais). |
| `TriggerServerEvent(nome, ...)` | manda ao servidor (que precisa de `RegisterNetEvent`). |
| `TriggerEvent(nome, ...)` | evento local. `TriggerEvent('chat:addMessage', {args={'Autor','texto'}})` escreve no chat. |
| `RegisterCommand(nome, fn)` | comando local (`/nome` no chat roda aqui antes de ir ao servidor). |
| `RegisterKeyMapping(comando, descricao, 'keyboard', tecla)` | a tecla roda o comando (ex.: `'F2'`, `'E'`, `'F5'`). Só quando nenhuma tela tem o foco e o chat está fechado. |
| `CreateThread(fn)`, `Wait(ms)`, `SetTimeout(ms, fn)`, `GetGameTimer()` | como no FiveM. |
| `PlayerId()`, `GetPlayerServerId(PlayerId())`, `PlayerPedId()`, `GetEntityCoords(PlayerPedId())`, `GetActivePlayers()`, `GetPlayerName(id)` | você e os jogadores perto (posições do servidor/cliente; sem natives do jogo). |
| `ShowNotification(texto)` | aviso no chat. |
| `json.encode(t)`, `json.decode(s)`, `print(...)` | `print` vai para `sixm-client.log`. |
| `AddBlipForCoord(x, y, z)` → blip, `SetBlipSprite`, `SetBlipColour`, `SetBlipScale`, `SetBlipName(b, texto)` (ou `BeginTextCommandSetBlipName`/`AddTextComponentString`/`EndTextCommandSetBlipName`), `SetBlipCoords`, `GetBlipCoords`, `DoesBlipExist`, `RemoveBlip(b)`, `SetNewWaypoint(x, y)`, `SetWaypointOff()` | ícones no mapa e GPS (máx. 64; saem quando o recurso para). No jogo: `multiplayer/docs/blips.md` (ícone/cor/estilo do GTA VI ainda não medidos; nome não aparece). |

Não existe (ainda): natives do jogo direto do script (`Citizen.InvokeNative` é `nil`), `io`, `os.execute`,
`require`, arquivos. Um script travado (laço infinito) é parado depois de 2 s de processador.

## 3. A tela (tabela)

Tudo é medido como se a tela tivesse **1920 x 1080**; o cliente escala.
A tabela de fora é a raiz. Os filhos vão na parte de lista da tabela (`{ ..., {filho1}, {filho2} }`).

Campos de qualquer elemento: `largura`, `altura` (px; sem = o tamanho do conteúdo, ou a largura do pai),
`fundo` (`'#rrggbb'` ou `'#rrggbbaa'`), `raio`, `padding`, `visivel` (false esconde).

Só na raiz: `posicao` = `'centro'` (padrão), `'esquerda'`, `'direita'`, `'topo'`, `'baixo'`,
`'topo-esquerda'`, `'topo-direita'`, `'baixo-esquerda'`, `'baixo-direita'`; `x`, `y` (deslocamento em px);
`esc = 'acao'` (Esc chama essa ação).

| `tipo` | Campos |
|---|---|
| `'coluna'` | filhos um embaixo do outro; `espaco` entre eles; `alinhar = 'esquerda'/'centro'/'direita'` |
| `'linha'` | filhos lado a lado; `espaco` |
| `'texto'` | `texto`, `tamanho` (padrão 20), `cor`, `fonte = 'normal'/'titulo'`, `alinhar`; quebra linha sozinho |
| `'botao'` | `texto`, `acao`, `dados` (qualquer tabela, volta no callback), `cor`, `fundo`, `desligado` |
| `'entrada'` | `id`, `valor` (texto inicial), `dica`, `max` (letras), `acao` (Enter chama) |
| `'lista'` | `itens = { {texto='...', dados=...}, ... }`, `acao`, `selecionado` (número), `linhas` (quantos aparecem; rola) |
| `'espaco'` | só ocupa `largura`/`altura` |

O callback recebe `d` com: `d.acao`, `d.dados` (do botão ou do item), `d.indice` (item da lista),
`d.valores` (texto de **todas** as `entrada` da mesma tela, por `id`).

Teclado com foco: Tab passa de uma entrada para outra; Enter numa entrada chama a `acao` dela;
setas ↑/↓ mudam o item da lista selecionada; Enter na lista chama a `acao`; Esc chama `esc` da raiz.
