# Dados do jogo (RPF9 / TTPF) — o que dá pra ler e o que falta

Medido em 15/12 em cima de cópias (só leitura) de `common.rpf`, `script.rpf`, `data/ttdb/ui/platform.ttpf`
e do exe (`game_scarlett_master.exe`, mesmo do HANDOFF). Nada rodou no jogo. Nada mexido no PC.

## 1. Formato RPF9 (Series 1.0.2.1)

- Magia `RPF9` (bytes `39 46 50 52`, u32 LE 0x52504639). Cabeçalho 16 bytes: magia, u32 tamanho total do cabeçalho+TOC,
  u32 tamanho sem a parte de nomes, u32 tamanho dos nomes. Depois: 8 bytes de hash, `00 7a 04 00 50 01 00 00` fixo,
  u16 versão/flags, u16, **u32 número de entradas**, u32 hash, `0x00090f0X`, `0x10`.
  Em 0x40..0x60 há 32 bytes **iguais em todos os RPF** (id/hash da chave). De 0x60 até o fim do TOC: **criptografado** (entropia ~7.6).
- Quem lê: exe 0x01FB2600 (confere a magia 0x01FB2616/0x01FB268E, lê 16 bytes e depois o resto do TOC pelo campo +4/+8);
  chamado do montador 0x00FC21C0/0x00FC2240 e de 0x028CDFC0. A AES do exe é uma biblioteca genérica (AES‑NI) em 0x05649F80..0x0565D900
  (aesdec só em 0x0564A359 = AES‑256; key schedules em 0x0564A42B..). Testei AES‑256 ECB/CBC/CTR com a chave = bytes 0x40..0x60 e IV do
  cabeçalho: **não abre**. A chave real não está em claro no exe (não achei os 32 bytes).
- **Os dados dos arquivos NÃO são criptografados**: cada arquivo é um stream zlib normal (`78 da`) no meio do RPF. Dá pra extrair tudo,
  só não dá pra saber o **nome** de cada arquivo sem abrir o TOC.
- VODKA (skuza-oss/vodka v0.7.2) **não tem leitor de RPF**: o próprio jogo abre os arquivos; o VODKA só serve o DirectStorage
  (`larp-hle/src/modules/dstorage*`: zlib + BCPack, cache de resultado). Não serve de referência para o TOC.

## 2. Conteúdo

### script.rpf (4,3 MB)
- É um RPF com **2 RPF dentro**: um pequeno em 0x1000 (7 entradas) e o principal em 0x0C4000 com **0x3F4 = 1012 entradas** (TOC 0x11F10 bytes,
  nomes 0x62B0 bytes ≈ 25 letras por nome → são nomes de verdade, não hashes). Extraí 1057 streams zlib: bytecode de script (páginas de código/
  strings), **sem o nome dentro** e sem o hash joaat do nome (procurei os 75 hashes conhecidos: zero acertos, nem no arquivo cru).
- Conclusão: a **lista completa dos ~1000 nomes de script está só no TOC criptografado**. Até abrir o TOC, a melhor lista é a de 75 nomes
  que já temos (`NOMES_DE_SCRIPT` em `crates/client/src/cru.rs`), com hash pela mesma `joaat` do cliente:

