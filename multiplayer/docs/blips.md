# Blips (ícones no mapa) e GPS

Estado 2026-12-15: **nada disto rodou no jogo.** Medido só no arquivo `game_scarlett_master.exe`
(SHA-256 `e95020b2...8993`). Tudo desligado por padrão (`blips = 0`). Código: `crates/client/src/blip.rs`.

## Caminho de um blip

1. Script de cliente (Lua): `AddBlipForCoord`, `SetBlipSprite`, `SetBlipColour`, `SetBlipScale`,
   `BeginTextCommandSetBlipName`/`AddTextComponentString`/`EndTextCommandSetBlipName` (ou `SetBlipName`),
   `RemoveBlip`, `DoesBlipExist`, `GetBlipCoords`, `SetBlipCoords`, `SetNewWaypoint`, `SetWaypointOff`
   (`online/script/client_resources.cpp`, `ClientHost::blipSet/blipRemove/waypoint`). Quem fizer o Lua
   de cliente dentro do jogo liga esses três métodos ao `blip::vivo::pedir` (mesmos campos).
2. Servidor → cliente do jogo, já funciona hoje sem o Lua de cliente:
   - `TriggerClientEvent('__lv:blip', src, id, x, y, z, sprite, cor, escala[, estilo])` (sprite 0 / cor -1 / escala 0 = não mexe)
   - `TriggerClientEvent('__lv:blip_remove', src, id)`
   - `TriggerClientEvent('__lv:waypoint', src, x, y, z)` liga o GPS; sem argumentos desliga.
   A loja de roupas do base-6m já manda `__lv:blip` ao nascer (`server/roupas.lua`).
3. Cliente do jogo (`blip.rs`): uma chamada a cada 50 ms, de dentro do gancho de scripts.

O nome do blip NÃO chega ao jogo (o `_BLIP_SET_TEXT` pede um objeto de texto do script; formato não medido).

## O que foi medido no arquivo

| Nativa | RVA | Células lidas do handler | Chega no handler do script? |
|---|---|---|---|
| BLIP_ADD_FOR_COORDS | 0x044BBFE0 | Hash (dword) @0, Vector3 @8 (16 bytes: x \| y<<32, z) → int | **sim** |
| SET_BLIP_SPRITE | 0x044C29C0 | int @0, Hash @8, BOOL @16 (significado desconhecido; mandamos 0) | não (3 níveis) |
| SET_BLIP_SCALE | 0x044BCE30 | int @0, f32 @8 → BOOL | não |
| _BLIP_OVERRIDE_COLOUR (nome fraco) | 0x044BC410 | int @0, BOOL @8, int @16 → BOOL | **sim** |
| REMOVE_BLIP | 0x044C2080 | célula 0 = PONTEIRO para a variável do blip | **sim** |
| _SET_NEW_WAYPOINT_AT_COORD | 0x044C3730 | f32 @0, f32 @8, f32 @16, int @0x18 (desconhecido; mandamos 0) | não |
| SET_WAYPOINT_OFF | 0x044C4050 | nada | não |
| _SET_BLIP_TYPE_ENABLED | 0x044C2B70 | Hash @0, BOOL @8 | não |
| _SET_SHOW_MINIMAP_OVERRIDE | 0x044C3CF0 | BOOL @0 | não |

"Chega no handler": `0x00A54D90` devolve `[thread atual + 0x378]` ou 0, e `BLIP_ADD_FOR_COORDS` chama
`0x00D3B910(handler, ...)`, que lê `[handler]` sem testar nulo → crash com handler nulo (o mesmo crash
do `SET_ENTITY_AS_MISSION_ENTITY`). Trava do cliente: no mesmo tick, chama `0x00A54D90` antes
(bytes conferidos na imagem viva) e só segue se der diferente de 0; senão espera outro tick.
Consequência: o blip pertence ao script do jogo que estava rodando naquele tick; se esse script acabar
ou for encerrado (`cru_matar`), o blip provavelmente some. Não medido.

