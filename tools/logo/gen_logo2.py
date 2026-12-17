"""Logotipo multiSIX v2 (pedido do Ian, a partir da referência): "multi" em cursiva de pincel + "SIX" em itálico
pesado, em ouro metálico, encaixado por cima do fim da cursiva e descendo. Texto convertido em curvas.
Uso: python3 -I gen_logo2.py <pasta das fontes> <pasta de saída>
Fontes (SIL OFL): MrDafoe-Regular.ttf, GreatVibes-Regular.ttf, BarlowCondensed-ExtraBoldItalic.ttf,
BarlowCondensed-SemiBold.ttf (frase)."""
import sys, os
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.boundsPen import BoundsPen

src, out = sys.argv[1], sys.argv[2]
os.makedirs(out, exist_ok=True)

def run(fname, text, size, x, y, track=0.0):
    f = TTFont(os.path.join(src, fname))
    gs, cmap, upm = f.getGlyphSet(), f.getBestCmap(), f["head"].unitsPerEm
    kern = {}
    if "kern" in f:
        for t in f["kern"].kernTables: kern.update(t.kernTable)
    sc = size / upm
    pen, bp = SVGPathPen(gs), BoundsPen(gs)
    cx, prev = 0.0, None
    for ch in text:
        g = cmap[ord(ch)]
        if prev: cx += kern.get((prev, g), 0)
        m = (sc, 0, 0, -sc, x + cx * sc, y)
        gs[g].draw(TransformPen(pen, m)); gs[g].draw(TransformPen(bp, m))
        cx += gs[g].width + track * upm; prev = g
    return pen.getCommands(), bp.bounds

def capH(fname):
    f = TTFont(os.path.join(src, fname)); return f["OS/2"].sCapHeight / f["head"].unitsPerEm

def union(*bs): return (min(b[0] for b in bs), min(b[1] for b in bs), max(b[2] for b in bs), max(b[3] for b in bs))

# ouro de verdade: escuro quente -> brilho -> ouro fundo -> reflexo -> escuro (nada de amarelo chapado)
def defs(b, shine):
    x0, y0, x1, y1 = b
    h = y1 - y0
    d = f'''<linearGradient id="ouro" x1="0" y1="0" x2=".55" y2="1">
<stop offset="0" stop-color="#a8792a"/><stop offset=".22" stop-color="#e8c47a"/><stop offset=".36" stop-color="#fbeac0"/>
<stop offset=".5" stop-color="#d6a54a"/><stop offset=".68" stop-color="#9a6a22"/><stop offset=".84" stop-color="#c89740"/>
<stop offset="1" stop-color="#e2b866"/></linearGradient>
<linearGradient id="reflexo" gradientUnits="userSpaceOnUse" x1="0" y1="{y0:.0f}" x2="0" y2="{y1:.0f}">
<stop offset="0" stop-color="#fff6dc" stop-opacity=".55"/><stop offset=".42" stop-color="#fff6dc" stop-opacity=".08"/>
<stop offset=".5" stop-color="#3a2508" stop-opacity=".18"/><stop offset="1" stop-color="#3a2508" stop-opacity="0"/></linearGradient>
<linearGradient id="faixa" x1="0" y1="0" x2="1" y2="0">
<stop offset="0" stop-color="#fff8e6" stop-opacity="0"/><stop offset=".5" stop-color="#fff8e6" stop-opacity=".85"/>
<stop offset="1" stop-color="#fff8e6" stop-opacity="0"/></linearGradient>
<linearGradient id="branco" gradientUnits="userSpaceOnUse" x1="0" y1="{y0:.0f}" x2="0" y2="{y1:.0f}">
<stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#e9e2d4"/></linearGradient>
<filter id="sombra" x="-10%" y="-10%" width="120%" height="130%"><feDropShadow dx="0" dy="3" stdDeviation="4" flood-color="#000" flood-opacity=".45"/></filter>'''
    return d

