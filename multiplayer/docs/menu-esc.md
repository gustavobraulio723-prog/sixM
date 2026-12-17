# Menu do ESC só com Mapa + Configurações (`esc.rs`)

Pedido: no ESC só "Mapa" e "Configurações". Código: `crates/client/src/esc.rs`. Tudo DESLIGADO por padrão.
Estado: **medido no arquivo (exe), NADA rodou no jogo.** Relatório da rodada: 16/12/2026.

## 1. Duas coisas diferentes (não misturar)

| O que | O que é | Tratado aqui? |
|---|---|---|
| **Itens do ESC desta versão (Xbox/Scarlett)** | as 6 LINHAS da lista de pausa: Mapa, Jogo, Loja, Ajuda, Estúdio de fotos, Configurações (a 6ª é Configurações) | **SIM** (`esc.rs`) |
| **Abas** | Jason/Lucia, Mapa, Registro, Progresso: é a tela do "app" do mapa (nome `map`, hash 0x8646B488 = joaat("map")), com layout próprio, que abre quando se escolhe a linha Mapa | NÃO (outro layout; mesmo método serve, ver §6) |

Os itens NÃO são natives: no catálogo VISE (6829 natives) não existe `ACTIVATE_FRONTEND_MENU`, `SET_PAUSE_MENU_*`,
`PAUSE_MENU_*`, `RESTART_FRONTEND_MENU`, `DISABLE_FRONTEND_THIS_FRAME`. Só há `_SET_PAUSEMAP_MESSAGE`,
`_SET_PAUSEMAP_COORDS_WITH_RADIUS`, `_CLEAR_PAUSEMAP_COORDS`, `_SET_PAUSEMAP_ZONE_OVERRIDE_ACTIVE` (conteúdo do mapa, não abas),
`_SET_UI_STATE`/`_SET_SCRIPT_UI_STATE_HASH`/`SCRIPT::_SET_GAME_MODE_UI_STATE` (estado de UI que não liga/desliga linhas, não medido) e
`_GET_PAUSE_STATE_FLAGS` (só leitura). Nenhuma lista de abas/linhas está no exe como tabela ou texto.

## 2. Como o ESC é montado (o que se sabe)

O menu é Scaleform/`fwui`. A lista de pausa vem de um **layout-fonte** (árvore de nós lida de arquivo de dados em RPF) e é
construída pelo leitor genérico de arrays **0x04062610**. O VISE (docs/ui/pause-settings.md, `core/src/game_ui.cpp`) já usa isso para
INSERIR linhas: o nó da lista tem **7 filhos = 6 linhas + o painel oculto `rage__fwuiStackPanel`**; copia a linha Configurações antes do
parser. Aqui fazemos o contrário: tiramos linhas do encadeamento antes do parser.

### MEDIDO NO ARQUIVO (exe e95020b2...8993; capstone; os bytes são conferidos antes de instalar)
- Os 7 símbolos do VISE (parse_array 0x4062610, copy_element 0x40786E0, insert_after 0x4FB59E0, attach 0x57E5AB0, send 0x591110,
  route 0x22BEE30, is_panel 0x593240) e as 4 vtables batem byte a byte com este exe.
- Parser 0x04062610: `rcx` = parser, `rdx` = elemento-fonte, `r8` = destino; só usa esses 3 argumentos (nenhum na pilha); prólogo de 19 bytes
  sem instrução relativa (copiável). Lê filhos com `mov rdi,[rdi+0x48]` (0x0406275A, primeiro filho) e `mov rdi,[rdi+0x30]` (0x04062868,
  próximo irmão). Flag `[elem+0x1A] & 0x20` (0x040626DA) = array de valores crus (sem filhos).
- Atributos do nó (0x44FDF0 -> 0x05283330): vetor em `[nó+8]`, contagem u16 em `[nó+0x10]`, entradas de 0x18 bytes (nome C-string +0, valor +8,
  tipo +0x10: 0 texto, 1 dword); busca binária se `[nó+0x1A]` bit 0.