| nome | joaat | classe (chute pelo nome) |
|---|---|---|
| `nieauthored` | `0x71BD9CF7` | missao/evento (provavel) |
| `storyhubs` | `0x074C5C69` | missao/evento (provavel) |
| `coppatdown` | `0x354022B2` | missao/evento (provavel) |
| `drivethrumeltdown` | `0x5CC8BB14` | missao/evento (provavel) |
| `acthub` | `0x26AEA22E` | missao/evento (provavel) |
| `activityhub` | `0x8AD37FC4` | missao/evento (provavel) |
| `addictrecoverycenter` | `0x2AA27345` | missao/evento (provavel) |
| `airportheistarmouredtruck` | `0x99A94129` | missao/evento (provavel) |
| `airportheistbondbeach` | `0xA2845437` | missao/evento (provavel) |
| `airportheistbondbusintro` | `0xE5B35080` | missao/evento (provavel) |
| `airportheistcateringtruck` | `0xA06A51D6` | missao/evento (provavel) |
| `airportheistdrone` | `0x16966C32` | missao/evento (provavel) |
| `airportheistfinale` | `0x974213CC` | missao/evento (provavel) |
| `airportheistgangintegrationintro` | `0xAE3D1BD5` | missao/evento (provavel) |
| `arcadegamehunter` | `0x21193D88` | missao/evento (provavel) |
| `arcadegamesurvivor` | `0xC8A2CAC4` | missao/evento (provavel) |
| `bankheistfinale` | `0x73E0C081` | missao/evento (provavel) |
| `bankheistprepacquireexplosives` | `0x14407421` | missao/evento (provavel) |
| `bankheistprepcartelkidnap` | `0x220B60AA` | missao/evento (provavel) |
| `bankheistpreprescuesafecracker` | `0x9BB3A5AA` | missao/evento (provavel) |
| `bankheistprepstealsafe` | `0xFC5335B8` | missao/evento (provavel) |
| `basketballchallengedowntown` | `0x52118BD8` | minigame/atividade (provavel) |
| `beachbumpreacherrant` | `0x050B4A2F` | missao/evento (provavel) |
| `billionairefinale` | `0xDE343EEE` | missao/evento (provavel) |
| `billionairepenthouse` | `0x8F03F4F9` | missao/evento (provavel) |
| `billionairepickup` | `0x92E4B039` | missao/evento (provavel) |
| `billionaireprecinctassault` | `0xEE3186AF` | missao/evento (provavel) |
| `boatdisaster` | `0xD75EBAA9` | missao/evento (provavel) |
| `brokendowncarracer` | `0x2106B619` | missao/evento (provavel) |
| `brokendowncarwanted` | `0xB90C3361` | missao/evento (provavel) |
| `clubmeet` | `0x93C25F1F` | contato/intro (provavel) |
| `clubscuffle` | `0x6BDA3A96` | missao/evento (provavel) |
| `clubstealcar` | `0xEDFB7F73` | missao/evento (provavel) |
| `clubvideo` | `0x3A73C1AD` | missao/evento (provavel) |
| `coastguardcargoship` | `0x91247C37` | missao/evento (provavel) |
| `coastguardstealhelis` | `0x1AD09E00` | missao/evento (provavel) |
| `compoundcriminalcartheftring` | `0xC41C3DEF` | missao/evento (provavel) |
| `compoundcriminaldrugkingpin` | `0x4058221E` | missao/evento (provavel) |
| `compoundkoltdocks` | `0x8D5605C5` | missao/evento (provavel) |
| `compoundkoltworkvangarage` | `0x3953CCE8` | missao/evento (provavel) |
| `couchloader` | `0xE5B42696` | minigame/atividade (provavel) |
| `cubanintro` | `0xC00BE7F1` | contato/intro (provavel) |
| `dirtracerfinale` | `0x32BC00F2` | missao/evento (provavel) |
| `drugplaneaftermath` | `0xD191F120` | missao/evento (provavel) |
| `farmhouseemergency` | `0x0784D728` | missao/evento (provavel) |
| `fightchallenge` | `0xD8EAD8ED` | minigame/atividade (provavel) |
| `freewaychallenge` | `0xE27526D0` | minigame/atividade (provavel) |
| `gamemodes` | `0x17CA1D94` | sistema (MANTER) |
| `gunnut` | `0x77EDAB43` | minigame/atividade (provavel) |
| `hangoutpartnertattoo` | `0xD7638991` | contato/intro (provavel) |
| `introprologue` | `0xB5DDD565` | contato/intro (provavel) |
| `lifeguardtower` | `0x7F62B89E` | minigame/atividade (provavel) |
| `meditationminigame` | `0x3B13D5CD` | minigame/atividade (provavel) |
| `mistermangrovehelicopterhunt` | `0x05DFEEA1` | missao/evento (provavel) |
| `moneykidnap` | `0x50D5CF7B` | missao/evento (provavel) |
| `moneypartyhard` | `0xCF4876EA` | missao/evento (provavel) |
| `motelambulance` | `0x054F6C98` | missao/evento (provavel) |
| `motelgetpainkillers` | `0x12A06BC0` | missao/evento (provavel) |
| `motelmudclub` | `0x8B52C44C` | missao/evento (provavel) |
| `narcoboatrunner` | `0x4CB165A1` | missao/evento (provavel) |
| `overpassidiots` | `0xD72B258A` | missao/evento (provavel) |
| `planesmuggling` | `0x6D4C9187` | missao/evento (provavel) |
| `planesmugglingdoublecross` | `0x6B668875` | missao/evento (provavel) |
| `policechopperhunt` | `0x8833C1BC` | missao/evento (provavel) |
| `realestate` | `0x8A6A62BF` | sistema (MANTER) |
| `regions` | `0x2F44071A` | sistema (MANTER) |
| `robberboatchase` | `0xB87825F4` | missao/evento (provavel) |
| `robbergetvehicle` | `0x87478AB6` | missao/evento (provavel) |
| `shared` | `0x08D17348` | sistema (MANTER) |
| `story000` | `0x5B5EEFFE` | sistema (MANTER) |
| `targetpracticefriendlyfire` | `0x7C24F811` | minigame/atividade (provavel) |
| `targetpracticerednecks` | `0xF47A3FA5` | minigame/atividade (provavel) |
| `treasurehuntercharter` | `0x1689EF4B` | minigame/atividade (provavel) |
| `vehicleracing` | `0x3B87E6A5` | minigame/atividade (provavel) |
| `worldevents` | `0xBAB1B2FB` | sistema (MANTER) |

