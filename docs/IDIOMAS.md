# Idiomas (languages) do multiSIX

**Inglês é o idioma principal (padrão).** Português do Brasil (`pt`) e francês (`fr`) são opções que o jogador escolhe.
Tudo o que estiver sem tradução cai para o inglês; o que estiver sem inglês mostra a própria chave (nunca fica vazio).

Conferir tudo de uma vez (faltas, chaves diferentes, `{1}` trocados, cópias do `locale.lua`):

```
python3 scripts/i18n-check.py
```

## Como o jogador escolhe

1. No launcher: botão **EN / PT / FR** no topo (ao lado da engrenagem) ou **Configurações > Idioma**. Vale na hora.
2. O launcher guarda em `%APPDATA%\LeonidaVIOnline\settings.json` (`"language": "en"|"pt"|"fr"`, padrão `en`) e grava
   `idioma = en|pt|fr` no `VODKA\mods\sixm.ini` (na abertura do launcher e quando o jogador troca).
3. O 6M-Setup (instalador/atualizador) lê o mesmo `settings.json` (primeira instalação: inglês).
4. No jogo: `net::parse_ini` lê `idioma` (cliente Rust, `multiplayer/crates/client/src/net/idioma.rs`); a tela nativa de
   carregamento (`carregando.rs`) já usa. Os scripts Lua leem com `__idioma()` e cada recurso com `locale.lua` manda o
   idioma ao servidor (`TriggerServerEvent('multisix:idioma', 'fr')`).
5. No servidor: cada jogador recebe as mensagens no idioma dele (`TP(src, ...)`). Antes do cliente mandar (logo ao
   entrar) vale o padrão do servidor: convar `"idioma"` do `server.json` (padrão `en`).

## Launcher (6M.exe e 6M-Setup.exe)

Duas tabelas, as duas com en/pt/fr:

| Onde | Arquivo | Chave |
|---|---|---|
| C++ (status, erros, caixinha "Conectando", telas ImGui, console F8, Discord, 6M-Setup) | `src/core/i18n_table.inc` | o texto em **português** escrito no código |
| Página HTML do launcher (`res/launcher-ui/`) | `res/launcher-ui/i18n.js` | nome curto (`act_play`) |
| Telas do instalador (`res/setup-ui/screens.html`) | dicionário `TX` dentro do próprio arquivo | nome curto |

### Adicionar um texto no C++

```cpp
A->status = tr("Baixando cliente");                                 // texto fixo
A->error = trf("Essa pasta não contém {1}.", {exe});                // com parâmetros ({1}..{9}, podem mudar de ordem)
```

e uma linha em `src/core/i18n_table.inc`:

```cpp
{"Essa pasta não contém {1}.", "That folder doesn't contain {1}.", "Ce dossier ne contient pas {1}."},
```

- Nunca compare texto traduzido (`progLabel.find("Baixando")` quebra em inglês): guarde um número/estado.
- ImGui: `tr("Salvar##btn")` traduz só o `Salvar` e mantém o `##btn`.
- Os testes (`tests/tests.cpp`) rodam em português e conferem a tabela inteira (en/fr não vazios, mesmos `{n}` e `%d`).

### Adicionar um texto na página do launcher

1. Em `res/launcher-ui/i18n.js`, a mesma chave nos três blocos (`en`, `pt`, `fr`): `minha_chave: 'Texto',`
   (use `’` em vez de `'` dentro do texto).
2. No HTML: `<span data-i18n="minha_chave">Texto</span>` (também `data-i18n-ph` para placeholder,
   `data-i18n-aria` para aria-label, `data-i18n-title`). No `app.js`: `t('minha_chave', parametro1)`.
3. Texto que o C++ manda pronto no estado (status, erros, toast) já vem traduzido pelo `tr()` do C++.

## Recursos Lua (servidor e cliente)

Cada recurso tem uma cópia de `locale.lua` (oficial: `docs/dev/locale.lua`, a cópia tem que ser igual) e uma pasta
`locales/` com `en.lua`, `pt.lua` e `fr.lua`:

```lua
-- fxmanifest.lua (nesta ordem; recurso só de cliente: client_script)
shared_script 'locale.lua'
shared_script 'locales/en.lua'
shared_script 'locales/pt.lua'
shared_script 'locales/fr.lua'

-- locales/en.lua
Locales.en = {
    balance = "Wallet: ${1} | Bank: ${2}",
}
```

