# Sistema de resources (como funciona por dentro)

Guia de uso completo (API, NUI, mapas): [SCRIPTS.md](SCRIPTS.md). Aqui está o ciclo de vida, os eventos entre
servidor e cliente, os **exports** entre recursos e o que acontece quando um script dá erro.

Código: `online/server/resources.cpp` (servidor), `online/script/runtime.cpp` (Lua de cada recurso),
`online/script/client_resources.cpp` (cliente). Testes: `online/tests/script_tests.cpp`.

## 1. Manifest

Cada pasta com `fxmanifest.lua` (ou o antigo `__resource.lua`) dentro de `resources/` é um recurso.
Pastas `[entre colchetes]` são só categorias.

| Diretiva | Efeito |
|---|---|
| `server_script(s)` | roda só no servidor (aceita `*` e `**`) |
| `client_script(s)` | baixado e rodado em cada jogador |
| `shared_script(s)` | roda nos dois lados, antes dos outros |
| `file(s)`, `ui_page`, `stream/` | publicados para download |
| `map` | JSON com props/veículos/peds/spawns |
| `dependency` / `dependencies` | inicia esses recursos antes (dependência circular dá erro) |
| `server_export 'Nome'` | a função **global** `Nome` do servidor vira export |
| `export 'Nome'` / `client_export 'Nome'` | idem no cliente |
| `version`, `description`, `author`… | metadados (`GetResourceMetadata`) |

O manifest é relido a cada `start`/`restart`: editou, reiniciou, pegou.

## 2. Ciclo de vida e console

```
start loja     -> inicia banco (dependency) e depois loja
stop banco     -> onResourceStop, apaga comandos e entidades do banco, destrói o Lua dele
restart banco  -> stop + start (estado em memória volta do zero)
ensure x       -> inicia, ou reinicia se já estava rodando
refresh        -> procura recursos novos
resources      -> lista ([rodando]/[parado])
help           -> lista estes comandos
```

Ao iniciar: novo Lua isolado → `shared_script` → `server_script` → exports do manifest → mapas →
evento `onResourceStart(nome)` para **todos** os recursos → clientes recebem o índice novo e baixam só o que mudou.
Ao parar: `onResourceStop(nome)` → comandos e entidades do recurso somem → Lua fechado.
`StartResource`/`StopResource` dentro de um script são executados no próximo tick (nunca no meio do próprio script).

## 3. Eventos servidor <-> cliente

| De → para | Quem manda | Quem recebe |
|---|---|---|
| servidor → servidor | `TriggerEvent(nome, ...)` | `AddEventHandler(nome, fn)` em qualquer recurso |
| cliente → servidor | `TriggerServerEvent(nome, ...)` | só se o servidor fez `RegisterNetEvent(nome)`; `source` = id do jogador |
| servidor → cliente | `TriggerClientEvent(nome, alvo, ...)` (`-1` = todos) | `RegisterNetEvent(nome, fn)` no cliente |
| cliente → cliente (local) | `TriggerEvent` | `AddEventHandler` |

Argumentos viajam como JSON (até 4 KB, 60 eventos/s por jogador). `vector3` vira `{x,y,z}` e volta `vector3`.
Funções não atravessam. Eventos de cliente sem `RegisterNetEvent` são ignorados e aparecem no log.

## 4. Exports entre recursos

```lua
-- no recurso banco (server.lua)
exports('AddSaldo', function(jogador, valor) ... return true, novo end)
exports.RemoveSaldo = function(jogador, valor) ... end      -- mesma coisa
function GetSaldo(j) return ... end                         -- + server_export 'GetSaldo' no fxmanifest

-- em outro recurso
local ok, novo = exports.banco:AddSaldo(source, 100)
local s = exports['banco'].GetSaldo(source)
```

- Chamada **síncrona**, retorna vários valores. Funciona igual no servidor e no cliente (cada lado só vê
  os recursos do próprio lado).
- Argumentos e retornos são copiados como JSON: tabelas e `vector3` passam, **funções viram `nil`**.
- Erro dentro do export, export inexistente ou recurso parado viram erro Lua em quem chamou:
  use `pcall(function() return exports.banco:X() end)` quando o outro recurso pode estar fora.
- Dentro de um export não dá para usar `Wait` (dá erro). Se precisar esperar, use um evento.
- Exports encadeados (A chama B que chama A…) param em 16 níveis, com erro em vez de travar.
- Os exports somem quando o recurso para e voltam no `start`.

## 5. Sandbox e erros

- Cada recurso tem seu próprio Lua 5.4: sem `io`, `require`, `dofile`, `os.execute`, bytecode.
- Memória: 256 MB por recurso no servidor, 128 MB no cliente.
- Loop sem `Wait`: interrompido com "rodou tempo demais sem pausar"; só aquela corrotina morre.
- Qualquer erro (script, evento, comando, export, timeout) é registrado com arquivo e linha e
  **não derruba o servidor nem o recurso**: os outros handlers continuam rodando.
- Erro de sintaxe no fxmanifest: o recurso não inicia e o motivo aparece no `start`.

## 6. Exemplos

`online/server/resources/[exemplos]/`:

- **banco**: saldo por jogador em memória; exports `GetSaldo` (via manifest), `AddSaldo`, `RemoveSaldo`;
  evento `banco:pedirSaldo` (cliente→servidor) e `banco:saldo` (servidor→cliente); `/saldo`, `/darDinheiro` (admin);
  no cliente, export `MeuSaldo`.
- **loja**: `dependency 'banco'`; `/comprar cone|carro` e evento `loja:comprar` cobram pelo
  `exports.banco:RemoveSaldo` e criam o item na frente do jogador; se o banco estiver parado responde
  "Banco fora do ar" em vez de quebrar; `/loja` (local no cliente) lista os preços do `shared_script`.

Para usar: adicione `"loja"` em `"resources"` no `server.json` (o banco vem junto) ou digite `ensure loja`.

## 7. Limites honestos

- Nada disto foi testado dentro do GTA VI: os testes rodam servidor + cliente de rede de verdade, mas com
  um jogo falso. Criar veículos/props no jogo depende da integração do cliente.
- Não existe callback assíncrono de servidor (estilo `lib.callback`): use par de eventos.
- Estado só em memória (sem banco de dados ainda).