**DESCONHECIDO:** o primeiro argumento de `BLIP_ADD_FOR_COORDS` (hash de estilo; os nomes ficam nos dados
`fwuiAreaBlipStyle`, que não temos). Sem `blip_estilo` nada é criado. Também desconhecidos: hashes de
sprite, números de cor, tipos de ícone da história, o que 0/1 faz no `_SET_SHOW_MINIMAP_OVERRIDE`.

## `sixm.ini`

```
blips = 0              # 1 liga (com 0 nada é chamado)
# blip_estilo = 0x...  # hash (ou nome, vira joaat) do 1º argumento do BLIP_ADD_FOR_COORDS. Sem padrão.
# blip_gps = 0         # 1 = obedece __lv:waypoint / gps do console
# blip_esconder =      # tipos para _SET_BLIP_TYPE_ENABLED(tipo, 0), uma vez: tirar ícones da história
# blip_minimapa =      # 0 ou 1: _SET_SHOW_MINIMAP_OVERRIDE(valor), uma vez
```

Console (`sixm-cmd.txt`): `N blip <id> <x> <y> <z> [estilo hex]`, `N blipoff <id>`, `N gps <x> <y> <z>`, `N gps off`.
Números decimais; o estilo em hex. As linhas `blip: ...` saem no `sixm-client.log`.

## Receita (UMA sessão de jogo, sem reiniciar)

Antes: `sixm.ini` com `blips = 1`, `blip_gps = 1` (o resto do teu ini como está). Jogo aberto, na rua.
O log deve ter `blip: pode chamar: ...`. Se tiver `blip: PARADO`, parar e mandar o log.

1. **GPS** (não precisa de estilo): `1 gps -2395 -3500 9` → olhar o mapa/minimapa: apareceu rota/marca?
   Depois `2 gps off` → sumiu? Mandar o que viu.
2. **Estilo do blip** (procurar um que funcione): para cada candidato, `N blip <id novo> <x> <y> <z> <hash>`
   perto de você (use a posição do log `pos x=...`). Linha `blip: 1 criado ... -> handle H` = o jogo aceitou
   (olhar se apareceu ícone); `NAO criado ... devolveu 0` = estilo não existe. Candidatos: joaat de nomes
   de estilo (ver abaixo). Se uma linha `blip: esperando um script com handler` ficar se repetindo, o nosso
   gancho nunca cai num script com handler: anotar e parar este passo.
3. Com um estilo que funcionou: `N blipoff <id>` → sumiu? (REMOVE_BLIP)
4. **Ícones da história**: com o mapa aberto, testar `blip_minimapa = 0` e depois `= 1` (`N reload` a cada
   troca) e ver o que muda.
5. Mandar `sixm-client.log` e `crashes.log` (se caiu: a última linha `blip:` diz qual chamada).

Como achar candidatos de estilo sem chutar: o mapa de estilos fica no pool em `0x00C1C150` (alocação) e
o hash é tratado por `0x02A57580`; os nomes reais vêm dos arquivos de dados do jogo
(`platform:/data/ui/loose/map/data/fwuiAreaBlipStyle`). Com esses arquivos do PC do dono, os nomes dão os
hashes (joaat). Sem eles, outro caminho: ler um blip que a história já criou (`_GET_RADAR_BLIPS_BY_CATEGORY`,
formato de array não medido) — mais caro.

## Tirar os ícones da história (`icones.rs`, `icones = 0` por padrão) — medido no arquivo, NÃO rodou

- Pool de blips lido direto da memória (RVA `0x07BC6828`; layout tirado da busca `0x00C1A900`, bytes conferidos
  na imagem viva). Pega TODO blip vivo, de qualquer script ou sistema (não precisa saber o tipo).
- Cada `icones_intervalo` ms: `SET_BLIP_SCALE(handle, icones_escala)` (padrão 0) em todo blip que não é do 6M,
  nem da bússola (estilos 0xA41C8E01 / 0xD9819535), nem de `icones_manter`. SET_BLIP_SCALE acha o blip pelo pool,
  sem handler de script e sem conferir dono.
