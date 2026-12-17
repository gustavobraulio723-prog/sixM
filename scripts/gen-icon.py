#!/usr/bin/env python3
# Ícone multiSIX (logo A: "multi" branco + "SIX" ouro) em quadrado compacto; 16/24/32 só o SIX (lê melhor pequeno).
import sys
from PIL import Image, ImageDraw
src = Image.open(sys.argv[1]).convert("RGBA"); W, H = src.size
px = src.load()
six = Image.new("RGBA", src.size); multi = Image.new("RGBA", src.size)
for y in range(H):
    for x in range(W):
        p = px[x, y]
        if p[3] == 0: continue
        (six if (p[0] - p[2] > 45 and x >= 270) else multi).putpixel((x, y), p)
six = six.crop(six.getbbox()); multi = multi.crop(multi.getbbox())
def bg(n):
    i = Image.new("RGBA", (n, n), (0, 0, 0, 0)); d = ImageDraw.Draw(i)
    d.rounded_rectangle([0, 0, n - 1, n - 1], radius=max(2, n // 6), fill=(12, 10, 8, 255))
    return i
def place(base, im, w, cx, cy):
    h = round(im.height * w / im.width); r = im.resize((w, h), Image.LANCZOS)
    base.alpha_composite(r, (round(cx - w / 2), round(cy - h / 2)))
def full(n):
    i = bg(n); s = n / 256
    place(i, six, round(196 * s), n * .53, n * .62)
    place(i, multi, round(210 * s), n * .47, n * .30)
    return i
def small(n):
    i = bg(n); place(i, six, round(n * .86), n / 2, n / 2); return i
sizes = [16, 24, 32, 48, 64, 128, 256]
imgs = [small(n) if n <= 32 else full(n) for n in sizes]
imgs[-1].save(sys.argv[2], format="ICO", sizes=[(n, n) for n in sizes], append_images=imgs[:-1])
if len(sys.argv) > 3:
    for n, im in zip(sizes, imgs):
        if n in (16, 32, 48, 256): im.save(f"{sys.argv[3]}/icone-{n}.png")