- Widgets: contagem u32 de filhos em +0x16C, vetor de ponteiros (passo 8) em +0x170 (0x0148FC1E.., ~30 métodos da vtable da linha).
- `joaat("map") == 0x8646B488` (conta). O VISE diz que o ESC abre o app `0x8646B488` para o Mapa: é o NOME do app (`map`).
- Eval de condição por nome (uiConditionStore): 0x008CD740 (acha o hash no mapa de grupos [contagem store+0x30, grupos store+0x38], cacheia o resultado em 2 bytes e chama
  `cond->vtable[+0x38]`); dados em store+0x28 (ver `menu.rs`). NÃO descobrimos quais linhas do ESC usam condição; por isso a opção
  daqui não depende do uiConditionStore.

### ASSUMIDO (não verificado)
- Que a linha do Mapa traga em algum atributo o nome `map` (texto) ou o dword 0x8646B488, e a de Configurações o dword 0x2226FB22
  (rótulo do VISE) ou o app `settings` (joaat 0xA4FEB6F7, palpite). Sem isso o módulo RECUSA e não mexe em nada.
- Que o parser da lista de pausa rode a CADA abertura do ESC (o VISE sugere); se rodou só no boot, antes do cliente, o gancho nunca a vê.
- Que a lista fique consistente sem as linhas 1..4 (foco, navegação, tamanho).

### DESCONHECIDO
- Os arquivos de dados do menu: estão em `data.rpf` (481 MB). A ferramenta de leitura do ambiente só entrega arquivos até 400 MB, então NÃO deu
  para ler o layout; o TOC do RPF é criptografado (chave não está em claro no exe, docs/dados-do-jogo.md).
- Nomes/ordem das 4 linhas intermediárias (só se sabe que a 6ª é Configurações), efeito visual, e as abas do mapa.

## 3. Estratégia (a mais segura que dá para medir)

Não se mexe em RPF nem em dados do usuário. Em tempo de execução:
1. `esc::vivo::iniciar`: confere 7 trechos de código + 4 vtables; instala um gancho `jmp [rip+0]` (14 bytes) no prólogo de 0x04062610 com
   trampolim (19 bytes originais + salto de volta), com as outras threads suspensas e nenhuma executando nesses bytes (mesmo padrão do `hook.rs`).
2. No gancho (roda em qualquer thread de carga): 1 leitura barata; só se o elemento tem 7 filhos, 6 com filhos e o 7º tem `type = rage__fwuiStackPanel`
   é "a lista de pausa". Aí: despeja a árvore (até 5 níveis, 48 nós por linha) em `sixm-out-esc-fonte-N.txt` (máx. 3 por sessão) e, com `acao`,
   escolhe linhas e reescreve **só ponteiros de irmão (+0x30)**. Caso normal (Mapa = linha 0): UMA escrita de 8 bytes (`linha0.+0x30 := linha5`).
   O gancho confere que o ponteiro ainda vale o valor lido antes de escrever e devolve tudo se uma escrita falhar. Pânico dentro do gancho é contido.
3. Reversão: `N reload` devolve os ponteiros (só se ainda valem o que escrevemos) e tira o gancho. `N esc volta` devolve na hora.
4. Recusas (nada mexido): hash do Configurações fora da linha 5 ou ausente; linha do Mapa em 0 ou 2+ linhas 0..4; plano inconsistente.
   Tudo vai para o log com `esc: RECUSADO ...`.

## 4. Ini e console