- `N blips`: lista vaga, handle, estilo, sprite, endereço e contagem por estilo.
- NÃO medido: se escala 0 some com o ícone; se o marcador rosa no mundo ("AG") é do blip; se ícones que não
  estão neste pool (ex.: dados do mapa por outro sistema) existem.

```
icones = 1
# icones_manter = 0x...,0x...   # estilos que ficam (ver N blips)
# icones_escala = 0
# icones_intervalo = 3000
```

## Como o jogo faz os ícones (modelo, 2026-12-15) — medido no arquivo; partes marcadas NÃO medidas

**Resumo simples:** cada ícone do mapa é um "blip" numa lista grande do jogo (o pool, ~800 a 1400 vivos).
Cada blip tem um **estilo** (um número tipo 0xc43f3a7c) que diz como ele aparece. Os estilos ficam numa
tabela do jogo (`N estilos` lista todos). Mover o blip para longe tira ~80% dos ícones; uns 160
(estilos 0x50a12a3a, 0x76743d16, 0xde6e2c29, ...) voltam sozinhos, porque o dono recoloca ou o objeto de
posição deles ignora a troca.

**Técnico:**
- Pool: ponteiro RVA 0x07BC6828 (+0 itens, +8 tamanho 0x150, +0xC vagas, +0x10 usados, +0x28 bandeiras, +0x30 máscara).
  Criar: 0x00C1C150 (pega vaga, 0x02A58430 zera e grava handle em +0x140, 0x02A57580 põe o estilo).
- Blip: +0x40/+0x44/+0x48 pilha de estilos (u32), +0x88 estilo base, +0xB0 objeto de posição
  (vtable +0x28 lê, +0x60 põe posição, +0x68 escala), +0x100..+0x10C floats (a update compara; parece faixa
  de distância, NÃO medido), +0x114 u16 bandeiras (bit 0 = atualizar neste quadro), +0x11B byte,
  +0x128 sprite próprio, +0x140 handle, +0x14A apagando, +0x14B estado (1 pendente, 2 em update).
- Atualização por quadro: laço 0x006C63F2 (lotes de 64) -> 0x0534B2E0 e 0x02A57410.
- Tabela de estilos: RVA 0x0999AA00 (ponteiro), 0x0999AA08 (u16 contagem), entradas de 0x28 bytes ordenadas
  por hash. O significado dos campos NÃO foi medido (`N estilos` despeja crus; a categoria da legenda deve
  estar aí ou nos dados apontados).
- Natives sem handler (acham pelo pool): SET_BLIP_SCALE, SET_BLIP_COORDS, GET_BLIP_COORDS, DOES_BLIP_EXIST.
  Com handler (só blips do script do tick): REMOVE_BLIP, _BLIP_SET_STYLE, BLIP_ADD_FOR_COORDS.
- Não existem neste exe: SET_BLIP_DISPLAY, SET_BLIP_ALPHA, SET_BLIP_HIDDEN_ON_LEGEND.
- NÃO achado ainda: a barra de legenda (categorias) e a lista HISTÓRIA; onde o mapa lê "visível".

**Criar um ícone nosso:** `blips = 1` e `N blip <id> <x> <y> <z> <estilo hex>` com um estilo real do `N blips`/`N estilos`.

### Estilos (dados vivos, `N estilos`, 1101 estilos)
Entrada de 0x28 bytes: +0 hash, +8 hash do **pai** (herança: 0xc43f3a7c -> 0xff09764c -> 0xe4df46d5 raiz),
+0x10/+0x14 n itens, +0x18 ponteiro da lista, +0x20 = 1 quando tem lista. `N estilo <hash>` mostra a cadeia e as listas.
`N blip aqui <estilo> [id]` cria um blip na posição do jogador (id padrão 900).

