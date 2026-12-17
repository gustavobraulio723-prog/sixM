# Mundo branco (`mundo_branco = 1`) — cliente v80w — NADA rodou no jogo

Ideia (igual ao FiveM, `scrEngine.cpp`): um gancho só impede os scripts originais de começar; o mundo
mostra só o que o servidor manda. Antes a gente limpava peça por peça (lista de matar, flag de missão,
mover ícones, esconder HUD). Agora uma chave liga tudo junto, e a recusa de scripts começa no boot.

## O que é medido (no arquivo, exe e95020b2...8993)
- Toda largada de script passa pelo ponteiro `.data` RVA `0x06C32278`; o jogo grava nele `0x029DE990` na partida
  (antes: `0x00004810`, `xor eax,eax; ret`). Devolver 0 = "script não carregado", que os chamadores já tratam.
- Registro de scripts: `0x09DD7C48` (entradas), `0x09DD7C58` (baldes), `0x09DD7C60` (qtd). `N dumpscripts` lista.
- Fora do ponteiro: `0x02F5A23A` chama `0x029DE990` direto. NÃO barrado (desconhecido o que inicia por ali).
- No jogo (v47): lista branca recusou 0x9513bb24 e 0x5a4d41dc; nenhuma missão; nada quebrou.

## O que é novo no v80w
- `branco.rs`: preset. Força `cru = 1`, `cru_bloquear = 4` (lista branca). Preenche, se não estiverem no ini:
  `cru_matar_modo = 1`, `cru_matar_jeito = 2`, `cru_celular/missoes/blips/hud/eventos/policia = 1`,
  `cru_transito = mundo_branco_transito`, `zerado = 1`, `sem_autosave = 2`.
- Largada CEDO (`cru::vivo::largada_cedo`): o cliente toma o slot assim que o jogo grava a função real, pelo
  laço do cliente, sem esperar o jogador. Antes só era tomado no 1º tick com jogador, então o que o jogo
  começava no boot só era morto depois.

## Chaves (`sixm.ini`)
```
mundo_branco = 1            # 0 = desligado (padrão). O caminho cru antigo continua igual.
mundo_branco_cedo = 1       # 0 = slot no 1º tick com jogador | 1 = slot cedo, antes do jogador SÓ LOG | 2 = recusa desde o boot
mundo_branco_transito = 1   # nível de cru_transito (0 = deixa carros/pedestres do jogo)
# cru_permitir = story000, regions, 0x9866af61, 0x9055121a, 0x8e304ce4, 0xa84e304a   (padrão; story000 sempre)
```

## Desconhecido (e receita)
1. **Se o cliente chega antes do boot.** A linha `mundo_branco: largada CEDO ... vazio em N conferências`
   diz: N > 0 = chegamos antes do jogo gravar o slot (vemos o boot inteiro); N = 0 = chegamos depois.
2. **Conjunto mínimo do boot.** Com `mundo_branco_cedo = 1`, as linhas `cru: largada: <hash> ...` antes de
   `mundo_branco: jogador existe` são tudo que o jogo começa até o jogador aparecer. Pôr em `cru_permitir` só
   os que o jogo precisa; depois testar `mundo_branco_cedo = 2`. Se travar no carregamento: voltar para 1.
3. **Thread de script nosso (PLANO P6).** Nossas nativas rodam dentro do thread do story000 (hook.rs), por isso
   story000 fica sempre liberado. Não medido: como o jogo monta um thread (a função 0x029DE990 recebe hash +
   descritor de 0x28 bytes; tipo 0 = nome, 1 = delegate). Receita: no exe, seguir 0x029DE990 até a alocação do
   thread e ver se um programa de bytecode é obrigatório; se for, achar um script pequeno do registro (`N dumpscripts`,
   coluna carregável) que possa hospedar o tick no lugar do story000.
4. **Calar o story000 sem matar.** Não medido. Receita: com tudo recusado, ver no log quais largadas o story000
   ainda tenta (`[nome|delegate]`); `cru_missao_flag = 1` para ver o byte de missão.
5. **Trânsito pelo servidor.** Hoje é só pela chave. Falta um evento do servidor para ligar/desligar em tempo real.

## Teste no jogo (uma sessão)
1. Copiar o `sixm-core.bin` novo. No `sixm.ini`: `mundo_branco = 1` (deixar `mundo_branco_cedo = 1`). Abrir o jogo.
2. No log procurar `mundo_branco: ligado`, `mundo_branco: largada CEDO`, as linhas `cru: largada:` e
   `mundo_branco: jogador existe`. Mandar o `sixm-client.log`.
3. Andar 3 minutos perto de ícones de missão: nenhuma missão, ícone, celular, troca de personagem ou autosave.
   `N scripts` mostra os threads e os recusados.
4. Servidor manda `__lv:teleport` para o ponto de nascer.
5. Se tudo ok: `mundo_branco_cedo = 2`, reabrir o jogo. Se travar/cair: `crashes.log` e voltar para 1.