### common.rpf (6,6 MB, 0x1A2 = 418 entradas)
954 streams zlib: 257 XML + 693 binários. Principais tipos (tag raiz): timecycle (76), CVehiclePoints (32), ContentChangeSetDef (23),
CTuningFile (9), CDamageDataManager (5), e ~70 managers únicos (combate, peds, veículos, garagens, clima, oceano, respawn, relações...).
**Nenhum dado de UI/menu** aqui. Achado útil: **`CMissions`** (stream em 0x219000) = lista oficial das **145 missões** (MissionId):

`INT_PROLO` `INT_CHASE` `FT_AMUCO` `FT_KMODSHP` `COM_KBOS_SHOP` `COM_KBOS_COLAT` `COM_KBOS_RADR` `COM_KBOS_NEIGHB` `COM_SFH_MVFN` `INT_PRISO` `INT_BANK` `CTI_PIL_RD_BC_PARENT` `COM_KBOS_PLNDATE` `INT_PLNSH` `BIL_FUN` `INT_AIR` `COM_KBOS_CLEAN` `HO_PAR_KEYCO` `BIL_PICK` `BIL_HOUSE` `BIL_WHEEL` `MTL_WAKE` `robbergetawaydriverprep` `FT_MOTEL_SHOP` `MTL_DRIVE` `COM_MECH_INTR` `CTI_MECH_STFC` `MTL_PAIN` `MTL_MONT` `HO_PAR_FRINT` `MTL_CONT` `MTL_MUD` `CSC_DRT_CNVY` `BIL_MOTEL` `CLB_MEET` `CLB_DEAL` `ROB_VEH` `ANT_SRCH` `ANT_CHASE` `CSC_MOM_FLIP` `CSC_MOM_MSEVN` `COM_DEAL_INTR` `COM_DLR_MISS` `AO_DEAL_T_SYNTH` `COM_DLR_COOK` `COM_ROB_DRIVEPREP` `CLB_SCUFF` `COM_CBO_CBINT` `ROB_DRIVE` `BIL_RED` `ROB_BOAT_J` `ROB_BANK` `CTI_SHOW_HATH` `AO_SHOW_L_EXP` `COM_SHOW_TRAILER` `BAN_SETUP` `BAN_RESCU` `CLB_STEAL` `BAN_EXPLO` `BAN_CARTE` `BAN_SAFE` `CLB_VIDEO` `CLB_TOWER` `FT_BAN_DISTR` `BAN_FINAL` `MNY_HOTEL` `SFH_TAXI` `MNY_CAR` `CSC_DIG_DATA` `MNY_PARTY` `AIR_TAIL` `CLB_HELI` `AIR_TRAIN` `CLB_PROMO` `AIR_BEACH` `AIR_BUS` `AIR_GANG` `AIR_SCOPE` `MNY_ESCRT` `CLB_EVI` `AIR_TRUCK` `MNY_KIDNP` `CLB_PARTY` `AIR_DRONE` `AIR_HACK` `AIR_RECRU` `AIR_CATER` `AIR_FINAL` `ROB_DEATH` `BIL_CONFR` `COA_HELIS` `BIL_BOSS` `BIL_PREG` `COA_DOG` `COA_SHIP` `BIL_PRECI` `BIL_PENT` `ANT_RECOV` `ANT_INTRO` `BIL_LAW` `CSC_TRH_CHART` `BIL_PENT_M_MENDEZ` `BIL_PENT_B_BRIAN` `MTL_CHECK_LOW_REL` `MTL_CHECK_HIGH_REL` `RecoverDropTipShackDonnieAlive` `RecoverDropTipShackDonnieDeadUnknown` `INT_CRED` `AIR_CATER_DHF` `AIR_CATER_DHP` `AIR_CATER_DHS` `AIR_FINAL_DATA_HACK_FAILED` `AIR_FINAL_DATA_HACK_PASSED` `ANT_CHASE_AUTOLAUNCH` `BIL_MOTEL_NON_VIOLENT` `BIL_MOTEL_VIOLENT` `BIL_PICK_DAY_TIME_START` `BIL_PICK_NIGHT_TIME_START` `FT_AMUCO_FIRST_INTERACTION` `FT_AMUCO_SECOND_INTERACTION` `FT_KMODSHP_FIRST` `FT_KMODSHP_SECOND` `INT_PRISO_TRIGGER_EARLY` `INT_PRISO_TRIGGER_LATE` `MNY_KIDNP_AUTO-LAUNCH` `ANT_INTRO_APARTMENT` `ANT_INTRO_STORAGE` `COM_SFH_FLTPK` `COM_UP_BBWOR` `ROB_BOAT_L_LUCIA` `UP_MLSPM` `UP_MLSPM_CONFRONT` `FIN_CONT` `ANT_GIVE` `FT_UP_MMRENT` `FT_UP_MMRENT_MANAGER_INITIAL` `FT_UP_MMRENT_MANAGER_CONFRONTED` `FT_UP_MMRENT_MANAGER_LATE_NO_COPS` `FT_UP_MMRENT_MANAGER_LATE_COPS` `BAN_PKBMB` `COM_KBOS_PLNDATE_PLANE_N_DINNER_DATE` `ROB_BOAT_J_JASON` `BIL_FINALE_M` `BIL_FINAL_B` `MNY_HOTEL_AUTOLAUNCH` 

