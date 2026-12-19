# multiSIX x servidor Kiwi (FasterMP): o que falta para ter tudo

Levantamento de 19/12/2026. Fontes:
- os 15 scripts de cliente que o servidor **KiwiRP** (`cried-bobby.tun.ply.gg:14684`) mandou para o jogo do Ian
  (o lado do servidor do Kiwi não vem para o jogador: as regras dele não são conhecidas, só deduzidas);
- o código aberto do **FasterMP** (antigo SixM), `github.com/traidy2222/FasterMP`, licença **GPL-3.0-or-later**;
- este repositório (`server-data/base-rp`, `multiplayer/crates/client/src/scripts.rs`, `docs/NATIVES.md`).

Regra: o código e a arte do Kiwi são dos donos do Kiwi (sem licença aberta). A gente **refaz** cada sistema do nosso
jeito, no visual `design/plus-a/`, sem copiar os scripts, fontes, mascote nem imagens deles.
Código do FasterMP pode ser reaproveitado **só se o multiSIX virar GPL** (decisão dos dois donos, ver "Decisões").

## Por que não dá para só "trazer" os scripts

O Kiwi roda em cima da API de scripts do FasterMP. Os scripts chamam ~150 funções da plataforma
(`car.unlock_keys`, `car.engine`, `phone.screen_list`, `map.icon`, `peds.place`, `wanted.set`, `ammo.fill`,
`skin.outfit`, `voice.radio_held`, `ui.page`...). A API de scripts do multiSIX hoje tem ~35
(`scripts.rs`: vida, combustível, armas, roupa, NPC, câmera, cena) e 40 nativas medidas (`docs/NATIVES.md`).
Então são duas frentes:

1. **Plataforma** (Rust, `multiplayer/`): dar aos scripts as funções do jogo que faltam.
2. **Base RP** (Lua, `server-data/base-rp/`): os sistemas de RP em cima delas.

## Sistema por sistema

Legenda: ✅ já tem no base-rp · 🟡 tem uma parte · ❌ não tem.
"Plataforma" = função do jogo que falta no multiSIX e onde ela existe no FasterMP (`mods/sixm/src/`).

| Sistema do Kiwi | base-rp hoje | Plataforma que falta | No FasterMP |
|---|---|---|---|
| Personagem, dinheiro, banco, inventário com peso | ✅ | — | — |
| Fome e sede (`kiwi_jauges`) | ✅ | — | — |
| Chat `/me` `/do` `/ooc`, sugestões de comando | ✅ / 🟡 sugestões | — | `chat_*.rs` |
| Admin (kick, ban, tp, dar item/dinheiro) | ✅ | painel na tela (F12) | `god.rs`, `noclip.rs`, `tp*.rs` |
| Roupas e aparência | 🟡 `rp-roupas` | conjuntos prontos, barbeiro, alfaiate | `outfit*.rs`, `barber.rs`, `tailor.rs` |
| Emotes / gestos | 🟡 `rp-emotes` | gestos com outro jogador (mão dada etc.) | `gestures.rs`, `gesture_*.rs` |
| **Chave de carro / trancar** (`kiwi_cles`) | ❌ | trava de chave do jogo, portas, motor | `car_keys.rs`, `car_doors.rs` (hashes do Kerosene, MIT) |
| **Roubo de carro / clonar chave** (`kiwi_vol`) | ❌ | achar carro perto, lugar do motorista | `car_keys.rs`, `seat.rs` |
| **Garagem, carro próprio, guincho (fourrière)** | ❌ (tabela existe) | criar carro do jogador, cor/tuning, apagar | `direct_car.rs`, `vehicle_*.rs`, `car_tune.rs` |
| Combustível e posto (`plein`, galão) | 🟡 plataforma tem `__comb_*` | — | — |
| Consertar carro (kit, oficina) | ❌ | `car.repair`, `car.health` | `damage/` |
| **Empregos com salário** (livreur, coursier, routier, bus, taxi, capitaine, éboueur...) | ❌ | carro de serviço, roupa de trabalho, marcadores no mapa | `script_markers.rs`, `map_icons.rs` |
| Pedidos entre jogadores (táxi, entrega, corrida com taxímetro) | ❌ | marcador/rota | `script_map.rs`, `world_markers.rs` |
| **Celular com apps** (contratos, anúncios, entregas) | ❌ | o celular do próprio jogo | `game_phone.rs`, `phone_held.rs` |
| **Casas** (comprar, vender, mercado, garagem da casa) | ❌ | pontos no mapa | `map_icons.rs` |
| Lojas / vendedores / entrega por celular | ❌ | NPC vendedor | `npcs.rs`, `peds.place` |
| Polícia: algemar, escoltar, desarmar, procurado | ❌ | algema/escolta, nível de procurado | `wanted.rs`, `ride.rs`, `held.rs` |
| Hospital: coma, reviver, taxa | 🟡 renasce sozinho | segurar vida, efeito de tela | `health.hold`, `screen_fx.rs` |
| Armas com munição contada (`weapons`, `stock`) | 🟡 plataforma tem armas | encher munição | `ammo.fill` em `resources.rs` |
| Ilegal: matador de aluguel, desmanche, lavagem | ❌ | área no mapa que fecha | `script_map.rs` |
| Marcar no mapa e chamar alguém (`waypoint`) | ❌ | ler/pôr o marcador do mapa | `map.waypoint` |
| Jogadores no mapa (`playerblips`) | ❌ | ícone por jogador | `playerblips.rs` |
| Voz por proximidade + rádio por canal | 🟡 voz existe | rádio por canal no script | `voice.rs`, `radio.rs` |
| Lista de jogadores com foto (`roster`) | ❌ | — (só tela) | — |
| Tela de entrada com notícias (`kiwi_rideau`) | 🟡 tela de carregamento | — (só tela) | — |
| 3 idiomas | ✅ en/pt/fr | — | — |

## Ordem de trabalho proposta

1. **Plataforma, bloco carro**: trava de chave, portas, motor, criar carro do jogador, consertar, achar carro perto.
   Destrava chave, roubo, garagem, oficina e todos os empregos com veículo.
2. **Base RP, bloco carro**: chaves (`rp-chaves`), garagem (`rp-garagem`), oficina, posto.
3. **Plataforma, bloco mapa**: marcadores, ícones, ler/pôr o marcador, jogadores no mapa.
4. **Base RP**: empregos com salário e pedidos, lojas, casas.
5. **Plataforma**: celular do jogo; **Base RP**: apps do celular, contratos, anúncios.
6. Polícia/hospital, ilegal, rádio, lista de jogadores, tela de entrada.

Cada bloco de plataforma precisa ser medido no jogo antes (regra do repositório: nada de nativa inventada).
Juntar testes no jogo por bloco, para abrir o jogo poucas vezes.

## Decisões dos donos (Ian e Reflexo) antes de começar

- **Licença**: usar código do FasterMP obriga o multiSIX inteiro a ser GPL-3.0 (código aberto, crédito ao FasterMP).
  Sem isso, cada função de plataforma é escrita do zero a partir das fontes MIT (Kerosene, gta6-runtime-hashes).
  O Ian já topou GPL; falta o Reflexo.
- **Mexer na plataforma**: o `COMECE-AQUI.md` diz para não mexer em `multiplayer/`, `online/`, `src/` sem combinar.
</content>
</invoke>
