# Plano do multiSIX (antigo "6M")

Data: 15/12/2026. Baseado no `multiplayer/HANDOFF.md` e nos docs de `multiplayer/docs/`, `docs/`, `online/`,
`port/`, `hosting/` e `server-data/base-6m` como estão no `main` hoje.

Como ler este plano:
- Frases curtas. Cada item diz **o que é**, **como fazer**, **do que depende** e **o risco**.
- Os estados são sempre um destes 4:
  - **VISTO** = funcionou dentro do jogo (com prova no log ou o dono viu).
  - **FEITO** = o código existe e compila/passa nos testes, mas **ninguém viu no jogo**.
  - **MEDIR** = precisa descobrir algo no jogo ou nos arquivos antes (não sabemos se dá).
  - **NADA** = não começou.
- "No arquivo" = lido no `game_scarlett_master.exe` (SHA-256 `e95020b2...8993`), não no jogo rodando.

---

## 1. A ideia (visão) e as regras

O multiSIX é o "FiveM do GTA VI". O jogo fica **cru** (só mapa e jogadores). Tudo o que existe num servidor
(emprego, loja, carro, tela, chat) vem **do servidor**, em scripts.

Regras que não mudam:
1. **Jogo cru + servidor manda.** O cliente só sabe "mostrar e obedecer". Quem decide é o servidor.
2. **Nunca recompilar o cliente para mudar uma base.** Mudou a base? Muda o script no servidor, reinicia o
   recurso, o jogador reconecta. Só se troca o `sixm-core.bin` quando falta uma *capacidade nova* do motor
   (ex.: um jeito novo de criar carro).
3. **Toda tela do servidor é dentro do jogo.** Chat, carregamento, personagem, menus: tudo desenhado no jogo
   (camada do VODKA + `tela.rs`/`nui.rs`). Nada de janela por cima.
4. **O launcher só escolhe o servidor.** Lista, favoritos, conectar, instalar/atualizar. Mais nada.
5. **Nada liga sozinho sem teste.** Toda peça nova vem desligada no `sixm.ini`, com uma receita de UMA sessão.
6. **Menos reinício do jogo.** Usar `N reload` (troca do `sixm-core.bin` com o jogo aberto). Juntar o máximo
   de testes numa sessão.
7. **Nunca chamar nativa que chega no "handler do script" (0x00A54D90) sem trava.** Isso já derrubou o jogo 2 vezes.
8. **Código aberto** (o VODKA é GPL-3.0; os patches ficam no repo).

---

## 2. Quadro de estado (o que já existe)

### 2.1 Base técnica

| Peça | Estado | Prova |
|---|---|---|
| Mod carregado pelo VODKA (`sixm_client.dll`) | VISTO | log "game image found", várias sessões |
| Ler posição/direção do jogador | VISTO | HANDOFF "Measured" |
| Chamar nativas do jogo pelo gancho | VISTO | PLAYER_PED_ID, GET_ENTITY_COORDS, teleporte |
| Console `sixm-cmd.txt` | VISTO | usado em todos os testes |
| Recarregar o cliente com o jogo aberto (`N reload`) | VISTO | "load 1, built v14" e depois sempre |
| VODKA do 6M feito no GitHub (patch 0001) | VISTO | `sixm-play.exe` "abriu sim, direto" (14/12 15:12) |
| Camada de desenho no jogo (patch 0002) | FEITO | só `cargo xwin check`; ninguém viu o chat desenhado |
| Instalador pequeno `6M-Setup.exe` | FEITO | testes compilados; nunca rodou num Windows |
| Instalador Inno (`installer/6M.iss`) | FEITO | workflow `installer.yml` nunca rodou |
| Launcher redesenhado (6M.exe) | FEITO | compila no GitHub; dono não mandou print dele aberto |
| Tela de carregamento no launcher | FEITO | não visto |

### 2.2 Rede e servidor

| Peça | Estado | Prova |
|---|---|---|
| Servidor C++ `leonida-server` (protocolo lv) | VISTO | conectou como jogador 2, 30 snapshots/s (14/12 13:28) |
| 64 bots no servidor (loopback) | FEITO (teste fora do jogo) | 181 kbps por bot, README |
| Conta por licença (`license:`) | VISTO | v30: base-6m migrou "Ian Oliveira" para a licença |
| Senha do servidor | FEITO | testes `lv_server`; não visto |
| Teleporte pelo servidor (`__lv:teleport`) | VISTO | log "server teleport: moved to ..." |
| Morte e respawn pelo servidor | VISTO | v30 |
| Chat (janela `6M-chat.exe` por cima) | VISTO | v30, `/money 1 1999` ok |
| Chat desenhado dentro do jogo (`tela.rs`) | FEITO | não visto |
| Voz 3D (`sixm_voice.dll`) | VISTO só "carregou" | falar com 2º jogador: NÃO testado |
| Scripts Lua de cliente + telas (`scripts.rs`, `nui.rs`) | FEITO | 37 testes; não visto |
| Tela de personagens no base-6m | FEITO | testes; não visto |
| Tela de carregamento do servidor no jogo (`carregando.rs`) | FEITO | não visto |
| Hora e clima do servidor (`clima.rs`) | FEITO / MEDIR | nunca rodou |
| Blips e GPS (`blip.rs`) | MEDIR | falta o "estilo" do blip (dado fora do exe) |
| Recursos/fxmanifest/stream no servidor C++ | FEITO | testes `script_tests` |
| Admin por comando (kick/ban/whitelist/perms) | FEITO | `online/server/admin.cpp`; não usado no jogo |
| Menu de admin (F7) | NADA | só levantamento |

### 2.3 Outros jogadores (bonecos)

| Peça | Estado | Prova |
|---|---|---|
| Criar um ped para o jogador remoto | VISTO | v13 "new ped ... is in the world"; print do dono |
| Boneco anda com animação (TASK_GO_STRAIGHT) | VISTO | dono: "agora sim ele segue" |
| Boneco gira certo (radianos) | FEITO | v16+, não confirmado pelo olho |
| Nome em cima do boneco | FEITO | não visto |
| Mesma roupa/modelo do jogador remoto | FEITO / MEDIR | `aparencia_vestir` nunca rodou |
| Boneco "calmo" (não foge) | FEITO | não visto |
| Remoto dentro de carro, pulo | FEITO | não visto |
| Tiro e dano entre jogadores (`pvp.rs`) | FEITO / MEDIR | hoje o jogo não deixa mirar no boneco (v30) |
| Interpolação suave (`proto::interp`) nos bonecos | NADA | só nos testes |
| Soltar seguradores de tarefa (limite 96) | NADA | conhecido |

### 2.4 Jogo cru (tirar coisas)

| Peça | Estado | Prova |
|---|---|---|
| Sem procurado / polícia | VISTO | dono: atirou e não ganhou estrela |
| Sem pedestres | VISTO | v22 |
| Sem carros na rua | VISTO quase | "bem pouco carro" (v24) |
| Limpeza não apaga o boneco criado | VISTO | 14 s com a limpeza ligada |
| Celular | VISTO parcial | fecha, mas abre/fecha piscando; falta bloquear a tecla |
| Encerrar scripts de missão | FEITO / MEDIR | `cru_matar` ainda não encerrou nada no jogo |
| Barrar largada de missão (`cru_bloquear`) | FEITO | não rodou |
| Câmera lenta no TAB (`cru_tempo`) | FEITO | não rodou |
| HUD (`hud.rs`) | FEITO / MEDIR | não rodou |
| Menu de pausa sem parar o mundo | FEITO / MEDIR | não rodou |
| Menu ESC só com Mapa + Configurações | MEDIR | itens vêm de dados Scaleform fora do exe |
| Entrar sem save (`save_base`) / sem SHIFT | FEITO | não rodou |
| Trocar o modelo do jogador (`modelo.rs`) | FEITO / MEDIR | não rodou |
| Carros criados por nós (`carro.rs`) | FEITO / MEDIR | não rodou |
| Ferramentas de dev (noclip, god, tpm) | FEITO | não rodou |

Resumo honesto: **o caminho "abrir → conectar → ver outro jogador andando" já foi VISTO.** Quase todo o resto
está FEITO e espera **uma sessão de teste do dono**. O maior gargalo não é escrever código: é testar.

---

## 3. O que TIRAR do GTA VI (lista completa)

Legenda de "como": **conhecido** (já temos nativa/endereço), **pesquisa** (precisa medir), **dados** (está em
arquivo de dados do jogo, fora do exe; precisa extrair pelo VODKA).

### 3.1 História e missões

