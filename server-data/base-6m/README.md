# Base 6M — servidor pronto (estilo base vRP)

É um servidor de RP básico já montado. Você liga e ele já tem: personagem, dinheiro, emprego, mochila, garagem, chat de RP e comandos de admin.

> Aviso honesto: isto foi testado com o servidor de verdade e jogadores de teste (sem o jogo aberto). Dentro do GTA VI ainda não foi testado.

## Como ligar

1. Compile o servidor (uma vez): na pasta do projeto, rode `./build-linux.sh` (Linux) ou use o `leonida-server.exe` do Windows.
2. Entre nesta pasta e ligue:

```
cd server-data/base-6m
../../build-linux/leonida-server
```

Tem que aparecer a linha `[base-6m] carregado: 4 grupos, 5 itens, spawn NÃO definido (veja config.lua)`.

3. Para ser admin, abra o `server.json` e ponha o seu nome do jogo em `"admins"`: `"admins": ["SeuNome"]`.

## O que o jogador faz

| Comando | O que faz |
|---|---|
| `/registrar Nome Sobrenome Idade` | cria o personagem (só na primeira vez) |
| `/rg` | mostra id, nome, idade, registro (RG), telefone e emprego |
| `/saldo` | dinheiro na carteira e no banco |
| `/depositar 100` · `/sacar 100` | carteira ⇄ banco |
| `/pix id 100` | manda do seu banco para o banco de outro |
| `/emprego` | mostra seu emprego |
| `/inv` · `/usar agua` · `/daritem id agua 1` | mochila |
| `/garagem` · `/retirar 1` · `/guardar` | seus carros |
| `/me texto` · `/do texto` | fala de RP, só quem está perto vê |
| `/ooc texto` | fala fora do RP, todo mundo vê |
| `/multar id 100` | só a polícia |
| `E` perto da loja (ou `/roupas`) | loja de roupas — ponto em `Config.lojasRoupa`; aplicar a roupa no boneco ainda depende de native não medida (`multiplayer/docs/loja-roupas.md`) |

O `id` desses comandos é o número do personagem (o `#1`, `#2`… do `/rg`).

## Comandos de admin

Só funciona para quem está em `"admins"` no `server.json` (e no console do servidor).

| Comando | O que faz |
|---|---|
| `/tp x y z` ou `/tp jogador` | teleporta |
| `/car modelo` | cria um carro na sua frente (`/car modelo guardar` também põe na sua garagem) |
| `/money jogador 500` | dá dinheiro na carteira (`/money jogador 500 banco` no banco; número negativo tira) |
| `/group jogador policia` | troca o emprego: `civil`, `policia`, `medico`, `admin` |
| `/item jogador agua 2` | dá item |
| `/kick jogador motivo` | expulsa |
| `/salvar` | salva tudo agora |

Aqui o `jogador` é o número de conexão (o que aparece em `status` no console), não o id do personagem.

## Onde mudar as coisas

Tudo fica em `resources/[base]/base-6m/config.lua`: dinheiro inicial, salários, empregos, itens, peso da mochila, distância do chat.

### Ponto de nascer — FALTA DEFINIR

`Config.spawn` está vazio de propósito: ninguém mediu ainda uma coordenada boa dentro do jogo, e eu não inventei uma. Enquanto estiver vazio, o servidor não move o jogador (ele fica onde o jogo colocar).

Como medir:
1. Entre no jogo e vá até o lugar onde todo mundo deve nascer.
2. Leia sua posição (o recurso de exemplo `comandos` tem o `/pos`).
3. Cole no `config.lua`: `Config.spawn = { x = ..., y = ..., z = ..., heading = ... }`.
4. Reinicie o servidor.

Depois de definido, o jogador que sair volta no último lugar onde estava.

### Modelos de carro

`/car` e `Config.veiculoInicial` aceitam qualquer nome de modelo, mas a base não traz nenhum nome pronto: use nomes que você confirmou que existem no jogo.

## Onde fica salvo

