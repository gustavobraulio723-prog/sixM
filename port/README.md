# 6M em cima do VODKA

O 6M roda a versão de Xbox do GTA VI no PC usando o **VODKA** (https://github.com/skuza-oss/vodka),
de skuza-oss, licença **GPL-3.0-or-later**. O 6M é distribuído com o código aberto, sob a mesma licença,
e mantém o crédito ao VODKA.

Para ficar fácil acompanhar as atualizações do VODKA, o código dele **não é copiado** para cá.
Aqui ficam só:

- `VODKA_VERSION`: a versão do VODKA usada como base (uma tag do repositório deles).
- `patches/*.patch`: as nossas mudanças por cima dele, aplicadas em ordem.

O GitHub monta tudo sozinho (`.github/workflows/6m-port.yml`): baixa o VODKA na versão anotada, aplica os
patches, roda o script de release do próprio VODKA (`scripts/build-release.ps1`) e junta o multiplayer
(`multiplayer/bin`) na pasta `mods`. O resultado aparece em **Actions → 6M (VODKA + multiplayer) → Artifacts**.

## Mudanças (patches)

- `0001-6m-name-and-updates.patch`: nome e título da janela "6M"; o atualizador procura versões no
  repositório do 6M, nunca no do VODKA (uma versão do VODKA apagaria o 6M).
- `0002-6m-mod-overlay.patch`: a camada do 6M por cima do quadro (`crates/larp-gpu/src/modlayer.rs`): o cliente
  desenha numa memória compartilhada e o VODKA sobe só o pedaço que mudou e mistura no present. v140: troca
  tripla (versão 2, nunca lê imagem pela metade) e, na imagem única antiga, desenha a última imagem inteira em vez
  de nada quando a leitura pega uma escrita (era o pisca-pisca). Com uma tela do 6M com o foco
  (`mouselook.rs`, `idle_keepalive`): a cada 4 s o olhar recebe 1 contagem do mouse e, no tick seguinte, a
  volta (nada gira), como um mouse mexido de leve, para a câmera de "AFK" (idle) do jogo não começar.
- `0003-6m-face-photo.patch` (v159): UM quadro do jogo quando o cliente pede (fotos dos rostos da tela de personagem):
  o cliente escreve o pedido no bloco `V2_OFF + 1024` da memória da camada (recorte e tamanho); no present seguinte o
  VODKA lê o back buffer ANTES de desenhar a camada do 6M, converte (8 bits, 10 bits ou meia-precisão HDR) para RGBA8,
  reduz e escreve na área da imagem v1 (sem uso com a troca tripla). Nunca nos primeiros 600 presents, nada automático
  (sem os `frame-<n>.png` do `LARP_CAPTURE`).

O identificador do app continua `app.skuza.vodka` de propósito: é ele que decide a pasta dos saves e
das configurações, então quem já usa o VODKA não perde nada.

## Atualizar a base do VODKA

1. Trocar a tag em `VODKA_VERSION`.
2. Rodar o workflow. Se um patch não aplicar mais, refazer só aquele patch na versão nova.
