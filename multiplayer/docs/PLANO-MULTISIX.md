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
