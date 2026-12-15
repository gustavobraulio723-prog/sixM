# Loja de roupas (base-6m) — estado e o que falta medir

Arquivos: `server-data/base-6m/resources/[base]/base-6m/` → `roupas.lua` (regras puras: validar, preço,
distância, menu), `server/roupas.lua` (servidor), `client_roupas.lua` (cliente), bloco "Loja de roupas" no
`config.lua`. Teste: `online/tests/roupas_test.lua` + casos no `base6m_tests`.

## Funciona hoje (servidor real + clientes de teste, sem o jogo)
- `Config.lojasRoupa` (coordenadas; a 1ª a ~8 m do `Config.spawn`, lugar NÃO conferido no jogo).
- Cliente perto (raio) → aviso "Aperte [E]"; E (`roupas_e`, ou `/roupas`) → `base6m:roupas:abrir`.
- Servidor confere a distância pela posição do jogador (+`Config.roupaToleranciaServidor`) e manda
  `base6m:roupas:menu (i, roupaAtual)`. Menu: cima/baixo linha, esq/dir modelo (drawable), PgUp/PgDn cor
  (texture), Enter em "Comprar", Esc sai (servidor reaplica a roupa salva = desfaz a prévia).
- Compra: valida slot/limites/repetidos, cobra da carteira só as partes que mudaram, salva em `p.roupa`
  (`{versao=1, roupas={{slot,drawable,texture}}, acessorios={...}}` = listas clothes/props do
  `proto/appearance.rs`), manda `base6m:roupas:aplicar (src, roupa)` para todos.
- Ao nascer (`base6m:nasceu`): a roupa vai para todos e quem chega recebe a de quem já está online.

## DESCONHECIDO (desligado, `Config.roupaNatives` = nil)
| Peça | Situação |
|---|---|
| Blip no mapa | nenhuma native de criar blip achada (HANDOFF: "blips (no confirmed native at all)"). Em `cru.rs` só há `_SET_BLIP_TYPE_ENABLED`, `_CLEAR_BLIP` etc., nenhuma cria. |
| Aplicar roupa / acessório | o catálogo do VI NÃO tem SET_PED_COMPONENT_VARIATION / SET_PED_PROP_INDEX (`client/src/appearance.rs`). As roupas parecem ser "outfit collections". |
| Contar modelos/cores | GET_NUMBER_OF_PED_DRAWABLE_VARIATIONS não existe no catálogo; o menu usa `maxDrawable/maxTexture` do config. |
| Significado dos slots | os números do config seguem o GTA V só como chute. |
| Teclas/tela no jogo | usa a API de `docs/scripts-nui.md` (`SetUi`, `RegisterKeyMapping` E, `RegisterNuiCallback`) quando existe; senão `DrawText2D` + comandos `roupas_*` (cliente de teste). Não testado no jogo. |

## Receitas para medir
1. **Blip**: no catálogo VISE (`profiles/natives.1.0.2.1.json`) procurar natives `MAP::`/`HUD::` com "BLIP" no
   nome que devolvem int e recebem 3 floats (ou um vetor). Se não houver, achar no exe a string de um blip de
   loja (ex.: nome de ícone usado pelo minimapa) e seguir a xref até a função que monta o blip; conferir os
   argumentos lendo as células que o handler lê (como em `game::native`). Confirmar: chamar no console, ver o
   ícone no mapa, e `DOES_BLIP_EXIST` (já catalogada, bloqueada em `cru.rs`) devolver 1 com o id.
2. **Roupa**: seguir a receita do topo de `crates/client/src/appearance.rs` (ler `_GET_EQUIPPED_OUTFIT_FOR_PED`,
   `_RESOLVE_OUTFIT_COLLECTION_FROM_PED` + `_GET_ELEMENTS_OF_OUTFIT` no jogador enquanto troca de roupa no
   guarda-roupa do próprio jogo). Isso diz o que é um "item". Se não for slot/drawable/texture, mudar o modelo
   (versão 2 no proto, `Roupas.VERSAO` aqui) em vez de forçar.
3. **Contagem**: depois do passo 2, procurar natives que devolvem o tamanho de uma coleção/categoria e trocar
   `maxDrawable` por ela.
4. Pôr o valor medido em `Config.roupaNatives` só depois de chamado com sucesso no jogo e anotar no HANDOFF.

## Bonecos dos outros jogadores (`client/src/puppet.rs`)
Atualização (15/12, cliente v35): a roupa REAL do jogo já vai para os bonecos por outro caminho, sem a loja:
`aparencia_ler` + `aparencia_vestir` no `sixm.ini` (itens de roupa do próprio jogo = kit|estado em u64, evento
`6m:aparencia`, `server/aparencia.lua`). Ver HANDOFF "bonecos parecidos com o jogador". A loja continua com
`Config.roupaNatives` nil: o modelo slot/drawable/texture não existe neste jogo; trocar a loja para itens (kit, estado)
é o próximo passo dela.

Para a roupa aparecer no boneco: (a) o cliente Rust precisa repassar o evento `base6m:roupas:aplicar` (ou o
`Appearance` do protocolo) para o ped do boneco daquele id — hoje `puppet::set_appearance` só guarda o modelo
(u64) e está desligado; (b) a mesma native do passo 2 chamada no ped do boneco (ped criado por script, não o
jogador); (c) reaplicar quando o boneco é recriado (ele troca de ped quando o ped some). O cliente Lua já
guarda `roupaDe[serverId]` para isso.
