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
### v124 (branch mapa-so-map, 17/12): abas só LIDAS; procura do "year(s) ago"
- Pedido do dono: no mapa só a aba MAP (hoje: Tab JASON & LUCIA MAP BRIEF PROGRESS Q) e tirar o texto "... year(s) ago in VC".
- `menu_esc_mapa_so_map = 1` agora é IGNORADO (log `esc: menu_esc_mapa_so_map = 1 IGNORADO`). Medido no exe: o laço de desmontagem
  0x010DA4A0 (slot +0x50 da vtable 0x06310470) anda só até a contagem +0x16C e, para cada filho com [+0x70] != 0 e byte [+0x155] == 1,
  chama 0x010DA500 (solta). Com a contagem 1 as outras abas não eram soltas: bate com o crash ao fechar o mapa (pilha +0x10DA51A < +0x10DA4E3).
- Nenhum flag de visibilidade de widget foi provado no arquivo. Candidatos vistos nos despejos v104c: dword +0x140 dos textos da aba
  (0xd06 x 0xc06: bit 0x100 muda na aba "diferente"), +0x144 (0xffffff5e x 0x200), byte +0x14D, byte +0x14F (0x3c/0x64). Por isso nada é escrito.
- Leitura nova (só leitura, roda com `menu_esc_medir = 1`, já ligado no server.json): barra de 2..8 abas (antes só 3 com 12 nós),
  `esc: abas do mapa: N abas achadas ...` e `esc: abas: campos que mudam entre as N abas ...` (u32 que diferem nó a nó, ponteiros pulados).
  Com isso o próximo log diz qual campo marca a aba selecionada e, comparando com o sublinhado rosa (só na selecionada), o de visibilidade.
- Procura de texto (só leitura, `menu_esc_mapa_textos = 0` desliga; até 2 vezes por sessão, ~10 s depois do ESC, até 180 s): "years ago",
  "year ago", "ago in " (e maiúsculas), ASCII e UTF-16, na memória toda; quem aponta para eles nos blocos dos widgets; e despejo do
  uiConditionStore marcando hashes iguais a joaat de nomes de aba (palpites). Arquivo `sixm-out-mapa-textos-N.txt`.
### v126 (branch mapa-cobrir): abas do mapa cortadas NA FONTE, igual ao ESC
- Medido no exe: os widgets das abas nascem por fábrica de tipo (ex.: 0x01FBD550 = `new 0x1C0` + construtor da vtable 0x0631AD00,
  registrado em 0x05CDD060), ou seja, vêm do layout lido pelo parser 0x04062610 — o mesmo do corte do ESC que funciona.
- Gancho do parser (esc.rs `abas_fonte`): com o menu de pausa aberto (u32 0x074462F0 > 0, lido a cada 100 ms; logs v104c..v108c: 1 do ESC
  até o `pausa: fim`) e depois da lista do ESC, todo nó-fonte com 2..8 filhos de mesmo dword +0x20, cada um com 6+ nós, vira
  `esc: abas FONTE candidata k: ... -> menu_esc_abas_fonte = 0xHASH/N/T` + `sixm-out-abas-fonte-k.txt`.
- Corte (`menu_esc_mapa_so_map_v2 = 1` + `menu_esc_abas_fonte` igual ao candidato): como o `plano` do ESC, reescreve o 1º filho (+0x48)
  e a contagem u32 +0x60 (só se ela = nº de filhos), mantendo a aba `menu_esc_abas_manter` (padrão 1 = MAP). Antes do parser: só 1 aba
  é criada e a desmontagem (0x010DA4A0, anda até a contagem) solta essa 1 — consistente, ao contrário do 3 -> 1 do v105c (depois de criadas).
  Guarda `sixm-abas-guarda.txt`: se o jogo cair até 15 s depois do corte, a próxima abertura não corta.
- Tab/Q (`menu_esc_abas_teclas`, padrão ligado): apagadas no WH_GETMESSAGE só com o menu de pausa aberto (fora do chat e de tela de script).
### v127: o que o teste v125 (17/12) mostrou sobre as abas
- A fonte das abas NÃO está nos despejos: os 40 `sixm-out-mapa-N` encheram em ~3 ms (2,73-2,74 s depois do 2º ESC) com a máquina de
  estados do app do mapa (`StateAppLauncher`, `StateToggleFade`, `StateUIObjectStreamedSceneHost`, links `key="back"`,
  `key="to_uiapp_progress"`, `key="next"`, `key="exit"`). Ou seja, as abas são APPS (uiapp_*) e trocar de aba é transição de estado;
  o layout da barra seria lido depois do limite. Não dá para tirar `menu_esc_abas_fonte` destes arquivos.
- A leitura viva não achou a barra porque usou blocos aprendidos ANTES do mapa abrir: a 2ª abertura do ESC (a do mapa, 128,8 s) não
  recomeçou as leituras, e a varredura "com o mapa aberto" (10 s depois do 1º ESC) não tinha terminado quando o log acabou (149 s).
- Pausadores classe 1 (0x074462F0): 1 do ESC (128,81 s) até depois de 149 s, com o mapa aberto: o sinal "menu aberto" vale com o mapa.
- v127: lista compacta de TODAS as listas lidas com o menu aberto (`sixm-out-mapa-fonte-lista.txt`, até 4000, com textos crus dos nós-valor:
  ponteiro +0x50 e tamanho +0x58, visto nos despejos), despejo até 120 listas, leituras vivas recomeçam a cada ESC e a varredura é 4 s depois.
### v128: fonte da barra de abas ACHADA no v126c e corte ligado por padrão
- `sixm-out-mapa-fonte-lista.txt` (v126c), +8416 ms depois do ESC (o mapa abriu ~8,2 s depois): nó `0x136c6f980`, +0x60 = 4, 4 filhos
  `type="rage__fwuiTabItemControl"` (cada um com um `rage__fwuiGrid`). O pai (+8415 ms, 5 filhos) traz o `rage__fwuiStackPanel`
  das abas, `UIIcon` (Tab), `rage__fwuiPanel`, `UIIcon` (Q). Antes (+8413/8414) a `rage__fwuiTabHeaderControl`. Nenhum outro nó da lista
  tem filhos desse tipo. As 16 candidatas genéricas (todas a 128,57 s, no ESC) eram do próprio ESC: o limite 16 acabou antes do mapa.
- Corte (esc.rs `barra_de_abas` + `cortar_barra`): igual ao ESC (+0x48 e +0x60 antes do parser), só depois de ver o app do mapa abrir no
  mesmo menu (`key="to_uiapp_progress"`, visto no v125c e no v126c), 1 vez por abertura do mapa. Aba mantida: a única com marca de mapa
  (texto "map"/"..._map" ou joaat("map")), senão `menu_esc_abas_manter` (padrão 1: MAP é a 2ª na tela). `menu_esc_mapa_so_map_v2` padrão 1.
- Risco não medido: o controle de abas pode guardar o índice da aba selecionada (MAP = 1) e, com 1 aba, ler fora. Se cair, a guarda
  `sixm-abas-guarda.txt` desliga o corte na abertura seguinte e o log diz `GUARDA ABAS v2`.
- A leitura viva segue sem achar a barra porque a varredura com o mapa aberto (17 GB) não termina antes de o mapa fechar; não importa mais.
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

## v108: varredura de todas as nativas do story000 (`mundo_branco_ui_historia`)
Fonte: vmout/used.json + story000.asm (dump 5b5eeffe), bytes do exe e95020b2. `regions` não tem despejo: não varrido.
Desligar só onde: 0 retornos (ou retorno medido em [[rcx+8]]), handler só pela tabela de nativas, não usado pelo 6M.
Mantido = o mundo precisa, só leitura, devolve valor (sem medida do retorno) ou é limpeza (UNREGISTER/CLEAR/HALT).