def STYLE(dist):  # uma faixa de luz atravessa o ouro a cada 6,5 s; parada se o sistema pede menos movimento
    return ('<style>.brilho{transform:translateX(0);animation:passa 6.5s cubic-bezier(.65,0,.35,1) 1.2s infinite}'
            f'@keyframes passa{{0%{{transform:translateX(0)}}30%{{transform:translateX({dist:.0f}px)}}100%{{transform:translateX({dist:.0f}px)}}}}'
            '@media (prefers-reduced-motion:reduce){.brilho{animation:none;opacity:0}}</style>')

def build(script_font, white, tagline, shine, scale_six=0.50, over=0.80, drop=0.30, size=260):
    p1, b1 = run(script_font, "multi", size, 0, 0)
    six_cap = size * scale_six
    sf = "BarlowCondensed-ExtraBoldItalic.ttf"
    six_px = six_cap / capH(sf)
    x = b1[0] + (b1[2] - b1[0]) * over
    base = six_cap * drop
    p2, b2 = run(sf, "SIX", six_px, x, base, 0.02)
    parts = [b1, b2]
    p3 = None
    if tagline:
        tf = "BarlowCondensed-SemiBold.ttf"
        tsize = size * 0.16
        p3, b3 = run(tf, "MULTIPLAYER PERSONALIZADO PARA GTA VI", tsize, 0, 0, 0.16)
        cx = (min(b1[0], b2[0]) + max(b1[2], b2[2])) / 2
        w3 = b3[2] - b3[0]
        ty = b2[3] + size * 0.30
        p3, b3 = run(tf, "MULTIPLAYER PERSONALIZADO PARA GTA VI", tsize, cx - w3 / 2, ty, 0.16)
        parts.append(b3)
    b = union(*parts)
    pad = size * 0.14
    vb = (b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad)
    w, h = vb[2] - vb[0], vb[3] - vb[1]
    gold = "url(#ouro)"
    multi_fill = "url(#branco)" if white else gold
    s = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb[0]:.1f} {vb[1]:.1f} {w:.1f} {h:.1f}" width="{w:.0f}" height="{h:.0f}">',
         '<title>multiSIX</title>', STYLE(w * 1.5) if shine else "", f"<defs>{defs(b, shine)}",
         f'<clipPath id="ouroforma">{"" if white else f"<path d=\"{p1}\"/>"}<path d="{p2}"/></clipPath></defs>',
         f'<g filter="url(#sombra)">',
         f'<path d="{p1}" fill="{multi_fill}"/>',
         f'<path d="{p2}" fill="{gold}"/>',
         '</g>',
         # reflexo especular de cima, só sobre o ouro
         f'<g clip-path="url(#ouroforma)"><rect x="{vb[0]:.0f}" y="{vb[1]:.0f}" width="{w:.0f}" height="{h:.0f}" fill="url(#reflexo)"/>']
    if shine:
        bw = w * 0.22
        s.append(f'<g class="brilho"><rect x="{vb[0] - bw * 1.6:.0f}" y="{vb[1]:.0f}" width="{bw:.0f}" height="{h:.0f}" '
                 f'fill="url(#faixa)" transform="skewX(-20)" style="mix-blend-mode:screen"/></g>')
    s.append('</g>')
    if p3:
        s.append(f'<path d="{p3}" fill="{"#f3ece0" if white else "url(#ouro)"}" opacity=".92"/>')
    s.append('</svg>')
    return "".join(s)

V = {
    "v2-branco-ouro": dict(script_font="MrDafoe-Regular.ttf", white=True),
    "v2-tudo-ouro": dict(script_font="MrDafoe-Regular.ttf", white=False),
    "v2-fina-branco-ouro": dict(script_font="GreatVibes-Regular.ttf", white=True, scale_six=0.46, over=0.82),
}
for name, kw in V.items():
    for tag in (False, True):
        for shine in (False, True):
            fn = f"{out}/{name}{'-frase' if tag else ''}{'-brilho' if shine else ''}.svg"
            open(fn, "w").write(build(tagline=tag, shine=shine, **kw))
print("ok")
