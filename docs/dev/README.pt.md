# multiSIX — manual do desenvolvedor de recursos

O multiSIX é a plataforma. Scripts de jogo (empregos, inventário, lojas) são do **dono do servidor**:
aqui está o que ele usa para escrevê-los, no mesmo formato do FiveM.

Exemplos prontos: [`docs/examples`](../examples) (hello, comando de chat, NUI, loadscreen e um `server.cfg`).
Nativas do jogo disponíveis: [`docs/NATIVES.md`](../NATIVES.md) (gerado).

## 1. Servidor: `server.cfg`

```
leonida-server +exec server.cfg
```

| Linha | Efeito |
|---|---|
| `endpoint_add_udp "0.0.0.0:30120"` | porta (UDP do jogo + TCP do HTTP) |
| `sv_hostname "Nome"`, `sv_maxclients 48` | nome e vagas |
| `set k v` / `sets k v` | convar só do servidor (`GetConvar`) |
| `setr k v` | convar replicado: vai também para os clientes (`GetConvar` no client_script) |
| `setr sixm_<chave> <valor>` | configuração do MUNDO do cliente (qualquer chave do `sixm.ini`, menos as locais do jogador: teclas, voz, gráficos, conexão). Vai para o cliente pelo `__lv:config` ao entrar e na hora em que muda (`servidor_cfg.rs`). |
| `ensure x` / `start x` / `stop x` | recursos |
| `add_ace group.admin command.kick allow\|deny`, `remove_ace` | permissões |
| `add_principal identifier.license:… group.admin`, `add_principal group.a group.b` | quem está em qual grupo / herança |
| `exec outro.cfg` | inclui outro arquivo |

Os mesmos comandos funcionam no console do servidor e com `ExecuteCommand` (ex.: `setr` muda na hora e
manda para quem está conectado). `test_ace identifier.name:Fulano command.kick` mostra allow/deny.
O `server.json` antigo continua funcionando igual; a API abaixo só liga com `"platform": true` nele
(ou automaticamente com `server.cfg`).

## 2. Recurso: `fxmanifest.lua`

```lua
fx_version 'cerulean'        -- aceito e ignorado
game 'gta6'                  -- aceito e ignorado
shared_script 'config.lua'
server_scripts { 'server/*.lua' }
client_script 'client.lua'
files { 'html/*' }
ui_page 'html/index.html'
dependency 'outro'
loadscreen 'tela.json'                  -- tela de carregamento do servidor (ver 6)
loadscreen_manual_shutdown 'yes'
```

Arquivos de cliente são baixados com SHA-256 e guardados em cache (`mods\sixm-cache`): só o que mudou baixa de novo.

## 3. API (servidor e cliente)

| Grupo | Funções |
|---|---|
| Threads | `Citizen.CreateThread`, `Citizen.Wait`, `Citizen.SetTimeout`, `CreateThread`, `Wait`, `SetTimeout`, `GetGameTimer` |
| Eventos | `AddEventHandler`, `RegisterNetEvent`, `TriggerEvent`, `TriggerServerEvent`, `TriggerClientEvent(nome, alvo|-1, ...)`, `TriggerLatent*Event`, `CancelEvent`. Argumentos até 8 KB por evento; 60 eventos/s por jogador. |
| Exports | `exports('Nome', fn)`, `exports.outro:Nome(...)` (servidor e cliente) |
| State bags | `GlobalState.x`, `Player(src).state.x`, `Entity(id).state.x`, `state:set(k, v, replicado)`, `AddStateBagChangeHandler(chave, bag, fn)`, `LocalPlayer.state` (cliente). O servidor manda; escrita no cliente é só local. Até 16 KB por valor, 256 chaves por bag. |
| Convars | `GetConvar`, `GetConvarInt`, `GetConvarFloat`, `GetConvarBool` (servidor), `SetConvar`, `SetConvarReplicated` |
| Comandos | `RegisterCommand(nome, fn, restrito)` — restrito exige `command.<nome>` por ACE; `IsPlayerAceAllowed`, `IsPrincipalAceAllowed` |
| KVP | `SetResourceKvp(Int/Float)`, `GetResourceKvpString/Int/Float`, `DeleteResourceKvp`, `StartFindKvp/FindKvp/EndFindKvp` (servidor: `kvp/<recurso>.json`; cliente: no PC do jogador) |
| HTTP | `PerformHttpRequest(url, cb, método, corpo, cabeçalhos)` — `http://` e `https://` (Windows: WinHTTP; Linux: precisa do programa `curl`). `SetHttpHandler(function(req, res) res.send('oi') end)` responde em `http://ip:porta/<recurso>/...`; `req.body`, `req.headers` e `req.setDataHandler` trazem o corpo (até 1 MB) |
| Conexão | `AddEventHandler('playerConnecting', function(nome, setKickReason, deferrals) deferrals.defer() ... deferrals.done([motivo]) end)` — o texto de `update` aparece para o jogador (tela de carregamento do jogo e do launcher); limite 120 s |
| Routing buckets | `SetPlayerRoutingBucket`, `GetPlayerRoutingBucket`, `SetEntityRoutingBucket`, `GetEntityRoutingBucket` — implementados pelo sync v2 (`authority.h`; com `"sync": 2`) |
| Nativas (cliente) | `Citizen.InvokeNative(hash, ..., Citizen.ResultAsInteger/Float/Vector/Entity/Bool())` — só as da tabela medida; o jogador liga com `scripts_natives = 1` (ou 2). Hash desconhecido = erro claro |
| NUI (cliente) | `ui_page 'html/index.html'` + `files {...}`: a página HTML/JS roda no `multisix-nui.exe` (WebView2/Chromium, como o CEF do FiveM) e aparece por cima do jogo. `SendNUIMessage` → `window.addEventListener('message')`; `fetch('https://<recurso>/<nome>', {method:'POST', body})` → `RegisterNUICallback(nome, function(data, cb) cb(resposta) end)`; `SetNuiFocus(teclado, mouse)`. Também existem as telas declarativas `SetUi`/`RemoveUi` (`docs/scripts-nui.md`) |

## 4. Rodar sem o jogo (Linux)

```
./build-linux.sh && ./build-linux/platform_tests docs/examples
```
Sobe o servidor de verdade com os recursos, conecta clientes de rede de verdade (jogo falso) e confere tudo acima.

## 5. O que NÃO foi visto dentro do GTA VI

Nada desta API foi testado dentro do jogo ainda: os testes usam servidor e rede reais com um jogo falso.

## 6. Tela de carregamento

Só existe se um recurso declarar `loadscreen`. Sem isso o cliente não desenha nada por cima do jogo
(a tela de brilho/calibração da primeira vez sempre aparece; na primeira entrada no PC nada a esconde).
Um `.html` roda no `multisix-nui.exe` como no FiveM e recebe `{eventName:'loadProgress', loadFraction}` por `message`.
Um `.json` (`title`, `text`, `rules`, `color`, `image`) usa o desenho nativo. Com `loadscreen_manual_shutdown 'yes'`
ela fica até um client_script chamar `ShutdownLoadingScreenNui()` (no máximo 120 s).
