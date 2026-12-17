# Personagem freemode + nascer padrão — cliente v84f — NADA rodou no jogo

Meta do produto: baixou, abriu o multiSIX, entrou no servidor -> mundo branco, sem missão, sem save, um
personagem genérico onde o recurso base mandar; se o base não mandar nada, num ponto aleatório seguro do mapa.

## Personagem (`modelo.rs`, chave `modelo_jogador`)
- GTA VI 1.0.2.1 NÃO tem um "mp_m_freemode". Procurado: common.rpf (954 streams), script.rpf, platform.ttpf e o exe:
  zero nomes de ped (só veículos/props/missões). A VISE chega ao mesmo resultado no exe.
- Então "freemode" = ped humano genérico escolhido NO JOGO, da lista de modelos registrados. Medido no exe
  (capstone, ver `game::modelinfo`): `CModelInfo::GetByIndex` 0x04E929D0 (base 0x076D5C98, passo u32 0x076D5CA0,
  bitmap 0x076D5CC0), `GetMaxModelSlots` 0x026777A0 (0x076D5CA8), IS_MODEL_A_PED 0x020F31C0 (`[info+0x99]&7 == 6`),
  predicado de protagonista 0x00051B90 (`[info+0x60]` = hash u64).
- O cliente lê a lista (pela ReadProcessMemory: ponteiro ruim = falha, não crash), tira Jason/Lucia, embaralha por
  jogador e tenta até 16: IS_MODEL_VALID + IS_MODEL_A_PED -> REQUEST_MODEL/HAS_MODEL_LOADED -> cria o ped
  (`spawn::create`) -> IS_PED_HUMAN (bicho é escondido e pula) -> `_CHANGE_PLAYER_TO_PED` (se o jogo recusar, ex.: ped
  sem a flag "pode ser jogador", esconde e pula). Nenhum serviu = fica o personagem da história (log).
- `SET_PLAYER_MODEL` não serve. Conferido por nós no exe (v100m): stub 0x044FCDC0 -> 0x0451BDA0 só grava num anel de
  16 em 0x06D31698 (cauda 0x06D31818, contagem 0x06D31820); varredura RIP-relativa do .text: só 0x0451BDA0 e 0x0451D160
  tocam esses endereços, e os dois só ESCREVEM (ninguém lê/esvazia). Chamar não faz nada.
- v100m: com `thread_proprio = 1` o personagem roda no gancho do script REAL (o nosso thread não tem programa, por isso
  "nenhum script criou o ped"). O crash que fez o v94c desfazer isso era o PLAYER_ID do primeira.rs (larp+0x22D3143,
  corrigido no v99c), não a criação do ped.

## Nascer padrão (`freemode.rs`)
- Se em `spawn_espera` s (padrão 10) depois de o jogador existir o servidor não mandou `__lv:teleport` nem
  `__lv:respawn`, o cliente teleporta (mesma chamada medida do `__lv:teleport`) para um ponto aleatório.
- Pontos embutidos: posições do jogador A PÉ lidas da memória nos logs de teste (linhas `pos x=.. y=.. z=..` repetidas
  dezenas de vezes = parado no chão) + o `Config.spawn` do base-6m. Sem os z = 11.22 (altura do noclip).
- GET_GROUND_Z não é usado (células não medidas por nós).

## Chaves do DONO DO SERVIDOR (`__lv:config`; o `sixm.ini` do jogador não precisa de nada)
Já no `server-data/base-6m/server.json` (bloco `game`): `modelo_jogador = auto`, `spawn_padrao = 1`, `spawn_espera = 10`.
O personagem e o ponto padrão esperam o sinal `primeira::jogador_pronto()` (jogador com controle, tela livre); sem ele, 60 s.
```
modelo_jogador = auto        # auto|freemode (padrão com servidor) | historia (Jason/Lucia) | <nome> | 0x<hash64>
spawn_padrao = 1             # 1 = padrão com servidor; 0 = nunca teleporta sozinho
spawn_espera = 10            # segundos esperando o base mandar o ponto (1..120)
spawn_pontos = x,y,z,h; x,y,z,h   # troca a lista embutida (até 64)
```
- `modelo_jogador` vale na hora (também no `__lv:config`). `spawn_*` valem na próxima abertura (como as outras de partida).
- Evento em tempo real: `TriggerClientEvent('__lv:modelo', src, 'auto' | 'historia' | '0x<hash>')`.
- Aparência depois: o base pode usar `modelo_por_sexo`/`modelo_roupa_*` e `N vestir` como antes.

## Teste no jogo (uma abertura)
1. `sixm-core.bin` novo; servidor com o base-6m. Para testar o ponto padrão: tirar `Config.spawn` do base (ou o base não
   mandar teleporte).
2. Log: `freemode: personagem Auto, nascer padrao ligado`, `modelo: freemode: N modelos de ped registrados, M candidatos`,
   `modelo: freemode: tentando 0x...`, `modelo: _CHANGE_PLAYER_TO_PED devolveu true`, `modelo: freemode: jogador agora e 0x...`.
3. Depois de 10 s sem teleporte: `freemode: servidor nao mandou ponto ...; nascendo em ...` e `server teleport: moved to ...`.
4. Se `N modelos de ped registrados` = 0: a leitura falhou (mandar o log). Se todos recusarem: anotar os motivos do log.
5. Câmera/controles depois da troca: não medidos. Se ficar sem controle: `N modelo volta`.