## v96c: jogo limpo pelo servidor (base-6m)
`hud_mapa = 1`: a cada 1 s `SET_MINIMAP_HIDE_FOW(1)`, `_SET_PAUSEMAP_ZONE_OVERRIDE_ACTIVE(0)`, `_CLEAR_PAUSEMAP_COORDS` (medidos: sem
handler de script, célula 0 BOOL, gravam bytes +0x460/+0x486 do gerente do minimapa). `hud_gps_off = 1`: `SET_WAYPOINT_OFF` só nos
primeiros 90 s. `icones_canais = 0`: tira os blips da história de todas as vistas (mapa/radar/legenda). `_SET_OBJECTIVE_BLIP_ACTIVE`
precisa de handler (crash) e NÃO é usado. Abas BRIEF/PROGRESSO e o dinheiro do mapa: sem nativa e sem despejo do layout do app `map`; NÃO feito.
Efeito visual de tudo acima: NÃO medido no jogo.

## v100 (branch tel-blank-phone): celular e caixas de ajuda
- `cru_celular_jogador = 1` (base-6m): o celular da história é fechado (`_DESTROY_MOBILE_PHONE_FOR_PED`) no MESMO tick em que
  `_IS_PED_MOBILE_PHONE_ACTIVE` dá 1, sem a espera de 3 s e sem desistir. Exceção: o jogador apertou `INPUT_PHONE` (0x25418315,
  tabela do exe) num pad 0..2 nos últimos 2 s (`IS_CONTROL_JUST_PRESSED`) — o celular que ELE abriu fica até fechar. Ligações,
  diálogos e legendas continuam com `hud_conversas = 1`.
- `hud_mensagens = 3` (base-6m): a lista de mensagens do HUD (caixas de ajuda/tutorial, tipo 4 no log v99c) é lida no thread de
  script a cada tick (ReadProcessMemory, sem nativa) e `_STOP_ALL_HUD_MESSAGES_OF_TYPE` sai no mesmo tick (máx. 1 por tipo a
  cada 50 ms). Antes (2) a leitura era a cada 200 ms e a caixa piscava.
- Desconhecido: se o celular chega a desenhar 1 quadro antes de fechar; se `IS_CONTROL_JUST_PRESSED` vê a tecla que o VODKA manda;
  impedir o celular de abrir ANTES (sem nativa medida: `_SET_PLAYER_MOBILE_PHONE_MODE`/`_SET_MOBILE_PHONE_STATE_FOR_PED` sem
  significado medido, ficam desligadas); `CLEAR_FLOATING_HELP` (id sem significado medido, desligada); tipos de mensagem além do 4.

## pendente: abas do mapa (MAP/BRIEF/PROGRESS) e o $0 — parado em 17/12 (v106c)
- A barra de abas NÃO passa pelo parser de layout que o gancho do ESC vê: os widgets nascem quando o mapa abre.
  Só a varredura completa com o mapa aberto acha (v104c: `sixm-out-mapa-vivo-19.txt`, seção `## ABAS?`).
- Dono da barra: widget vtable RVA `0x0631AD00`, contagem de filhos u32 em `+0x16C` (= 3; `+0x168` também 3), vetor de filhos
  em `+0x170`. Cada aba: vt `0x06310470` -> `0x0631AD00` -> (`0x0630F060`, `0x06310470` com 6 filhos, 4 deles vt `0x061A7660`).
  Todo widget do mapa tem `joaat("map")` 0x8646B488 em `+0x84`. Texto das abas não decodificado (não é ASCII/UTF-16 em claro).
  Ordem do vetor = ordem na tela (provado no ESC), então a 1ª aba deve ser MAP.
- v105c (`menu_esc_mapa_so_map = 1`): contagem 3 -> 1 NÃO muda o desenho (as 3 abas continuaram) e ao FECHAR o mapa o jogo caiu:
  0xC0000005 lendo 0x12E4 em larp+0x76C177 (pilha +0x10DA51A < +0x10DA4E3 < +0x16019B8 < +0xBD74D, thread do jogo). Desligado no base.
- $0: não achado. A árvore sob o dono só tem as 3 abas; o pai do dono não foi achado (8 ponteiros para ele, nenhum é vetor de filhos reconhecido).
- Próximo passo possível: achar o flag de visibilidade do widget (não a contagem), ou o pai da tela inteira para achar o $0.
## v106 (branch limpar-tudo): auditoria do que ainda é da história
Fonte: logs v97c..v105c + dump do story000 (vmout/used.json, 806 nativas).
- Scripts: com a lista branca só rodam story000, regions e o nosso thread (0xd65ed092). A abertura 0xf024c932 é
  encerrada ~7 s depois do jogador; nieauthored é recusado. Nada mais tentou largar. Toda largada já sai no log (`cru: largada`).
- Ícones: no começo só a bússola (0xa41c8e01/0xd9819535, motor) e a seta (0x3ea0a440). Depois o pool fica em 11..13
  blips que entram e saem a cada passada: são os do story000 (só cria por `_BLIP_ADD_FOR_STYLE` e `BLIP_ADD_FOR_ENTITY`).
  Novo `mundo_branco_blips = 1`: os dois handlers devolvem 0 (atividades.rs, BLIPS; medido no arquivo).
- Atividades (lojas, interações, locais, eventos): entravam 50..60 s depois da abertura, porque `primeira` nunca dava
  "pronto" (cai nos 60 s). Novo `mundo_branco_atividades_cedo = 1`: entram 3 s depois de a abertura ser encerrada.
- Novo log só leitura: `icones: blip novo <handle> estilo .. sprite .. nome ..` uma vez por blip, com o tempo.
- Ficam sem nativa medida (só log): prompts "segure para usar" já registrados antes do patch, colecionáveis
  (`_COLLECTABLE_*`, só leitura/contagem no story000), `_SUBMIT_SCRIPT_EVENT` (44 lugares), pesca.
