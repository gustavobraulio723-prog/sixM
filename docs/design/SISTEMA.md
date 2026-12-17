# Ouro — o design system do multiSIX

Tudo que o jogador vê do multiSIX (site, 6M-Setup, launcher 6M.exe, NUI do jogo, base RP) usa este sistema.

## Onde está
- `design/ouro/ouro.css` — tokens (variáveis CSS `--ou-*`) e componentes prontos (`.ou-btn`, `.ou-input`, `.ou-progress`, `.ou-toast`, `.ou-reveal`...).
- `design/ouro/fonts/` — fontes embutidas, todas com licença aberta (SIL OFL 1.1, licenças junto).
- `design/ouro/logo/` — logotipo em SVG (texto já convertido em curvas).
- Telas nativas (C++): as mesmas cores estão em `src/art.h` (`art::col`) e `src/setup/setup.cpp`.

**NUI (recurso do servidor):** a página só enxerga a pasta do próprio recurso. Copie `design/ouro/` para
`html/ouro/` do recurso e use `<link rel="stylesheet" href="ouro/ouro.css">` com `class="ou"` no `<body>`.

## Cor
Ouro é a cor principal; o fundo é preto quente (nunca azul/roxo). Vermelho não é cor de marca: só erro.

| papel | token | valor |
|---|---|---|
| fundo | `--ou-bg` / ink-950 | #0c0a08 |
| superfície | `--ou-surface` / ink-900 | #13110d |
| superfície elevada | ink-850 | #1a1712 |
| ouro principal | `--ou-accent` / gold-500 | #c39443 |
| ouro claro (texto/realce) | `--ou-accent-hi` / gold-300 | #e9c97f |
| ouro escuro | gold-600 / gold-700 | #9c7431 / #6b4f22 |
| texto | `--ou-text` bone | #f3ece0 |
| texto 2 | sand | #b9ae9b |
| texto 3 | dust | #7c7365 |
| ok / aviso / erro | ok, warn, bad | #8fb98a / #e3a447 / #e0644a |
| linha | `--ou-line` | ouro a 14% |

Regra: no máximo uma área cheia de ouro por tela (o botão principal). O resto é linha fina e texto.

## Tipografia
- **Display — Instrument Serif** (regular e itálico, OFL). Títulos grandes, com uma palavra em itálico ouro.
- **Label — Barlow Condensed** SemiBold/Bold (OFL). Rótulos em caixa alta com espaçamento 0.16em, números, botões.
- **Texto — Inter** Regular/SemiBold (OFL). Corpo e interface.
Escala: 12 · 14 · 16 · 20 · 28 · 44 · 72 · hero (clamp 64–168).

## Espaço e forma
Base 4: 4 · 8 · 12 · 16 · 24 · 32 · 48 · 64 · 96 · 144. Raio quase reto: 2 / 4 / 8.
Sombra só para profundidade. Proibido: brilho/neon, cantoneiras, glitch, ícones decorativos, degradê roxo.

## Movimento
- Curvas: entrada `cubic-bezier(.16,1,.3,1)`, troca `(.65,0,.35,1)`, saída `(.7,0,.84,0)`.
- Durações: 140 (hover) · 240 (estado) · 480 (painel) · 900 (entrada de tela). Cascata de 70 ms entre itens.
- Entradas: subir 14 px + aparecer; títulos sobem de dentro de uma máscara linha por linha.
- Barra de progresso: linha de 2 px que anda com suavização, nunca pula.
- `prefers-reduced-motion`: tudo vira instantâneo (já está no ouro.css). Nas telas nativas a animação é curta e sem loop.

## Logotipo (v2, opção A escolhida pelo Ian)
"multi" em cursiva de pincel branca + "SIX" em itálico pesado de **ouro metálico**, encaixado sobre o fim da cursiva
e descendo. Variante com a frase "MULTIPLAYER PERSONALIZADO PARA GTA VI" embaixo.

- Fontes (todas SIL OFL, Google Fonts): **Mr Dafoe** (cursiva), **Barlow Condensed ExtraBold Italic** (SIX),
  Barlow Condensed SemiBold (frase). Texto já convertido em curvas: o SVG não precisa das fontes.
- Ouro metálico: degradê de 7 paradas (#a8792a → #e8c47a → #fbeac0 brilho → #d6a54a → #9a6a22 → #c89740 → #e2b866)
  com um reflexo claro em cima. Nada de brilho neon. Sombra curta e escura só para separar da foto.
- Brilho animado: uma faixa de luz passa pelo ouro a cada 6,5 s (CSS dentro do SVG); some com `prefers-reduced-motion`.
- Arquivos: `design/ouro/logo/multisix-logo.svg` (A, com brilho), `multisix-logo-flat.svg` (A, parado),
  `design/ouro/logo/v2/` (A, B tudo ouro, C cursiva fina; com/sem frase; com/sem brilho) e `v2/previa-animada.html`.
  `res/logo.png` (launcher e instalador) sai do A parado. Ícone: `multisix-monograma.svg` → `res/app.ico`.
- Gerador: `python3 -I tools/logo/gen_logo2.py <pasta das fontes> <saída>` (v1, que não foi escolhida: `gen_logo.py`).
- Prévias: `docs/design/previews/logo-v2-opcoes.png`, v1 em `logo-opcoes.png`.
