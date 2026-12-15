# Scripts, mapas e props (recursos estilo FiveM)

O servidor do Leonida VI Online roda **recursos** do mesmo jeito que o FiveM: cada recurso é uma pasta
com um `fxmanifest.lua`, scripts em **Lua 5.4** e, se quiser, mapas, arquivos e modelos para os jogadores
baixarem. Quem já fez script de FiveM vai reconhecer quase tudo: `RegisterCommand`, `AddEventHandler`,
`TriggerClientEvent`, `Citizen.CreateThread`, `Wait`, `CreateVehicle`…

> **NUI (HTML/CSS/JS na tela):** suportada no cliente com o WebView2 — veja a [seção 6](#6-nui-páginas-htmlcssjs).
>
> **O que funciona hoje e o que depende do jogo.** Tudo que é do servidor funciona de verdade: scripts,
> comandos, eventos, veículos/props/peds sincronizados por proximidade, mapas, download dos arquivos
> para os jogadores (com conferência de SHA-256). O **cliente de teste** (`LeonidaClient.exe`) roda os
> `client_script`, mostra carros, props e peds no mapa visto de cima e baixa os arquivos de `stream/`.
> **Fazer o modelo 3D aparecer dentro do GTA VI** precisa de uma integração com o jogo (o "adaptador",
> veja `online/README.md`), que este projeto não faz.

---

## 1. Teste rápido (5 minutos)

1. Abra a pasta do servidor (`leonida-server.exe`, `server.json` e a pasta `resources`).
2. Dê dois cliques em `leonida-server.exe`. A janela mostra:
   ```
   [comandos] carregado — 8 comandos
   recurso iniciado: comandos
   [praia-props] mapa map.json: 40 entidades, 3 spawnpoints
   recurso iniciado: praia-props
   ...
   ```
3. Abra o `LeonidaClient.exe`, aperte **F8** e digite:
   ```
   name SeuNome
   connect 127.0.0.1:30120
   ```
4. Ainda no F8 (ou no chat com `/`), teste:
   ```
   ajuda
   car adder
   prop prop_beach_parasol_01
   pos
   hora
   players
   hud
   dv
   ```
   Feche o F8 (F8 ou Esc) e veja os carros (retângulos laranja), props (losangos azuis) e peds (pontos
   amarelos) no mapa. Use a roda do mouse para dar zoom.
5. No console do servidor:
   ```
   resources
   entities
   restart praia-props
   stop meu-hud
   anunciar Olá do console!
   ```

### Jogar com um amigo pelo Radmin VPN

1. Os dois instalam o **Radmin VPN** e entram na **mesma rede** (um cria, o outro entra com nome e senha).
2. Quem hospeda roda `LIBERAR-FIREWALL.bat` uma vez (como administrador) e depois `INICIAR-SERVIDOR.bat`.
   Se o Windows perguntar, permita o acesso em redes **privadas e públicas** (o Radmin costuma ser "pública").
3. No Radmin, copie o **seu IP** (começa com `26.`).
4. O amigo abre o `LeonidaClient.exe`, aperta F8 e digita `connect 26.x.x.x:30120` (o seu IP do Radmin).
5. Quem hospeda também entra, pelo `connect 127.0.0.1:30120`.

Os comandos restritos (como `/anunciar`) só funcionam para quem tem permissão (veja "Administração" abaixo).

---

## 2. Onde ficam os recursos

```
servidor/
├─ leonida-server.exe
├─ server.json
└─ resources/
   ├─ [exemplos]/              ← pasta entre [colchetes] = só uma categoria, para organizar
   │  ├─ comandos/
   │  │  ├─ fxmanifest.lua
   │  │  ├─ config.lua         (shared_script)
   │  │  ├─ server.lua         (server_script)
   │  │  └─ client.lua         (client_script)
   │  ├─ praia-props/          (mapa: props, veículos, peds e spawnpoints)
   │  ├─ meu-hud/              (só client_script: HUD)
   │  └─ carro-custom/         (carro "add-on": stream/ + data/*.meta)
   └─ meu-recurso/
```

No `server.json`:

```json
"resourcesDir": "resources",
"resources": ["comandos", "praia-props", "meu-hud", "carro-custom"],
"admins": ["Brau"],
"convars": { "minha_config": "valor" }
```

`resources` é a lista que o servidor dá `ensure` ao iniciar (igual às linhas `ensure` do `server.cfg` do FiveM).

### Comandos do console do servidor

| Comando | O que faz |
|---|---|
| `resources` | lista os recursos encontrados e se estão rodando |
| `ensure <nome>` | inicia (ou reinicia, se já estiver rodando) |
| `start <nome>` / `stop <nome>` / `restart <nome>` | igual ao FiveM |
| `refresh` | procura recursos novos ou com `fxmanifest.lua` alterado |
| `entities` | quantos veículos, props e peds existem |
| `help` | lista os comandos do console |
| `status`, `say <texto>`, `quit` | básico |
| `players`, `kick`, `ban`, `unban`, `bans`, `whitelist`, `password`, `setgroup`, `perms`, `audit` | administração (abaixo) |
| qualquer outro | comando criado com `RegisterCommand` (sem a barra), com `source = 0` |

Ciclo de vida, eventos e **exports entre recursos**: veja [RESOURCES.md](RESOURCES.md).

Editou um script? Salve e digite `restart <nome>`. Os jogadores conectados baixam a versão nova sozinhos.

### Administração (grupos, ban, whitelist, senha)

Tudo no `server.json` (exemplo completo em `online/server/server.example.json`):

```json
"password": "",
"whitelist": { "enabled": false, "identifiers": ["name:Brau", "ip:26.10.20.30"] },
"admin": {
  "groups": {
    "user":      { "inherits": [], "permissions": [] },
    "moderator": { "inherits": ["user"], "permissions": ["command.kick", "command.ban", "command.unban", "command.bans", "command.players", "command.say", "command.perms"] },
    "admin":     { "inherits": ["moderator"], "permissions": ["*"] }
  },
  "principals": { "ip:26.10.20.30": "admin", "name:Ana": "moderator" },
  "logins": [ { "group": "admin", "secretSha256": "<sha256 do segredo>" } ],
  "bansFile": "bans.json",
  "auditFile": "audit.log"
}
```

- **Identificadores**: `ip:1.2.3.4` (de onde o jogador conectou) e `name:Nome`. O nome qualquer um escolhe,
  então `name:` serve para ban/whitelist de gente comum, mas **não** para dar poder. Para admin use `ip:` (ex.: IP
  do Radmin) ou `logins`: o admin digita `/login <segredo>` no chat e ganha o grupo até sair. Gere o hash com
  `printf '%s' 'meu segredo' | sha256sum`.
- **Permissões**: `command.<comando>` para cada comando (de admin ou `RegisterCommand(..., true)`), `*` = tudo,
  `command.*` = prefixo, `-command.ban` = nega (a negação vence). Todos estão no grupo `user`.
  `admin.immune`: não pode ser expulso/banido por quem não é o console (o grupo `admin` tem por causa do `*`).
- No exemplo `principals` vem vazio de propósito: não coloque `ip:127.0.0.1` como admin se o servidor fica atrás
  de túnel/proxy (playit, ngrok…), porque aí todo mundo chega com esse IP.
- A lista antiga `"admins": ["Nome"]` ainda funciona: vira `name:Nome` -> `admin`.
- **Senha**: o cliente manda no Hello (campo `password` do `lvnet::Client`). 5 senhas erradas do mesmo IP em 1 minuto
  bloqueiam esse IP por 1 minuto.

| Comando (console, ou `/comando` no chat com permissão) | O que faz |
|---|---|
| `players` | lista ids, nomes e identificadores |
| `kick <id> [motivo]` | expulsa |
| `ban <id\|ip:…\|name:…> <30m\|2h\|7d\|1w\|perm> [motivo]` | bane (pelo id bane o IP e o nome; offline pelo identificador) |
| `unban <#n\|identificador>` / `bans` | remove / lista bans ativos (gravados em `bansFile`) |
| `whitelist on\|off\|add <ident>\|remove <ident>\|list` | whitelist (mudanças valem até reiniciar; para ficar, edite o json) |
| `password <nova>\|off` | troca/desliga a senha até reiniciar |
| `setgroup <ident> <grupo\|none>` | dá um grupo até reiniciar (ninguém dá grupo com mais poder que o seu) |
| `perms [id]` / `audit [n]` | grupos de um jogador / últimas ações |
| `say <mensagem>` | aviso do servidor para todos |
| `login <segredo>` / `logout` | só no chat (5 segredos errados seguidos = expulso) |

Toda ação de admin (e cada tentativa negada) vai para o `audit.log`: data, quem, ação, detalhes. Senhas e
segredos nunca são gravados.

---

## 3. `fxmanifest.lua`

```lua
fx_version 'cerulean'
game 'leonida'            -- aceita qualquer valor; está aqui para compatibilidade

author 'Você'
description 'O que o recurso faz'
version '1.0.0'

shared_script 'config.lua'               -- roda no servidor e no cliente
server_scripts { 'server/*.lua' }        -- só no servidor (nunca é enviado aos jogadores)
client_scripts { 'client/main.lua' }     -- baixado e rodado por cada jogador

files { 'html/**', 'data/*.meta' }       -- arquivos extras enviados aos jogadores
dependency 'comandos'                    -- inicia esse antes

this_is_a_map 'yes'
map 'map.json'                           -- mapa (veja a seção 7)
```

- Globs: `*` = qualquer nome numa pasta, `**` = qualquer coisa, inclusive subpastas.
- Tudo dentro de `stream/` vai para os jogadores automaticamente (como no FiveM).
- `server_script` **nunca** é enviado ao cliente, mesmo que um glob de `files` pegue o arquivo.
- Caminhos com `..` ou absolutos são recusados.
- Diretivas que o servidor não usa (`data_file`, `ui_page`, `lua54`…) são aceitas e ficam disponíveis em
  `GetResourceMetadata`.

---

## 4. API do servidor (`server_script`)

### Básico (servidor e cliente)

| Função | Observação |
|---|---|
| `print(...)` | aparece no console do servidor como `[recurso] ...` (no cliente, no F8) |
| `Citizen.CreateThread(fn)` / `CreateThread(fn)` | roda `fn` numa corrotina |
| `Wait(ms)` / `Citizen.Wait(ms)` | pausa a corrotina (eventos e comandos também podem usar) |
| `SetTimeout(ms, fn)` | chama `fn` depois de `ms` |
| `GetGameTimer()` | milissegundos desde que o servidor/cliente abriu |
| `GetCurrentResourceName()` | nome do recurso |
| `AddEventHandler(nome, fn)` → id | ouve um evento |
| `RemoveEventHandler(id)` | |
| `RegisterNetEvent(nome [, fn])` | libera o evento para vir **da rede** (cliente → servidor ou servidor → cliente) |
| `TriggerEvent(nome, ...)` | evento local, para todos os recursos do mesmo lado |
| `CancelEvent()` / `WasEventCanceled()` | |
| `vector3(x, y, z)` | `+ - *`, `#(a - b)` = distância, `tostring` |
| `json.encode(t)` / `json.decode(s)` | |

Variável global `source`: id do jogador que causou o evento/comando (0 = console). **Guarde numa
`local` antes de `Wait`/`SetTimeout`**, porque outro evento pode mudá-la.

### Jogadores

| Função | |
|---|---|
| `GetPlayers()` | lista de ids (strings, como no FiveM) |
| `GetPlayerName(id)`, `GetPlayerPing(id)`, `GetPlayerEndpoint(id)` | |
| `GetPlayerPed(id)` | o "ped" do jogador (mesmo número do id) |
| `DropPlayer(id, motivo)` | expulsa |
| `IsPlayerAceAllowed(id, permissao)` | `true` se os grupos do jogador dão a permissão (padrão `"command"`) |
| `SetPlayerVoiceMuted(id, true/false)` (ou `MumbleSetPlayerMuted`) | ninguém ouve esse jogador no chat de voz |
| `IsPlayerTalking(id)` | `true` se o jogador está falando agora |

### Comandos e eventos

```lua
RegisterCommand('nome', function(source, args, raw) ... end, restrito)
TriggerClientEvent('evento', alvo, ...)   -- alvo = id do jogador ou -1 (todos)
```

- `/nome` no chat ou `nome` no F8 do jogador chamam o comando com `source` = id do jogador.
- No console do servidor, `source` = 0.
- `restrito = true`: só o console e quem tem a permissão `command.<nome>`.
- `TriggerClientEvent('chat:addMessage', alvo, { color = {r,g,b}, args = {'Autor', 'texto'} })` escreve no chat.
- Limites do chat (valem também para `/comandos`): 200 bytes por mensagem (o servidor corta sem partir letra com acento e tira caracteres de controle) e 5 mensagens seguidas, depois uma a cada 1,5 s. Quem passa disso recebe um aviso e a mensagem não chega a ninguém nem ao `chatMessage`.

### Entidades (veículos, props, peds)

| Função | |
|---|---|
| `CreateVehicle(modelo, x, y, z, heading, ...)` → entidade | modelo = nome (`'adder'`) ou número |
| `CreateObject(modelo, x, y, z, ...)` / `CreateObjectNoOffset` | prop |
| `CreatePed(tipo, modelo, x, y, z, heading, ...)` | |
| `DeleteEntity(e)`, `DoesEntityExist(e)` | |
| `GetEntityCoords(e)` → vector3, `SetEntityCoords(e, x, y, z)` | num jogador, teleporta |
| `GetEntityHeading(e)`, `SetEntityHeading(e, h)` | graus, 0 = norte |
| `GetEntityRotation(e)`, `SetEntityRotation(e, pitch, roll, yaw)` | |
| `GetEntityForwardVector(e)` → vector3 | direção para onde olha |
| `GetEntityModel(e)`, `GetEntityType(e)` | tipo: 1 ped, 2 veículo, 3 objeto |
| `GetAllVehicles()`, `GetAllObjects()`, `GetAllPeds()` | |

As entidades são do servidor: aparecem para todos os jogadores num raio de `cullRadius` (424 m) e somem
sozinhas quando o recurso que as criou para.

### Combate (vida, colete, tiro, morte)

O servidor é o dono da vida e do colete de cada jogador. O cliente só avisa "atirei em fulano" e o servidor
confere antes de tirar vida: arma na mão, cadência (tiros por minuto), distância, se o alvo está na linha do tiro
e o dano máximo por tiro. Quem manda tiro inválido demais é removido. O cliente nunca consegue se curar sozinho.
O servidor não conhece as paredes do mapa, então tiro através de parede não é barrado.

| Função | |
|---|---|
| `GetEntityHealth(ped)`, `GetEntityMaxHealth(ped)` | vida que o servidor tem |
| `SetEntityHealth(ped, vida)` | cura/tira vida; `0` mata |
| `GetPedArmour(ped)`, `SetPedArmour(ped, colete)` | colete absorve o dano antes da vida |
| `ApplyDamageToPed(ped, dano, atacante)` | dano por script (atacante é opcional) |
| `IsEntityDead(ped)` | |
| `GetSelectedPedWeapon(ped)` | hash da arma na mão; `4294967295` = o cliente ainda não sabe ler |

| Evento | Argumentos |
|---|---|
| `lv:playerDamaged` | vítima, atacante, arma, dano, vida, colete, zona (0 corpo, 1 cabeça, 2 membro) |
| `lv:playerDied` | vítima, assassino (`65535` = ninguém: queda, carro...), arma, ms até renascer |
| `lv:playerRespawned` | jogador |

Ajustes no `server.json`:

```json
"combat": {
  "enabled": true,
  "maxHealth": 200, "maxArmor": 100,
  "respawnSeconds": 5, "spawnProtectionSeconds": 3,
  "maxDamagePerShot": 150,
  "fallback": { "damage": 25, "rpm": 600, "range": 150, "headMult": 2, "limbMult": 0.75 },
  "weapons": { "0x1B06D571": { "damage": 40, "rpm": 300, "range": 60 } }
}
```

`weapons` usa o hash da arma como chave; arma fora da lista usa `fallback`. Os hashes das armas do jogo ainda
não foram medidos, então por enquanto todas as armas usam `fallback`.

**No jogo, hoje:** o cliente (com `combat = 1` no `sixm.ini`) só avisa o servidor quando você morre e te leva ao
ponto de renascer. Ler vida/colete/arma e detectar tiro dentro do jogo ainda depende de medições
(lista em `multiplayer/crates/client/src/game.rs`, módulo `combat`).

### Configuração e recursos

`GetConvar(nome, padrão)`, `GetConvarInt(nome, padrão)` (lista `"convars"` do `server.json`),
`GetResourceState(nome)`, `GetNumResources()`, `GetResourceByFindIndex(i)`,
`GetResourceMetadata(recurso, chave, i)`, `LoadResourceFile(recurso, caminho)`,
`SaveResourceFile(recurso, caminho, texto)` (grava dentro da pasta do recurso; devolve `true`/`false`),
`StartResource(nome)`, `StopResource(nome)`, `ExecuteCommand('restart mapa')`.

### Eventos do servidor

| Evento | Argumentos | |
|---|---|---|
| `playerJoining` | — (`source` = jogador) | |
| `playerDropped` | motivo | o nome ainda funciona aqui |
| `chatMessage` | source, autor, texto | `CancelEvent()` bloqueia a mensagem |
| `onResourceStart` / `onResourceStop` | nome do recurso | também `onServerResourceStart/Stop` |

---

## 5. API do cliente (`client_script`)

Além das funções básicas:

| Função | |
|---|---|
| `TriggerServerEvent(nome, ...)` | o servidor só recebe se tiver `RegisterNetEvent(nome)` |
| `RegisterCommand(nome, fn)` | comando **local** (roda no PC do jogador, nem vai ao servidor) |
| `ExecuteCommand('car adder')` | comando local, ou do servidor se não houver local |
| `PlayerId()`, `PlayerPedId()`, `GetPlayerPed(-1)` | você |
| `GetPlayerName(id)`, `GetPlayerServerId(id)`, `GetActivePlayers()` | |
| `GetEntityCoords(e)`, `GetEntityHeading(e)`, `GetEntityForwardVector(e)`, `GetEntityModel(e)`, `DoesEntityExist(e)` | jogadores e entidades no seu raio |
| `SetEntityCoords(PlayerPedId(), x, y, z)` | teleporta você |
| `GetGamePool('CVehicle' / 'CObject' / 'CPed')` | entidades do servidor perto de você |
| `ShowNotification(texto)` | aviso no topo da tela |
| `NetworkIsPlayerTalking(id)` / `MumbleIsPlayerTalking(id)` | `true` se o jogador está falando no chat de voz (`PlayerId()` = você) |
| `DrawText2D(x, y, texto, escala, r, g, b, a)` | texto na tela (0..1); chame **todo frame** num `Wait(0)`. Com `x > 0.5` alinha à direita |
| `TriggerEvent('chat:addMessage', { args = {'Autor', 'texto'} })` | escreve no chat |

Eventos do cliente: `onClientResourceStart`, `onClientResourceStop` e qualquer um que o servidor mandar
com `TriggerClientEvent` (precisa de `RegisterNetEvent` no cliente).

`DrawText2D` e `ShowNotification` são do Leonida: no FiveM o equivalente usa `SetTextFont` + `DrawText`
ou a NUI.

---

## 6. NUI (páginas HTML/CSS/JS)

Igual ao FiveM: cada recurso pode ter uma página web desenhada por cima do jogo, com fundo
transparente. Serve para menus, HUD, celular, inventário, loja, tela de login, etc.

```lua
-- fxmanifest.lua
ui_page 'html/index.html'                       -- entra no download sozinha
files { 'html/style.css', 'html/app.js', 'html/img/*.png' }   -- o resto (CSS, JS, imagens, fontes)
client_script 'client.lua'
```

| Lua (client_script) | Página (JS) |
|---|---|
| `SendNUIMessage({ action = 'abrir', carros = lista })` | `window.addEventListener('message', (e) => e.data.action)` |
| `RegisterNUICallback('spawn', function(data, cb) ... cb({ ok = true }) end)` | `` fetch(`https://${GetParentResourceName()}/spawn`, { method: 'POST', body: JSON.stringify({ modelo: 'adder' }) }) `` |
| `SetNuiFocus(true, true)` | a página recebe mouse e teclado (e mostra o cursor) |
| `SetNuiFocus(false, false)` | volta tudo para o jogo; a página continua visível (HUD) |
| `IsNuiFocused()` · `GetParentResourceName()` | `GetParentResourceName()` também existe na página |

- `$.post` do jQuery (XMLHttpRequest) também funciona, como nos scripts de FiveM.
- Pode usar bibliotecas de CDN (`<script src="https://...">`), Vue, React, fontes do Google, etc.
- O `data` do callback chega como tabela Lua (o JSON do `body`); o que você passa para `cb(...)` volta
  como JSON para a página. O callback pode usar `Wait`.
- **F8 sempre devolve o controle ao jogo**, mesmo se o script esquecer de tirar o foco.
- **F12** com a página em foco abre o DevTools (console do navegador) para depurar o HTML/JS.
- Os recursos iniciados depois ficam por cima dos anteriores.
- Precisa do **Microsoft Edge WebView2 Runtime**, que já vem no Windows 10 e 11 (se faltar, o F8 avisa
  "NUI desligada" e o resto do jogo funciona normalmente). O `WebView2Loader.dll` fica ao lado do
  `LeonidaClient.exe`.
- Digite `nui` no F8 para ver o estado.

Exemplo pronto: `resources/[exemplos]/garagem-nui` (adicione `"garagem-nui"` em `"resources"` no `server.json`) — `/garagem` abre um menu com busca, categorias e
teclado (Enter, setas, Esc); o servidor confere o modelo pedido antes de criar o carro. Tem também um
HUD em HTML no canto, sempre visível.

> No GTA VI, a página aparece por cima da janela do jogo. Desenhar dentro da imagem do próprio jogo
> (tela cheia exclusiva) depende da integração com o jogo.

---

## 7. Mapas (props, veículos e peds fixos)

No `fxmanifest.lua`: `map 'map.json'`. O arquivo aceita comentários `//`:

```json
{
  "spawnpoints": [ { "x": -10, "y": 30, "z": 7.5, "heading": 0 } ],
  "objects":  [ { "model": "prop_beach_parasol_01", "x": -60, "y": 70, "z": 6.5, "heading": 0, "pitch": 0, "roll": 0 } ],
  "vehicles": [ { "model": "infernus", "x": -40, "y": 20, "z": 7.2, "heading": 90 } ],
  "peds":     [ { "model": "a_f_y_beach_01", "x": 2, "y": 88, "z": 6.8, "heading": 180 } ]
}
```

- Coordenadas em metros, heading em graus (0 = norte). Use `/pos` para descobrir onde você está.
- Quem entra no servidor nasce num spawnpoint sorteado entre os mapas rodando.
- `restart praia-props` recria tudo; `stop praia-props` apaga para todo mundo.

---

## 8. Carros e props "add-on" (stream)

Igual ao FiveM: coloque os arquivos do modelo em `stream/` e os metadados em `files`:

```
carro-custom/
├─ fxmanifest.lua     files { 'data/vehicles.meta', 'data/carvariations.meta' }
├─ data/vehicles.meta
├─ stream/vicecruiser.yft, vicecruiser.ytd …
└─ server.lua         CreateVehicle('vicecruiser', ...)
```

Ao entrar, cada jogador baixa esses arquivos para
`%LOCALAPPDATA%\LeonidaVI\cache\servers\<ip_porta>\<recurso>\` e confere o SHA-256. Da próxima vez só baixa o
que mudou. Carregar o modelo dentro do jogo é papel da integração com o GTA VI (os formatos de modelo
do GTA VI ainda não são públicos).

---

## 9. Limites e segurança

- Cada recurso roda num Lua isolado: sem `io`, `os.execute`, `require`, `dofile` nem bytecode.
- Limite de memória por recurso: 256 MB no servidor, 128 MB no cliente.
- Um loop sem `Wait` é interrompido com o erro *"o script rodou tempo demais sem pausar"* e o servidor segue.
- Erros aparecem com arquivo e linha: `[comandos] erro em comando /car: comandos/server.lua:21: …`.
- Eventos vindos de jogadores só chegam se o recurso fez `RegisterNetEvent`.
  Os argumentos são JSON (até 4 KB) e há limite de 60 eventos por segundo por jogador.
  **Nunca confie no cliente**: confira tudo no servidor (dinheiro, permissões, posições).
- `name:` confere o **nome** do jogador, e qualquer um escolhe qualquer nome: para dar poder use `ip:` ou
  `/login`. Ainda não existe conta/licença por jogador.
- `/files/` só serve o que o `fxmanifest` publicou.

## 10. Diferenças em relação ao FiveM

- Não há `server.cfg`: a configuração é o `server.json`.
- ACE/principals simplificados no `server.json` (`admin.groups`/`admin.principals`), sem `add_ace` no console.
- Mapas em JSON (o FiveM usa `.lua`/`.ymap`).
- NUI: uma página por recurso (o FiveM usa iframes numa página só); `SendNUIMessage`, `RegisterNUICallback`,
  `SetNuiFocus`, `fetch`/`$.post` funcionam igual. `SetNuiFocusKeepInput` e `nui://` ainda não existem.
- Natives do jogo (`GetHashKey`, `TaskWarpPedIntoVehicle`, armas, animações…) dependem da integração com o
  GTA VI e ainda não existem.