| Função | Onde | O que faz |
|---|---|---|
| `T('chave', ...)` | cliente e servidor | cliente: idioma do jogador; servidor: idioma padrão do servidor |
| `TP(src, 'chave', ...)` | servidor | no idioma do jogador `src` (no cliente é igual a `T`) |
| `TL('fr', 'chave', ...)` | os dois | num idioma escolhido |
| `LangOf(src)` / `Lang()` | os dois | `'en'`, `'pt'` ou `'fr'` |

Parâmetros são `{1}`, `{2}`... (não `%s`): o tradutor pode mudar a ordem, e `%` no texto não quebra nada.
Funções que devolvem erro devem devolver a **chave** (e os parâmetros), e quem sabe o `src` traduz
(veja `Base.criarPersonagem` / `Base.mandarLista` no base-6m). No base-6m, `Base.aviso(src, 'chave', ...)` manda
no chat já traduzido; nomes de grupos/itens do `config.lua` têm chave opcional `group_<id>` / `item_<id>`.

Telas HTML (NUI) de um recurso: tenha um dicionário en/pt/fr na própria página e mande o idioma do `client.lua`:
`SendNUIMessage({ tipo = 'idioma', idioma = Lang() })` (exemplo: `ouro-ui/html/avisos.html`). A tela de carregamento
(loadscreen) abre antes dos scripts: usa o idioma do sistema e troca quando chega a mensagem.

### Adicionar um idioma novo (ex.: espanhol `es`)

1. `src/core/i18n.h/.cpp`: `Lang::Es`, `parseLang`, `langCode`, e uma 4ª coluna na `i18n_table.inc` (e em `pick`).
2. `res/launcher-ui/i18n.js`: bloco `es: {...}` e `['es', 'Español', 'ES']` em `LANGS`; `res/setup-ui/screens.html`: `TX.es`.
3. `multiplayer/crates/client/src/net/idioma.rs`: `Lang::Es` e o texto nas chamadas de `t(...)` (carregando.rs).
4. `docs/dev/locale.lua`: `es = true` em `LANGS` e copiar para os recursos; `locales/es.lua` em cada recurso.
5. `scripts/i18n-check.py`: incluir `es` nas listas. Rodar o script e os testes.

## O que falta: converter rp-base, rp-personagens e rp-roupas

Estes três estavam sendo reescritos por outro agente durante a criação do sistema, então continuam só em português.
Plano (fazer depois que o trabalho dele entrar na main):

1. Copiar `docs/dev/locale.lua` para cada um e pôr os `shared_script` acima no `fxmanifest.lua` (rp-personagens e
   rp-roupas: conferir se o script é só de cliente).
2. Trocar cada texto para o jogador por chave + `locales/en.lua`, `pt.lua` (o texto atual), `fr.lua`:
   - rp-base/server: `admin.lua` (~31 textos), `conexao.lua` (~24, inclusive motivos de recusa/whitelist: usar `TP(src, ...)`),
     `inventario.lua` (~12), `banco.lua` (~10), `personagens.lua` (~10), `core.lua`, `inicio.lua`, `chat.lua`, `status.lua`;
     `shared/regras.lua` (~10 mensagens de validação: devolver chave + parâmetros); `config.lua` (nomes de itens/grupos:
     chaves opcionais como no base-6m).
   - rp-base/client/main.lua (~28) e as telas `html/index.html` (~44), `html/app.js` (~31), `html/carregando.html` (~11):
     dicionário en/pt/fr na página (como `i18n.js` do launcher) e `SendNUIMessage({ tipo = 'idioma', idioma = Lang() })`.
   - rp-personagens/client.lua (~10) e a tela dele.
   - rp-roupas: `client.lua` (~30), `server.lua` (~11), `shared.lua`; `catalogo.lua` (~128 nomes de peças: chave por peça
     só se o dono quiser traduzir; senão fica o nome do catálogo).
3. Os testes (`online/tests/baserp_tests.cpp`) já fixam o servidor em português (`cfg.convars["idioma"] = "pt"`): os textos
   conferidos continuam valendo; acrescente um teste mandando `multisix:idioma` como no `base6m_tests` (teste "idioma").
4. Rodar `python3 scripts/i18n-check.py`, `./build-linux.sh` e `./build-linux/baserp_tests`.

## Linhas que faltam nos arquivos do cliente (entram no merge)

O Lua do cliente só recebe `__idioma()` com esta linha em `multiplayer/crates/client/src/scripts.rs`, logo depois de
`g.set("__cam_ok", ...)` (até lá o `locale.lua` usa inglês no cliente e não manda nada ao servidor):

```rust
        g.set("__idioma", lua.create_function(|_, ()| Ok(crate::net::idioma::codigo()))?)?;
```
