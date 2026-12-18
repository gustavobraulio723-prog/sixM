#!/usr/bin/env python3
"""multiSIX image pipeline: source artwork -> gold-graded, cropped, optimized AVIF/WebP/JPEG for the site.

Usage:
  python3 site-src/tools/process_images.py <source-folder>            # process every slot in site-src/images.json
  python3 site-src/tools/process_images.py <source-folder> --preview  # also write contact previews to /tmp

Config: site-src/images.json  (one entry per slot: id, src, optional portrait src, aspect, focal point, widths, alt).
Look:   site-src/tools/gold_look.json  (measured from the original multiSIX "plus-a" photos):
        - lut: luminance (0..255) -> mean RGB of the original graded photos  => the gold gradient map
        - lum_quantiles: luminance distribution of the originals              => tone curve target
The recipe (in images.json "look"): tone = mix(original luminance, luminance matched to the originals, tone_match);
then colour = gradient map(tone) mixed with the original colour by chroma_keep; then contrast/vignette.
Output: design/ouro/img/<id>[-p]-<width>.<hash>.{avif,webp}, a JPEG fallback, and design/ouro/img/manifest.json
(read by site-src/build_site.py). Old files of a slot are removed. Source JPGs are never copied into the repo.
"""
import hashlib
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

ROOT = Path(__file__).resolve().parents[2]
CFG = ROOT / "site-src" / "images.json"
LOOK = ROOT / "site-src" / "tools" / "gold_look.json"
OUT = ROOT / "design" / "ouro" / "img"


def load_look():
    j = json.loads(LOOK.read_text())
    return np.array(j["lut"], dtype=np.float64), np.array(j["lum_quantiles"], dtype=np.float64)


def grade(im, look, recipe):
    """Apply the multiSIX gold look to a PIL RGB image."""
    lut, q_ref = look
    a = np.asarray(im.convert("RGB"), dtype=np.float64)
    L = 0.2126 * a[..., 0] + 0.7152 * a[..., 1] + 0.0722 * a[..., 2]
    # tone: histogram-match luminance to the original photos, mixed with the source tone
    q_src = np.percentile(L, np.linspace(0, 100, 101))
    matched = np.interp(L, q_src + np.arange(101) * 1e-6, q_ref)
    t = recipe.get("tone_match", 0.6)
    L2 = (1 - t) * L + t * matched
    L2 = np.clip((L2 - 128) * recipe.get("contrast", 1.0) + 128 + recipe.get("lift", 0), 0, 255)
    # colour: gradient map through the measured gold LUT, keep a little original colour
    li = np.clip(L2, 0, 255)
    lo = np.floor(li).astype(int)
    hi = np.minimum(lo + 1, 255)
    f = (li - lo)[..., None]
    mapped = lut[lo] * (1 - f) + lut[hi] * f
    k = recipe.get("chroma_keep", 0.12)
    if k:
        # original colour re-lit to the new luminance
        scale = (L2 / np.maximum(L, 1))[..., None]
        orig = np.clip(a * scale, 0, 255)
        mapped = (1 - k) * mapped + k * orig
    out = Image.fromarray(np.clip(mapped, 0, 255).astype(np.uint8))
    v = recipe.get("vignette", 0)
    if v:
        w, h = out.size
        yy, xx = np.mgrid[0:h, 0:w]
        d = np.sqrt(((xx - w / 2) / (w / 2)) ** 2 + ((yy - h / 2) / (h / 2)) ** 2) / np.sqrt(2)
        m = 1 - v * np.clip(d, 0, 1) ** 2
        out = Image.fromarray(np.clip(np.asarray(out, dtype=np.float64) * m[..., None], 0, 255).astype(np.uint8))
    return out


def crop_to(im, aspect, focal, pre=None):
    """pre: optional {"rotate": deg, "box": [x0,y0,x1,y1] in 0..1} (straighten/cut a postcard). Then crop to aspect around focal."""
    if pre:
        if pre.get("rotate"):
            im = im.rotate(pre["rotate"], resample=Image.BICUBIC, expand=False)
        if pre.get("box"):
            W, H = im.size
            x0, y0, x1, y1 = pre["box"]
            im = im.crop((round(x0 * W), round(y0 * H), round(x1 * W), round(y1 * H)))
    W, H = im.size
    aw, ah = aspect
    if W / H > aw / ah:  # too wide
        nw = round(H * aw / ah)
        x = min(max(round(focal[0] * W - nw / 2), 0), W - nw)
        return im.crop((x, 0, x + nw, H))
    nh = round(W * ah / aw)
    y = min(max(round(focal[1] * H - nh / 2), 0), H - nh)
    return im.crop((0, y, W, y + nh))