### Ícone de verdade = estilo + sprite (v61i)
Teste no jogo (v60i): `N blip aqui c43f3a7c` criou um ponto preto no mapa e no mundo. Os ícones do jogo
usam estilo + sprite próprio (+0x128). Pares mais comuns no pool (estilo sprite, quantos):
c43f3a7c 881d1193 (79), c43f3a7c 48b01986 (72), ff09764c 6a226e4e (57), ff09764c 7602fcd1 (37),
76743d16 59de5c6c (35), 21ef9ae7 40523e2e (19), b10e6543 93b89d7c (17), de6e2c29 6a1df6ab (15).
`N blip aqui <estilo> [id] [sprite]` chama SET_BLIP_SPRITE(handle, sprite, 0) depois de criar.

### Nome do blip (v63i) — comparação nosso x jogo (mesmo estilo c43f3a7c + sprite 881d1193)
- O do jogo tem um objeto de texto em +0x130 (vtable 0x063162D0; hash do texto em obj+0x10, ex. 0x077428a0,
  igual ao u32 em blip+0xC8). O nosso não tinha. Quem cria: _BLIP_SET_TEXT_BY_HASH 0x044BC690 (int, Hash) ->
  0x020F47F0 -> 0x00C1B770, sem handler.
- Outras diferenças (NÃO medidas): +0x104/+0x108 (nosso 933.5, jogo 3.38e9 — parece distância), +0x118/+0x11B,
  listas +0x10..+0x38 (jogo 3 itens em +0x30, nosso 2), +0x14C/+0x14E/+0x14F.
- `N blips` agora mostra `nome`. `N blip aqui <estilo> [id] [sprite] [nome]`.

### Texto do jogo (caminho para nome próprio) — medido no arquivo, nada escrito ainda
- DOES_TEXT_LABEL_EXIST 0x044BDC40 -> 0x044F7020 -> 0x01CD5270: trava 0x0AB444B8, chama 0x0375D280(ctx, hash, 1)
  -> 0x037580D0 (acha a fonte de texto que tem o hash) e a vtable +0x8 dela; devolve ponteiro (não-nulo = existe).
- Plano: medir 0x037580D0 e a fonte (lista de blocos de texto) para registrar hash -> string nossa; ou desviar
  0x0375D280. Nada disso foi feito.
- `N blipcampo <handle> <off> <u32>` (v64i): escreve 4 bytes num blip do 6M, off 0x100..0x11C, para testar
  +0x104/+0x108 (distância? 3D).

### Busca de texto por hash (medido no arquivo) e troca de texto (v65i)
- 0x037580D0: lista de fontes de texto (contagem 0x0AB4449C, entradas u64 em 0x0AB444A0, objetos por id em
  0x0AB44480), da mais nova para a mais velha; cada fonte: +4 contagem, +8 tabela; 0x03758400 resolve id
  (0x04DA2470) e acha o hash no contêiner (0x004FFE10). Registrar uma fonte nossa pede montar esse contêiner:
  formato NÃO medido, não feito.
- Atalho testável: `N textoachar <texto>` acha o texto na memória (UTF-8/UTF-16), `N textotroca <addr> <novo>`
  troca um achado (só se os bytes ainda forem os originais e o novo couber). Renomeia TODOS os usos desse texto.

### Cor e texto (v69i, a partir do teste no jogo com v68i)
- Cor confirmada no jogo: +0xF0 = cor do desenho, +0xF4 = cor do fundo (bytes R G B A). +0xF8/+0xFC: nada visível.
  `N blipcor <handle> <RRGGBBAA desenho> <RRGGBBAA fundo>` (só blips do 6M).
- +0x104/+0x108/+0x118 não mudam o ícone 3D. `N blipcampo` agora aceita 0x80..0x14C (menos ponteiros e handle).
- Texto: o ponteiro do `textohash` é o próprio texto UTF-8 num bloco de textos colados. `N textohashtroca <hash> <texto>`
  troca no lugar (se couber), `N textohashvolta <hash>` desfaz. Texto maior pede trocar a entrada da tabela (não feito).

### v70i
- Criar com nome (hash) e cores: evento `__lv:blip [id,x,y,z,sprite,cor,escala,estilo,nome_hash,cor_desenho,cor_fundo]`
  (cores em RRGGBBAA, as duas juntas); console `N blip aqui <estilo> [id] [sprite] [nome] [desenho fundo]`.