Em `resources/[base]/base-6m/dados/`: `personagens.json` (todo mundo) e `meta.json` (próximo id). Salva sozinho a cada 60 segundos, quando alguém sai e quando o servidor desliga. Para zerar o servidor, apague esses dois arquivos com ele desligado.

A conta hoje é reconhecida pelo **nome do jogador** (é a única coisa que o servidor sabe sobre quem entra). Quem entrar com outro nome cria outro personagem.

## Para quem programa: pontos de ligação

Outros recursos conversam com a base por eventos do servidor (`AddEventHandler`):

| Evento | Quando | Dados |
|---|---|---|
| `base6m:personagemCriado` | personagem novo | `src, personagem` |
| `base6m:nasceu` | jogador entrou/nasceu (aplicar roupa aqui) | `src, personagem` |
| `base6m:grupoMudou` | emprego trocado | `src, grupo` |
| `base6m:usouItem` | `/usar` | `src, item` |
| `base6m:veiculoRetirado` | `/retirar` | `src, entidade, {modelo, placa}` |
| `base6m:chatRP` | `/me /do /ooc` | `src, tipo, texto, quemEstaPerto` |
| `base6m:salvarTabela` | toda gravação | `nome, textoJson` |

Entradas (outro recurso dispara):

- Cliente → servidor: `TriggerServerEvent('base6m:criarPersonagem', { nome, sobrenome, idade })` — para a tela de criação. O servidor manda `base6m:abrirCriacao` ao cliente quando precisa abrir a tela, e `base6m:identidade` com os dados quando o jogador nasce.
- Servidor: `TriggerEvent('base6m:definirAparencia', src, tabela)` — guarda a aparência junto do personagem.

Trocas (convars no `server.json`):

- `"base6m_chat_externo": "1"` — a base para de escrever o `/me /do /ooc` no chat; quem escuta `base6m:chatRP` desenha.
- `"base6m_db_externo": "1"` — a base para de gravar os arquivos; quem escuta `base6m:salvarTabela` grava.

Conta: `Base.chaveDe(src)` em `server/core.lua` usa `GetPlayerIdentifiers` se o servidor passar a ter; senão usa o nome.

Dentro do próprio recurso, a tabela `Base` tem: `personagem(src)`, `porId(id)`, `criarPersonagem`, `nascer`, `darDinheiro`, `pagar`, `temPermissao(src, 'policia.multar')`, `setGrupo`, `darItem`, `peso`, `darVeiculo`, `avisar`.

## Conta do jogador (licença)

Quem entra pelo launcher 6M (ou pelo `LeonidaClient.exe`) manda a licença do PC; o base-6m guarda o
personagem pela chave `license:<sha256>` (função `Base.chaveDe`, usa `GetPlayerIdentifierByType(src, 'license')`).
Sem licença, usa o nome como antes (`nome:<nome>`).

- `Config.migrarPorNome = true`: um personagem antigo, guardado pelo nome, passa para a licença na primeira vez que
  alguém com licença entrar com aquele nome (fica no log: "passou da chave nome:... para a licença"). Depois disso,
  trocar de nome não perde o personagem e outra pessoa com o mesmo nome não pega ele.
- `Config.exigirLicenca = true`: recusa quem entrar sem licença.

## Teste automático

Da pasta do projeto: `./build-linux/base6m_tests`. Ele liga o servidor com esta pasta (numa cópia), entra com jogadores de teste e confere tudo, inclusive desligar e ligar de novo para ver se salvou.

## Telas padrão do multiSIX (ouro-ui)
`resources/[base]/ouro-ui` traz a tela de carregamento e os avisos na linguagem visual "plus A" (design/plus-a/plus-a-jogo.css).
Para usar, ponha `"ouro-ui"` no começo da lista `resources` do `server.json`.
Aviso de qualquer recurso: `TriggerClientEvent('ouro:aviso', src, { titulo = 'Banco', texto = 'Depósito feito', tipo = 'ok' })`.