def save_set(base, im, widths, aspect, q):
    files = {"avif": [], "webp": []}
    for w in widths:
        if w > im.width:
            continue
        h = round(w * aspect[1] / aspect[0])
        r = im.resize((w, h), Image.LANCZOS)
        if w <= 1024:
            r = r.filter(ImageFilter.UnsharpMask(radius=0.6, percent=40, threshold=2))
        for fmt, kw in (("avif", {"quality": q["avif"], "speed": 6}), ("webp", {"quality": q["webp"], "method": 6})):
            tmp = OUT / f".tmp.{fmt}"
            r.save(tmp, fmt.upper(), **kw)
            hsh = hashlib.sha1(tmp.read_bytes()).hexdigest()[:8]
            name = f"{base}-{w}.{hsh}.{fmt}"
            tmp.rename(OUT / name)
            files[fmt].append([name, w])
    # jpeg fallback at a middle width
    fw = min([w for w in widths if w <= im.width] or [im.width], key=lambda x: abs(x - 1024))
    r = im.resize((fw, round(fw * aspect[1] / aspect[0])), Image.LANCZOS)
    tmp = OUT / ".tmp.jpg"
    r.save(tmp, "JPEG", quality=q["jpg"], optimize=True, progressive=True)
    hsh = hashlib.sha1(tmp.read_bytes()).hexdigest()[:8]
    name = f"{base}-{fw}.{hsh}.jpg"
    tmp.rename(OUT / name)
    files["jpg"] = name
    files["size"] = [fw, round(fw * aspect[1] / aspect[0])]
    return files


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    src = Path(sys.argv[1])
    preview = "--preview" in sys.argv
    cfg = json.loads(CFG.read_text())
    look = load_look()
    OUT.mkdir(parents=True, exist_ok=True)
    only = [a for a in sys.argv[2:] if not a.startswith("--")]
    manifest_path = OUT / "manifest.json"
    manifest = json.loads(manifest_path.read_text()) if manifest_path.exists() else {}
    manifest["credit"] = cfg.get("credit", "")
    manifest.setdefault("slots", {})
    q = cfg.get("quality", {"avif": 52, "webp": 74, "jpg": 78})
    for s in cfg["slots"]:
        if only and s["id"] not in only:
            continue
        recipe = {**cfg["look"], **s.get("look", {})}
        for old in OUT.glob(f"{s['id']}-*"):
            old.unlink()
        for old in OUT.glob(f"{s['id']}-p-*"):
            old.unlink()
        entry = {"alt": s.get("alt", "")}
        asp = s["aspect"]
        im = Image.open(src / s["src"]).convert("RGB")
        im = crop_to(im, asp, s.get("focal", [0.5, 0.5]), s.get("pre"))
        im = grade(im, look, recipe)
        entry["main"] = save_set(s["id"], im, s.get("widths", [640, 1024, 1600, 2048]), asp, q)
        entry["main"]["aspect"] = asp
        if preview:
            im.resize((640, round(640 * asp[1] / asp[0]))).save(f"/tmp/prev-{s['id']}.jpg", quality=80)
        if s.get("portrait"):
            p = s["portrait"]
            pa = p.get("aspect", [9, 16])
            pim = Image.open(src / p["src"]).convert("RGB")
            pim = crop_to(pim, pa, p.get("focal", [0.5, 0.5]), p.get("pre"))
            pim = grade(pim, look, {**recipe, **p.get("look", {})})
            entry["portrait"] = save_set(s["id"] + "-p", pim, p.get("widths", [480, 720, 1080]), pa, q)
            entry["portrait"]["aspect"] = pa
            entry["portrait"]["media"] = p.get("media", "(max-width: 700px) and (orientation: portrait)")
            if preview:
                pim.resize((300, round(300 * pa[1] / pa[0]))).save(f"/tmp/prev-{s['id']}-p.jpg", quality=80)
        manifest["slots"][s["id"]] = entry
        print("ok", s["id"])
    manifest_path.write_text(json.dumps(manifest, indent=1))
    total = sum(f.stat().st_size for f in OUT.iterdir() if f.is_file())
    print(f"{OUT}: {len(list(OUT.iterdir()))} files, {total // 1024} KB")


if __name__ == "__main__":
    main()