| Família | Nativa | RVA | Lugares | Ret | Decisão |
|---|---|---|---|---|---|
| areas_locais | ANIMSCRIPT::_CREATE_PROPERTY_LISTENER | 0x03ed6ec0 | 11 | 1 | mantida |
| areas_locais | MISC::_ATTACH_SCRIPT_AREA_TO_ENTITY | 0x03c18930 | 9 | 1 | mantida |
| areas_locais | MISC::_CLEAR_ALL_SCRIPT_AREA_EVENT_TRIGGERS | 0x03c18a20 | 24 | 0 | mantida |
| areas_locais | MISC::_CLEAR_SCRIPT_AREA_EVENT_TRIGGER | 0x03c18ac0 | 1 | 0 | mantida |
| areas_locais | MISC::_CREATE_SCRIPT_AREA | 0x03c18bb0 | 14 | 1 | mantida |
| areas_locais | MISC::_GET_DISCOVERABLE_LOCATION_ATTRIBUTE_AS_INT | 0x03cd18a0 | 4 | 1 | mantida |
| areas_locais | MISC::_GET_DISCOVERABLE_LOCATION_ATTRIBUTE_HASH | 0x03cd1900 | 18 | 1 | mantida |
| areas_locais | MISC::_GET_PROPERTY_INFO | 0x0445e990 | 13 | 0 | mantida |
| areas_locais | MISC::_GET_SCRIPT_AREA_FROM_NAME_HASH | 0x03c19880 | 2 | 1 | mantida |
| areas_locais | MISC::_GET_SCRIPT_AREA_INFO | 0x02f1f550 | 1 | 1 | mantida |
| areas_locais | MISC::_GET_SCRIPT_AREA_NAME_HASH | 0x03c19990 | 1 | 1 | mantida |
| areas_locais | MISC::_GET_SCRIPT_AREA_POSITION | 0x03c19a50 | 4 | 2 | mantida |
| areas_locais | MISC::_IS_DISCOVERED_CONTENT_LOCATION | 0x03cd3f80 | 5 | 1 | mantida |
| areas_locais | MISC::_IS_POINT_IN_SCRIPT_AREA | 0x03c19fe0 | 26 | 1 | mantida |
| areas_locais | MISC::_REGISTER_SCRIPT_AREA_EVENT_TRIGGER_FOR_ENTITY | 0x03c1a2c0 | 13 | 0 | DESLIGADA (atividades) |
| areas_locais | MISC::_REGISTER_SCRIPT_AREA_EVENT_TRIGGER_FOR_ENTITY_TAG | 0x03c1a240 | 1 | 0 | DESLIGADA (atividades) |
| areas_locais | MISC::_REMOVE_AREA | 0x03c1a390 | 48 | 1 | mantida |
| areas_locais | MISC::_SET_DISCOVERED_CONTENT_LOCATION | 0x03cd6c10 | 11 | 0 | DESLIGADA (atividades) |
| areas_locais | MISC::_SET_SCRIPT_AREA_COORDS | 0x03c1a7b0 | 2 | 0 | mantida |
| areas_locais | MISC::_SET_SCRIPT_AREA_EVENT_TRIGGER | 0x03c1a810 | 14 | 0 | DESLIGADA (atividades) |
| areas_locais | MISC::_UNREGISTER_SCRIPT_AREA_EVENT_TRIGGER_FOR_ALL_ENTITY_TAGS | 0x03c1aa20 | 1 | 0 | mantida |
| areas_locais | MISC::_UNREGISTER_SCRIPT_AREA_EVENT_TRIGGER_FOR_ENTITY | 0x03c1aac0 | 19 | 0 | mantida |
| areas_locais | PLAYER::GET_DISCOVERABLE_NAME_HASH_AND_TYPE_FOR_ENTITY | 0x03c09590 | 3 | 1 | mantida |
| areas_locais | PLAYER::_GET_DISCOVERABLE_LINKED_NAME_HASH | 0x03c1ad50 | 1 | 1 | mantida |
| areas_locais | PLAYER::_GET_DISCOVERABLE_NAME_HASH_FOR_CHARACTER | 0x03c095f0 | 1 | 1 | mantida |
| areas_locais | PLAYER::_GET_HAS_PLAYER_DISCOVERED_CHARACTER_NAME_SP | 0x044ff7a0 | 1 | 1 | mantida |
| areas_locais | PLAYER::_GET_IS_DISCOVERED_CHARACTER_NAME_KNOWN | 0x044ff980 | 1 | 1 | mantida |
| areas_locais | PLAYER::_SET_PLAYER_HAS_DISCOVERED_CHARACTER_NAME_SP | 0x04507ef0 | 1 | 0 | mantida |
| areas_locais | SCRIPT::_SYNC_GET_PROPERTY_COORDS | 0x04465740 | 13 | 1 | mantida |
| audio | AUDIO::CANCEL_MUSIC_EVENT | 0x04bf2700 | 1 | 1 | mantida |
| audio | AUDIO::DISABLE_PED_PAIN_AUDIO | 0x04bf8bc0 | 3 | 0 | mantida |
| audio | AUDIO::IS_SCRIPTED_CONVERSATION_PLAYING | 0x04bf69d0 | 2 | 1 | mantida |
| audio | AUDIO::IS_SCRIPTED_SPEECH_PLAYING | 0x04bf6a30 | 1 | 1 | mantida |
| audio | AUDIO::PLAY_PED_AMBIENT_SPEECH_NATIVE | 0x04bf3050 | 1 | 1 | mantida |
| audio | AUDIO::PREPARE_MUSIC_EVENT | 0x04bf72c0 | 1 | 1 | mantida |
| audio | AUDIO::SET_ANIMAL_MOOD | 0x04a8e380 | 2 | 0 | mantida |
| audio | AUDIO::SET_IS_SCRIPTED_SPEECH_DISABLED | 0x04bf8c90 | 3 | 0 | mantida |
| audio | AUDIO::STOP_PED_SPEAKING | 0x04bf8b40 | 3 | 0 | mantida |
| audio | AUDIO::STOP_SCRIPTED_CONVERSATION | 0x04bf06d0 | 3 | 1 | mantida |
| audio | AUDIO::_ADD_BLACKBOARD_DATA_ARRAY | 0x04bf07d0 | 5 | 0 | mantida |
| audio | AUDIO::_AUDIO_SOUNDBANK_CREATE | 0x04bf1e60 | 7 | 1 | mantida |
| audio | AUDIO::_AUDIO_SOUNDBANK_LOAD | 0x04bf1f20 | 1 | 0 | mantida |
| audio | AUDIO::_AUDIO_SOUNDBANK_SOUND_PLAY | 0x04bf2140 | 1 | 0 | mantida |
| audio | AUDIO::_AUDIO_SOUNDBANK_SOUND_SET_VARIABLE_FLOAT | 0x04bf22a0 | 3 | 0 | mantida |
| audio | AUDIO::_AUDIO_SOUNDBANK_SOUND_STOP | 0x04bf2340 | 1 | 0 | mantida |
| audio | AUDIO::_AUDIO_SOUND_SET_CREATE | 0x04bf1a10 | 6 | 1 | mantida |
| audio | AUDIO::_AUDIO_SOUND_SET_SOUND_CHANGE_SOUND | 0x04bf1a70 | 6 | 0 | mantida |
| audio | AUDIO::_AUDIO_SOUND_SET_SOUND_CREATE | 0x04bf1b10 | 6 | 1 | mantida |
| audio | AUDIO::_AUDIO_SOUND_SET_SOUND_PLAY_FRONTEND | 0x04bf1b70 | 6 | 0 | mantida |
| audio | AUDIO::_AUDIO_SOUND_SET_SOUND_STOP | 0x04bf1d60 | 1 | 0 | mantida |
| audio | AUDIO::_CLEAR_CONVERSATION_LINE_HISTORY | 0x04bf2940 | 1 | 0 | mantida |
| audio | AUDIO::_IS_ANY_SPEECH_OR_CONVERSATION_PLAYING | 0x04bf5520 | 1 | 1 | mantida |
| audio | AUDIO::_PLAY_SCRIPTED_CONVERSATION | 0x04bf7140 | 4 | 1 | mantida |
| audio | AUDIO::_REGISTER_TIMED_AUDIO_SCENE | 0x04bf7c00 | 3 | 0 | mantida |
| audio | AUDIO::_REMOVE_BLACKBOARD_VALUE | 0x04bf7ca0 | 9 | 0 | mantida |
| blip | MAP::BLIP_ADD_FOR_ENTITY | 0x044bc040 | 12 | 1 | DESLIGADA (blips) |
| blip | MAP::BLIP_ADD_MODIFIER | 0x044bc2f0 | 4 | 1 | mantida |
| blip | MAP::_BLIP_ADD_FOR_STYLE | 0x044bc230 | 21 | 1 | DESLIGADA (blips) |
| blip | MAP::_BLIP_SET_STYLE | 0x044bc630 | 1 | 1 | mantida |
| camera_cutscene | ANIMSCENE::IS_ENTITY_PLAYING_ANIM_SCENE | 0x03c0e450 | 2 | 1 | mantida |
| camera_cutscene | CAMERA::IS_GAMEPLAY_CAM_RENDERING | 0x03cd4260 | 3 | 1 | mantida |
| camera_cutscene | CAMERA::IS_SCREEN_FADED_IN | 0x03cd48c0 | 2 | 1 | mantida |
| camera_cutscene | CAMERA::IS_SCREEN_FADING_IN | 0x03cd4960 | 1 | 1 | mantida |
| camera_cutscene | CAMERA::IS_SCREEN_FADING_OUT | 0x03cd49b0 | 1 | 1 | mantida |
| camera_cutscene | CAMERA::STOP_CODE_GAMEPLAY_HINT | 0x03cd9330 | 3 | 0 | mantida |
| camera_cutscene | CAMERA::_CAM_SET_SCRIPTED_SCENE_MODE | 0x03ccdc90 | 5 | 0 | mantida |
| camera_cutscene | CAMERA::_CREATE_CAMERA_DATA_REQUEST | 0x03212b70 | 1 | 1 | mantida |
| camera_cutscene | CAMERA::_CREATE_GAMEPLAY_HINT | 0x03212bc0 | 1 | 1 | mantida |
| camera_cutscene | CAMERA::_FORCE_CINEMATIC_CAM_RENDERING | 0x03cd0890 | 2 | 0 | mantida |
| camera_cutscene | CAMERA::_FORCE_GAMEPLAY_CAM_HEADING_LIMITS | 0x03cd0940 | 2 | 0 | mantida |
| camera_cutscene | CAMERA::_INITIATE_SCREEN_FADE_OUT | 0x03cd38f0 | 3 | 0 | mantida |
| celular | MOBILE::_CAN_PED_ENTER_MOBILE_PHONE_STATE | 0x04c12590 | 1 | 1 | mantida |
| celular | PED::IS_PED_RUNNING_MOBILE_PHONE_TASK | 0x04bd18b0 | 3 | 1 | mantida |
| colecionavel | COLLECTABLE::_COLLECTABLE_CATEGORY_GET_COLLECTABLES | 0x03cce6d0 | 11 | 1 | mantida |
| colecionavel | COLLECTABLE::_COLLECTABLE_CATEGORY_GET_COUNT | 0x03cce730 | 1 | 1 | mantida |
| colecionavel | COLLECTABLE::_COLLECTABLE_CATEGORY_GET_NUM_COLLECTED | 0x03cceb00 | 1 | 1 | mantida |
| colecionavel | COLLECTABLE::_COLLECTABLE_CATEGORY_GET_NUM_FOUND | 0x03ccebc0 | 2 | 1 | mantida |
| colecionavel | COLLECTABLE::_COLLECTABLE_GET_CATEGORY_NAME | 0x03cced40 | 3 | 1 | mantida |
| colecionavel | COLLECTABLE::_COLLECTABLE_GET_NUM_FOUND | 0x03ccf1c0 | 20 | 1 | mantida |
| colecionavel | COLLECTABLE::_COLLECTABLE_GET_PICKUP_ITEM | 0x03ccf280 | 16 | 1 | mantida |
| colecionavel | COLLECTABLE::_COLLECTABLE_GET_SPAWN_MODEL | 0x03ccf340 | 17 | 1 | mantida |
| colecionavel | COLLECTABLE::_COLLECTABLE_INCREMENT_NUM_FOUND | 0x03ccf500 | 1 | 0 | DESLIGADA (ui_historia) |
| colecionavel | COLLECTABLE::_TALLY_GET_COLLECTABLES_IN_GROUP | 0x04468930 | 7 | 0 | DESLIGADA (ui_historia) |
| colecionavel | COLLECTABLE::_TALLY_IS_COLLECTABLE_IN_GROUP | 0x04468980 | 6 | 1 | mantida |
| colecionavel | MISC::_GET_TRACKED_CONTENT_COLLECTION_ITEMS | 0x03cd3600 | 1 | 2 | mantida |
| colecionavel | MISC::_INSERT_OUTFIT_COLLECTION_ITEM | 0x03e82810 | 2 | 1 | mantida |
| colecionavel | MISC::_IS_CONTENT_COLLECTION_AVAILABLE | 0x03cd3ec0 | 3 | 1 | mantida |
| colecionavel | MISC::_IS_CONTENT_COLLECTION_ITEM_UNLOCKED | 0x03cd3f20 | 2 | 1 | mantida |
| colecionavel | MISC::_REMOVE_OUTFIT_COLLECTION_ITEM | 0x03e8f0b0 | 4 | 1 | mantida |
| entidade | ENTITY::APPLY_FORCE_TO_ENTITY | 0x03c05850 | 5 | 0 | mantida |
| entidade | ENTITY::DOES_ENTITY_EXIST | 0x03c07510 | 213 | 1 | mantida |
| entidade | ENTITY::DOES_ENTITY_HAVE_DRAWABLE | 0x03c07570 | 2 | 1 | mantida |
| entidade | ENTITY::DOES_ENTITY_HAVE_PHYSICS | 0x03c075f0 | 4 | 1 | mantida |
| entidade | ENTITY::GET_ENTITY_ALBEDO | 0x03c09720 | 2 | 1 | mantida |
| entidade | ENTITY::GET_ENTITY_BONE_INDEX_BY_NAME | 0x03c09b00 | 2 | 1 | mantida |
| entidade | ENTITY::GET_ENTITY_MODEL | 0x03c0a460 | 27 | 1 | mantida |
| entidade | ENTITY::GET_ENTITY_ROTATION | 0x03c0a7b0 | 1 | 2 | mantida |
| entidade | ENTITY::GET_ENTITY_SPEED | 0x03c0a900 | 6 | 1 | mantida |
| entidade | ENTITY::GET_ENTITY_SUBMERGED_LEVEL | 0x03c0a970 | 1 | 1 | mantida |
| entidade | ENTITY::GET_ENTITY_TYPE | 0x03c0a9e0 | 2 | 1 | mantida |
| entidade | ENTITY::GET_ENTITY_UPRIGHT_VALUE | 0x03c0aa40 | 1 | 1 | mantida |
| entidade | ENTITY::GET_ENTITY_VELOCITY | 0x03c0aab0 | 1 | 2 | mantida |
| entidade | ENTITY::GET_IS_ANIMAL | 0x03c0b060 | 4 | 1 | mantida |
| entidade | ENTITY::GET_IS_PREDATOR | 0x03c0b3d0 | 1 | 1 | mantida |
| entidade | ENTITY::GET_OFFSET_FROM_ENTITY_GIVEN_WORLD_COORDS | 0x03c0bc90 | 1 | 2 | mantida |
| entidade | ENTITY::GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS | 0x03c0bd10 | 2 | 2 | mantida |
| entidade | ENTITY::GET_WORLD_POSITION_OF_ENTITY_BONE | 0x03c0ccf0 | 1 | 2 | mantida |
| entidade | ENTITY::HAS_COLLISION_LOADED_AROUND_ENTITY | 0x03c0ce60 | 1 | 1 | mantida |
| entidade | ENTITY::IS_ENTITY_AN_OBJECT | 0x03c0d940 | 3 | 1 | mantida |
| entidade | ENTITY::IS_ENTITY_ATTACHED | 0x03c0dc90 | 13 | 1 | mantida |
| entidade | ENTITY::IS_ENTITY_ATTACHED_TO_ENTITY | 0x03c0dc20 | 1 | 1 | mantida |
| entidade | ENTITY::IS_ENTITY_A_MISSION_ENTITY | 0x03c0d820 | 1 | 1 | mantida |
| entidade | ENTITY::IS_ENTITY_A_PED | 0x03c0d880 | 29 | 1 | mantida |
| entidade | ENTITY::IS_ENTITY_A_VEHICLE | 0x03c0d8e0 | 7 | 1 | mantida |
| entidade | ENTITY::IS_ENTITY_IN_AIR | 0x03c0ded0 | 9 | 1 | mantida |
| entidade | ENTITY::IS_ENTITY_IN_WATER | 0x03c0e0a0 | 4 | 1 | mantida |
| entidade | ENTITY::IS_MAP_ENTITY_PINNED | 0x03c0ed20 | 2 | 1 | mantida |
| entidade | ENTITY::PIN_CLOSEST_MAP_ENTITY | 0x03c0fa70 | 2 | 1 | mantida |
| entidade | ENTITY::SET_ENTITY_AS_MISSION_ENTITY | 0x03c12f00 | 5 | 0 | mantida |
| entidade | ENTITY::SET_ENTITY_LOAD_COLLISION_FLAG | 0x03c14600 | 2 | 0 | mantida |
| entidade | ENTITY::SET_ENTITY_NO_COLLISION_ENTITY | 0x03c14850 | 1 | 0 | mantida |
| entidade | ENTITY::SET_OBJECT_AS_NO_LONGER_NEEDED | 0x03c12fc0 | 11 | 0 | mantida |
| entidade | ENTITY::SET_PED_AS_NO_LONGER_NEEDED | 0x03c12f70 | 1 | 0 | mantida |
| entidade | ENTITY::SET_VEHICLE_AS_NO_LONGER_NEEDED | 0x03c13060 | 3 | 0 | mantida |
| entidade | ENTITY::_ADD_ENTITY_TAG | 0x03c046a0 | 7 | 0 | mantida |
| entidade | ENTITY::_DOES_THREAD_OWN_THIS_ENTITY | 0x03c07940 | 2 | 1 | mantida |
| entidade | ENTITY::_GET_CARRIABLE_ENTITY_CARRY_TYPE | 0x03c08df0 | 1 | 1 | mantida |
| entidade | ENTITY::_GET_CARRIABLE_ENTITY_LIST_FROM_PED | 0x03c08e50 | 1 | 1 | mantida |
| entidade | ENTITY::_GET_ENTITIES_NEAR_POINT | 0x03c096b0 | 1 | 1 | mantida |
| entidade | ENTITY::_GET_ENTITY_FACTION | 0x03c09e00 | 1 | 1 | mantida |
| entidade | ENTITY::_GET_ENTITY_LOCAL_BOUNDING_BOX | 0x03c0a2b0 | 3 | 0 | mantida |
| entidade | ENTITY::_GET_ENTITY_MASS | 0x03c0a370 | 3 | 1 | mantida |
| entidade | ENTITY::_GET_ENTITY_MOST_RECENT_OWNER_DATA | 0x03c0a530 | 4 | 1 | mantida |
| entidade | ENTITY::_GET_IS_CARRYING_SOMETHING | 0x03c0b1f0 | 1 | 1 | mantida |
| entidade | ENTITY::_GET_IS_CROCODILIAN | 0x03c0b250 | 1 | 1 | mantida |
| entidade | ENTITY::_GET_IS_DANGEROUS_ANIMAL | 0x03c0b2b0 | 1 | 1 | mantida |
| entidade | ENTITY::_GET_IS_LARGE_ANIMAL | 0x03c0b310 | 1 | 1 | mantida |
| entidade | ENTITY::_GET_OBJECT_ITEM_HASH | 0x044bf1c0 | 10 | 1 | mantida |
| entidade | ENTITY::_GET_OWNED_ENTITY | 0x03c0bde0 | 1 | 2 | mantida |
| entidade | ENTITY::_GET_PINNED_MAP_ENTITY | 0x03c0c030 | 2 | 2 | mantida |
| entidade | ENTITY::_GET_STORED_ENTITIES_OF_ENTITY | 0x04c13cc0 | 3 | 1 | mantida |
| entidade | ENTITY::_HAS_ENTITY_TAG | 0x03c0d430 | 37 | 1 | mantida |
| entidade | ENTITY::_PLACE_ENTITY_ON_GROUND_PROPERLY_DEFERRED | 0x03cd5410 | 1 | 0 | mantida |
| entidade | ENTITY::_QUERY_ENTITY_ATTACHED_AT_SLOT | 0x03c0fee0 | 8 | 1 | mantida |
| entidade | ENTITY::_REMOVE_ENTITY_TAG | 0x03c11030 | 4 | 0 | mantida |
| entidade | ENTITY::_REQUEST_ENTITY_PROP_STATE_UPDATE | 0x04c163c0 | 2 | 0 | mantida |
| entidade | ENTITY::_SET_ENTITY_CARRYING_FLAG | 0x03c13410 | 1 | 0 | mantida |
| entidade | ENTITY::_SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET | 0x03c135b0 | 1 | 0 | mantida |
| entidade | ENTITY::_SET_ENTITY_GHOSTED | 0x03c13ac0 | 30 | 0 | mantida |
| entidade | ENTITY::_SET_LIQUID_TINT_INDEX_FOR_ENTITY | 0x03c156e0 | 1 | 0 | mantida |
| entidade | ENTITY::_SET_WAIT_FOR_COLLISIONS_BEFORE_PROBE | 0x03c16ad0 | 2 | 0 | mantida |
| entidade | ENTITY::_UNPIN_MAP_ENTITY | 0x03c17b00 | 2 | 0 | mantida |
| entidade | NETWORK::NETWORK_TRY_ACCESS_TUNABLE_BOOL_HASH | 0x04c17f00 | 2 | 1 | mantida |
| entidade | NETWORK::_NETWORK_ACTIVITY_SET_CURRENT | 0x04c14750 | 1 | 0 | mantida |
| entidade | NETWORK::_NETWORK_TRY_ACCESS_TUNABLE_BOOL_DEFAULT_CONTEXT | 0x04c17ea0 | 10 | 1 | mantida |
| entidade | NETWORK::_NETWORK_TRY_ACCESS_TUNABLE_INT_DEFAULT_CONTEXT | 0x04c17fc0 | 14 | 1 | mantida |
| entidade | OBJECT::DELETE_OBJECT | 0x04c12de0 | 1 | 0 | mantida |
| entidade | OBJECT::GET_OFFSET_FROM_COORD_AND_HEADING_IN_WORLD_COORDS | 0x04c139b0 | 1 | 2 | mantida |
| entidade | OBJECT::_CLEAR_PROP_STATE | 0x04c127f0 | 2 | 0 | mantida |
| entidade | OBJECT::_FORCE_PROP_STATE | 0x04c13110 | 2 | 0 | mantida |
| entidade | OBJECT::_GET_MODEL_EXTENSION_HASH | 0x04c13670 | 3 | 1 | mantida |
| entidade | OBJECT::_GET_OFFSET_FROM_COORD_AND_ROTATION_IN_WORLD_COORDS | 0x04c13a30 | 4 | 2 | mantida |
| entidade | OBJECT::_IS_PROP_STORAGE_BUSY | 0x04c14330 | 1 | 1 | mantida |
| entidade | OBJECT::_OBJECT_FORCE_PHYSICS_INSTANCE | 0x04c15fc0 | 1 | 1 | mantida |
| entidade | OBJECT::_SET_MODEL_EXTENSION_HASH | 0x04c17bd0 | 3 | 0 | mantida |
| entidade | OBJECT::_SET_OBJECT_TARGETTABLE_OPTION_8 | 0x04c17630 | 3 | 0 | mantida |
| entidade | STREAMING::REQUEST_MODEL | 0x04461060 | 5 | 0 | mantida |
| entidade | STREAMING::SET_MODEL_AS_NO_LONGER_NEEDED | 0x04460770 | 7 | 0 | mantida |
| entidade | VEHICLE::GET_DISPLAY_NAME_FROM_VEHICLE_MODEL | 0x04a82d90 | 1 | 1 | mantida |
| entidade | VEHICLE::GET_DRIVER_OF_VEHICLE | 0x04a82e70 | 2 | 2 | mantida |
| entidade | VEHICLE::GET_VEHICLE_BODY_HEALTH | 0x04a86150 | 2 | 1 | mantida |
| entidade | VEHICLE::GET_VEHICLE_ENGINE_HEALTH | 0x04a865d0 | 1 | 1 | mantida |
| entidade | VEHICLE::GET_VEHICLE_MODEL_VALUE | 0x04a86db0 | 5 | 1 | mantida |
| entidade | VEHICLE::IS_THIS_MODEL_A_BIKE | 0x04a89780 | 1 | 1 | mantida |
| entidade | VEHICLE::IS_THIS_MODEL_A_CAR | 0x04a89840 | 1 | 1 | mantida |
| entidade | VEHICLE::IS_VEHICLE_DRIVEABLE | 0x04a89b90 | 2 | 1 | mantida |
| entidade | VEHICLE::IS_VEHICLE_SEAT_FREE | 0x04a8a720 | 2 | 1 | mantida |
| entidade | VEHICLE::SET_VEHICLE_FIXED | 0x04a93300 | 2 | 0 | mantida |
| entidade | VEHICLE::SET_VEHICLE_FORWARD_SPEED | 0x04a933c0 | 1 | 0 | mantida |
| entidade | VEHICLE::SET_VEHICLE_NEEDS_TO_BE_HOTWIRED | 0x02b79190 | 2 | 0 | mantida |
| entidade | VEHICLE::_ADD_MOD_ITEM_TO_VEHICLE | 0x04a7e390 | 3 | 0 | mantida |
| entidade | VEHICLE::_DOES_VEHICLE_HAVE_ALL_TAGS | 0x04a80db0 | 1 | 1 | mantida |
| entidade | VEHICLE::_DOES_VEHICLE_MODEL_HAVE_ANY_TAG | 0x04a810d0 | 7 | 1 | mantida |
| entidade | VEHICLE::_GET_CURRENT_MOD_ITEM_IN_SLOT_ON_VEHICLE | 0x04a82780 | 1 | 1 | mantida |
| entidade | VEHICLE::_GET_CURRENT_VEHICLE_ITEM | 0x04a829c0 | 5 | 1 | mantida |
| entidade | VEHICLE::_GET_ENTRY_POINT_POSITION | 0x04bf41b0 | 1 | 2 | mantida |
| entidade | VEHICLE::_GET_ITEM_VARIANT | 0x04a83d10 | 4 | 1 | mantida |
| entidade | VEHICLE::_GET_SHOP_TYPES_FOR_VEHICLE_ITEM | 0x04a85d10 | 1 | 0 | mantida |
| entidade | VEHICLE::_GET_VEHICLE_FITTED_MAKE_ITEM | 0x04a86720 | 1 | 1 | mantida |
| entidade | VEHICLE::_GET_VEHICLE_MAKE_NAME_HASH | 0x04a86900 | 4 | 1 | mantida |
| entidade | VEHICLE::_GET_VEHICLE_MAKE_NAME_HASH_FROM_MODEL | 0x04a868a0 | 5 | 1 | mantida |
| entidade | VEHICLE::_GET_VEHICLE_MAKE_TEXTURE | 0x04a86a10 | 1 | 1 | mantida |
| entidade | VEHICLE::_GET_VEHICLE_MANUFACTURER_TEXTURE_FROM_MODEL | 0x04a86a70 | 2 | 1 | mantida |
| entidade | VEHICLE::_GET_VEHICLE_MODEL_FROM_ITEM | 0x04a86ca0 | 4 | 1 | mantida |
| entidade | VEHICLE::_GET_VEHICLE_NAME_HASH | 0x04a86e10 | 1 | 1 | mantida |
| entidade | VEHICLE::_GET_VEHICLE_PETROL_CAPACITY_AND_LEVEL | 0x04a86fc0 | 1 | 0 | mantida |
| entidade | VEHICLE::_HAS_NITROUS | 0x04a88170 | 3 | 1 | mantida |
| entidade | VEHICLE::_IS_VEHICLE_GRAPHICS_READY | 0x04a8a100 | 1 | 1 | mantida |
| entidade | VEHICLE::_PICK_VEHICLE_MODEL_FROM_POPULATION_SET | 0x04a8c4f0 | 1 | 0 | mantida |
| entidade | VEHICLE::_SET_GENERIC_VEHICLE_FLAG | 0x04a8f9f0 | 6 | 0 | mantida |
| entidade | VEHICLE::_SET_NITROUS_LEVEL | 0x04a907b0 | 4 | 0 | mantida |
| entidade | VEHICLE::_SET_PETROL_LEVEL_FRACTION | 0x04a90d90 | 5 | 0 | mantida |
| entidade | VEHICLE::_VEHICLE_IS_KEY_LOCKED | 0x04a96d60 | 1 | 1 | mantida |
| eventos | EVENT::ADD_SHOCKING_EVENT_AT_POSITION | 0x03c04dd0 | 1 | 1 | mantida |
| eventos | EVENT::_ADD_OBJECT_MONITOR | 0x03c04ad0 | 25 | 2 | mantida |
| eventos | EVENT::_CAN_ADD_OBJECT_MONITOR | 0x03c05f40 | 1 | 1 | mantida |
| eventos | EVENT::_EMIT_WORLD_FLOW_EVENT | 0x044be0a0 | 4 | 0 | DESLIGADA (atividades) |
| eventos | SCRIPT::GET_EVENT_DATA | 0x029cc370 | 11 | 1 | mantida |
| eventos | SCRIPT::_HAS_FORCED_EVENT_PED | 0x04469580 | 3 | 1 | mantida |
| eventos | SCRIPT::_SUBMIT_SCRIPT_EVENT | 0x04465310 | 44 | 0 | mantida |
| interacao | ENTITY::_SET_ENTITY_INTERACTION_FLAGS | 0x03c13f90 | 1 | 0 | DESLIGADA (ui_historia) |
| interacao | ENTITY::_SET_ENTITY_INTERACTION_LOCKON_MODE | 0x03c13ff0 | 2 | 0 | mantida |
| interacao | PED::_GET_PED_INTERACTION_PERSONALITY | 0x04bccd30 | 1 | 1 | mantida |
| interacao | PED::_LOAD_PED_ITEM_INTERACTION | 0x044c10f0 | 1 | 1 | mantida |
| interacao | PED::_UNLOAD_PED_ITEM_INTERACTION | 0x044cb6f0 | 1 | 0 | mantida |
| interacao | PLAYER::_ADD_INTERACTION_CONTEXT | 0x044fbdd0 | 2 | 0 | DESLIGADA (atividades) |
| interacao | PLAYER::_ADD_INTERACTION_GROUP_FLAG | 0x044fbf20 | 3 | 0 | DESLIGADA (ui_historia) |
| interacao | PLAYER::_ADD_INTERACTION_OPTION | 0x044fbfc0 | 13 | 1 | mantida |
| interacao | PLAYER::_ADD_INTERACTION_OPTION_FLAG | 0x044fbf70 | 54 | 0 | DESLIGADA (ui_historia) |
| interacao | PLAYER::_GRANT_INTERACTION | 0x04502530 | 6 | 0 | DESLIGADA (atividades) |
| interacao | PLAYER::_HALT_INTERACTION | 0x045025d0 | 8 | 0 | mantida |
| interacao | PLAYER::_HOLD_INTERACTION | 0x04502840 | 11 | 0 | DESLIGADA (ui_historia) |
| interacao | PLAYER::_HOLD_INTERACTION_CLEAR | 0x045027f0 | 1 | 0 | mantida |
| interacao | PLAYER::_IS_INTERACTION_DISABLED | 0x04502e80 | 1 | 1 | mantida |
| interacao | PLAYER::_IS_INTERACTION_GROUP_VALID | 0x04502ee0 | 7 | 1 | mantida |
| interacao | PLAYER::_REGISTER_INTERACTION_GROUP | 0x04504dd0 | 3 | 1 | mantida |
| interacao | PLAYER::_REGISTER_INTERACTION_ON_TRIGGERED | 0x04504ea0 | 18 | 0 | DESLIGADA (atividades) |
| interacao | PLAYER::_REGISTER_INTERACTION_ON_USE_CHANGED | 0x04504f60 | 1 | 0 | DESLIGADA (atividades) |
| interacao | PLAYER::_REGISTER_STANDALONE_INTERACTION | 0x045050e0 | 1 | 1 | mantida |
| interacao | PLAYER::_REQUEST_INTERACTION_PRIORITY | 0x045058c0 | 11 | 0 | DESLIGADA (ui_historia) |
| interacao | PLAYER::_UNREGISTER_INTERACTION_GROUP | 0x0450a780 | 7 | 0 | mantida |
| interacao | PLAYER::_UNREGISTER_INTERACTION_ON_TRIGGERED | 0x0450a7d0 | 10 | 0 | mantida |
| interacao | PLAYER::_UNREGISTER_INTERACTION_ON_USE_COMPLETED | 0x0450a890 | 1 | 0 | mantida |
| interacao | PLAYER::_UNREGISTER_STANDALONE_INTERACTION | 0x0450a950 | 18 | 0 | mantida |
| interacao | TASK::START_TASK_ITEM_INTERACTION | 0x04bf99b0 | 3 | 0 | DESLIGADA (ui_historia) |
| interacao | TASK::_SET_ITEM_INTERACTION_STATE | 0x044c3680 | 2 | 0 | DESLIGADA (ui_historia) |
| interacao | TASK::_START_ITEM_INTERACTION | 0x044c40d0 | 1 | 1 | mantida |
| interacao | TASK::_TASK_ENTITY_INTERACTION | 0x044c4d60 | 2 | 1 | mantida |
| jogador | PLAYER::GET_PLAYER_INDEX | 0x04501320 | 121 | 1 | mantida |
| jogador | PLAYER::IS_PLAYER_BEING_ARRESTED | 0x03e8bb00 | 2 | 1 | mantida |
| jogador | PLAYER::_BLOCK_PLAYER_ACTIVITY_FLAGS | 0x044fcba0 | 1 | 0 | mantida |
| jogador | PLAYER::_CLEAR_PLAYER_CHARACTER_STATE_REQUEST | 0x044fd680 | 5 | 0 | mantida |
| jogador | PLAYER::_GET_CURRENT_PLAYER_ID | 0x044fefd0 | 2 | 1 | mantida |
| jogador | PLAYER::_GET_NET_RELATIONSHIP_SCORE | 0x045006f0 | 1 | 1 | mantida |
| jogador | PLAYER::_GET_PARTNER_PED | 0x04500980 | 27 | 2 | mantida |
| jogador | PLAYER::_GET_PARTNER_PLAYER_CHARACTER_HASH | 0x045009e0 | 24 | 1 | mantida |
| jogador | PLAYER::_GET_PLAYER_CHARACTER_HASH | 0x04500a90 | 52 | 1 | mantida |
| jogador | PLAYER::_GET_PLAYER_IDEAL_AIM_TARGET | 0x045012c0 | 1 | 1 | mantida |
| jogador | PLAYER::_GET_RELATIONSHIP_TIER | 0x04501860 | 1 | 1 | mantida |
| jogador | PLAYER::_GET_STORY_CHARACTER_TEMPERAMENT_LEVEL | 0x04502000 | 4 | 1 | mantida |
| jogador | PLAYER::_IS_PROTAGONIST_RELATIONSHIP_GOOD_OR_BETTER | 0x04503610 | 1 | 1 | mantida |
| jogador | PLAYER::_IS_SWITCH_PARTNER_ACTIVE | 0x04503d50 | 5 | 1 | mantida |
| jogador | PLAYER::_MODIFY_INFINITE_TRAIL_VISION | 0x04503f40 | 4 | 0 | mantida |
| jogador | PLAYER::_REGISTER_ENTITY_INTERACTIVE_FOCUS | 0x04504a50 | 3 | 1 | mantida |
| jogador | PLAYER::_SAVE_GET_PLAYER_RESPAWN_COORDS | 0x04461c00 | 1 | 2 | mantida |
| jogador | PLAYER::_SET_EXPLOSIVE_AMMO_CHEAT | 0x03e90510 | 7 | 0 | mantida |
| jogador | PLAYER::_SET_FORCE_PLAYER_CHEAT_FLAG | 0x03e905e0 | 2 | 0 | mantida |
| jogador | PLAYER::_SET_PLAYER_ACTION_POINT_APPEARANCE | 0x04507350 | 2 | 0 | mantida |
| jogador | PLAYER::_SET_PLAYER_DEFENSE_TYPE_MODIFIER | 0x04507db0 | 2 | 0 | mantida |
| jogador | PLAYER::_UNLINK_INTERACTIVE_FOCUS | 0x0450a3c0 | 5 | 0 | mantida |
| jogador | PLAYER::_UNLOCK_PLAYER_ACTIVITY_FLAGS | 0x0450a4b0 | 1 | 0 | mantida |
| minigame | EVENT::_EMIT_FISHING_EVENT | 0x044bde70 | 1 | 0 | DESLIGADA (ui_historia) |
| minigame | OBJECT::_GET_FISHING_LINE_DATA | 0x04a830f0 | 1 | 1 | mantida |
| minigame | OBJECT::_GET_FISHING_ROD_STATE_FLAG | 0x04a831d0 | 1 | 1 | mantida |
| minigame | OBJECT::_GET_FISHING_TACKLE_ENTITY | 0x04a83230 | 19 | 2 | mantida |
| minigame | OBJECT::_SET_ACTIVE_FISHING_LINE_TARGET | 0x04a8dbf0 | 1 | 0 | DESLIGADA (ui_historia) |
| minigame | OBJECT::_SET_FISHING_ROD_LINE_TENSION | 0x04a8f5b0 | 5 | 0 | DESLIGADA (ui_historia) |
| minigame | OBJECT::_SET_FISHING_ROD_STATE_FLAGS | 0x04a8f610 | 37 | 0 | DESLIGADA (ui_historia) |
| minigame | OBJECT::_UPDATE_FISHING_ROD_FISH_ACTIVITY | 0x04a96b40 | 12 | 0 | DESLIGADA (ui_historia) |
| minigame | OBJECT::_UPDATE_FISHING_ROD_FISH_STRENGTH | 0x04a96ba0 | 2 | 0 | DESLIGADA (ui_historia) |
| minigame | STATS::_STAT_FISH_CAUGHT | 0x04463730 | 1 | 0 | DESLIGADA (ui_historia) |
| minigame | STATS::_STAT_FISH_WEIGHED | 0x04463790 | 1 | 0 | DESLIGADA (ui_historia) |
| minigame | TASK::TASK_SWAP_FISHING_BAIT | 0x044c8720 | 1 | 0 | DESLIGADA (ui_historia) |
| minigame | TASK::_GET_FISHING_REEL_INPUT | 0x04a83160 | 1 | 1 | mantida |
| minigame | TASK::_GET_HOLD_TO_REEL_SETTING_ENABLED | 0x044be6e0 | 2 | 1 | mantida |
| minigame | TASK::_SET_FISHING_BAIT | 0x04a8f470 | 2 | 1 | mantida |
| minigame | TASK::_SET_FISHING_PED_ANIM_RATE | 0x04a8f4e0 | 3 | 1 | mantida |
| minigame | WEAPON::_IS_WEAPON_A_FISHING_ROD | 0x04a8add0 | 15 | 1 | mantida |
| outros | ? | 0x01225b6a | 1 | 150 | mantida |
| outros | ? | 0x03f2f888 | 1 | 249 | mantida |
| outros | ANIMSCRIPT::_ANIMSCRIPT_APPLY_ENTITY_ANIM_PARAM | 0x03182750 | 1 | 1 | mantida |
| outros | ANIMSCRIPT::_ANIMSCRIPT_GET_PED_BREATH_PHASE | 0x031827a0 | 1 | 1 | mantida |
| outros | ANIMSCRIPT::_ANIMSCRIPT_GET_SUSPENSION_COMPRESSION | 0x031827f0 | 8 | 1 | mantida |
| outros | ANIMSCRIPT::_ANIMSCRIPT_GET_TARGET_MOVE_BLEND_RATIO | 0x03182840 | 1 | 1 | mantida |
| outros | ANIMSCRIPT::_ANIMSCRIPT_GET_VEHICLE_WHEEL_RADIUS | 0x03182890 | 12 | 1 | mantida |
| outros | ANIMSCRIPT::_ANIMSCRIPT_IS_PED_IN_ANY_VEHICLE | 0x031828e0 | 2 | 1 | mantida |
| outros | ANIMSCRIPT::_ANIMSCRIPT_IS_PED_MALE | 0x03182920 | 19 | 1 | mantida |
| outros | ANIMSCRIPT::_ANIMSCRIPT_SET_HEADING_LIMITS | 0x03182960 | 1 | 0 | mantida |
| outros | ANIMSCRIPT::_ANIMSCRIPT_SET_PITCH_LIMITS | 0x031829a0 | 1 | 0 | mantida |
| outros | ANIMSCRIPT::_ANIMSCRIPT_SET_ROLL_LIMITS | 0x031829e0 | 1 | 0 | mantida |
| outros | ANIMSCRIPT::_ANIMSCRIPT_SET_TWIST_LIMITS | 0x03182a20 | 1 | 0 | mantida |
| outros | ANIMSCRIPT::_ANIMSCRIPT_SET_VECTOR2_PARAMS | 0x03182a60 | 9 | 0 | mantida |
| outros | ANIMSCRIPT::_ANIMSCRIPT_SET_VECTOR_PARAMS | 0x03182ab0 | 10 | 0 | mantida |
| outros | ANIMSCRIPT::_CREATE_BLACKBOARD_BOOL_LISTENER | 0x02bb29c0 | 7 | 1 | mantida |
| outros | ANIMSCRIPT::_CREATE_BLACKBOARD_FLOAT_LISTENER | 0x02bb2a60 | 70 | 1 | mantida |
| outros | ANIMSCRIPT::_CREATE_BLACKBOARD_QUATERNION_LISTENER | 0x02bb2b00 | 1 | 1 | mantida |
| outros | ANIMSCRIPT::_CREATE_BLACKBOARD_VECTOR2_LISTENER | 0x02bb2ba0 | 2 | 1 | mantida |
| outros | ANIMSCRIPT::_CREATE_BLACKBOARD_VECTOR_LISTENER | 0x02bb2c40 | 3 | 1 | mantida |
| outros | ANIMSCRIPT::_DECLARE_BLACKBOARD_KEY | 0x02bb2ce0 | 9 | 0 | mantida |
| outros | ANIMSCRIPT::_EVALUATE_NODE_TRANSFORMS | 0x03ed6f50 | 1 | 0 | mantida |
| outros | ANIMSCRIPT::_GET_ANIM_SCRIPT_DATA | 0x02bb2d30 | 82 | 1 | mantida |
| outros | BUILTIN::_GET_TYPE_HANDLE | 0x03ddf140 | 119 | 1 | mantida |
| outros | CLOCK::ADVANCE_CLOCK_TIME_TO | 0x03ccd7e0 | 1 | 0 | mantida |
| outros | CLOCK::GET_CLOCK_DAY_OF_MONTH | 0x03cd0d70 | 1 | 1 | mantida |
| outros | CLOCK::GET_CLOCK_MONTH | 0x03cd0eb0 | 1 | 1 | mantida |
| outros | CLOCK::GET_CLOCK_SECONDS | 0x03cd0f00 | 3 | 1 | mantida |
| outros | CLOCK::GET_CLOCK_YEAR | 0x03cd0f50 | 1 | 1 | mantida |
| outros | CLOCK::PAUSE_CLOCK | 0x03cd53c0 | 2 | 0 | mantida |
| outros | CLOCK::_ADD_TO_SECONDS_SINCE_BASE_YEAR | 0x03ccd720 | 2 | 0 | mantida |
| outros | CLOCK::_GET_HOURS_FROM_SECONDS | 0x03cd21b0 | 2 | 1 | mantida |
| outros | CLOCK::_GET_SECONDS_SINCE_BASE_YEAR | 0x03cd3220 | 10 | 1 | mantida |
| outros | CLOCK::_SET_ENCODED_DATE_TIME | 0x03cd70b0 | 1 | 0 | mantida |
| outros | CLOCK::_SET_HOURS_IN_SECONDS | 0x03cd7640 | 3 | 0 | mantida |
| outros | CLOCK::_SET_MINUTES_OF_SECONDS_SINCE_BASE_YEAR | 0x03cd77d0 | 3 | 0 | mantida |
| outros | DECORATOR::DECOR_EXIST_ON | 0x03cda370 | 8 | 1 | mantida |
| outros | DECORATOR::DECOR_GET_BOOL | 0x03cda3d0 | 2 | 1 | mantida |
| outros | DECORATOR::DECOR_GET_INT | 0x03cda430 | 7 | 1 | mantida |
| outros | DECORATOR::DECOR_IS_REGISTERED_AS_TYPE | 0x03cda590 | 9 | 1 | mantida |
| outros | FIRE::ADD_EXPLOSION | 0x03c04930 | 3 | 0 | mantida |
| outros | FIRE::ADD_OWNED_EXPLOSION | 0x03c04bb0 | 6 | 0 | mantida |
| outros | GRAPHICS::DOES_PARTICLE_FX_LOOPED_EXIST | 0x03c07810 | 10 | 1 | mantida |
| outros | GRAPHICS::DRAW_LIGHT_WITH_RANGE | 0x03c07a90 | 1 | 0 | mantida |
| outros | GRAPHICS::SET_PARTICLE_FX_LOOPED_EVOLUTION | 0x03c18130 | 4 | 0 | mantida |
| outros | GRAPHICS::STOP_PARTICLE_FX_LOOPED | 0x03c17540 | 8 | 0 | mantida |
| outros | GRAPHICS::USE_PARTICLE_FX_ASSET | 0x03c18490 | 4 | 0 | mantida |
| outros | GRAPHICS::_FORCE_FINISH_ANIMPOSTFX_STACKHASH | 0x03c088b0 | 1 | 0 | mantida |
| outros | GRAPHICS::_IS_ANIMPOSTFX_STACKHASH_PLAYING | 0x03c0d5f0 | 4 | 1 | mantida |
| outros | GRAPHICS::_PLAY_ANIMPOSTFX_STACKHASH | 0x03c0fc80 | 7 | 0 | mantida |
| outros | GRAPHICS::_PLAY_ANIMPOSTFX_STACKHASH_TIMED | 0x03c0fc30 | 16 | 0 | mantida |
| outros | GRAPHICS::_REMOVE_PARTICLE_FX_FROM_OBJECT | 0x03c112d0 | 1 | 0 | mantida |
| outros | GRAPHICS::_SET_TRIGGERED_PARTICLE_FX_NON_LOOPED_EVOLUTION | 0x03c16920 | 2 | 0 | mantida |
| outros | GRAPHICS::_START_PTFX_LOOPED_AT_COORD | 0x03c16e50 | 1 | 1 | mantida |
| outros | GRAPHICS::_START_PTFX_LOOPED_ON_ENTITY_BONE | 0x03c16f00 | 1 | 1 | mantida |
| outros | GRAPHICS::_STOP_ANIMPOSTFX_STACKHASH | 0x03c17370 | 21 | 0 | mantida |
| outros | GRAPHICS::_TRIGGER_PARTICLE_FX_NON_LOOPED_AT_COORD | 0x03c178a0 | 2 | 1 | mantida |
| outros | INTERIOR::ACTIVATE_INTERIOR_ENTITY_SET | 0x03e82440 | 1 | 0 | mantida |
| outros | INTERIOR::DEACTIVATE_INTERIOR_ENTITY_SET | 0x03e93140 | 1 | 0 | mantida |
| outros | INTERIOR::DISABLE_INTERIOR | 0x03e824a0 | 1 | 0 | mantida |
| outros | INTERIOR::GET_INTERIOR_AT_COORDS | 0x03e85d40 | 2 | 1 | mantida |
| outros | INTERIOR::GET_INTERIOR_FROM_ENTITY | 0x03e85e00 | 1 | 1 | mantida |
| outros | INTERIOR::IS_COLLISION_MARKED_OUTSIDE | 0x03e934b0 | 2 | 1 | mantida |
| outros | INTERIOR::IS_INTERIOR_ENTITY_SET_ACTIVE | 0x03e93510 | 2 | 1 | mantida |
| outros | INTERIOR::IS_VALID_INTERIOR | 0x03e8c660 | 3 | 1 | mantida |
| outros | INTERIOR::_GET_ENTITIES_OF_INTERIOR_ENTITY_SET | 0x03e85420 | 2 | 1 | mantida |
| outros | ITEMSETS::CREATE_ITEMSET | 0x03e83890 | 3 | 1 | mantida |
| outros | ITEMSETS::DESTROY_ITEMSET | 0x03e83b00 | 3 | 0 | mantida |
| outros | ITEMSETS::GET_INDEXED_ITEM_IN_ITEMSET | 0x03e85c20 | 3 | 1 | mantida |
| outros | MISC::ACTIVATE_GOAL_CONTEXT | 0x03c04220 | 8 | 1 | mantida |
| outros | MISC::CLEAR_AREA | 0x03e82f40 | 1 | 0 | mantida |
| outros | MISC::DEACTIVATE_GOAL_CONTEXT | 0x03c06ea0 | 10 | 0 | mantida |
| outros | MISC::GET_FRAME_COUNT | 0x03e85700 | 11 | 1 | mantida |
| outros | MISC::GET_GAME_TIMER | 0x03e85810 | 7 | 1 | mantida |
| outros | MISC::GET_HEADING_FROM_VECTOR_2D | 0x03e85ab0 | 2 | 1 | mantida |
| outros | MISC::GET_MODEL_DIMENSIONS | 0x03e867b0 | 1 | 0 | mantida |
| outros | MISC::_ADD_CHILD_GOAL_CONTEXT | 0x03c04490 | 672 | 0 | mantida |
| outros | MISC::_CLEAR_STATE_FLAG_OF_CONTENT_LOCATION | 0x03cce580 | 12 | 0 | mantida |
| outros | MISC::_CONDITION_ACTIVATE | 0x03ccf5a0 | 2 | 1 | mantida |
| outros | MISC::_CONDITION_DEACTIVATE | 0x03ccf6a0 | 1 | 1 | mantida |
| outros | MISC::_CONDITION_IS_ACTIVE | 0x03ccf7c0 | 42 | 1 | mantida |
| outros | MISC::_CREATE_KEY_SET | 0x03ed6f10 | 23 | 1 | mantida |
| outros | MISC::_DELETE_GOAL_CONTEXT_CALLBACKS | 0x03c070e0 | 8 | 0 | mantida |
| outros | MISC::_DOES_ITEM_HAVE_VALID_BASE | 0x03e83c90 | 3 | 1 | mantida |
| outros | MISC::_DOOR_SYSTEM_IS_LOCATION_OF_TYPE | 0x03cd0310 | 1 | 1 | mantida |
| outros | MISC::_DO_ANY_ACTIVE_INSTANCES_HAVE_FLAG | 0x04a80bd0 | 1 | 1 | mantida |
| outros | MISC::_FIND_BEST_RESPAWN_POINT_ASYNC | 0x03c18eb0 | 2 | 1 | mantida |
| outros | MISC::_GET_ASSIGNED_LOCATION_SLOT_ID | 0x03cd0ab0 | 1 | 1 | mantida |
| outros | MISC::_GET_CONTENT_LOCATION_STATE | 0x03cd1190 | 1 | 1 | mantida |
| outros | MISC::_GET_CURRENT_GAME_MODE_HASH | 0x03c091f0 | 2 | 0 | mantida |
| outros | MISC::_GET_CURRENT_GAME_MODE_PLAYER_CHARACTERS | 0x03c09240 | 2 | 2 | mantida |
| outros | MISC::_GET_CURRENT_OWNED_ESTATES | 0x0445dca0 | 2 | 1 | mantida |
| outros | MISC::_GET_ELEMENT_ENTRY_HASHES_OF_LOCATION | 0x03cd1d20 | 1 | 1 | mantida |
| outros | MISC::_GET_ENTITY_FROM_ITEM | 0x03e85480 | 3 | 2 | mantida |
| outros | MISC::_GET_ESTATE_ENTITY_DATA | 0x0445dde0 | 1 | 1 | mantida |
| outros | MISC::_GET_ESTATE_ENTRY_ENTITIES | 0x0445de40 | 1 | 2 | mantida |
| outros | MISC::_GET_ESTATE_OWNER_CHARACTERS | 0x0445df70 | 4 | 1 | mantida |
| outros | MISC::_GET_GAME_TIMER_NON_SCALED_CLIPPED | 0x03e857d0 | 19 | 1 | mantida |
| outros | MISC::_GET_GROUND_Z_AND_MATERIAL_FOR_3D_COORD | 0x03e858b0 | 4 | 1 | mantida |
| outros | MISC::_GET_HASH_OF_LOCATION_TYPE | 0x03cd2080 | 9 | 1 | mantida |
| outros | MISC::_GET_LOCK_CODE_INFO | 0x0445e290 | 1 | 1 | mantida |
| outros | MISC::_GET_LOT_INDEX_OF_ESTATE | 0x0445e2f0 | 1 | 1 | mantida |
| outros | MISC::_GET_METADATA_OF_COMPOUND | 0x03c0ba30 | 4 | 1 | mantida |
| outros | MISC::_GET_PERLIN_NOISE_3D | 0x04d02420 | 9 | 1 | mantida |
| outros | MISC::_GET_PROGRESS_DATA_OF_COMPOUND | 0x03c0c150 | 1 | 1 | mantida |
| outros | MISC::_GET_RANDOM_FLOAT_0_TO_1 | 0x04d02770 | 17 | 1 | mantida |
| outros | MISC::_GET_REAL_ESTATE_ENTRIES | 0x0445eb40 | 2 | 2 | mantida |
| outros | MISC::_GET_SPECIAL_TYPE_OF_CONTENT_LOCATION | 0x03cd3380 | 2 | 1 | mantida |
| outros | MISC::_GET_STATE_FLAGS_OF_CONTENT_LOCATION | 0x03cd33e0 | 10 | 1 | mantida |
| outros | MISC::_IS_CONTEXT_GOAL_ACTIVE | 0x03c0d770 | 9 | 1 | mantida |
| outros | MISC::_IS_NAMED_ITEM_AT_LOCATION | 0x03cd4560 | 1 | 1 | mantida |
| outros | MISC::_IS_OF_LOCATION_TYPE | 0x03cd45c0 | 5 | 1 | mantida |
| outros | MISC::_IS_STATE_FLAG_OF_COMPOUND_SET | 0x03c0efc0 | 4 | 1 | mantida |
| outros | MISC::_IS_STATE_FLAG_OF_CONTENT_LOCATION_SET | 0x03cd4ac0 | 19 | 1 | mantida |
| outros | MISC::_IS_TASK_IN_COMPOUND | 0x03c0f020 | 1 | 1 | mantida |
| outros | MISC::_IS_TASK_OF_COMPOUND_COMPLETE | 0x03c0f080 | 1 | 1 | mantida |
| outros | MISC::_QUATERNION_BETWEEN_VECTORS | 0x04d024d0 | 9 | 2 | mantida |
| outros | MISC::_QUATERNION_CONJUGATE | 0x04d02530 | 15 | 2 | mantida |
| outros | MISC::_QUATERNION_FROM_AXIS_ANGLE | 0x04d02470 | 19 | 2 | mantida |
| outros | MISC::_QUATERNION_FROM_EULER | 0x04d02110 | 205 | 2 | mantida |
| outros | MISC::_QUATERNION_INVERSE_ROTATE_VECTOR | 0x04d02710 | 12 | 2 | mantida |
| outros | MISC::_QUATERNION_LOOK_AT | 0x04d02240 | 65 | 2 | mantida |
| outros | MISC::_QUATERNION_LOOK_AT_UP_FROM_QUATERNION | 0x04d022c0 | 180 | 2 | mantida |
| outros | MISC::_QUATERNION_MULTIPLY | 0x04d02590 | 115 | 2 | mantida |
| outros | MISC::_QUATERNION_NLERP_NEAR | 0x04d02350 | 21 | 2 | mantida |
| outros | MISC::_QUATERNION_ROTATE_VECTOR | 0x04d026b0 | 78 | 2 | mantida |
| outros | MISC::_QUATERNION_SLERP_NEAR | 0x04d02b50 | 13 | 2 | mantida |
| outros | MISC::_QUATERNION_TO_EULER | 0x04d02650 | 19 | 2 | mantida |
| outros | MISC::_QUERY_DATA_ITEM_HAS_TAG | 0x045046d0 | 3 | 1 | mantida |
| outros | MISC::_REGISTER_GOAL_CONTEXT_CALLBACKS | 0x03c10460 | 8 | 0 | mantida |
| outros | MISC::_REMOVE_CHILD_GOAL_CONTEXT | 0x03c10b60 | 3 | 0 | mantida |
| outros | MISC::_SET_CONTENT_LOCATION_DEFAULT_STATE | 0x03cd6a60 | 3 | 0 | mantida |
| outros | MISC::_SET_CURRENT_GOAL_CONTEXT | 0x03c12c20 | 4 | 0 | mantida |
| outros | MISC::_SET_HELD_LOCATION_CATEGORY | 0x03cd75a0 | 27 | 0 | mantida |
| outros | MISC::_SET_SCRIPT_GLOBAL_FLAG | 0x04a91170 | 4 | 0 | mantida |
| outros | MISC::_SET_STATE_FLAG_OF_CONTENT_LOCATION | 0x03cd8a00 | 15 | 0 | mantida |
| outros | MISC::_SET_UNLOCKED_FOR_GUID | 0x04a918b0 | 4 | 0 | mantida |
| outros | MISC::_SHOULD_USE_METRIC_WEIGHT | 0x03e92470 | 7 | 1 | mantida |
| outros | MISC::_SYNC_GET_DATA_BY_HASH | 0x04465620 | 2 | 1 | mantida |
| outros | MISC::_TELEMETRY_CONTEXT_GET_SCRIPT_FLAGS | 0x044caaa0 | 2 | 1 | mantida |
| outros | MISC::_TELEMETRY_SET_CHAPTER | 0x044caed0 | 2 | 0 | mantida |
| outros | MISC::_TELEMETRY_SET_SCRIPT_FLAGS | 0x044caf70 | 2 | 0 | mantida |
| outros | MISC::_TRANSFORM_INVERT | 0x04d027b0 | 1 | 4 | mantida |
| outros | MISC::_TRANSFORM_MULTIPLY | 0x04d02820 | 7 | 4 | mantida |
| outros | MISC::_TRANSFORM_MULTIPLY_INVERSE | 0x04d02930 | 17 | 4 | mantida |
| outros | MISC::_TRANSFORM_POINT | 0x04d028c0 | 4 | 2 | mantida |
| outros | MISC::_TRANSFORM_POINT_INVERSE | 0x04d029d0 | 22 | 2 | mantida |
| outros | MISC::_TRY_GET_LOCATION_ZONE_FLAGS | 0x0450a2b0 | 1 | 1 | mantida |
| outros | MISC::_VECTOR_ALMOST_EQUAL | 0x04d02170 | 10 | 1 | mantida |
| outros | MISC::_VECTOR_ANGLE | 0x04d01ee0 | 8 | 1 | mantida |
| outros | MISC::_VECTOR_CROSS | 0x04d01f90 | 10 | 2 | mantida |
| outros | MISC::_VECTOR_DISTANCE | 0x04d01ff0 | 89 | 1 | mantida |
| outros | MISC::_VECTOR_DOT | 0x04d02050 | 61 | 1 | mantida |
| outros | MISC::_VECTOR_LERP | 0x04d021d0 | 181 | 2 | mantida |
| outros | MISC::_VECTOR_NORMALIZE | 0x04d023c0 | 91 | 2 | mantida |
| outros | MISC::_WRAP_ANGLE_RADIANS | 0x04d01f40 | 6 | 1 | mantida |
| outros | PATH::GET_APPROX_HEIGHT_FOR_POINT | 0x04bca620 | 1 | 1 | mantida |
| outros | PATH::GET_SPAWN_COORDS_FOR_VEHICLE_NODE | 0x0445f450 | 1 | 0 | mantida |
| outros | PATH::IS_VEHICLE_NODE_ID_VALID | 0x04460650 | 1 | 1 | mantida |
| outros | PATH::_FIND_CLOSEST_VEHICLE_NODE | 0x0445d730 | 1 | 1 | mantida |
| outros | PERSCHAR::_ALLOW_PERSISTENT_CHARACTER_SPAWN | 0x04bc6840 | 2 | 0 | mantida |
| outros | PERSCHAR::_CREATE_PERSISTENT_CHARACTER | 0x04bc9120 | 1 | 2 | mantida |
| outros | PERSCHAR::_DOES_THREAD_OWN_PERSCHAR | 0x04bc98a0 | 1 | 1 | mantida |
| outros | PERSCHAR::_FORCE_SPAWN_PERSCHAR | 0x04bca310 | 1 | 2 | mantida |
| outros | PERSCHAR::_GET_ACTIVE_PERSCHAR_OUTFIT_HASH | 0x03e848e0 | 7 | 1 | mantida |
| outros | PERSCHAR::_GET_HANDLE_OF_PERSCHAR_OUTFIT | 0x03e85a00 | 6 | 1 | mantida |
| outros | PERSCHAR::_GET_OWNING_THREAD_OF_PERSCHAR | 0x04bcb870 | 1 | 1 | mantida |
| outros | PERSCHAR::_GET_PERSCHAR_INDEX_FROM_PED_INDEX | 0x04bcdd80 | 13 | 2 | mantida |
| outros | PERSCHAR::_GET_PERSCHAR_INFO_HASH | 0x04bcde10 | 15 | 1 | mantida |
| outros | PERSCHAR::_GET_PERSCHAR_LOCALIZED_NAME | 0x04bcdee0 | 1 | 1 | mantida |
| outros | PERSCHAR::_GET_PERSCHAR_MODEL_NAME | 0x04bcdf30 | 1 | 1 | mantida |
| outros | PERSCHAR::_GET_PERSCHAR_NAME | 0x04bcdf80 | 2 | 1 | mantida |
| outros | PERSCHAR::_GET_PERSCHAR_PED_INDEX | 0x04bce040 | 15 | 2 | mantida |
| outros | PERSCHAR::_GET_PERSCHAR_SCHEDULE | 0x04bce120 | 1 | 1 | mantida |
| outros | PERSCHAR::_GET_PRESET_MODELS_WITH_ALL_TAGS | 0x045015f0 | 1 | 0 | mantida |
| outros | PERSCHAR::_IS_PERSISTENT_CHARACTER_VALID | 0x04bd1f90 | 12 | 1 | mantida |
| outros | PERSCHAR::_OVERRIDE_PERSCHAR_AMBIENT_CONTROL | 0x04bd2b40 | 1 | 0 | mantida |
| outros | PERSCHAR::_QUERY_PERSCHAR_INDEX_FROM_HASH | 0x04bd3b00 | 15 | 2 | mantida |
| outros | PERSCHAR::_REGISTER_PERSCHAR_OUTFIT_CHANGED_CALLBACK | 0x03e8ebd0 | 2 | 0 | mantida |
| outros | PERSCHAR::_RELEASE_PERSCHAR_OWNERSHIP | 0x04bd3d00 | 1 | 1 | mantida |
| outros | PERSCHAR::_SHOULD_PERSCHAR_USE_SCHEDULE | 0x04bdbfc0 | 1 | 1 | mantida |
| outros | PERSCHAR::_TRY_TO_CLAIM_PERSCHAR_OWNERSHIP | 0x04bdc750 | 1 | 1 | mantida |
| outros | PHYSICS::ACTIVATE_PHYSICS | 0x044fbb70 | 2 | 0 | mantida |
| outros | PHYSICS::_GET_MATERIAL_ID_FROM_BOUND_HANDLE | 0x04952b20 | 1 | 1 | mantida |
| outros | SHAPETEST::GET_SHAPE_TEST_RESULT | 0x0445f390 | 1 | 1 | mantida |
| outros | SHAPETEST::START_SHAPE_TEST_BOX | 0x044630a0 | 1 | 1 | mantida |
| outros | UNLOCK::UNLOCK_IS_UNLOCKED | 0x044cb870 | 20 | 1 | mantida |
| outros | UNLOCK::UNLOCK_IS_VISIBLE | 0x044cb930 | 4 | 1 | mantida |
| outros | VOLUME::DELETE_VOLUME | 0x04a80580 | 1 | 0 | mantida |
| outros | VOLUME::DOES_VOLUME_EXIST | 0x04a811a0 | 1 | 1 | mantida |
| outros | VOLUME::GET_VOLUME_LOCK_REQUEST_STATUS | 0x04a87750 | 1 | 1 | mantida |
| outros | VOLUME::IS_POINT_IN_VOLUME | 0x04a89530 | 1 | 1 | mantida |
| outros | VOLUME::REQUEST_VOLUME_LOCK_WITH_ARGS | 0x04a8d6f0 | 1 | 1 | mantida |
| outros | VOLUME::_ATTACH_VOLUME_LOCK_TO_ENTITY | 0x04a7f0a0 | 1 | 0 | mantida |
| outros | VOLUME::_CREATE_VOLUME_BY_HASH | 0x04a80330 | 2 | 1 | mantida |
| outros | VOLUME::_GET_VOLUME_LOCK_FROM_REQUEST | 0x04a87670 | 1 | 1 | mantida |
| outros | VOLUME::_IS_VEHICLE_WORLD_LOCK_REQUEST_VALID | 0x04a8ac30 | 3 | 1 | mantida |
| outros | VOLUME::_RELEASE_LOCK_VOLUME | 0x04a8ccb0 | 2 | 0 | mantida |
| outros | WATER::GET_WATER_HEIGHT | 0x04a879a0 | 5 | 1 | mantida |
| outros | WEAPON::GET_CURRENT_PED_WEAPON_ENTITY_INDEX | 0x04a82850 | 9 | 2 | mantida |
| outros | WEAPON::GET_MAX_AMMO | 0x04a842e0 | 4 | 1 | mantida |
| outros | WEAPON::GET_MAX_AMMO_IN_CLIP | 0x04a84280 | 2 | 1 | mantida |
| outros | WEAPON::GET_PED_WEAPON_GUID_AT_ATTACH_POINT | 0x04a853e0 | 1 | 1 | mantida |
| outros | WEAPON::IS_WEAPON_A_GUN | 0x04a8ae30 | 2 | 1 | mantida |
| outros | WEAPON::IS_WEAPON_MELEE_WEAPON | 0x04a8b250 | 3 | 1 | mantida |
| outros | WEAPON::MAKE_PED_DROP_WEAPON | 0x04a8bce0 | 5 | 2 | mantida |
| outros | WEAPON::_CREATE_WEAPON_OBJECT_ASYNC | 0x04a803b0 | 1 | 1 | mantida |
| outros | WEAPON::_GET_AMMO_TYPES_FOR_PED | 0x04a81d50 | 1 | 1 | mantida |
| outros | WEAPON::_HIDE_PED_EQUIPPED_WEAPONS | 0x04a885a0 | 5 | 0 | mantida |
| outros | WEAPON::_IS_WEAPON_A_LONGARM | 0x04a8ae90 | 2 | 1 | mantida |
| outros | WEAPON::_IS_WEAPON_A_TOOL | 0x04a8af50 | 1 | 1 | mantida |
| outros | WEAPON::_IS_WEAPON_SPECIAL | 0x04a8b8b0 | 1 | 1 | mantida |
| outros | WEAPON::_IS_WEAPON_SUBLETHAL | 0x04a8b910 | 1 | 1 | mantida |
| outros | WEAPON::_IS_WEAPON_TASER | 0x04a8b970 | 1 | 1 | mantida |
| outros | WEAPON::_SET_PED_INFINITE_AMMO_ALL | 0x04a90bd0 | 2 | 0 | mantida |
| outros | WEAPON::_SET_PED_INFINITE_AMMO_CLIP | 0x04a90c30 | 2 | 0 | mantida |
| pad | PAD::GET_CONTROL_NORMAL | 0x04bca980 | 3 | 1 | mantida |
| pad | PAD::IS_CONTROL_PRESSED | 0x04bcf600 | 3 | 1 | mantida |
| pad | PAD::_ADD_CONTROL_REQUEST | 0x04bc6130 | 4 | 1 | mantida |
| pad | PAD::_DEACTIVATE_CONTROL_REQUEST | 0x04bc9180 | 8 | 1 | mantida |
| pad | PAD::_GET_INPUT_ACTION_FOR_SCRIPT | 0x04bcb110 | 13 | 1 | mantida |
| ped_task | PED::CREATE_GRAVITY_WELL | 0x03c053b0 | 2 | 1 | mantida |
| ped_task | PED::DELETE_PED | 0x04bc9280 | 1 | 0 | mantida |
| ped_task | PED::GET_PED_BLACKBOARD_SCRIPT_BOOL | 0x04bcbd60 | 12 | 1 | mantida |
| ped_task | PED::GET_PED_CONFIG_FLAG | 0x04bcc150 | 2 | 1 | mantida |
| ped_task | PED::GET_PED_IS_DOING_COMBAT_ROLL | 0x04bcce30 | 1 | 1 | mantida |
| ped_task | PED::GET_PED_PARACHUTE_STATE | 0x04bcd4c0 | 1 | 1 | mantida |
| ped_task | PED::GET_PED_QUALITY | 0x04bcd5c0 | 5 | 1 | mantida |
| ped_task | PED::GET_RELATIONSHIP_BETWEEN_PEDS | 0x04bce450 | 2 | 1 | mantida |
| ped_task | PED::GET_VEHICLE_PED_IS_USING | 0x04bf5050 | 22 | 2 | mantida |
| ped_task | PED::GIVE_PED_HASH_COMMAND | 0x04bceb40 | 1 | 0 | mantida |
| ped_task | PED::IS_META_PED_USING_COMPONENT | 0x03e8bf70 | 1 | 1 | mantida |
| ped_task | PED::IS_PED_A_PLAYER | 0x04bcfb50 | 1 | 1 | mantida |
| ped_task | PED::IS_PED_BEING_JACKED | 0x04bcfcc0 | 1 | 1 | mantida |
| ped_task | PED::IS_PED_CLIMBING | 0x04bcff40 | 1 | 1 | mantida |
| ped_task | PED::IS_PED_DIVING | 0x04bd0090 | 1 | 1 | mantida |
| ped_task | PED::IS_PED_FALLING | 0x04bd0500 | 2 | 1 | mantida |
| ped_task | PED::IS_PED_FALLING_OVER | 0x04bd0480 | 1 | 1 | mantida |
| ped_task | PED::IS_PED_FATALLY_INJURED | 0x04bd0580 | 1 | 1 | mantida |
| ped_task | PED::IS_PED_FLEEING | 0x04bd05e0 | 1 | 1 | mantida |
| ped_task | PED::IS_PED_HUMAN | 0x04bd0a10 | 1 | 1 | mantida |
| ped_task | PED::IS_PED_IN_ANY_VEHICLE | 0x04bf5e90 | 7 | 1 | mantida |
| ped_task | PED::IS_PED_IN_COMBAT | 0x03cd46a0 | 1 | 1 | mantida |
| ped_task | PED::IS_PED_JACKING | 0x04bd0e20 | 1 | 1 | mantida |
| ped_task | PED::IS_PED_LANDING | 0x04bd0f20 | 2 | 1 | mantida |
| ped_task | PED::IS_PED_MALE | 0x04bd10a0 | 6 | 1 | mantida |
| ped_task | PED::IS_PED_ON_ANY_BIKE | 0x04bd1220 | 2 | 1 | mantida |
| ped_task | PED::IS_PED_RAGDOLL | 0x04bd1410 | 3 | 1 | mantida |
| ped_task | PED::IS_PED_SWIMMING | 0x04bd1ab0 | 2 | 1 | mantida |
| ped_task | PED::IS_PED_SWIMMING_UNDER_WATER | 0x04bd1a30 | 1 | 1 | mantida |
| ped_task | PED::IS_PED_TRYING_TO_ENTER_A_LOCKED_VEHICLE | 0x04bf6470 | 1 | 1 | mantida |
| ped_task | PED::IS_PED_VAULTING | 0x04bd1cd0 | 1 | 1 | mantida |
| ped_task | PED::RESERVE_AMBIENT_PEDS_TOTAL | 0x04bd4a60 | 1 | 0 | mantida |
| ped_task | PED::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS | 0x04bd5cb0 | 8 | 0 | mantida |
| ped_task | PED::SET_PED_CAN_BE_KNOCKED_OFF_VEHICLE | 0x04bf8da0 | 5 | 0 | mantida |
| ped_task | PED::SET_PED_CONFIG_FLAG | 0x04bd8670 | 31 | 0 | mantida |
| ped_task | PED::SET_PED_INTO_VEHICLE | 0x04bf8ea0 | 2 | 0 | mantida |
| ped_task | PED::SET_PED_KEEP_TASK | 0x04bd95e0 | 1 | 0 | mantida |
| ped_task | PED::_ADD_MEMBER_TO_AI_GROUP | 0x04bf0ae0 | 3 | 0 | mantida |
| ped_task | PED::_ADD_PED_DRUNKNESS | 0x04bc6410 | 2 | 0 | mantida |
| ped_task | PED::_CLEAR_PED_MELEE_ACTION_DISABLE_FLAGS | 0x04bc7fb0 | 1 | 0 | mantida |
| ped_task | PED::_CLEAR_SECTION_OF_AI_GROUP | 0x04bf2a40 | 8 | 0 | mantida |
| ped_task | PED::_CLEAR_SPORTS_PED_STATE | 0x04a7fc40 | 7 | 0 | mantida |
| ped_task | PED::_CREATE_EMPTY_AI_GROUP | 0x04bf3240 | 3 | 2 | mantida |
| ped_task | PED::_CREATE_PED_OUTFIT_VARIANT | 0x04bc8cf0 | 1 | 1 | mantida |
| ped_task | PED::_DELETE_GRAVITY_WELL | 0x03c05470 | 15 | 0 | mantida |
| ped_task | PED::_DOES_GRAVITY_WELL_EXIST | 0x03c054c0 | 17 | 1 | mantida |
| ped_task | PED::_DO_AI_GROUP_CLEANUP | 0x04bf3530 | 8 | 0 | mantida |
| ped_task | PED::_GET_BEST_ROUTE_TO_COORD_EXISTS | 0x04a82230 | 1 | 1 | mantida |
| ped_task | PED::_GET_BLOCKING_STATE_IS_IDLE | 0x04a822b0 | 5 | 1 | mantida |
| ped_task | PED::_GET_CHARACTER_BUDDIES | 0x04bca760 | 4 | 1 | mantida |
| ped_task | PED::_GET_CURRENTLY_HELD_ENTITY | 0x04a82a20 | 2 | 2 | mantida |
| ped_task | PED::_GET_EQUIPPED_ITEM_KIT_DATA_FOR_PED | 0x03e85540 | 1 | 1 | mantida |
| ped_task | PED::_GET_HAS_PED_RECEIVED_EVENT_RECENTLY | 0x04bcb000 | 4 | 1 | mantida |
| ped_task | PED::_GET_LAST_VEHICLE_PED_WAS_USING | 0x04bcb520 | 6 | 2 | mantida |
| ped_task | PED::_GET_NUM_FREE_SLOTS_IN_PED_POOL | 0x04bcb700 | 1 | 1 | mantida |
| ped_task | PED::_GET_NUM_RESERVED_AMBIENT_PEDS_DESIRED | 0x04bcb750 | 3 | 1 | mantida |
| ped_task | PED::_GET_PED_BLACKBOARD_BOOL | 0x04bcbbb0 | 2 | 1 | mantida |
| ped_task | PED::_GET_PED_DAMAGE_CLEANLINESS | 0x04bcc350 | 2 | 1 | mantida |
| ped_task | PED::_GET_PED_HAS_INTERACTED_WITH_PLAYER | 0x04bcca80 | 9 | 1 | mantida |
| ped_task | PED::_GET_PED_IS_INTERACTING_WITH_ENTITY | 0x04bccfc0 | 1 | 1 | mantida |
| ped_task | PED::_GET_PED_PERSONALITY | 0x04bcd540 | 2 | 1 | mantida |
| ped_task | PED::_GET_PED_SEARCH_STATE | 0x04bcd780 | 1 | 1 | mantida |
| ped_task | PED::_GET_PED_UNDERWATER_BREATH_REMAINING | 0x04bcdb20 | 1 | 1 | mantida |
| ped_task | PED::_GET_SPORTS_PED_DATA | 0x04a85dc0 | 1 | 0 | mantida |
| ped_task | PED::_IS_EXECUTING_AI_GROUP_SECTION | 0x04bf5770 | 9 | 1 | mantida |
| ped_task | PED::_IS_PED_ACTIVE | 0x04bcfbb0 | 59 | 1 | mantida |
| ped_task | PED::_IS_PED_AIMING | 0x04bcfc60 | 1 | 1 | mantida |
| ped_task | PED::_IS_PED_CLIMBING_LADDER | 0x04bcfec0 | 1 | 1 | mantida |
| ped_task | PED::_IS_PED_COWERING | 0x04bcffc0 | 1 | 1 | mantida |
| ped_task | PED::_IS_PED_DOING_FORCED_ENTRY | 0x04bf5980 | 2 | 1 | mantida |
| ped_task | PED::_IS_PED_EFFECTIVELY_DRUNK | 0x04bd02e0 | 1 | 1 | mantida |
| ped_task | PED::_IS_PED_INTIMIDATED | 0x04bd0d20 | 1 | 1 | mantida |
| ped_task | PED::_IS_PED_OPERATING_STOLEN_VEHICLE | 0x04bf5d00 | 1 | 1 | mantida |
| ped_task | PED::_IS_PERSISTENT_AI_GROUP_VALID | 0x04bf65e0 | 11 | 1 | mantida |
| ped_task | PED::_IS_RESPONDING_TO_EVENTS | 0x04bd2290 | 1 | 1 | mantida |
| ped_task | PED::_REMOVE_PED_BLACKBOARD_BOOL | 0x04bd4210 | 3 | 0 | mantida |
| ped_task | PED::_REMOVE_PED_BLACKBOARD_HASH | 0x04bd42d0 | 6 | 0 | mantida |
| ped_task | PED::_REQUEST_PED_ALL_PROPS_VISIBILITY | 0x03c119d0 | 1 | 0 | mantida |
| ped_task | PED::_REQUEST_PED_ATTACH_SLOT_PROPS_VISIBILITY | 0x03c11a30 | 1 | 0 | mantida |
| ped_task | PED::_RESET_ALL_PED_PROPS_VISIBILITY | 0x03c11bd0 | 3 | 0 | mantida |
| ped_task | PED::_RESET_PED_DRUNKNESS | 0x04bd4d50 | 2 | 0 | mantida |
| ped_task | PED::_SET_AI_PED_TASK_MODE | 0x04a8dd60 | 9 | 0 | mantida |
| ped_task | PED::_SET_BLOCK_EVENTS_FOR_BUDDY_PEDS | 0x04bd5b20 | 1 | 0 | mantida |
| ped_task | PED::_SET_OUTFIT_DIRT_LEVEL | 0x04bd7530 | 2 | 0 | mantida |
| ped_task | PED::_SET_OUTFIT_WETNESS_LEVEL | 0x04bd75c0 | 2 | 0 | mantida |
| ped_task | PED::_SET_PED_BLACKBOARD_BOOL | 0x04bd7bf0 | 10 | 0 | mantida |
| ped_task | PED::_SET_PED_BLACKBOARD_HASH | 0x04bd7cc0 | 4 | 0 | mantida |
| ped_task | PED::_SET_PED_DRUNKNESS | 0x04bd8c40 | 2 | 0 | mantida |
| ped_task | PED::_SET_PED_FALL_HEIGHT_THRESHOLD | 0x04bd8cd0 | 2 | 0 | mantida |
| ped_task | PED::_SET_PED_GAMEPLAY_RESPONSE_FLAG | 0x04bd8ed0 | 1 | 0 | mantida |
| ped_task | PED::_SET_PED_HAIR_WETNESS | 0x04bd9040 | 2 | 0 | mantida |
| ped_task | PED::_SET_PED_MELEE_ACTION_DISABLE_MASK | 0x04bd9bc0 | 1 | 0 | mantida |
| ped_task | PED::_SET_PED_WETNESS_FADE_TARGET | 0x04bdabb0 | 2 | 0 | mantida |
| ped_task | PED::_SET_REMOVE_PED_NETWORKED | 0x04bdb460 | 1 | 0 | mantida |
| ped_task | PED::_SET_SHOULD_PED_REACT_TO_EVENTS | 0x04bdb7d0 | 2 | 0 | mantida |
| ped_task | PED::_SET_SPORTS_PED_DATA | 0x04a91390 | 3 | 0 | mantida |
| ped_task | PED::_START_PED_SCRIPTED_REACTION | 0x04a95800 | 4 | 0 | mantida |
| ped_task | PED::_STOP_PED_SCRIPTED_REACTION | 0x04a95980 | 3 | 0 | mantida |
| ped_task | PED::_UNRESERVE_AMBIENT_PEDS | 0x04bdca30 | 2 | 0 | mantida |
| ped_task | TASK::CLEAR_PED_TASKS | 0x044bd630 | 21 | 0 | mantida |
| ped_task | TASK::DOES_SCENARIO_POINT_EXIST | 0x04461ef0 | 1 | 1 | mantida |
| ped_task | TASK::GET_SCENARIO_POINTS_IN_AREA | 0x0445f170 | 1 | 1 | mantida |
| ped_task | TASK::GET_SCRIPT_TASK_STATUS | 0x044bf470 | 18 | 1 | mantida |
| ped_task | TASK::IS_PED_SPRINTING | 0x044c14b0 | 1 | 1 | mantida |
| ped_task | TASK::TASK_ANIMAL_UNALERTED | 0x044c88d0 | 3 | 0 | mantida |
| ped_task | TASK::TASK_CLEAR_LOOK_AT | 0x044bd2a0 | 5 | 0 | mantida |
| ped_task | TASK::TASK_FLEE_COORD | 0x044c5010 | 2 | 0 | mantida |
| ped_task | TASK::TASK_FLEE_PED | 0x044c5260 | 1 | 0 | mantida |
| ped_task | TASK::TASK_FOLLOW_NAV_MESH_TO_COORD | 0x044c56c0 | 4 | 0 | mantida |
| ped_task | TASK::TASK_GO_TO_ENTITY | 0x044c6440 | 5 | 0 | mantida |
| ped_task | TASK::TASK_PLACE_CARRIED_ENTITY_ON_MOUNT | 0x044c78b0 | 4 | 0 | mantida |
| ped_task | TASK::TASK_SHOOT_WITH_WEAPON | 0x044c8cf0 | 3 | 0 | mantida |
| ped_task | TASK::TASK_START_SCENARIO_IN_PLACE_HASH | 0x044c85f0 | 1 | 0 | mantida |
| ped_task | TASK::TASK_TURN_PED_TO_FACE_ENTITY | 0x044c87f0 | 2 | 0 | mantida |
| ped_task | TASK::TASK_USE_NEAREST_SCENARIO_TO_COORD | 0x044c8ad0 | 1 | 0 | mantida |
| ped_task | TASK::TASK_USE_SCENARIO_POINT | 0x044c8b70 | 1 | 0 | mantida |
| ped_task | TASK::_CREATE_ANIM_CLIP_NODE | 0x04952e40 | 3 | 1 | mantida |
| ped_task | TASK::_CREATE_ANIM_CLIP_NODE_FROM_DICTIONARY | 0x04952ea0 | 1 | 1 | mantida |
| ped_task | TASK::_CREATE_ANIM_ITEM_NODE | 0x04953110 | 6 | 1 | mantida |
| ped_task | TASK::_CREATE_ANIM_MOTION_NODE | 0x04952ef0 | 1 | 1 | mantida |
| ped_task | TASK::_CREATE_ANIM_MOTION_NODE_EXTENDED | 0x04952fa0 | 1 | 1 | mantida |
| ped_task | TASK::_CREATE_ANIM_MOTION_PARAMS | 0x04952e00 | 1 | 1 | mantida |
| ped_task | TASK::_CREATE_ANIM_TARGET_NODE | 0x04953170 | 1 | 1 | mantida |
| ped_task | TASK::_GET_ANIM_ITEM_CLIP_DATA | 0x04952cc0 | 3 | 1 | mantida |
| ped_task | TASK::_GET_ANIM_ITEM_MOTION_CLIP | 0x04952d20 | 1 | 1 | mantida |
| ped_task | TASK::_GET_ANIM_ITEM_TYPE | 0x04952d70 | 2 | 1 | mantida |
| ped_task | TASK::_GET_PED_USING_SCENARIO_POINT | 0x0445e6d0 | 1 | 2 | mantida |
| ped_task | TASK::_GET_SCENARIO_POINT_ENTITY | 0x0445f020 | 1 | 2 | mantida |
| ped_task | TASK::_GET_SCENARIO_POINT_PED_IS_USING | 0x0445f080 | 1 | 2 | mantida |
| ped_task | TASK::_IS_ANIM_ITEM_DEBUG_ENABLED | 0x049531e0 | 1 | 1 | mantida |
| ped_task | TASK::_IS_ANIM_ITEM_DEBUG_OVERRIDE_ACTIVE | 0x04952b60 | 1 | 1 | mantida |
| ped_task | TASK::_IS_PED_WITHIN_CONVERSE_AREA | 0x044c0a40 | 1 | 1 | mantida |
| ped_task | TASK::_MARK_ANIM_ITEM_USED | 0x04952db0 | 4 | 1 | mantida |
| ped_task | TASK::_SELECT_ANIM_ITEM | 0x04952b90 | 3 | 1 | mantida |
| ped_task | TASK::_SHOULD_USE_ANIM_ITEM_DATABASE | 0x04953210 | 1 | 1 | mantida |
| ped_task | TASK::_TASK_DROP_ENTITY | 0x044c4bd0 | 3 | 0 | mantida |
| ped_task | TASK::_TASK_FOLLOW_PED_AND_CONVERSE | 0x044c57f0 | 5 | 0 | mantida |
| policia | LAW::IS_LAW_INCIDENT_ACTIVE | 0x03e8bd00 | 4 | 1 | mantida |
| policia | LAW::_CLEAR_PED_CRIMES_FOR_FACTION | 0x03c06460 | 2 | 0 | mantida |
| policia | LAW::_GET_EVASION_STATE_FOR_PED | 0x03e85610 | 5 | 1 | mantida |
| policia | LAW::_GET_FACTION_STANDING_FOR_ENTITY | 0x03c0acb0 | 1 | 1 | mantida |
| policia | LAW::_GET_RECOGNITION_STATE_FOR_PED_APPEARANCE | 0x03e871c0 | 1 | 1 | mantida |
| policia | LAW::_GET_RECOGNITION_STATE_FOR_PED_IDENTITY | 0x03e87270 | 1 | 1 | mantida |
| policia | LAW::_GET_RECOGNITION_STATE_FOR_PED_VEHICLE | 0x03e87320 | 1 | 1 | mantida |
| policia | LAW::_HAS_ENTITY_CRIMES_FOR_FACTION | 0x03c0d3c0 | 2 | 1 | mantida |
| policia | LAW::_IS_FACTION_OF_TYPE | 0x03c0eaa0 | 4 | 1 | mantida |
| policia | LAW::_IS_THREATENED | 0x04bd2390 | 1 | 1 | mantida |
| policia | LAW::_IS_TRESPASSING_IN_ANY_AREA | 0x04bd2410 | 1 | 1 | mantida |
| policia | LAW::_SET_FACTION_STANDING_FOR_ENTITY | 0x03c15210 | 1 | 0 | mantida |
| policia | LAW::_SHOULD_LAW_SEARCH_POSITION | 0x03e922e0 | 4 | 1 | mantida |
| policia | PLAYER::IS_PLAYER_WANTED_LEVEL_GREATER | 0x03e8c860 | 1 | 1 | mantida |
| policia | PLAYER::SET_PLAYER_WANTED_LEVEL | 0x03e91db0 | 1 | 0 | mantida |
| script | SCRIPT::GET_HASH_OF_THIS_SCRIPT_NAME | 0x0445e0b0 | 2 | 1 | mantida |
| script | SCRIPT::HAS_SCRIPT_WITH_NAME_HASH_LOADED | 0x04469840 | 1 | 1 | mantida |
| script | SCRIPT::IS_THREAD_ACTIVE | 0x04469a40 | 6 | 1 | mantida |
| script | SCRIPT::_GET_ENTITY_FIXTURE_TRANSFORM | 0x04468e40 | 1 | 1 | mantida |
| script | SCRIPT::_GET_ENTITY_FIXTURE_TYPE_COUNT | 0x04468ec0 | 1 | 1 | mantida |
| script | SCRIPT::_GET_FIXTURE_ROBBERY_INFO | 0x04468f90 | 1 | 1 | mantida |
| script | SCRIPT::_GET_NAMED_ROBBERY_SITE_LOCATION | 0x04469150 | 1 | 1 | mantida |
| script | SCRIPT::_GET_OPEN_ROBBERY_SITE_FLAG | 0x04469240 | 4 | 1 | mantida |
| script | SCRIPT::_GET_SCRIPT_THREAD_GUID | 0x0445f2c0 | 5 | 2 | mantida |
| script | SCRIPT::_GET_WRAPPER_SCRIPT_HASH | 0x03e88bd0 | 2 | 1 | mantida |
| script | SCRIPT::_HAS_PED_ROBBERY_SITE_FLAG | 0x044696a0 | 1 | 1 | mantida |
| script | SCRIPT::_REGISTER_SAVE_DATA_STRUCT | 0x0450b390 | 4 | 0 | mantida |
| script | SCRIPT::_REGISTER_SCRIPT_TIMER | 0x03e8ed90 | 69 | 1 | mantida |
| script | SCRIPT::_SAVEGAME_IS_RESTORE_PENDING | 0x04461dc0 | 1 | 1 | mantida |
| script | SCRIPT::_SERIALIZE_SCRIPT_OBJECT | 0x029cc670 | 6 | 1 | mantida |
| script | SCRIPT::_START_SCRIPT_TIMER | 0x03e925b0 | 2 | 1 | mantida |
| script | SCRIPT::_STOP_SCRIPT_TIMER | 0x03e92610 | 160 | 0 | mantida |
| script | SCRIPT::_SYNC_GET_DATA_LIST | 0x044656e0 | 1 | 1 | mantida |
| stats_itens | INVENTORY::_INVENTORY_GET_ITEM_DATA_WITH_GUID | 0x03e8a5d0 | 2 | 1 | mantida |
| stats_itens | ITEMDATABASE::ITEMDATABASE_FILLOUT_ITEM_INFO | 0x03e8cf10 | 16 | 1 | mantida |
| stats_itens | ITEMDATABASE::_GET_INSTANCE_GUID | 0x04a834a0 | 1 | 2 | mantida |
| stats_itens | ITEMDATABASE::_GET_INSTANCE_GUID_FROM_KEY | 0x04a83450 | 1 | 2 | mantida |
| stats_itens | ITEMDATABASE::_ITEMDATABASE_DOES_ITEM_HAVE_ANY_TAG | 0x03e8ca20 | 2 | 1 | mantida |
| stats_itens | ITEMDATABASE::_ITEMDATABASE_DOES_ITEM_HAVE_TAG | 0x03e8ca90 | 3 | 1 | mantida |
| stats_itens | ITEMDATABASE::_ITEMDATABASE_FILLOUT_AWARD_ITEM_INFO | 0x03e8cbb0 | 1 | 1 | mantida |
| stats_itens | ITEMDATABASE::_ITEMDATABASE_GET_ACQUIRE_COSTS_COUNT | 0x03e8d040 | 1 | 1 | mantida |
| stats_itens | ITEMDATABASE::_ITEMDATABASE_GET_ITEM_SHOP_COST | 0x03e8da70 | 1 | 1 | mantida |
| stats_itens | ITEMDATABASE::_ITEMDATABASE_GET_ITEM_TINT_INDEX | 0x03e8dd90 | 1 | 1 | mantida |
| stats_itens | ITEMDATABASE::_ITEMDATABASE_IS_BUNDLE_VALID | 0x03e8deb0 | 1 | 1 | mantida |
| stats_itens | ITEMDATABASE::_ITEMDATABASE_IS_KEY_VALID | 0x03e8e030 | 17 | 1 | mantida |
| stats_itens | STATS::STAT_ID_GET_FLOAT | 0x04463d80 | 2 | 1 | mantida |
| stats_itens | STATS::STAT_ID_GET_INT | 0x04463de0 | 8 | 1 | mantida |
| stats_itens | STATS::STAT_ID_IS_VALID | 0x04463f40 | 2 | 1 | mantida |
| stats_itens | STATS::STAT_SET_CHEAT_IS_ACTIVE | 0x04464940 | 1 | 0 | mantida |
| stats_itens | STATS::_CHAL_DISABLE_ALL_GOALS | 0x03ccde80 | 2 | 0 | mantida |
| stats_itens | STATS::_STAT_ADD_AREA_EVENT | 0x04463350 | 1 | 0 | mantida |
| stats_itens | STATS::_STAT_BASKETBALL_MISSED_SHOT | 0x044633a0 | 1 | 0 | mantida |
| stats_itens | STATS::_STAT_BASKETBALL_SHOT_MADE | 0x044633e0 | 1 | 0 | mantida |
| ui | DATABINDING::_DATABINDING_UNREGISTER_OBJECT | 0x044ce460 | 12 | 0 | mantida |
| ui | DATABINDING::_REGISTER_OBJECT | 0x044ccee0 | 2 | 0 | DESLIGADA (ui_historia) |
| ui | DATABINDING::_REGISTER_TYPE | 0x044cd140 | 2 | 1 | mantida |
| ui | DATABINDING::_REGISTER_TYPE_FIELD | 0x044cd080 | 30 | 0 | DESLIGADA (ui_historia) |
| ui | DATABINDING::_UI_IS_SOURCE_REGISTERED | 0x044cc510 | 1 | 1 | mantida |
| ui | HUD::DOES_TEXT_BLOCK_EXIST | 0x044bdbe0 | 1 | 1 | mantida |
| ui | HUD::GET_HUD_SCREEN_POSITION_FROM_WORLD_POSITION | 0x044be7a0 | 9 | 1 | mantida |
| ui | HUD::TEXT_BLOCK_DELETE | 0x044cb300 | 1 | 0 | mantida |
| ui | HUD::TEXT_BLOCK_IS_LOADED | 0x044cb350 | 3 | 1 | mantida |
| ui | HUD::_CLEAR_MESSAGE_REQUEST | 0x044bd300 | 3 | 0 | mantida |
| ui | HUD::_CREATE_LOCALIZED_TEXT | 0x037589b0 | 332 | 1 | mantida |
| ui | HUD::_GET_IS_PROGRESS_FEED_MISSION_ENABLED | 0x044beaa0 | 1 | 1 | mantida |
| ui | HUD::_GET_IS_PROGRESS_FEED_PICKUPS_ENABLED | 0x044beaf0 | 2 | 1 | mantida |
| ui | HUD::_GET_IS_PROGRESS_NOTIFICATIONS_ENABLED | 0x044beb90 | 3 | 1 | mantida |
| ui | HUD::_PLAY_HUD_MESSAGE_11 | 0x044c1c70 | 1 | 1 | DESLIGADA (ui_historia (devolve 0)) |
| ui | HUD::_PLAY_HUD_MESSAGE_12 | 0x044c1d30 | 2 | 1 | DESLIGADA (ui_historia (devolve 0)) |
| ui | HUD::_TEXT_BLOCK_REQUEST_ASYNC | 0x044cb410 | 1 | 1 | mantida |
| ui | PLAYER::_SET_PLAYER_ACTION_PROMPT_LABEL | 0x04507870 | 12 | 0 | DESLIGADA (ui_historia) |
| ui | PLAYER::_SET_PLAYER_ACTION_PROMPT_LABEL_TEXT | 0x045077b0 | 11 | 0 | DESLIGADA (ui_historia) |
| ui | PLAYER::_SET_PLAYER_ACTION_PROMPT_ORDER | 0x045078c0 | 11 | 0 | DESLIGADA (ui_historia) |
| ui | PLAYER::_SET_PLAYER_ACTION_PROMPT_PROFILE | 0x04507960 | 7 | 0 | DESLIGADA (ui_historia) |
| ui | PLAYER::_SET_PLAYER_ACTION_PROMPT_RADIAL_PROGRESS | 0x04507a00 | 4 | 0 | DESLIGADA (ui_historia) |
| ui | UIAPPS::_PUSH_UI_NAVIGATION | 0x044ccd60 | 2 | 1 | mantida |
| ui | UIAPPS::_UIAPP_GET_HANDLE_BY_HASH | 0x044cd3b0 | 2 | 1 | mantida |
| ui | UIEVENTS::_EVENTS_UI_NOTIFY_ARRAY_APPENDED_BY_HASH | 0x044cc770 | 3 | 0 | DESLIGADA (ui_historia) |
| ui | UIEVENTS::_EVENTS_UI_NOTIFY_ARRAY_CLEARED | 0x044cc860 | 3 | 0 | mantida |
| ui | UIEVENTS::_EVENTS_UI_NOTIFY_ARRAY_CLEARED_BY_HASH | 0x044cc810 | 9 | 0 | mantida |
| ui | UIEVENTS::_EVENTS_UI_NOTIFY_FIELD_CHANGED | 0x044cc9a0 | 130 | 0 | DESLIGADA (ui_historia) |

Carro ("F Clone Key" / "R Smash Window"): opções de entrada do motor, não do story000; nenhuma nativa medida separa
essas opções da entrada normal pela porta. NÃO feito (sem chave), para não quebrar a entrada no carro.

Os anéis "WASD / Mouse" (v108c) NÃO são tutorial do story000: são o minigame de ligação direta (hotwire) do
roubo de carro, que aparece depois de "Smash Window" ao entrar num carro trancado (prints do v108c). Fazem parte
da mesma mecânica do motor acima. v109c: a opção do dono `carro_roubo` (0 = sem quebrar vidro / clonar chave /
ligação direta) ficou de fora: nenhuma nativa medida desliga só essa mecânica, e os valores de
SET_VEHICLE_DOORS_LOCKED que impedem arrombar (ou que abrem tudo) não foram medidos neste jogo.