```
menu_esc_medir = 1              # só despeja a fonte da lista de pausa e loga (não escreve nada no jogo)
menu_esc_so_mapa_config = 1     # age: ESC só com Mapa e Configurações
menu_esc_manter = 0x1234, NOME  # hashes/nomes EXTRAS que marcam a linha do Mapa (joaat se for texto)
menu_esc_manter_linhas = 0, 5   # índices 0..5 a manter (manda mais que a busca por hash)
```
- `N esc` (com o ESC ABERTO, jogador parado): despeja os widgets-linha vivos (vtable 0x06310470): endereços, listas de linhas seguidas num vetor de
  filhos, rótulos (+0x198) de cada sub-árvore, marca `<- Configuracoes` (0x2226FB22). Só leitura; 2 varreduras da memória (até 90 s). Saída em `sixm-out-N.txt`.
- `N esc estado`: contadores do gancho (chamadas do parser, listas vistas, escritas ativas).
- `N esc volta`: devolve os ponteiros agora.

## 5. Receita de teste (usuário)

1. `sixm.ini`: `menu_esc_medir = 1`. `N reload`. Log: `esc: ... gancho no parser de layout instalado`. Se `esc: PARADO (...)`, mandar o log e parar.
2. Abrir o ESC, esperar 5 s, fechar, abrir de novo (2 vezes). Mandar: as linhas `esc:`, o arquivo `mods\sixm-out-esc-fonte-1.txt` e `N esc estado`
   (`chamadas do parser` > 0 e `listas de pausa vistas` >= 1 = o gancho viu a lista; 0 = o parser da lista não roda a cada abertura ou a forma é outra).
3. Com o ESC aberto e parado: `N esc`; mandar `sixm-out-N.txt`.
4. Se (2) viu a lista: `menu_esc_so_mapa_config = 1` (pode deixar medir = 1). `N reload`. Abrir o ESC:
   - log `esc: lista de pausa reduzida: linhas mantidas [0, 5]` e o ESC só com Mapa e Configurações = deu certo (anotar se o foco/setas/Enter funcionam e se
     Configurações abre Configurações e Mapa abre o mapa);
   - log `esc: RECUSADO ...`: nada foi mexido; mandar o log e o arquivo da fonte (o hash/nome da linha do Mapa vai em `menu_esc_manter`);
   - ESC estranho/travado: `N esc volta`, depois `menu_esc_so_mapa_config = 0` e `N reload`. Se o jogo cair: `crashes.log` e voltar a 0.

## 6. Próximo passo (abas do mapa)

O app `map` tem layout próprio (abas Jason/Lucia, Registro, Progresso). O mesmo gancho já vê TODA lista parseada; falta um filtro de forma
para esse layout, que só se descobre com o despejo da fonte (a decisão é do agente principal depois de ler o log do passo 2/3). Alternativa de
dados: `tools/rpf_ui_scan.py` (somente leitura) varre um RPF atrás de streams zlib com marcas de UI (`rage__fwui`, `rage__fwuiStackPanel`...);
rode no `data.rpf` (localmente, saída FORA da pasta do jogo) para achar o arquivo-fonte do menu sem precisar da chave do TOC.

## CRASH em 16/12/2026: `menu_esc_so_mapa_config = 1`

Primeira execução do filtro em jogo. O log terminou em `esc: lista de pausa reduzida: linhas mantidas [0, 5]; 1 escrita(s) de ponteiro`
e o jogo caiu logo depois. Conclusão: reescrever o ponteiro da lista deixou a interface inconsistente. **Manter desligado** (padrão já é 0)
até o filtro ser refeito; a leitura (`menu_esc_medir = 1`) não causou problema. Qual linha é Mapa e qual é Configurações continua não confirmado.

### Causa provável do crash (medida nos despejos de 16/12)
`sixm-out-esc-fonte-1.txt` (visto aos 139 s) NÃO era a lista do ESC: linhas `UIRectangle`, `UIImage`, `rage__fwuiGrid`... com 7 filhos e o 7º
`rage__fwuiStackPanel`, o que o filtro antigo aceitava. As listas reais (`fonte-2/3`, vistas ao abrir o ESC aos 421 s e 423 s) têm 6 linhas
`rage__fwuiPanel` idênticas, cada uma com `uiScreenSelectableBehavior`. Agora `forma_pausa` exige isso (`linha_de_menu`). Ordem na tela
informada pelo usuário: Mapa, Jogo, Loja, Ajuda, Estúdio de fotos, Configurações (suposto = ordem da lista; 0 e 5). Não verificado em jogo.