| O que tirar | Como | Depende de | Risco |
|---|---|---|---|
| Prólogo / "novo jogo" | conhecido: `save_base` dá um save antes de abrir (com save o jogo vai direto ao mapa, VISTO) | um save base escolhido pelo dono | baixo; o save não vai no git |
| Tela "aperte SHIFT" | conhecido: `auto_continuar` (SendInput) | janela do jogo na frente | médio: não sabemos se aceita tecla injetada |
| Lançadores de missão (ícones que começam missão) | `cru_bloquear = 3` recusa a largada pelo nome; nomes vêm do log `largada:` | passo 1 da receita (registrar largadas) | médio: recusar errado pode quebrar algo |
| Missões em andamento | `cru_matar` + `cru_matar_jeito 1/2` | achar "o nosso thread" na lista | alto: TERMINATE_THREAD errado derruba |
| `story000` (o modo de jogo) | **NÃO tirar.** Ele é o modo. Calar só o que ele lança | — | tirar ele pode levar o mapa junto |
| `storyhubs`, `nieauthored` | `cru_matar` depois que o resto estiver ok | teste do passo 4 | médio |
| Flag de missão | `cru_missao_flag = 2` (byte RVA 0x09E40E38) | passo 5 da receita | médio: pode travar salvar/mapa |
| Contatos/ligações da história | pesquisa: provavelmente scripts; aparecem no log `largada:` | celular bloqueado | médio |
| Troca de protagonista (Jason/Lucia) | pesquisa: tecla da roda de troca (`DISABLE_CONTROL_ACTION` com o hash certo) + `STOP_PLAYER_SWITCH` (no módulo `entrada`) | hash da ação | médio |
| Habilidades especiais da história | pesquisa: não achamos nativa; achar a ação de controle e bloquear | lista de ações (enum no exe, como INPUT_PHONE) | baixo |
| Dinheiro e roupas da história | pesquisa: dinheiro não tem nativa medida; esconder na tela (HUD) e o servidor guarda o dinheiro dele | HUD/uiConditionStore | baixo |
| Lojas ligadas à história (roupa, arma, carro) | pesquisa: são scripts → `cru_bloquear`; os pontos somem junto com os blips | nomes no log | médio |
| Colecionáveis | pesquisa: scripts + blips → mesmo caminho | idem | baixo |
| Eventos aleatórios (`drivethrumeltdown`, `coppatdown`, `worldevents`, `vehicleracing`) | `cru_matar` (já no padrão do ini) | o encerrar funcionar | médio |
| Cutscenes | pesquisa: **não existe nativa de parar** neste jogo; evitar que comecem (barrar a missão) | missões barradas | alto se aparecer |
| Tutoriais e ajudas | `hud_mensagens` / `_STOP_ALL_HUD_MESSAGES_OF_TYPE` + achar os tipos no log | passo 2 do teste do HUD | baixo |
| Salvar / autosave | pesquisa: achar o script/chamada que salva; no começo **deixar salvar** (o save base protege) e depois bloquear | lista de scripts | médio: perder o save base |
| Conquistas (achievements) | pesquisa: é coisa do VODKA/plataforma; provavelmente já não vai a lugar nenhum. Conferir no log do VODKA | — | baixo |

### 3.2 Mapa e ícones

| O que tirar | Como | Depende de | Risco |
|---|---|---|---|
| Ícones da história no mapa/minimapa | dados: tipos de blip (`_SET_BLIP_TYPE_ENABLED`) + lista de tipos na memória (RVA 0x074F8B28) | medir os hashes dos tipos | baixo |
| Ícones de missão (amarelo etc.) | somem quando o lançador não começa | 3.1 | baixo |
| Marcadores no chão (círculos de missão) | somem com o lançador; pesquisa se ficar | 3.1 | baixo |
| Config do radar sem ícones | pesquisa: `_SET_RADAR_CONFIG_TYPE` (tabela em 0x074FC260) | listar configs | baixo |
| Minimapa inteiro (se o servidor quiser) | `hud_radar` / `_SET_SHOW_MINIMAP_OVERRIDE` (efeito não medido) | teste do HUD passo 4 | baixo |

### 3.3 Celular

| O que tirar | Como | Depende de | Risco |
|---|---|---|---|
| Celular abrir | `cru_controles = INPUT_PHONE/1`; se não der, `DpadUp = none` no `bindings.ini` do VODKA (garantido) | testar a seta para cima | baixo |
| Celular de script (ligações) | fecha com `_DESTROY_MOBILE_PHONE_FOR_PED` (VISTO) | — | baixo |
| Câmera/apps do celular | some junto | — | baixo |

### 3.4 HUD (tela)

| O que tirar | Como | Depende de | Risco |
|---|---|---|---|
| Estrelas de procurado | VISTO (some com `cru_policia`) | — | — |
| Texto de objetivo da missão | `_CLEAR_CACHED_OBJECTIVE` + `hud_missao` | — | baixo |
| Mensagens/balões de ajuda | `hud_mensagens` (tipos do log) | teste HUD | baixo |
| Feed de "descoberta"/notificações | `hud_feed` (`_SET_IDENTITY_DISCOVERY_FEED_ENABLED`) | teste | baixo |
| Dinheiro na tela | dados: uiConditionStore / `.gfx` | extrair dados | médio |
| Nome da rua/área | dados: sem nativa neste jogo | extrair dados | médio |
| Roda de armas em câmera lenta | `cru_tempo = 2` | teste TAB | baixo |

### 3.5 Menu de pausa (ESC) e mapa

Meta: **ESC só com "Mapa" e "Configurações". Tela do mapa só com a aba "Mapa".**

| O que tirar | Como | Depende de | Risco |
|---|---|---|---|
| Itens Jogo, Loja, Ajuda, Estúdio de fotos | dados: `platform:/data/ui/loose/uiConditionStore` + `.gfx` do menu (Scaleform). Extrair pelo VODKA, achar a condição de cada item, e (a) trocar o arquivo pelo VODKA (como o `shader-replace`) ou (b) forçar a condição no exe | pesquisa P1 (ver seção 7) | médio |
| Abas Jason/Lucia, Registro, Progresso | igual | P1 | médio |
| Painel esquerdo e dinheiro | igual | P1 | médio |
| Pausa que congela o mundo | `menu_sem_pausa` 1→2→3 (FEITO, não testado) | teste | médio: pode quebrar o menu |

### 3.6 Mundo

| O que tirar | Como | Estado | Risco |
|---|---|---|---|
| Polícia e procurado | `cru_policia` | VISTO | — |
| Pedestres | `cru_transito = 2` | VISTO | — |
| Carros da rua | idem + limpeza a cada 2 s | quase VISTO | baixo |
| Trens, barcos, aviões aleatórios | `SET_RANDOM_TRAINS/BOATS`, tipos de população | FEITO | baixo |
| Reação a sustos | `_DISABLE_SHOCKING_EVENTS` | FEITO | baixo |
| Hora e clima próprios | `clima.rs` (servidor decide) | FEITO | baixo |

Importante: um servidor de RP pode **querer** pedestres e trânsito. Então isso vira **opção do servidor**
(`server.json` → evento `__lv:mundo`), não algo fixo no cliente. Ver ADD A6.

---

## 4. O que ADICIONAR (para ficar igual ao FiveM)

### A1. Scripts e recursos
| Item | Estado | Próximo passo |
|---|---|---|
| Lua no servidor (eventos, comandos, `CreateVehicle` etc.) | FEITO (servidor C++) | — |
| Lua no cliente dentro do jogo (`scripts.rs`) | FEITO | ver no jogo com o base-6m |
| Nativas do jogo no Lua de cliente (`Citizen.InvokeNative`) | NADA | expor uma **lista branca** de nativas medidas (as das tabelas `game.rs`), com a trava do handler |
| Telas (NUI-like) declarativas | FEITO | ver no jogo; depois HTML opcional? (não: manter declarativo, mais leve) |
| `stream/` de arquivos (imagens, sons) | FEITO no servidor | cliente usar no carregamento/telas |
| Exportações entre recursos (`exports`) | MEDIR no código | conferir se o C++ tem; se não, adicionar |
| Banco de dados (tipo oxmysql) | NADA | começar com JSON/SQLite no servidor C++ |

### A2. Sincronização de jogadores
| Item | Estado |
|---|---|
| Posição/direção/andar | VISTO |
| Interpolação boa nos bonecos | NADA (código existe em `proto::interp`, falta ligar) |
| Pulo, queda, carro, assento | FEITO |
| Modelo e roupa | FEITO/MEDIR |
| Armas na mão do boneco | MEDIR (não há GIVE_WEAPON; struct de 48 bytes desconhecida) |
| Tiro, dano, morte | FEITO/MEDIR (jogo não deixa mirar no boneco: medir `_SET_ENTITY_TARGETTABLE` e grupos de relação) |
| Animações (emotes) | MEDIR (achar nativa de tocar animação) |
| Voz por proximidade | FEITO, falta testar com 2 pessoas |

### A3. Entidades e dono
| Item | Estado |
|---|---|
| Carros criados pelo servidor aparecem no jogo | FEITO (`carros_remotos`) |
| Dono da entidade (quem simula o carro) | FEITO no Rust (`server/vehicle.rs`); FALTA no C++ lv |
| Objetos/props do servidor no jogo | NADA (precisa nativa de criar objeto) |
| Peds de NPC do servidor | NADA (mesmo caminho do boneco) |

### A4. Personagem
| Item | Estado |
|---|---|
| Escolher/criar personagem no jogo | FEITO |
| Ped "freemode" / modelo por sexo | FEITO/MEDIR (`_CHANGE_PLAYER_TO_PED`) |
| Aparência (rosto, corpo) | MEDIR |
| Roupas (loja) | FEITO no servidor; aplicar no jogo = MEDIR |

### A5. Interface
| Item | Estado |
|---|---|
| Chat no jogo | FEITO |
| Notificações (toasts) | NADA (fácil com `nui.rs`) |
| HUD de RP (dinheiro, emprego, voz) | NADA/pausado |
| Inventário com tela | NADA (base-6m tem `/inv` por texto) |
| Tela de carregamento com música e dicas | parcial |
| Placar (TAB/Z com lista de jogadores) | NADA |

### A6. Servidor e administração
| Item | Estado |
|---|---|
| Permissões (ACE) | FEITO (`IsPlayerAceAllowed`) |
| Menu admin F7 (kick, ban, tp, reviver, noclip) | NADA (plano no HANDOFF) |
| Noclip/god só para quem o servidor deixa | FEITO no cliente com `dev = 1`; FALTA o servidor decidir |
| Opções do mundo pelo servidor (pedestres, trânsito, polícia) | NADA (hoje é o `sixm.ini`) |
| Painel web tipo txAdmin | NADA |

### A7. Anti-cheat básico
| Item | Estado |
|---|---|
| Servidor recusa velocidade alta / teleporte não avisado | FEITO (VISTO o kick) |
| Servidor decide dano (Msg::Shot) | FEITO |
| Chat com limite | FEITO |
| Conferir arquivos do cliente (hash do core) | NADA |
| Bloquear o console `sixm-cmd.txt` fora do modo dev | NADA (hoje qualquer um pode `N god`) |

### A8. Distribuição
| Item | Estado |
|---|---|
| Launcher com lista de servidores | FEITO |
| Instalador | FEITO, nunca rodou no Windows |
| Atualização automática do core/launcher | parcial (manifest + launcher-update.json) |
| Master server (lista pública) | FEITO em `online/master` (conferir) |