- `N textoobj <hash>`: objeto que a tabela de texto guarda para o hash (0x037580D0) + vtable; passo para apontar a
  entrada para texto nosso / registrar hash novo (não feito).

## Nome do blip de qualquer tamanho (`nomelongo.rs`, `blip_nome_longo = 0` por padrão) — 2026-12-16, medido no arquivo, NÃO rodou no jogo

**Resumo simples:** o texto do nome de um blip mora num bloco do jogo e o `textohashtroca` antigo só escrevia por cima dele (texto
maior que o original não cabia). Agora, com `blip_nome_longo = 1`, quando o texto não cabe o cliente NÃO mexe no texto original:
faz o jogo apontar para um buffer nosso. `N textohashvolta <hash>` (ou o `N reload`) devolve o ponteiro original.

**Medido no exe** (capstone; as mesmas verificações rodam na imagem viva antes de qualquer escrita):
- `0x037580D0` devolve o OBJETO que está na tabela (o valor da entrada que `0x004FFE10` lê em `grupo + slot*16 + 0x18`); `0x0375D280`
  chama `[vtable+8](objeto, edx = idioma 0, r8 = saída)`, que grava o ponteiro do texto em `saída+0x18`, e devolve esse ponteiro.
  Os consumidores (`0x00B85CF0`, `0x012B7D00`) tratam o ponteiro como texto C (até o NUL). Não existe tamanho guardado em lugar nenhum.
- Classe SIMPLES, vtable RVA `0x06501A20`, objeto de 0x10 bytes `{vtable, texto*}` (ctor `0x05946C40`; fábrica `0x03756710`):
  slot +8 = `0x03756770`: `saída+0x18 = [objeto+8]`. Ponteiro em **`objeto+8`**. (O destrutor `0x03756740` libera `[objeto+8]`.)
- Classe LOCAL, vtable RVA `0x06501A60`, objeto de 0x20 bytes (ctor `0x03756520`): `+0xC` = nº de entradas, `+0x10` = vetor de
  entradas de 0x20 bytes `{texto* @0, ..., idioma @8..0xA}`; slot +8 = `0x037565C0` -> `0x03756620` escolhe a entrada pelo idioma.
  Ponteiro em **`entrada+0`**.
- Achei essas duas varrendo todas as vtables do .rdata cujo slot +8 grava em `[r8+0x18]`: só estas duas ficam junto do código de
  texto (0x03756xxx).

**NÃO medido (precisa do jogo):** qual das duas classes o hash de um blip usa (`N textolayout` mede); se a UI do mapa copia o nome
para um buffer de tamanho fixo (por isso o limite e o padrão desligado); se algo no jogo destrói o objeto com o nosso ponteiro dentro
(o destrutor da classe simples liberaria um ponteiro que não é do alocador do jogo): por isso `N reload` devolve tudo.

**Limites:** texto até **256 bytes UTF-8** (`nomelongo::LIMITE`). Maior é CORTADO na última fronteira de caractere que cabe e o log diz
"CORTADO de X para Y". Vazio ou com NUL é recusado. A linha de comando aceita até 1024 bytes de texto. Até 64 hashes trocados por
sessão (cada troca deixa 288 bytes alocados de propósito: o jogo usa o ponteiro depois de soltar a trava, então não dá para saber
quando liberar).

**O que a troca confere antes de escrever:** bytes do exe (5 trechos), vtable do objeto é uma das duas medidas E o slot +8 dela é a
função medida, o ponteiro que o jogo devolve está EXATAMENTE no campo esperado (e em nenhum outro do objeto; classe LOCAL: em
exatamente 1 entrada), tudo sob a trava de texto (`0x0AB444B8`). Depois de escrever relê pelo mesmo caminho do jogo
(`0x0375D280`): se o ponteiro ou o texto não voltarem, desfaz na hora. Classe desconhecida: só mede, não escreve.

**Limitação que continua:** a troca vale para o HASH, então renomeia todo blip que usa esse hash (ex.: 0x077428a0). Para um nome
por blip faltaria criar hash novo na tabela (inserção no hash map: formato do grupo medido em `0x004FFE10`, mas escrita NÃO feita)
ou reservar hashes de textos que ninguém usa como "vagas" de nome.

