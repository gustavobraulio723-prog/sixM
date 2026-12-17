"""Gera o logotipo do multiSIX em SVG com o texto convertido em curvas (não precisa da fonte depois).
Uso: python3 -I gen_logo.py <pasta das fontes> <pasta de saída>
Fontes (todas SIL OFL, Google Fonts): PinyonScript-Regular.ttf, GreatVibes-Regular.ttf, Allura-Regular.ttf,
BodoniModa[opsz,wght].ttf (salva como Bodoni.ttf), BarlowCondensed-Bold.ttf, InstrumentSerif-Regular.ttf."""
import sys, os
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.boundsPen import BoundsPen
from fontTools.varLib import instancer

src, out = sys.argv[1], sys.argv[2]
os.makedirs(out, exist_ok=True)

def font(name, **axes):
    f = TTFont(os.path.join(src, name))
    if axes:
        f = instancer.instantiateVariableFont(f, axes)
    return f

def kern(f):
    pairs = {}
    if "kern" in f:
        for t in f["kern"].kernTables:
            pairs.update(t.kernTable)
    return pairs

def run(f, text, size, x, y, track=0.0):
    """Desenha `text` com a linha de base em (x, y), altura em px = size (em). Devolve (path, bounds, avanço)."""
    gs, cmap, upm = f.getGlyphSet(), f.getBestCmap(), f["head"].unitsPerEm
    k, sc = kern(f), size / upm
    pen, bp = SVGPathPen(gs), BoundsPen(gs)
    cx, prev = 0.0, None
    for ch in text:
        g = cmap[ord(ch)]
        if prev: cx += k.get((prev, g), 0)
        m = (sc, 0, 0, -sc, x + cx * sc, y)
        gs[g].draw(TransformPen(pen, m)); gs[g].draw(TransformPen(bp, m))
        cx += gs[g].width + track * upm; prev = g
    return pen.getCommands(), bp.bounds, (cx - track * upm) * sc

def capheight(f):
    os2 = f["OS/2"]
    return getattr(os2, "sCapHeight", 0) or f["head"].unitsPerEm * 0.7

GRAD = ('<linearGradient id="ouro" gradientUnits="userSpaceOnUse" x1="{gx0}" y1="{gy0}" x2="{gx1}" y2="{gy1}">'
        '<stop offset="0" stop-color="#9c7431"/><stop offset=".42" stop-color="#e9c97f"/>'
        '<stop offset=".7" stop-color="#d9ae5a"/><stop offset="1" stop-color="#b08338"/></linearGradient>')

def svg(paths, bounds, pad, fill, bg=None, sw=0):
    x0, y0, x1, y1 = bounds
    x0, y0, x1, y1 = x0 - pad, y0 - pad, x1 + pad, y1 + pad
    w, h = x1 - x0, y1 - y0
    g = GRAD.format(gx0=f"{x0:.0f}", gy0=f"{y0:.0f}", gx1=f"{x1:.0f}", gy1=f"{y1 + h * 0.4:.0f}")
    defs = f"<defs>{g}</defs>" if fill == "url(#ouro)" else ""
    back = f'<rect x="{x0:.1f}" y="{y0:.1f}" width="{w:.1f}" height="{h:.1f}" fill="{bg}"/>' if bg else ""
    body = "".join(f'<path d="{p}"/>' for p in paths)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{x0:.1f} {y0:.1f} {w:.1f} {h:.1f}" width="{w:.0f}" height="{h:.0f}">'
            f'<title>multiSIX</title>{defs}{back}<g fill="{fill}" stroke="{fill}" stroke-width="{sw}" stroke-linejoin="round">{body}</g></svg>')

def union(*bs):
    return (min(b[0] for b in bs), min(b[1] for b in bs), max(b[2] for b in bs), max(b[3] for b in bs))

OPTIONS = {
    # nome: (fonte cursiva, fonte das maiúsculas, eixos, tracking das maiúsculas, escala SIX, descida, espaço)
    "a-pinyon-bodoni": ("PinyonScript-Regular.ttf", "Bodoni.ttf", {"wght": 600, "opsz": 96}, 0.16, 0.26, 0.30, -0.02),
    "b-greatvibes-barlow": ("GreatVibes-Regular.ttf", "BarlowCondensed-Bold.ttf", {}, 0.22, 0.27, 0.30, -0.01),
    "c-allura-instrument": ("Allura-Regular.ttf", "InstrumentSerif-Regular.ttf", {}, 0.26, 0.30, 0.30, -0.02),
}

def lockup(name, opt, fill, bg=None):
    sf, cf, axes, track, six_scale, drop, gap = opt
    script, caps = font(sf), font(cf, **axes)
    S = 200.0
    p1, b1, adv = run(script, "multi", S, 0, 0)
    six_px = S * six_scale / (capheight(caps) / caps["head"].unitsPerEm)  # altura de maiúscula = six_scale * S
    capH = S * six_scale
    # SIX à direita do fim do "multi", descendo: o topo fica perto da linha de base da cursiva
    x = b1[2] + S * gap  # gap negativo encaixa o SIX sob a saída do "i"
    base = capH * (1 - drop)  # o SIX pendura: só `drop` da altura fica acima da linha de base da cursiva
    p2, b2, _ = run(caps, "SIX", six_px, x, base, track)
    return svg([p1, p2], union(b1, b2), S * 0.12, fill, bg)

def monogram(opt, fill, bg):
    sf = opt[0]
    script = font(sf)
    p, b, _ = run(script, "m", 200, 0, 0)
    cx, cy = (b[0] + b[2]) / 2, (b[1] + b[3]) / 2
    side = max(b[2] - b[0], b[3] - b[1]) * 1.12
    box = (cx - side / 2, cy - side / 2, cx + side / 2, cy + side / 2)
    return svg([p], box, 0, fill, bg, sw=5)

for name, opt in OPTIONS.items():
    open(f"{out}/{name}.svg", "w").write(lockup(name, opt, "url(#ouro)"))
best = OPTIONS[sys.argv[3] if len(sys.argv) > 3 else "b-greatvibes-barlow"]
COMPACT = best[:4] + (0.34, 0.45, best[6])  # SIX maior para ler pequeno
open(f"{out}/multisix-logo.svg", "w").write(lockup("best", best, "url(#ouro)"))
open(f"{out}/multisix-logo-flat.svg", "w").write(lockup("best", best, "#d9ae5a"))
open(f"{out}/multisix-logo-compact.svg", "w").write(lockup("best", COMPACT, "#d9ae5a"))
open(f"{out}/multisix-monograma.svg", "w").write(monogram(best, "url(#ouro)", "#0c0a08"))
print("ok")