### A9. Desempenho
Metas: 64 jogadores; ≤ 200 kbps por jogador; cliente usa ≤ 2 ms por quadro no gancho; tela no jogo só sobe o
"retângulo sujo"; no máximo 96 seguradores de tarefa (resolver o vazamento antes dos 64).

---

## 5. Roteiro por fases

Ordem: primeiro o que **deixa jogar com amigos mais cedo**. Cada tarefa abaixo é independente e pode ir para
um agente. Tamanho: P (horas), M (1 dia), G (vários dias). "Teste" = o que prova que acabou.

### Fase 0 — Sessão de testes do dono (antes de escrever mais código)
Um bloco só de testes no jogo, com o que já está FEITO. Isso destrava quase tudo.

- **T0.1 (P) Juntar as receitas numa só.** Agente escreve `multiplayer/docs/SESSAO-1.md`: uma ordem única
  dos testes (chat no jogo, tela de personagem, cru v38 passos 1–4, celular, TAB, HUD, clima, dev, carros,
  modelo), do mais seguro ao mais arriscado, com o `sixm.ini` de cada passo. Teste: o dono segue sem perguntar.
- **T0.2 (P) Pacote da sessão.** Gerar `sixm-core.bin` atual + VODKA com patch 0002 + `sixm.ini` de teste.
  Teste: arquivos no PC, `N reload` mostra a versão nova.

### Fase 1 — Jogar com 1 amigo (marco "M1")
Aceite: dono e amigo entram pelo launcher, veem um ao outro andando, falam pela voz, conversam no chat
dentro do jogo, sem polícia/pedestres, sem celular.

- **T1.1 (M) Amigo instala.** Rodar `6M-Setup.exe` num Windows limpo; corrigir o que falhar. Teste: amigo abre o
  launcher e o jogo sem ajuda.
- **T1.2 (P) Servidor público.** Script/guia para abrir o `leonida-server` + base-6m num PC/VPS com porta
  aberta. Teste: amigo conecta de fora.
- **T1.3 (M) Interpolação nos bonecos.** Ligar `proto::interp` no `puppet.rs`. Teste: boneco não "desliza" nem pula.
- **T1.4 (P) Voz com 2 pessoas.** Receita + correções. Teste: ouvem-se a 4 m, não a 60 m.
- **T1.5 (M) Celular bloqueado de vez.** Testar `INPUT_PHONE`; senão patch do `bindings.ini` pelo instalador.
- **T1.6 (M) Vazamento dos 96 seguradores.** Soltar o segurador quando o boneco/carro some. Teste: 200 entradas
  e saídas do fantasma sem parar de criar.

### Fase 2 — Jogo cru de verdade (marco "M2")
Aceite: 30 min andando pelo mapa sem missão começar, sem cutscene, sem ajuda na tela, ESC só com Mapa e
Configurações.

- **T2.1 (M) Missões.** Com o log da sessão 1, montar a lista `cru_matar`/`cru_bloquear` final. Teste: passa nos
  ícones antigos de missão e nada começa.
- **T2.2 (G) Extrair dados de UI.** Ferramenta que lê pelo VODKA `uiConditionStore`, `uiFeedConditions`,
  `helpDataset_core` e os `.gfx` do menu de pausa/mapa (pesquisa P1). Teste: arquivos legíveis no repo de pesquisa (não no git público se for conteúdo do jogo).
- **T2.3 (G) Menu ESC limpo.** Trocar ou forçar condições (depende de T2.2). Teste: ESC mostra só Mapa e Configurações.
- **T2.4 (M) Ícones da história fora do mapa.** Medir os tipos de blip e desligar. Teste: mapa sem ícones da história.
- **T2.5 (P) Entrar sem save.** Testar `save_base` + `auto_continuar` com a pasta de saves vazia. Teste: entra no
  spawn do servidor sem tocar no teclado.
- **T2.6 (M) Mundo pelo servidor.** Evento `__lv:mundo {pedestres, transito, policia, hora, clima}` mandado ao
  nascer; o cliente segue o servidor (o `sixm.ini` vira só "padrão"). Teste: mudar no `server.json`, reconectar, ver.

### Fase 3 — Servidor de RP jogável (marco "M3")
Aceite: 4+ amigos num servidor base-6m: criam personagem, ganham dinheiro, pegam carro da garagem, dirigem
juntos, com nome em cima, roupa da loja.

- **T3.1 (M) Carros no jogo.** Receita `carros.md`; consertar. Teste: `/car akane` aparece para todos.
- **T3.2 (M) Remoto no carro.** Teste com `sixm-ghost --carro`. Teste: boneco dirige ao lado.
- **T3.3 (G) Modelo do personagem.** `_CHANGE_PLAYER_TO_PED` + modelo por sexo. Teste: personagem novo não é o protagonista.
- **T3.4 (G) Roupas.** Ligar `aparencia_vestir` e a loja. Teste: compra na loja e o amigo vê.
- **T3.5 (M) Nativas no Lua de cliente.** Lista branca + trava. Teste: um recurso chama `GetEntityCoords` e `SetEntityCoords` de verdade.
- **T3.6 (M) HUD de RP + notificações.** Recurso Lua com `SetUi`. Teste: dinheiro aparece e muda com `/money`.
- **T3.7 (M) Inventário com tela.** Recurso Lua. Teste: usar item pela tela.
- **T3.8 (M) Menu admin F7 + permissões para dev (noclip/god).** Teste: só admin abre; jogador comum não consegue `N god`.

### Fase 4 — Combate (marco "M4")
- **T4.1 (G) Mirar e acertar o boneco.** Medir `_SET_ENTITY_TARGETTABLE`/grupos de relação. Teste: tiro tira vida do amigo.
- **T4.2 (G) Armas pelo servidor.** Medir a struct de 48 bytes de `_GIVE_WEAPON_TO_PED_WITH_OPTIONS`. Teste: `/arma` dá arma.
- **T4.3 (M) Arma na mão do boneco.** Teste: amigo vê a arma.

### Fase 5 — Plataforma (marco "M5": abrir para o público)
- **T5.1 (M) Renomear para multiSIX** (seção 6).
- **T5.2 (G) Painel web do servidor** (tipo txAdmin: jogadores, kick/ban, recursos, console, logs).
- **T5.3 (M) Anti-cheat básico:** console só com `dev` permitido pelo servidor; hash do core no Hello.
- **T5.4 (M) Atualização automática** do core/VODKA pelo launcher.
- **T5.5 (G) Teste de 32 → 64 jogadores reais** (ou bots dentro do jogo). Teste: 64 sem queda, metas da A9.
- **T5.6 (G) Objetos/props do servidor no jogo** (achar nativa de criar objeto).
- **T5.7 (M) Banco de dados no servidor** (SQLite).

---

## 6. Renomear "6M" → "multiSIX"

### 6.1 Regra de ouro
**Não quebrar o PC do dono.** O dono tem hoje `%LOCALAPPDATA%\VODKA\mods\sixm.ini`, `sixm-core.bin`,
`sixm_client.dll`, `sixm-cmd.txt` e um launcher `6M.exe`. Por isso:
1. **Primeiro** os programas aprendem a ler os dois nomes (novo primeiro, velho depois).
2. **Depois** o instalador passa a escrever os nomes novos (copiando o ini velho se o novo não existe).
3. **Só depois de 2 versões** (ou 1 mês) tira a leitura dos nomes velhos.

Nome escrito: **multiSIX** na tela. Nome técnico (arquivos, código): **multisix** (minúsculo).
Prefixo curto de código: `msix`? Não: usar `multisix` por extenso para não confundir.

### 6.2 Onde está o nome (inventário)