(é o "Progresso/Registro" do mapa; os nomes de script são outros, minúsculos, ver tabela acima.)
Os content XML citam ~3300 arquivos (`platform:/levels/...`, `platform:/anim/...`, `platform:/data/...`): `platform:/` = `data.rpf` e afins.

### platform.ttpf (223 KB)
Magia `RDS5` + bloco `ETPF` em 0x100; a partir de 0x1100 é zlib de **texturas BC7** (não é dado de menu). TTPF = pacote de texturas
(o VODKA chama de `.ttpf textures`). Então `ttdb_ui.ttpf` (845 MB) provavelmente também é só textura de UI.

## 2b. Menu de pausa / abas do mapa

- No exe só existem os caminhos (RVA da string → quem usa):
  `platform:/data/ui/loose/uiConditionStore` 0x067821D6 → carregado em **0x05844340** (lea em 0x05844358, chama 0x01D08000);
  `.../helpDataset_core` 0x0678232A → 0x01D4951B; `.../feeds/uiFeedConditions` 0x0677BA57 → 0x05BDECD5.
  Outros: `main_colortable`, `map/data/{fog_data,fwuiAreaBlipStyle,gps,map_buildings,map_interiors_attr}`.
- Os arquivos em si **não estão** em common.rpf, script.rpf nem platform.ttpf. Estão em `platform:/data/ui/loose/` → quase certo **data.rpf**.
  Os itens do ESC (Mapa, Jogo, Loja, Ajuda, Estúdio de fotos, Configurações), abas (Jason e Lucia, Mapa, Registro, Progresso), dinheiro e
  painel esquerdo do mapa são condições nesse uiConditionStore + filmes Scaleform `rockstar.fwui.*` (que devem estar no data.rpf também).
  **Não deu para ver as condições ainda** — falta o arquivo.

## 3. Como sobrescrever