### Receita de teste (jogador PARADO, uma sessão)
1. `sixm.ini`: `blips = 1`, `blip_nome_longo = 1` (o resto como está). Jogo aberto, parado. `N reload` se o jogo já estava aberto.
2. Medir (só leitura): `N textolayout 077428a0` (o hash do blip de teste v63i/v70i). Procurar no `sixm-client.log` a linha
   `textolayout 0x077428a0: objeto ... classe Simples|Local|Desconhecida ... slot+8 rva Some(...) (esperado Some(...))` e abaixo
   `campo escolhido: ...` ou `RECUSADO: ...`. Mandar as linhas `textolayout` inteiras.
   - `classe Desconhecida` ou `RECUSADO`: parar aqui e mandar o log (a troca nem tenta escrever).
3. Teste automático: `N textolayout 077428a0 teste`. Troca por um texto de 80 bytes ou mais, relê pelo caminho do jogo e devolve. O log
   deve ter `TESTE: trocou "..." (N bytes) -> M bytes; ... releitura pelo caminho do jogo: OK` e depois
   `TESTE: original de volta: "..."`. Qualquer outra coisa (RECUSADA, NAO voltou, ATENCAO) = mandar o log.
4. Ver no mapa: `N blip aqui c43f3a7c 900 881d1193 077428a0` (cria um blip com esse nome), abrir o mapa parado,
   `N textohashtroca 077428a0 <texto bem comprido de uns 100 a 250 caracteres>` e olhar o nome do blip. Anotar: o nome inteiro
   aparece? está cortado/quebrado? o jogo caiu? Depois `N textohashvolta 077428a0` e conferir que o nome original voltou.
5. Texto acima de 256: mandar um com 300 caracteres e conferir a linha `CORTADO de 300 para 256`.
6. Se cair: `crashes.log` + última linha do `sixm-client.log`; voltar `blip_nome_longo = 0`.

## Ícone só no mapa (2026-12-16, `canais.rs`) — medido no arquivo; NADA rodou no jogo

Pedido: o blip do 6M aparecer só no mapa/minimapa, sem o ícone 3D flutuando no mundo. **Ainda não se sabe qual campo
liga o ícone 3D.** O que foi medido (e é novo) é o campo que decide em QUAIS vistas um blip entra.

### MEDIDO no arquivo (capstone; bytes conferidos pelo cliente na imagem viva antes de escrever)
- Byte **+0xA9** do blip = máscara de "canais de exibição" (bits 0..4). O jogo grava uma vez ao aplicar o estilo
  (`0x01558FC0`; cada bit = padrão do estilo XOR "o hash do canal está no conjunto do estilo", `0x001D6340`):
  bit 0 radar `0xB8F9BAF0`=joaat("radar"), bit 1 pausemap `0x0D90A8D1`=joaat("pausemap"), bit 2 `0xC06E0B70` (nome
  desconhecido), bit 3 compass `0xDECFFE48`=joaat("compass"), bit 4 `0xA69555D4`=joaat("legend"). Blip novo nasce 0xFF.
- Por quadro, o classificador `0x006C6350` (trecho `0x006C64B4`) põe o blip em até 4 listas (uma por canal, bits 0..3) se
  `(u16 [+0x114] & 0x2023) == 3`; cada vista só percorre a lista do seu canal (`0x00A1B0D0`); o hash do canal de cada
  vista vem de dados (RPF), não do exe. Prioridade por canal: +0x8C radar, +0x90 pausemap, +0x94 canal2, +0x98 compass.
- No despejo do jogo (log v73c): estilos de bússola d9819535 = só bit 3 (0xE8); a norte a41c8e01, 3ea0a440, 50a12a3a =
  0xFF; 25ed0947 = 0xF7 (sem bit 3). Os blips do jogo têm canal 2 em quase todos; isso NÃO prova nada sobre o 3D.