| Lugar | Hoje | Novo | Compatível? |
|---|---|---|---|
| Launcher (exe, janela, textos) | `6M.exe`, "6M", `app.rc`, `src/ui.cpp` | `multiSIX.exe`, "multiSIX" | atalho novo; instalador apaga o atalho velho |
| Pasta de instalação | `%LOCALAPPDATA%\Programs\6M` | `...\Programs\multiSIX` | `findVodkaDir` procura as duas |
| Pasta do launcher no PC do dono | `VODKA\6M-launcher\` | `VODKA\multisix-launcher\` | procurar as duas |
| Instalador | `installer/6M.iss`, `6M-Setup.exe`, `src/setup` | `multisix.iss`, `multiSIX-Setup.exe` | manter `hosting/6M-Setup.exe` um tempo (link já enviado ao amigo) |
| VODKA patch 0001 | `productName "6M"`, título, wordmark | "multiSIX" | só texto |
| VODKA patch 0002 | memória `Local\6M-overlay-<pid>` | `Local\multisix-overlay-<pid>` | **o VODKA abre os dois nomes** por um tempo; o cliente cria o novo. Trocar o VODKA ANTES do cliente |
| Constante `SIXM_PIPELINES` = "VODKA v0.7.2 + 6M pipelines 1" | — | **NÃO MUDAR o texto** | mudar = o jogo recompila todos os pipelines (o dono reclamou disso) |
| DLL do mod | `sixm_client.dll` (loader), `sixm-core.bin` | `multisix_client.dll`, `multisix-core.bin` | loader novo procura `multisix-core.bin`, senão `sixm-core.bin`. Manter o DLL velho até o VODKA carregar o novo; nunca deixar os dois DLLs na pasta `mods` (carregaria 2 vezes) |
| Export `sixm_run` | — | `multisix_run` | loader tenta os dois |
| Config | `mods\sixm.ini` | `mods\multisix.ini` | ler `multisix.ini`; se não existe, ler `sixm.ini` e avisar no log. O instalador copia (marcado `keep`) |
| Console | `sixm-cmd.txt`, `sixm-out-N.txt` | `multisix-cmd.txt`... | ler os dois arquivos (ou só o novo e o instalador cria) |
| Logs | `sixm-client.log`, `sixm-play.log`, `sixm-loader.log` | `multisix-*.log` | o launcher lê o log para a barra de carregamento: ler os dois |
| Outros arquivos | `sixm-chat.txt`, `sixm-senha.txt`, `sixm-peds.txt`, `sixm-play-save.txt`, `sixm-save\`, `sixm-cache\`, `sixm-probe.bin` | `multisix-...` | ler os dois; cache pode ser recriado |
| Voz | `sixm_voice.dll`, funções `sixm_voice_*` | `multisix_voice.dll` | `voz.rs` tenta os dois nomes de DLL e de função |
| Chat por cima | `6M-chat.exe`, `Local\6M-chat`, `6M-chat.log` | `multisix-chat.exe` | `sixm-play` procura os dois |
| Programas | `sixm-play.exe`, `sixm-server.exe`, `sixm-ghost.exe` | `multisix-play.exe` ... | **manifest** do launcher passa a apontar o novo; `hosting/cliente/sixm-play.exe` fica um tempo |
| Crates Rust | `sixm-client`, `sixm-proto`, `sixm-server`, `sixm-loader`, `sixm-play`, `sixm-loadbot` | `multisix-*` | só código; fazer num commit só |
| Variável de build | `SIXM_BUILD_TAG` | `MULTISIX_BUILD_TAG` | aceitar as duas no `build-windows.sh` |
| Eventos Lua | `6m:aparencia`, `6m:voz` | `multisix:aparencia`, `multisix:voz` | cliente manda os dois por um tempo |
| Base de servidor | `server-data/base-6m`, `base6m:*`, `base6m_tests` | `base-multisix`? | **sugestão: deixar `base6m` como está** (é o nome da base, não da plataforma; servidores já usam esses eventos). Se mudar, manter apelidos dos eventos |
| Workflows | `6m-port.yml`, artifact `6M-windows` | `multisix-port.yml`, `multiSIX-windows` | `scripts/pack-installer.sh` aceita os dois |
| Hosting | `hosting/*` (URLs raw.githubusercontent com o nome do repo) | mesmo caminho | se o repo for renomeado, o GitHub redireciona, mas **não confiar**: deixar `manifestUrl` com o nome novo só depois do rename |
| Repo | `gustavobraulio723-prog/sixM` | `.../multiSIX` | GitHub redireciona git e web; raw.githubusercontent costuma redirecionar, testar antes |
| Docs | HANDOFF, `multiplayer/docs/*`, README, `LEIA-ME-6M.txt` | trocar o texto | sem risco |
| Nomes herdados do launcher do amigo | `LeonidaVI-Online`, `%APPDATA%\LeonidaVIOnline\license.key`, `%LOCALAPPDATA%\LeonidaVI\voice.json`, `leonida-server` | **não mudar a pasta da licença** (perde a conta do jogador). Se mudar, copiar a licença | alto se errar: jogador perde o personagem |

### 6.3 Ordem segura (cada passo = 1 tarefa; o PC do dono funciona depois de cada um)
1. **R1 Docs e textos de tela** (launcher, VODKA patch 0001, instalador). Nada de arquivo muda de nome.
2. **R2 Leitura dupla** no cliente, loader, sixm-play, launcher, chat, voz: aceitar nome novo E velho.
   Testes unitários para os dois casos. Entregar como v-nova com os **nomes velhos** ainda.
3. **R3 VODKA patch 0002** abre as duas memórias (`6M-overlay` e `multisix-overlay`). Manter `SIXM_PIPELINES` igual.
4. **R4 Instalador e pack** passam a escrever os nomes novos (copiando `sixm.ini` → `multisix.ini` se faltar;
   apagando o `sixm_client.dll` velho só quando o novo DLL foi escrito).
5. **R5 Crates, workflows, variáveis** (só código).
6. **R6 Renomear o repo** no GitHub; atualizar `manifestUrl`/`checkUrl`; deixar os arquivos velhos de `hosting/` uma versão.
7. **R7 (1 mês depois)** tirar a leitura dos nomes velhos.

---

## 7. Riscos, dúvidas e pesquisa pendente

### Riscos grandes
1. **Crash do "handler do script" (0x00A54D90).** Muitas nativas úteis (blips, DELETE_PED, REMOVE_BLIP) passam
   por ali. Saída: rodar a chamada num tick em que o handler não é nulo (já feito no `blip.rs`) ou achar um jeito
   de ter um script próprio do jogo (pesquisa P6).
2. **Só sabemos "no arquivo".** A maior parte do FEITO nunca rodou. Uma sessão pode derrubar várias coisas.
3. **Dados fora do exe** (UI, nomes de peds, estilos de blip, climas): precisamos extrair do jogo pelo VODKA.
   Não podem ir para o git público (são do jogo).
4. **Versão do jogo fixa** (1.0.2.1). Outra versão muda todos os RVAs. O launcher já confere o SHA-256.
5. **VODKA de upstream muda.** Os patches são presos na v0.7.2; atualizar exige reaplicar.
6. **Lei/plataforma.** Nunca distribuir arquivos do jogo; cada jogador tem a sua cópia.
7. **Dois servidores** (Rust e C++). Decisão tomada: C++ `lv`. O Rust vira só ferramenta de teste; não pôr coisa nova nele.

### Pesquisa (backlog)
| Id | Pergunta | Como descobrir |
|---|---|---|
| P1 | Onde estão os itens do ESC/mapa | extrair `uiConditionStore`, `uiFeedConditions`, `helpDataset_core`, `.gfx` do menu pelo VODKA (lê os RPF) |
| P2 | Nomes de scripts de missão/lançadores (`script.rpf`) | log `cru_bloquear = 2`; e listar os nomes dentro do RPF de scripts pelo VODKA |
| P3 | Nomes de modelos de ped (freemode) | dados do jogo (não estão no exe); `N modelos` no jogo |
| P4 | Estilo de blip (`fwuiAreaBlipStyle`) e tipos | dados + memória 0x074F8B28 |
| P5 | Hash da ação de controle de cada coisa (celular, troca de personagem, habilidade) | tabela de enum no exe (como INPUT_PHONE em 0x618DA90) |
| P6 | Como ter um "script nosso" com handler válido | estudar como o jogo cria thread (`START_NEW_SCRIPT`, ponteiro 0x06C32278) |
| P7 | Struct de 48 bytes das armas | disassembly de `_GIVE_WEAPON_TO_PED_WITH_OPTIONS` + um script do jogo que chama |
| P8 | Mirar/acertar boneco | `_SET_ENTITY_TARGETTABLE` 3º argumento, grupos de relação |
| P9 | Animações/emotes | catálogo VISE `TASK_PLAY_ANIM`-like |
| P10 | Criar objeto/prop | catálogo VISE `CREATE_OBJECT`-like + fila de criação |
| P11 | Salvar/autosave | log de largadas perto do salvar; byte do save |
| P12 | Valores de vida "morto", colete | `combate_ler` na sessão |

---

## 8. As 10 próximas tarefas (para mandar aos agentes)

1. **T0.1** Juntar todas as receitas numa sessão de teste única (`SESSAO-1.md`) com os `sixm.ini` de cada passo.
2. **T0.2** Montar o pacote da sessão (core atual + VODKA com patch 0002) e conferir no PC do dono.
3. **T1.1** Rodar o `6M-Setup.exe` num Windows limpo e consertar até o amigo instalar sozinho.
4. **T1.3** Ligar a interpolação (`proto::interp`) nos bonecos.
5. **T1.6** Soltar os seguradores de tarefa (vazamento dos 96).
6. **T1.5** Celular bloqueado de vez (INPUT_PHONE ou `bindings.ini` pelo instalador).
7. **T2.1** Lista final de missões/eventos a barrar, a partir do log da sessão 1.
8. **T2.6** Mundo controlado pelo servidor (`__lv:mundo`).
9. **T2.2** Ferramenta para extrair os dados de UI (P1) — destrava o ESC limpo.
10. **R1 + R2** Renome: textos de tela e leitura dupla dos nomes (sem quebrar o PC do dono).

---

# APÊNDICE A — Catálogo completo do que TIRAR ou MANTER no GTA VI

Como ler: cada linha é uma coisa do jogo. Colunas:
- **Decisão**: TIRAR (sempre), OPÇÃO (o servidor escolhe), MANTER.
- **Estado**: VISTO / FEITO / MEDIR / NADA (seção 2).
- **Como**: o caminho no multiSIX. "cru_X" = chave do `sixm.ini` (vai virar ordem do servidor, T2.6).
- **Teste**: o que o dono olha para dizer "pronto".

Lembrete: P1..P12 são pesquisas da seção 7.

## A.1 Início do jogo e sessão

| # | Coisa | O que é (simples) | Decisão | Estado | Como | Depende | Teste |
|---|---|---|---|---|---|---|---|
| 1 | Logo/intro da Rockstar | vídeos ao abrir | TIRAR | MEDIR | pular pelo VODKA (flag de início) ou SendInput | P1 | abre sem vídeo |
| 2 | Tela "aperte SHIFT" | tela de título | TIRAR | FEITO | `auto_continuar` | foco da janela | entra sem tocar |
| 3 | Menu de carregar save | escolher save | TIRAR | FEITO | `save_base` (com save o jogo vai direto, VISTO) | save base | não aparece |
| 4 | Prólogo / novo jogo | primeira missão | TIRAR | FEITO | `save_base` garante "continuar" | idem | nunca aparece |
| 5 | Tela de carregamento do jogo | imagem do GTA | TIRAR (trocar) | FEITO | `carregando.rs` por cima; `SHUTDOWN_LOADING_SCREEN` (módulo `entrada`) | camada 0002 | vê a tela do servidor |
| 6 | Ponto de nascimento da história | onde o save começa | TIRAR | VISTO | `__lv:teleport` do servidor | — | nasce no spawn do servidor |
| 7 | Fade preto/branco de início | escurecer | TIRAR | MEDIR | ler `IS_SCREEN_FADED_*`; achar fade in | P5/P6 | não fica preto |
| 8 | Player switch (troca de câmera do céu) | animação de troca | TIRAR | FEITO | `STOP_PLAYER_SWITCH` (`entrada = 2`) | — | sem câmera do céu |
| 9 | Modo de jogo `story000` | o "motor" da história | MANTER | VISTO | nunca encerrar; calar o que ele lança | — | mapa vivo |
| 10 | Script `regions` | regiões do mapa | MANTER | VISTO rodando | não encerrar | — | — |
| 11 | Modo `defaultgamemode` | modo de dev | NÃO USAR | medido: cai em `int3` | — | — | — |
| 12 | Contagem de saves | quantos saves tem | MANTER (ler) | VISTO | `entrada_sessao = 1` | — | log `saves=` |
| 13 | Deeplink `americas://Story000` | pedido de modo | MANTER | no arquivo | não mexer | — | — |
| 14 | Nome "americas" no jogo | gamertag do pack | TIRAR | MEDIR | achar a origem (save importado?) | — | nome do servidor aparece |

## A.2 História, missões e conteúdo de roteiro

| # | Coisa | O que é | Decisão | Estado | Como | Depende | Teste |
|---|---|---|---|---|---|---|---|
| 15 | Missões principais | história | TIRAR | FEITO | `cru_bloquear = 3` + `cru_matar` | P2 | passar no ícone, nada começa |
| 16 | Lançadores de missão | scripts que esperam o jogador | TIRAR | FEITO | recusar largada pelo nome | P2 | idem |
| 17 | Missões secundárias / estranhos | quests de rua | TIRAR | MEDIR | mesmo caminho | P2 | — |
| 18 | `storyhubs` | pontos da história | TIRAR | MEDIR | `cru_matar` no fim | teste | sem pontos |
| 19 | `nieauthored` | conteúdo autoral do mundo | TIRAR | FEITO | `cru_matar` padrão | encerrar funcionar | log `TERMINATE` |
| 20 | `drivethrumeltdown` | evento | TIRAR | FEITO | idem | idem | — |
| 21 | `coppatdown` | revista policial | TIRAR | FEITO | idem | idem | — |
| 22 | `vehicleracing` | corridas | TIRAR | FEITO | idem | idem | — |
| 23 | `worldevents` | sorteio de eventos | TIRAR | FEITO | idem | idem | — |
| 24 | Scripts sem nome (0xA84E304A etc.) | ? | MEDIR | MEDIR | log `largada:` | P2 | lista nomeada |
| 25 | Assaltos/roubos da história | heists | TIRAR | MEDIR | scripts + `_TOGGLE_ROBBERY_EVENTS_FOR_SCRIPT` (travada) | P2 | — |
| 26 | Atividades (minijogos) | jogos dentro do jogo | OPÇÃO | MEDIR | bloquear lançador; servidor pode liberar | P2 | — |
| 27 | Contatos que ligam | celular toca | TIRAR | MEDIR | celular bloqueado + scripts | A.4 | nunca toca |
| 28 | Mensagens/e-mail de história | texto no celular | TIRAR | MEDIR | idem | A.4 | — |
| 29 | Flag "tem missão" | byte global | OPÇÃO | FEITO | `cru_missao_flag` | teste passo 5 | eventos param |
| 30 | Cutscenes | filmes | TIRAR | MEDIR | evitar que comecem (sem nativa de parar) | 15–16 | nenhuma em 30 min |
| 31 | Diálogos ambiente de história | falas | TIRAR | MEDIR | vêm de scripts; somem com eles | 15 | — |
| 32 | Progresso da história (%) | estatística | TIRAR da tela | MEDIR | UI (P1) | P1 | — |
| 33 | Colecionáveis | itens escondidos | TIRAR | MEDIR | scripts + blips | P2,P4 | — |
| 34 | Desafios/estatísticas | contadores | TIRAR da tela | MEDIR | UI | P1 | — |
| 35 | Conquistas | troféus | TIRAR | MEDIR | conferir se o VODKA manda a algum lugar | — | nada aparece |
| 36 | Tutoriais | dicas de controle | TIRAR | FEITO | `hud_mensagens` + `helpDataset_core` | P1 | sem balões |
| 37 | Prisão/hospital da história | pós-morte da história | TIRAR | VISTO parcial | servidor faz respawn (VISTO) | — | morre → servidor decide |
| 38 | Esconderijos/casas (safehouse) | casas do protagonista | OPÇÃO | MEDIR | portas/interiores pelo servidor | B.9 | — |
| 39 | Lojas da história (roupa, armas, tatuagem, barbeiro, carros) | lojas oficiais | TIRAR (trocar por scripts) | MEDIR | bloquear lançador; servidor cria lojas Lua | P2 | entrar e nada abre |
| 40 | Postos de gasolina com compra | interação | TIRAR | MEDIR | idem | P2 | — |
| 41 | Caixas eletrônicos da história | sacar | TIRAR | MEDIR | idem | P2 | — |
| 42 | Táxi/transporte da história | chamar táxi | TIRAR | MEDIR | celular fora | A.4 | — |

## A.3 Personagem da história

| # | Coisa | O que é | Decisão | Estado | Como | Depende | Teste |
|---|---|---|---|---|---|---|---|
| 43 | Protagonista Jason/Lucia | modelo do jogador | TIRAR (trocar) | FEITO/MEDIR | `modelo.rs` `_CHANGE_PLAYER_TO_PED` | P3 | jogador com modelo do servidor |
| 44 | Troca entre protagonistas | roda de troca | TIRAR | MEDIR | bloquear ação de controle | P5 | tecla não faz nada |
| 45 | Habilidades especiais | poderes | TIRAR | MEDIR | bloquear ação; achar nativa | P5 | — |
| 46 | Dinheiro da história | saldo do jogo | TIRAR (tela) | MEDIR | esconder (P1); dinheiro real é do servidor | P1 | só HUD do servidor |
| 47 | Roupas/guarda-roupa da história | roupas salvas | TIRAR | MEDIR | servidor aplica roupa | B.13 | — |
| 48 | Armas do save | arsenal | TIRAR | MEDIR | `_REMOVE_PED_WEAPONS_OF_TYPE` (tipo desconhecido) | P7 | entra sem armas |
| 49 | Estatísticas (força, vigor) | atributos | MANTER/MEDIR | MEDIR | — | — | — |
| 50 | Relacionamento Jason+Lucia | parceiro IA | TIRAR | MEDIR | o outro protagonista some (`modelo_esconder`) | 43 | sem parceiro |
| 51 | Carros pessoais da história | garagem | TIRAR | MEDIR | scripts | P2 | — |

## A.4 Celular

| # | Coisa | Decisão | Estado | Como | Teste |
|---|---|---|---|---|---|
| 52 | Abrir celular (seta para cima) | TIRAR | VISTO parcial | `INPUT_PHONE` ou `DpadUp = none` | não abre |
| 53 | Celular na mão em cena | TIRAR | VISTO | `_DESTROY_MOBILE_PHONE_FOR_PED` | — |
| 54 | Câmera/selfie | TIRAR | MEDIR | some com 52 | — |
| 55 | Apps (redes sociais, mapa, contatos) | TIRAR | MEDIR | `_CLOSE_ALL_UIAPPS` (incerto) | — |
| 56 | Ligações recebidas | TIRAR | MEDIR | scripts | — |
| 57 | Celular "do servidor" | ADICIONAR | NADA | tela Lua (`SetUi`) como no FiveM (gcphone) | abre tela do servidor |

## A.5 Mapa, minimapa e ícones

| # | Coisa | Decisão | Estado | Como | Depende | Teste |
|---|---|---|---|---|---|---|
| 58 | Ícones de missão | TIRAR | MEDIR | somem com lançador | 15 | — |
| 59 | Ícones de loja/serviço | TIRAR | MEDIR | `_SET_BLIP_TYPE_ENABLED` | P4 | — |
| 60 | Ícones de colecionável/atividade | TIRAR | MEDIR | idem | P4 | — |
| 61 | Ícones de casa | TIRAR | MEDIR | idem | P4 | — |
| 62 | Áreas restritas / procurado no radar | TIRAR | MEDIR | idem (`restrictedarea`, `wanted`) | P4 | — |
| 63 | Ícone do jogador | MANTER | — | — | — | — |
| 64 | Ícones dos outros jogadores | ADICIONAR | NADA | blip por boneco (`blip.rs`) | P4 | vê o amigo no mapa |
| 65 | Ícones do servidor (lojas Lua) | ADICIONAR | FEITO/MEDIR | `__lv:blip` | P4 | — |
| 66 | GPS / waypoint | MANTER + servidor | FEITO | `__lv:waypoint` | — | rota aparece |
| 67 | Marcar ponto no mapa | MANTER | — | jogo | — | — |
| 68 | Config do radar | OPÇÃO | MEDIR | `_SET_RADAR_CONFIG_TYPE` | — | — |
| 69 | Minimapa ligado/desligado | OPÇÃO | FEITO/MEDIR | `hud_radar` | — | — |
| 70 | Mapa grande (expandido) | OPÇÃO | MEDIR | sem nativa (dados) | P1 | — |
| 71 | Neblina de mapa não descoberto | TIRAR | MEDIR | dados/save 100% | save base | mapa todo aberto |
| 72 | Regiões bloqueadas pela história | TIRAR | MEDIR | `_SET_REGION_BLIP_DISABLED` + save 100% | save base | ir a qualquer lugar |

## A.6 HUD (tudo que fica na tela)

| # | Coisa | Decisão | Estado | Como | Teste |
|---|---|---|---|---|---|
| 73 | Estrelas de procurado | TIRAR | VISTO | `cru_policia` | — |
| 74 | Texto de objetivo | TIRAR | FEITO | `_CLEAR_CACHED_OBJECTIVE` | — |
| 75 | HUD de missão (contadores, timers) | TIRAR | FEITO | `_UI_DESTROY_MISSION_HUD`, `hud_missao` | — |
| 76 | Balões de ajuda | TIRAR | FEITO/MEDIR | `hud_mensagens` | — |
| 77 | Ajuda flutuante | TIRAR | MEDIR | `CLEAR_FLOATING_HELP` (args desconhecidos) | — |
| 78 | Feed de notificações | TIRAR | FEITO | `hud_feed` | — |
| 79 | Dinheiro | TIRAR | MEDIR | P1 | — |
| 80 | Nome da rua/área | OPÇÃO | MEDIR | P1; ou HUD Lua própria | — |
| 81 | Vida/colete | OPÇÃO | MEDIR | jogo ou HUD Lua (ler vida, `combate_ler`) | — |
| 82 | Roda de armas | MANTER | — | — | — |
| 83 | Câmera lenta da roda | TIRAR | FEITO | `cru_tempo = 2` | TAB sem lentidão |
| 84 | Mira (crosshair) | MANTER/OPÇÃO | — | — | — |
| 85 | Prompts "aperte E" do jogo | TIRAR | MEDIR | vêm dos scripts | — |
| 86 | Legendas | OPÇÃO | MEDIR | configurações | — |
| 87 | Telas "missão concluída/falhou" | TIRAR | MEDIR | somem com missões | — |
| 88 | "Você morreu" (wasted) | TROCAR | MEDIR | servidor manda tela própria | — |

## A.7 Menu de pausa e telas do sistema

| # | Coisa | Decisão | Estado | Como | Teste |
|---|---|---|---|---|---|
| 89 | ESC: Mapa | MANTER | — | — | — |
| 90 | ESC: Configurações | MANTER | — | — | — |
| 91 | ESC: Jogo (salvar/carregar/novo) | TIRAR | MEDIR | P1 | some |
| 92 | ESC: Loja | TIRAR | MEDIR | P1 | some |
| 93 | ESC: Ajuda | TIRAR | MEDIR | P1 | some |
| 94 | ESC: Estúdio de fotos | TIRAR | MEDIR | P1 | some |
| 95 | Mapa: abas Jason/Lucia | TIRAR | MEDIR | P1 | só "Mapa" |
| 96 | Mapa: Registro | TIRAR | MEDIR | P1 | — |
| 97 | Mapa: Progresso | TIRAR | MEDIR | P1 | — |
| 98 | Painel esquerdo + dinheiro | TIRAR | MEDIR | P1 | — |
| 99 | Pausa que congela o mundo | TIRAR | FEITO | `menu_sem_pausa` | mundo anda com ESC |
| 100 | Pausa quando a janela perde foco | TIRAR | FEITO | `menu_sem_pausa_foco` | — |
| 101 | "Sair para o menu" | TROCAR | MEDIR | vira "Desconectar" (servidor) | — |
| 102 | Menu do servidor no ESC (estilo FiveM) | ADICIONAR | NADA | tela Lua no ESC? começa com F1 | — |

## A.8 Polícia, crime e lei

| # | Coisa | Decisão | Estado | Como |
|---|---|---|---|---|
| 103 | Nível de procurado | OPÇÃO (padrão TIRAR) | VISTO | `SET_MAX_WANTED_LEVEL 0` |
| 104 | Policiais aleatórios | OPÇÃO | FEITO | `SET_CREATE_RANDOM_COPS` |
| 105 | Despacho (viaturas, helicóptero) | OPÇÃO | FEITO/MEDIR | supressão + `SET_DISPATCH_COPS_FOR_PLAYER` |
| 106 | Testemunhas chamando a polícia | TIRAR | FEITO | `_DISABLE_INCIDENTS_THIS_FRAME` |
| 107 | Crimes por tipo | TIRAR | MEDIR | `SUPPRESS_CRIME_THIS_FRAME` (hashes) |
| 108 | Investigações | TIRAR | MEDIR | `_SET_INVESTIGATIONS_SUPPRESSED` |
| 109 | Revistas (`coppatdown`) | TIRAR | FEITO | `cru_matar` |
| 110 | Polícia do servidor (jogadores) | ADICIONAR | parcial | base-6m grupo `policia`, `/multar` |

## A.9 Mundo vivo

| # | Coisa | Decisão | Estado | Como |
|---|---|---|---|---|
| 111 | Pedestres | OPÇÃO | VISTO | densidade 0 / normal |
| 112 | Carros andando | OPÇÃO | VISTO quase | densidade + limpeza |
| 113 | Carros estacionados | OPÇÃO | FEITO | parked density |
| 114 | Cenários (gente sentada, trabalhando) | OPÇÃO | FEITO | scenario density |
| 115 | Animais | OPÇÃO | MEDIR | tipo de população 0..3 |
| 116 | Trens | OPÇÃO | FEITO | `SET_RANDOM_TRAINS` |
| 117 | Barcos | OPÇÃO | FEITO | `SET_RANDOM_BOATS` |
| 118 | Aviões/helicópteros | OPÇÃO | MEDIR | tipo de população |
| 119 | Reação a sustos | TIRAR | FEITO | `_DISABLE_SHOCKING_EVENTS` |
| 120 | Eventos aleatórios | TIRAR | FEITO | `cru_matar` |
| 121 | Gangues/territórios | OPÇÃO | MEDIR | grupos de relação |
| 122 | Hora do dia | SERVIDOR | FEITO | `__lv:clock` |
| 123 | Clima | SERVIDOR | FEITO | `__lv:weather` |
| 124 | Mesmo pedestre para todos | — | não dá | pedestres são locais (como FiveM sem OneSync de peds); manter densidade igual por servidor |

## A.10 Salvar e dados

| # | Coisa | Decisão | Estado | Como |
|---|---|---|---|---|
| 125 | Autosave | TIRAR | MEDIR | achar script/chamada (P11); o save base fica protegido (cópia) |
| 126 | Salvar manual | TIRAR | MEDIR | P1 (menu) |
| 127 | Saves na nuvem | TIRAR | — | VODKA |
| 128 | Dados do jogador | SERVIDOR | VISTO | base-6m por licença |

## A.11 Coisas do VODKA/sistema que ficam

| # | Coisa | Decisão | Nota |
|---|---|---|---|
| 129 | F10 menu do VODKA | MANTER (só para dono) | conflita com `input` da camada; documentar |
| 130 | Atualizador do VODKA | TIRAR | patch 0001 (VISTO) |
| 131 | Nome/ícone VODKA | TROCAR | patch 0001 |
| 132 | `bindings.ini` | MANTER + ajustar | instalador pode trocar `DpadUp` |
| 133 | Configurações gráficas | MANTER | ESC → Configurações |


---

# APÊNDICE B — Catálogo completo do que ADICIONAR (igual ao FiveM)

Colunas: **Item** (nome no FiveM) · **O que é** · **Estado** · **Como no multiSIX** · **Depende** · **Teste**.
"C++" = servidor `online/server` e `online/script`. "cliente" = `multiplayer/crates/client`.
Tarefa = id para mandar a um agente (B-xx).

## B.1 Recursos (resources)

| Id | Item | O que é | Estado | Como | Depende | Teste |
|---|---|---|---|---|---|---|
| B-01 | `fxmanifest.lua` | ficha do recurso (arquivos, versão) | FEITO (C++) | já lê `client_script`, `server_script`, `files`, `ui_page` | — | `script_tests` |
| B-02 | `shared_script` | script que roda nos dois lados | FEITO | cliente roda shared+client | — | — |
| B-03 | `dependency`/`dependencies` | ordem de carregar | MEDIR no código | conferir em `resources.cpp`; adicionar se falta | — | recurso B só sobe com A |
| B-04 | `ensure/start/stop/restart/refresh` | controlar recursos | FEITO (console) | — | — | — |
| B-05 | Restart a quente no cliente | recurso reinicia sem reconectar | NADA | servidor manda `__lv:resource_restart`; cliente recarrega só aquele Lua | B-01 | mudar texto, `restart`, ver no jogo |
| B-06 | `server.cfg` | arquivo de configuração | FEITO como `server.json` | aceitar também `server.cfg` (linhas `ensure`, `set`, `sv_hostname`) para quem vem do FiveM | — | servidor sobe com `.cfg` |
| B-07 | `@recurso/arquivo.lua` | importar arquivo de outro recurso | NADA | carregar do cache | B-01 | — |
| B-08 | `lua54 'yes'` | versão do Lua | FEITO (sempre 5.4) | aceitar e ignorar | — | — |
| B-09 | Pastas `[categoria]` | organização | FEITO | — | — | — |

## B.2 Eventos e comunicação

| Id | Item | O que é | Estado | Como | Teste |
|---|---|---|---|---|---|
| B-10 | `RegisterNetEvent`/`AddEventHandler` | ouvir eventos | FEITO | — | — |
| B-11 | `TriggerEvent` | evento local | FEITO | — | — |
| B-12 | `TriggerServerEvent` | cliente → servidor | FEITO (`Msg::Event`) | — | — |
| B-13 | `TriggerClientEvent(-1)` | servidor → todos | FEITO | — | — |
| B-14 | `TriggerLatentClientEvent` | evento grande em pedaços | NADA | fatiar no canal confiável | mandar 1 MB sem travar |
| B-15 | `source` | quem mandou | FEITO | — | — |
| B-16 | `CancelEvent`/`WasEventCanceled` | cancelar | MEDIR | conferir C++ | — |
| B-17 | Eventos do sistema (`playerConnecting`, `playerDropped`, `onResourceStart`, `onResourceStop`, `onClientResourceStart`, `gameEventTriggered`, `baseevents:onPlayerDied/Killed`) | avisos padrão | parcial | listar os que existem; criar os que faltam com os mesmos nomes | script de teste recebe todos |
| B-18 | `deferrals` (fila de entrada) | segurar a conexão (whitelist, fila) | MEDIR | `playerConnecting` com `deferrals.defer/update/done` | mensagem aparece no carregamento |
| B-19 | Limite e validação de eventos | anti-spam | parcial (chat) | limite por evento por segundo | spam é cortado |

## B.3 State bags (estado compartilhado)

| Id | Item | O que é | Estado | Como | Teste |
|---|---|---|---|---|---|
| B-20 | `GlobalState` | valores que todos veem | NADA | tabela no servidor, mudanças vão no canal confiável | mudar no servidor, cliente lê |
| B-21 | `Player(src).state` | estado de um jogador | NADA | idem por jogador | — |
| B-22 | `Entity(ent).state` | estado de um carro/ped | NADA | idem por entidade, só para quem vê | — |
| B-23 | `AddStateBagChangeHandler` | avisar quando muda | NADA | evento local | — |
| B-24 | `replicated` true/false | cliente pode escrever? | NADA | servidor só aceita do dono, com permissão | — |

## B.4 Exports, convars, comandos, timers

| Id | Item | O que é | Estado | Como | Teste |
|---|---|---|---|---|---|
| B-25 | `exports` | um recurso chama função de outro | MEDIR | `exports.nome:func()` nos dois lados | — |
| B-26 | `GetConvar`/`SetConvar`/`set`/`setr` | variáveis do servidor | MEDIR | `setr` vai também ao cliente | — |
| B-27 | `RegisterCommand` (restrito) | comando com permissão | FEITO | `command.<nome>` ACE | — |
| B-28 | `RegisterKeyMapping` | tecla configurável | FEITO (cliente) | salvar tecla do jogador em `mods\multisix-teclas.ini`; tela de teclas em Configurações (NUI) | trocar tecla e funcionar |
| B-29 | `CreateThread`/`Wait`/`SetTimeout` | laços e tempo | FEITO | — | — |
| B-30 | `GetGameTimer`/`GetNetworkTime` | relógio | MEDIR | — | — |
| B-31 | `PerformHttpRequest` | servidor chama site | MEDIR | WinHTTP/curl no C++ | webhook Discord |
| B-32 | `SetHttpHandler` | servidor responde site | parcial (info.json) | rota por recurso `/recurso/...` | — |
| B-33 | `json`, `msgpack`, `vector3`, `quat` | utilidades | parcial | adicionar `vector2/4`, `quat`, `#v` | — |
| B-34 | `LoadResourceFile`/`SaveResourceFile` | ler/gravar arquivo do recurso | MEDIR | só dentro da pasta | — |
| B-35 | `GetCurrentResourceName`, `GetResourceState`, `GetNumResources` | info | MEDIR | — | — |

## B.5 Nativas para scripts (cliente)

O mais importante para o FiveM: o script chama as funções do jogo.

| Id | Item | O que é | Estado | Como | Depende | Teste |
|---|---|---|---|---|---|---|
| B-36 | `Citizen.InvokeNative` | chamar nativa | NADA (nil) | **lista branca**: só nativas com células medidas (`game.rs`, `cru.rs`, `carro`, `dev`, `pvp`, `clima`, `blip`) | trava 0x00A54D90 | recurso chama 10 nativas sem cair |
| B-37 | Nomes FiveM (`GetEntityCoords`, `SetEntityCoords`, `PlayerPedId`...) | atalhos | parcial (só posições) | tabela nome→nativa medida; gerar a partir do catálogo VISE | B-36 | — |
| B-38 | Documentação de nativas | site/lista | NADA | gerar `docs/nativas.md` da lista branca: nome, argumentos, estado (VISTO/medido) | B-36 | — |
| B-39 | Nativas novas sem recompilar? | — | não dá com segurança | a lista branca vem no core; um core novo por mês | — | — |
| B-40 | Nativas do servidor (`GetPlayerName`, `GetPlayers`, `DropPlayer`, `GetPlayerPing`, `GetPlayerEndpoint`, `GetEntityCoords` no servidor, `SetPlayerRoutingBucket`) | — | parcial | completar a lista | — | — |

## B.6 Sincronização de entidades (tipo OneSync)

| Id | Item | O que é | Estado | Como | Teste |
|---|---|---|---|---|---|
| B-41 | Servidor dono do mundo | servidor sabe onde tudo está | FEITO (C++) | — | — |
| B-42 | Culling por distância | só recebe quem está perto | FEITO (424 m) | — | — |
| B-43 | Dono da entidade (owner) | quem simula o carro | FEITO no Rust; FEITO no C++ com OneSync (`online/server/onesync.h`, `onesync=1`; bots OK, jogo NÃO testado) | portar: motorista é dono; sem jogador perto → servidor congela | 2 jogadores batem carros |
| B-44 | Migração de dono | dono sai → outro assume | FEITO (OneSync; bots OK, jogo NÃO testado) | — | dono desconecta e carro segue |
| B-45 | `NetworkGetNetworkIdFromEntity` etc. | id de rede | NADA | mapa id rede ↔ handle local no cliente | — |
| B-46 | Entidades criadas pelo cliente | carro que o jogador cria | NADA | cliente pede, servidor aprova (anti-cheat) | — |
| B-47 | Entidades persistentes | não somem sem ninguém | parcial | `CreateVehicle` servidor | — |
| B-48 | Routing buckets | "dimensões" (cada grupo vê só o seu) | NADA | número por jogador/entidade; culling filtra | 2 jogadores em buckets diferentes não se veem |
| B-49 | População sincronizada | mesmo pedestre para todos | NÃO FAZER agora | caro; pedestres locais | — |
| B-50 | Interpolação/extrapolação | movimento suave | parcial | T1.3 | — |
| B-51 | Taxa adaptativa | menos dados de quem está longe | FEITO | — | — |

## B.7 Jogadores (peds)

| Id | Item | Estado | Como | Teste |
|---|---|---|---|---|
| B-52 | Posição/direção | VISTO | — | — |
| B-53 | Andar/correr/parar | VISTO | TASK_GO_STRAIGHT | — |
| B-54 | Pular/cair | FEITO | TASK_JUMP | — |
| B-55 | Agachar | não dá | IS_PED_DUCKING é stub | — |
| B-56 | Nadar/escalar | MEDIR | estado do ped; tarefa | ver amigo nadando |
| B-57 | Ragdoll | MEDIR | sem nativa | — |
| B-58 | Mirar (pose) | MEDIR | — | — |
| B-59 | Entrar/sair de carro com animação | MEDIR | hoje é teleporte para o banco | — |
| B-60 | Modelo e roupa | FEITO/MEDIR | `aparencia` | — |
| B-61 | Nome em cima | FEITO | `nomes` | — |
| B-62 | Vida/colete do outro | FEITO | Loadout | — |

## B.8 Veículos

| Id | Item | Estado | Como | Teste |
|---|---|---|---|---|
| B-63 | Criar carro (servidor/cliente) | FEITO/MEDIR | `carro.rs` | `/car akane` |
| B-64 | Apagar carro | FEITO | DELETE_VEHICLE | — |
| B-65 | Sincronizar posição/rotação/velocidade | FEITO | ext do State | — |
| B-66 | Portas trancadas | FEITO/MEDIR | DOORS_LOCKED | — |
| B-67 | Dano/saúde do motor | NADA | medir nativas | bater e o amigo ver |
| B-68 | Cor, placa, mods (tuning) | NADA | medir nativas | — |
| B-69 | Luzes, buzina, sirene | NADA | medir | — |
| B-70 | Combustível (script) | NADA | só Lua | — |
| B-71 | Passageiros | FEITO | assento | — |
| B-72 | Barcos, aviões, motos | MEDIR | mesmos caminhos | — |
| B-73 | Garagem (base) | FEITO (servidor) | — | — |

## B.9 Objetos, portas, interiores, mapas

| Id | Item | O que é | Estado | Como | Teste |
|---|---|---|---|---|---|
| B-74 | `CreateObject` | prop | NADA | P10 | prop aparece |
| B-75 | Mapas em JSON (props, spawnpoints) | já no C++ | FEITO servidor | cliente desenhar via B-74 | — |
| B-76 | Portas (trancar porta de prédio) | `doorlock` | NADA | medir nativas de porta | — |
| B-77 | Interiores / IPL | prédios por dentro | MEDIR | achar como o jogo carrega interiores | entrar num interior fechado |
| B-78 | Streaming de modelos novos (`stream/` .ydr/.yft) | carros/roupas próprias | MEDIR (difícil) | VODKA precisaria montar RPF extra; pesquisa grande | — |
| B-79 | Texturas/imagens novas na UI | imagens próprias | FEITO para telas Lua (`stream` + cache) | — | — |
| B-80 | Áudio próprio | música/sons | parcial | tocar no cliente (winmm) | — |

## B.10 Armas, dano e morte

| Id | Item | Estado | Como | Teste |
|---|---|---|---|---|
| B-81 | Dar/tirar arma | MEDIR | P7 | `/arma` |
| B-82 | Munição | MEDIR | — | — |
| B-83 | Tiro entre jogadores | FEITO/MEDIR | `pvp.rs` + P8 | — |
| B-84 | Dano decidido pelo servidor | FEITO | `combat.cpp` | — |
| B-85 | Morte e respawn (spawnmanager) | VISTO | `__lv:respawn` | — |
| B-86 | Tela de morte | NADA | Lua | — |
| B-87 | Reviver (médico) | NADA | `RevivePlayer` C++ | — |
| B-88 | Ataque corpo a corpo | MEDIR | — | — |
| B-89 | Explosões/fogo sincronizados | NADA | evento do servidor | — |

## B.11 Animações e cenários

| Id | Item | Estado | Como |
|---|---|---|---|
| B-90 | `TaskPlayAnim` (emotes) | MEDIR | P9 |
| B-91 | Cenários (`TaskStartScenarioInPlace`) | MEDIR | — |
| B-92 | Ver a animação do outro | NADA | campo no ext do State |
| B-93 | Props na mão (celular, copo) | NADA | B-74 + anexar |

## B.12 Interface (UI)

| Id | Item | O que é | Estado | Como | Teste |
|---|---|---|---|---|---|
| B-94 | NUI | telas dos scripts | FEITO (declarativo) | `nui.rs` | — |
| B-95 | NUI em HTML | telas web (como FiveM) | NADA | opção futura: WebView offscreen → imagem na camada (pesado). Começar declarativo | — |
| B-96 | `SendNUIMessage` | mandar dados à tela | FEITO via `SetUi` | apelido para quem vem do FiveM | — |
| B-97 | Chat | conversa | FEITO no jogo | — | — |
| B-98 | Sugestões de comando no chat | — | NADA | `chat:addSuggestion` | — |
| B-99 | Notificações | avisos | NADA | recurso `notify` | — |
| B-100 | Texto 3D | texto no mundo | parcial (`screen_tags`) | `DrawText3D` Lua usando GET_SCREEN_COORD_FROM_WORLD_COORD | — |
| B-101 | Markers (círculos no chão) | — | NADA | desenhar na camada projetado | — |
| B-102 | Blips | ícones | FEITO/MEDIR | P4 | — |
| B-103 | HUD própria | vida, dinheiro | NADA | recurso | — |
| B-104 | Placar (scoreboard) | lista de jogadores | NADA | recurso + `GetPlayers` | — |
| B-105 | Tela de carregamento | — | parcial | música, dicas, progresso | — |
| B-106 | Barra de progresso, menus prontos (estilo NativeUI/ox_lib) | — | NADA | biblioteca Lua `multisix-lib` | — |
| B-107 | Controle do minimapa | — | FEITO/MEDIR | — | — |
| B-108 | Controle do menu de pausa | — | MEDIR | P1 | — |
| B-109 | Discord Rich Presence | status no Discord | NADA | launcher/cliente usa Discord RPC (nome do servidor, jogadores) | aparece no Discord |

## B.13 Gerenciadores base (como no FiveM)

| Id | FiveM | O que faz | multiSIX | Estado |
|---|---|---|---|---|
| B-110 | `spawnmanager` | onde e como nascer | recurso padrão `multisix-spawn` (usa `__lv:teleport`, respawn) | parcial no base-6m |
| B-111 | `mapmanager` | escolher mapas/modos | recurso padrão | NADA |
| B-112 | `sessionmanager` | sessão/host | servidor C++ já é o host | não precisa |
| B-113 | `basic-gamemode` | modo mínimo | recurso padrão | NADA |
| B-114 | `chat` | chat | embutido | FEITO |
| B-115 | `hardcap` | limite de jogadores | servidor | FEITO |
| B-116 | `rconlog` | log remoto | painel | NADA |

## B.14 Frameworks (bases) e compatibilidade

| Id | Item | O que é | Estado | Como |
|---|---|---|---|---|
| B-117 | Base própria (base-6m) | RP pronto | FEITO (servidor) | manter |
| B-118 | Camada vRP | scripts vRP rodarem | NADA | módulo Lua com `vRP.getUserId`, `Proxy/Tunnel` |
| B-119 | Camada ESX | `ESX.GetPlayerFromId`... | NADA | idem |
| B-120 | Camada QBCore | `QBCore.Functions` | NADA | idem |
| B-121 | ox_lib-like | utilidades | NADA | B-106 |
| B-122 | Inventário | itens | parcial (texto) | tela Lua |
| B-123 | Dinheiro/banco | — | FEITO (base) | — |
| B-124 | Empregos | — | FEITO (grupos) | — |

Regra: a camada de compatibilidade só funciona para a parte de **servidor** e para o cliente que usa nativas da
lista branca. Scripts que dependem de nativas do GTA V que não existem no VI não vão rodar.

## B.15 Banco de dados e dados

| Id | Item | Estado | Como |
|---|---|---|---|
| B-125 | oxmysql-like (`MySQL.query`) | NADA | começar com SQLite embutido, mesma API; MySQL depois |
| B-126 | KVP (`SetResourceKvp`) | NADA | arquivo por recurso |
| B-127 | Backup automático | NADA | cópia diária da pasta `dados` |

## B.16 Permissões, admin, bans, logs

| Id | Item | Estado | Como |
|---|---|---|---|
| B-128 | ACE (`add_ace`, `add_principal`, `IsPlayerAceAllowed`) | FEITO | — |
| B-129 | Identificadores (license, ip, discord, steam) | parcial (license, name, ip) | Discord pelo launcher (OAuth) |
| B-130 | Whitelist | FEITO | — |
| B-131 | Ban com tempo e motivo | FEITO | — |
| B-132 | Menu admin no jogo | NADA | T3.8 |
| B-133 | Spectate | NADA | câmera seguindo boneco (medir câmera) |
| B-134 | Noclip/god/tp com permissão | FEITO (cliente) / NADA (servidor) | servidor manda `__lv:dev {noclip,god}` |
| B-135 | Logs (entradas, chat, mortes, admin) | parcial (audit) | arquivo + webhook Discord |
| B-136 | Painel txAdmin-like | NADA | HTTP do servidor: jogadores, ban, recursos, console, reinício agendado, avisos |
| B-137 | Reinício agendado | NADA | painel |

## B.17 Anti-cheat

| Id | Item | Estado | Como |
|---|---|---|---|
| B-138 | Velocidade/teleporte | FEITO | — |
| B-139 | Dano pelo servidor | FEITO | — |
| B-140 | Eventos com validação | parcial | B-19 |
| B-141 | Console de dev travado | NADA | `sixm-cmd.txt` só com `dev` dado pelo servidor |
| B-142 | Hash do core no Hello | NADA | servidor recusa core diferente |
| B-143 | Entidades criadas pelo cliente | NADA | B-46 |
| B-144 | Detectar DLL estranha | NADA (depois) | lista de módulos carregados |

## B.18 Distribuição, atualização e erros

| Id | Item | Estado | Como | Teste |
|---|---|---|---|---|
| B-145 | Lista de servidores (master) | FEITO | — | — |
| B-146 | Favoritos/histórico/por IP | FEITO | — | — |
| B-147 | Instalador | FEITO | T1.1 | — |
| B-148 | Atualização do launcher | FEITO | — | — |
| B-149 | Atualização do core e VODKA | parcial | manifest; launcher baixa antes de abrir | — |
| B-150 | Conferir versão do jogo | FEITO | gamecheck | — |
| B-151 | Relatório de crash | parcial (`crashes.log`) | ao abrir de novo, launcher oferece mandar `crashes.log` + `sixm-client.log` (com permissão) | — |
| B-152 | Perfilador (profiler) | NADA | tempo por recurso por tick no cliente e no servidor; comando `profiler` | — |
| B-153 | Console F8 no jogo | NADA no jogo | tela `nui.rs` | — |
| B-154 | `connect` por link (`multisix://ip:porta`) | NADA | protocolo no Windows | link abre o jogo |

## B.19 Desempenho (orçamento)

| Id | Meta |
|---|---|
| B-155 | Gancho do cliente ≤ 2 ms por quadro com 64 jogadores |
| B-156 | Lua do cliente: aviso se um recurso passar de 1 ms por tick |
| B-157 | Rede ≤ 200 kbps por jogador |
| B-158 | Servidor 64 jogadores ≤ 25% de 1 núcleo |
| B-159 | Camada de tela: só o retângulo sujo |
| B-160 | Seguradores de tarefa: nunca passar de 80 em uso |

## B.20 Voz

| Id | Item | Estado |
|---|---|---|
| B-161 | Proximidade 3D | FEITO, teste com 2 |
| B-162 | Alcances (sussurrar/normal/gritar) | FEITO |
| B-163 | Rádio (canais) | NADA: canal por número no servidor |
| B-164 | Ligação (celular do servidor) | NADA |
| B-165 | Ícone de quem fala | NADA (evento `6m:voz` pronto) |
| B-166 | Efeito dentro do carro | NADA |

---

# APÊNDICE C — Fichas de tarefa para agentes (copiar e colar)

Toda ficha segue o mesmo molde. Regras comuns: trabalhar num worktree próprio; não mudar o padrão do `sixm.ini`
(tudo novo desligado); escrever a receita de UMA sessão no fim do HANDOFF; dizer VISTO/FEITO/MEDIR com prova.

- **B-36 Nativas no Lua de cliente.** Entrada: tabelas de células em `game.rs`/`cru.rs`/`carro`/`dev`/`pvp`/`clima`.
  Fazer: `Citizen.InvokeNative(hash, ...)` só para a lista branca; conferir `48 B9 <hash>` na imagem viva; nativas que
  chegam em 0x00A54D90 só com handler ≠ 0. Gerar `docs/nativas.md`. Teste: `script_tests` + recurso de exemplo.
- **B-20..24 State bags.** Servidor C++: tabela global/jogador/entidade, mudanças no canal confiável, só para quem
  vê a entidade. Cliente: `GlobalState`, `LocalPlayer.state`, handlers. Teste: dois clientes de teste veem a mudança.
- **B-43/44 Dono da entidade no C++.** Portar a regra do Rust `server/vehicle.rs`. Teste: `lv_server` com 2 clientes.
- **B-48 Routing buckets.** Campo por cliente/entidade; culling filtra. Teste: `net_tests` novo.
- **B-28 Teclas configuráveis.** Gravar a escolha do jogador; tela em Configurações. Teste: unitário + receita.
- **B-99/B-103/B-104 Notificações, HUD, placar.** Recursos Lua no base-6m usando `SetUi`. Teste: `scripts.rs` roda o Lua.
- **B-118..120 Camadas vRP/ESX/QB.** Só servidor primeiro; recursos de exemplo dessas bases sobem. Teste: `base6m_tests`.
- **B-125 Banco.** SQLite no C++ com API `MySQL.query/insert/scalar` (async com callback e `.await`). Teste: unitário.
- **B-136 Painel.** HTTP no servidor com senha; páginas: jogadores, bans, recursos, console, logs. Teste: curl.
- **B-141/142 Anti-cheat base.** Console só com dev; hash do core no Hello. Teste: `lv_server`.
- **B-109 Discord.** Rich Presence no launcher e no `sixm-play`. Teste: aparece no Discord.
- **B-151 Crash.** Launcher oferece mandar os logs (com permissão). Teste: wine.
- **P1 Dados de UI.** Ler pelo VODKA (que já abre os RPF) os arquivos de UI; guardar fora do git público. Teste: listar itens do ESC.
- **P2 Nomes de scripts.** Listar nomes dentro do RPF de scripts; cruzar com hashes do log. Teste: tabela nome↔hash.