### 2º CRASH (16/12, 21:2x) — com a lista REAL: tirar linhas do encadeamento NÃO funciona
Com o filtro estrito (`67367fa`), o gancho viu a lista real (`fonte-1`: 6 `rage__fwuiPanel` com `uiScreenSelectableBehavior`), escreveu 1 ponteiro
(`linha0.+0x30 := linha5`) e o jogo caiu ~50 ms depois (log: `lista de pausa reduzida: linhas mantidas [0, 5]; 1 escrita(s) de ponteiro` e fim).
Conclusão medida: **cortar as linhas 1..4 do encadeamento-fonte derruba o jogo**, mesmo na lista certa. A causa exata não é conhecida (sem crash log).
Hipótese não testada: algo no UI espera 6 linhas (navegação/índices/contagem). Por isso `menu_esc_so_mapa_config` agora só age com o valor `2`;
`1` não faz nada. Próximos caminhos (nenhum medido): esconder as linhas depois de construídas (precisa achar o flag de visibilidade do widget) ou
tirar a entrada pelo lado do jogo (condição por nome, `uiConditionStore` 0x008CD740). Antes disso, rodar `N esc` com o ESC aberto para ler os widgets vivos.

## Causa provável dos 2 crashes e correção (16/12/2026, medido no exe; NÃO testada no jogo)
O parser `0x04062610` NÃO conta os filhos andando pelo encadeamento `+0x30`. Ele chama `0x011CC480`, que faz `mov eax,[rdx+0x60]`: um u32 guardado
no próprio nó-lista (`rdx` = nó-fonte). Com esse número ele aloca o vetor de elementos (`0x002945D0`) e o laço de filhos (`0x040628A9..0x040628EC`)
para por ele (`cmp r15,r14`); o que sobra da conta é preenchido por elementos PADRÃO (laço `0x04062939`, chamando `0x04EFCE80` com um
elemento vazio). Nosso filtro cortava o `+0x30` e deixava `+0x60 = 7`: o parser criava 4 elementos padrão vazios no lugar das linhas tiradas.
Hipótese (não provada): esses elementos vazios derrubam a UI.
Correção em `esc.rs::plano`: junto com o encadeamento escreve `+0x60 := linhas mantidas + 1` (u64 lido-e-reescrito, só o u32 baixo muda) e só se `+0x60`
vale 7 agora; senão RECUSA e o log diz o valor real (isso mede sem escrever). `devolver`/`N reload` voltam o u64 original. O despejo da fonte
agora mostra `contagem em +0x60`. Continua atrás de `menu_esc_so_mapa_config = 2`.
**Teste:** `menu_esc_so_mapa_config = 2`, abrir o ESC. Log `lista de pausa reduzida ... 3 escrita(s)` + ESC com 2 linhas = deu certo. Log `RECUSADO ... contagem ... vale N`
= a hipótese do +0x60 está errada para este nó (mandar o valor). Cair de novo = mandar o log; a causa então está fora do parser (widgets/navegação).

## v96c: ligado pelo servidor + guarda contra crash
`base-6m/server.json` manda `menu_esc_so_mapa_config = 2`. Antes do corte o cliente grava `sixm-esc-guarda.txt` (pasta do
cliente) e apaga 15 s depois. Se o arquivo existe ao abrir, o jogo caiu logo depois do corte: nessa abertura o ESC fica normal
(só mede, log `esc: GUARDA`) e a seguinte tenta de novo. Ou seja, no pior caso o jogo cai 1 vez e se desliga sozinho. Ainda NÃO testado no jogo.