### ASSUMIDO / DESCONHECIDO
- ASSUMIDO: o ícone 3D vem de um destes canais (candidato: bit 2, depois bit 3). Pode não depender de +0xA9.
- DESCONHECIDO: nome do canal 0xC06E0B70; que vista usa cada canal; outro campo/nativa que ligue o 3D (as nativas
  `SET_BLIP_DISPLAY/ALPHA/HIDDEN_ON_LEGEND/AS_SHORT_RANGE` não existem neste exe, ver acima; `_SET_VERTICAL_INDICATOR_ON_BLIP`,
  `_BLIP_ADD_MODIFIER`, `_SET_BLIP_STATE_FOR_REGION` existem no catálogo e NÃO foram desmontadas aqui).
- VISE (docs/game-ui-framework.md): só o estilo `BLIP_STYLE_WAYPOINT` 0x85C4987B está "provado" a desenhar marcador no mundo;
  estilos próprios com pai `BLIP_STYLE_SAFEHOUSE` 0xFA79D23F "desenham no mapa de pausa e no radar" (sem relato de 3D) →
  alternativa a testar sem escrever memória: `N blip aqui fa79d23f 900` (ver se vem sem o 3D).

### Comandos de medição (só com `blips = 1`; saída nas linhas `blipmundo:`/`blipcanal:`/`blipcanalteste:` do log)
- `N blipmundo [raio_m]` (padrão 80): resumo do pool por máscara de canais (+ estilos), os blips do jogo mais próximos
  (distância por GET_BLIP_COORDS) com estilo/sprite/canais/flags/prioridades/cores, os nossos, e o despejo completo de
  0x150 bytes do nosso e de cada um dos 3 mais próximos do jogo, com as diferenças byte a byte. Só leitura.
- `N blipcanal <handle hex|todos> <hex 0..1f>`: troca os bits 0..4 de +0xA9 dos blips NOSSOS (bits 5..7 ficam).
- `N blipcanalteste [seg]` (padrão 12): nos blips nossos, 5 s de preparo, depois 6 passos com UM canal ligado cada
  (0x00 controle, 0x01 radar, 0x02 pausemap, 0x04 canal2, 0x08 compass, 0x10 legend), `seg` s cada, com 5 s de pausa
  (canais como antes) entre eles; no fim devolve. O log marca `PASSO k/6 AGORA` com a hora.

### Opção (desligada por padrão)
```
blip_so_mapa = 1       # refaz a cada 1 s os canais dos blips do 6M para blip_mascara (confere os bytes antes)
blip_mascara = 0x13    # canais mantidos (bits 0..4); padrão 0x13 = radar + pausemap + legend (tira canal2 e compass)
```

### Receita (uma sessão, jogador na rua, `blips = 1` no ini)
1. `1 blip aqui c43f3a7c 900` (o ícone de teste que já deu "ponto preto no mapa e no mundo"). Confirmar: aparece no mundo (3D), no
   minimapa e no mapa.
2. `2 blipmundo 150` → mandar o `sixm-client.log` (linhas `blipmundo:`). Dá a máscara do nosso blip e de quem está perto.
   Se o blip do jogo mais próximo tem ícone 3D e o nosso também, dizer quais handles têm 3D e quais não.
3. `3 blipcanalteste 12` e ficar olhando ~100 s: em CADA passo anotar (a) o 3D está lá? (b) o ponto no minimapa? Passos
   sempre na ordem: 1 nada, 2 radar, 3 pausemap, 4 canal2, 5 compass, 6 legend; entre eles tudo volta (pausa de 5 s).
   Resultados: 3D presente só no passo 4 → o bit 2 é o do 3D (usar `blip_mascara = 0x1B`); 3D presente no passo 1 (nenhum canal)
   → o 3D NÃO depende de +0xA9 (mandar o `blipmundo` e seguir por outro campo); 3D em nenhum passo e presente na pausa → depende de
   mais de um canal (testar `N blipcanal todos 03`, `07`, `0b`... à mão).
4. Se achou: `blip_so_mapa = 1` e `blip_mascara = 0x..` no ini, `N reload`, criar o blip de novo.
