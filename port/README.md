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

O identificador do app continua `app.skuza.vodka` de propósito: é ele que decide a pasta dos saves e
das configurações, então quem já usa o VODKA não perde nada.

## Atualizar a base do VODKA

1. Trocar a tag em `VODKA_VERSION`.
2. Rodar o workflow. Se um patch não aplicar mais, refazer só aquele patch na versão nova.