- VODKA **não tem** pasta de arquivos soltos para dados do jogo. O `mods/` (`LARP_MODS_DIR`) é só troca de shader.
- Mas o VODKA já tem o molde certo para UI: `crates/larp-game/src/prompts/hook.rs` troca o ponteiro **movie_address_builder**
  (RVA 0x062F3388) e serve um filme Scaleform reescrito da memória; e engancha `ApplicationDomain.getDefinition` (0x058F2B90) para trocar classes.
  Isso funciona depois que o jogo já leu/descompactou o arquivo — **não precisa abrir o TOC criptografado**.
- Plano (passos exatos):
  1. Pegar `data.rpf` (em partes, ver abaixo), extrair os zlib e achar o XML/binário do uiConditionStore (procurar textos como
     `PHOTO`, `STORE`, `GALLERY`, `HELP`, `fwui`).
  2. No nosso core: gancho na função 0x05844340 (ou na leitura que ela faz via 0x01D08000) para trocar o buffer do uiConditionStore
     por uma versão nossa (condições sempre falsas para Loja/Estúdio/Ajuda/Progresso, etc.). Mesmo jeito para uiFeedConditions/helpDataset.
  3. Se um item for decidido no próprio filme Scaleform: copiar o mecanismo do `prompts/hook.rs` (movie_address) para servir o filme do menu editado.
  4. Para os nomes de TODOS os scripts: em vez de quebrar a AES, ler o TOC **já aberto na memória** em tempo de execução (o objeto que
     0x00FC2240 monta guarda o TOC decifrado; dump de nomes pelo nosso core com `N` comando) — ou achar a chave pelo chamador da AES a partir de 0x01FB2600.

## 2c. uiConditionStore na memória (15/12, dumpui do jogo rodando + exe) — cliente v55u, `menu.rs`

- **dumpui**: 218 ocorrências, mas **zero** de `uiConditionStore` e `helpDataset` (o store guarda só hashes, não nomes).
  Achado o **arquivo uiFeedConditions carregado** (multisix-ui-0.bin/20.bin em +0x6E00): formato binário com nomes
  (`Item`, `key`, `QueueConditions`, `type`, `Conditions`, `Condition`, `Visib...`). Tipos de condição: **uiConditionAnd,
  uiConditionOr, uiConditionNot, uiConditionAI** (ex.: `CAIConditionPlayerIsFocusModeActive`), slots `UI_VISIBILITY_SLOT_*`.
  Nomes dos tipos são joaat sensível a maiúscula (uiConditionNot 0xD9871F07, And 0x64BAB889, Or 0x2DB6F7A5, AI 0x7A9366E5).
  Também carregados: `platform:/data/ui/loose/visibilityConditions`, `compassBarStateDataStore`.
- **Scaleform**: só 3 filmes reais de ~100 KB (um é `input_icons.gfx`, `generic_movie`), 8 de ~28 KB; os 16 "GFX" em
  0x202a3842e5c.. / 0x20379fb62ec.. espaçados 0x10 são falso positivo (tabela). Nomes vistos: blip.gfx, input_icons.gfx,
  scaleform.gfx, gfxfontlib.swf, font_lib_efigs.swf. **Nenhum filme do ESC/mapa** na memória nesse dump (o menu
  provavelmente estava fechado; carregado só quando abre). Repetir `dumpui` COM o ESC/mapa aberto.
- **Exe (medido)**: store = gerenciador de UI + 0x851C0; ponteiro no global **RVA 0x074FA5A8** (escrito em 0x05841E8F).
  Loader 0x05844340 → dados em store+0x28; **dados+0x08 = vetor de 16 bytes {u32 hash, u32, u64 ponteiro condição}**,
  **dados+0x10 = u16 contagem**; ponteiro pode ser nulo. 0x05844450 monta o mapa hash→índice em store+0x30 (grupos 0xD0,
  itens 12 bytes {hash, índice, u16 0}) só para condições com `vtable[+0x28]() != 0`.
- **NÃO medido**: quem avalia (lê o vetor), se aceita nulo, quais hashes são Loja/Ajuda/Estúdio/abas/dinheiro.
  Por isso não há esconder automático. Experimento (`menu_limpo = 1`): `N menuler` (lista tudo), `N menutroca a b`,
  `N menucopia a b d` (a..b usam a condição de d — busca por metades), `N menuvolta`. Confere 3 trechos do código antes.
