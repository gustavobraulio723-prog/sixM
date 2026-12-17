# multiSIX plus-a (sistema visual aprovado)

Fonte única do visual "direção 1 plus A" usado no launcher (6M.exe) e para reaproveitar no jogo (NUI).

- `plus-a.css`: fontes (@font-face Archivo), cores/tokens (`--gold`, `--gold-lit`, `--metal`, `--ease`), componentes
  (botão ouro `.play`, `.ghost`, `.chip`, `kbd`, `.toggle`, `.slider`, `.keycap`, `.tile`, `.row`), grão e animações
  de entrada (`fadeUp`, `rise`, `wipe`, `sheen`, `slideIn`, `drift`, `capIn`, `grow`).
- `fonts/`, `img/` (fotos comprimidas, `*-wide.jpg` fundo e `*-tile.jpg` cartões), `logo/`.
- Palco fixo 1920x1080 escalado para caber (ver `res/launcher-ui/app.js`, função `fit`).

O release copia esta pasta para `6M-launcher/ui/plus-a/`.
