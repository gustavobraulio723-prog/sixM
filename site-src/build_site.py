#!/usr/bin/env python3
"""Builds the static multisix.net pages into site/.

  site-src/landing.html  -> site/index.html   (logo paths injected from design/plus-a/logo/multisix-logo.svg)
  site-src/docs/*.md     -> site/docs/<slug>.html + site/assets/docs-search.json
  site-src/404.html      -> site/404.html
  site-src/assets/**     -> site/assets/b/<name>.<hash>.<ext>  (minified with esbuild, cached forever by vercel.json)
  design/ouro/img/manifest.json (from site-src/tools/process_images.py) -> <picture> tags for {{IMG:slot|class|sizes|loading}}

Run from anywhere:  python3 site-src/build_site.py   (ESBUILD=/path/to/esbuild if it is not at the default path)
Needs: python-markdown, pygments, esbuild.  Vercel only copies site/ (see vercel.json); it does not run this script,
so commit the generated files.
"""
import hashlib
import html
import json
import os
import re
import shutil
import subprocess
from pathlib import Path

import markdown

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "site-src"
SITE = ROOT / "site"

NAV = [
    ("Introduction", [("index", "What is multiSIX"), ("coming-from-fivem", "Coming from FiveM")]),
    ("Players", [("getting-started", "Getting started"), ("launcher", "The launcher"), ("voice-chat", "Voice chat"),
                 ("troubleshooting", "Troubleshooting")]),
    ("Server owners", [("server-setup", "Server setup"), ("server-json", "server.json reference"),
                       ("server-cfg", "server.cfg (FiveM style)"), ("administration", "Administration"),
                       ("loading-screens", "Loading screens"), ("example-servers", "Example servers")]),
    ("Scripting", [("scripting", "Your first resource"), ("resources", "Resources & manifest"), ("events", "Events"),
                   ("nui", "NUI (HTML pages)"), ("in-game-ui", "SetUi screens"),
                   ("maps-and-streaming", "Maps & streamed files"), ("state-and-storage", "State, storage & buckets"),
                   ("localization", "Languages in resources")]),
    ("Reference", [("server-functions", "Server functions"), ("client-functions", "Client functions"),
                   ("event-reference", "Built-in events")]),
    ("Project", [("faq", "FAQ"), ("contributing", "Contributing")]),
]
ORDER = [s for _, items in NAV for s, _ in items]
TITLES = {s: t for _, items in NAV for s, t in items}
GROUP_OF = {s: g for g, items in NAV for s, _ in items}


ASSETS = SRC / "assets"
BUILT = SITE / "assets" / "b"          # hashed, minified, cached forever (see vercel.json headers)
IMG_MANIFEST = ROOT / "design" / "ouro" / "img" / "manifest.json"
ESBUILD = os.environ.get("ESBUILD", "/home/claude/sitework/eb/node_modules/.bin/esbuild")
URL = {}                                   # logical name -> /assets/b/<name>.<hash>.<ext>


def emit(logical, data, ext):
    """Write bytes to assets/b with a content hash in the name and remember the URL."""
    if isinstance(data, str):
        data = data.encode()
    h = hashlib.sha1(data).hexdigest()[:10]
    stem = Path(logical).stem
    name = f"{stem}.{h}.{ext}"
    (BUILT / name).write_bytes(data)
    URL[logical] = f"/assets/b/{name}"
    return URL[logical]


def minify(text, loader):
    if not Path(ESBUILD).exists():
        raise SystemExit("esbuild not found: set ESBUILD=/path/to/esbuild (npm i esbuild)")
    r = subprocess.run([ESBUILD, "--minify", f"--loader={loader}", "--target=es2018,chrome80,safari13,firefox78",
                        "--legal-comments=none"], input=text.encode(), capture_output=True, check=True)
    return r.stdout.decode()


def build_assets():
    if BUILT.exists():
        shutil.rmtree(BUILT)
    BUILT.mkdir(parents=True)
    for f in sorted((ASSETS / "fonts").glob("*.woff2")):
        emit(f"fonts/{f.name}", f.read_bytes(), "woff2")
    shutil.copy(ASSETS / "fonts" / "OFL-archivo.txt", BUILT / "OFL-archivo.txt")
    for css in ("site.css", "docs.css"):
        t = (ASSETS / "css" / css).read_text()
        t = re.sub(r"url\(\.\./fonts/([^)]+)\)", lambda m: f"url({URL['fonts/' + m.group(1)]})", t)
        emit(f"css/{css}", minify(t, "css"), "css")
    emit("js/emblem.js", (ASSETS / "js" / "emblem.bundle.js").read_bytes(), "js")
    landing = (ASSETS / "js" / "landing.js").read_text().replace("/assets/js/emblem.js", URL["js/emblem.js"])
    vendor = "\n".join((ASSETS / "vendor" / v).read_text() for v in ("gsap.min.js", "ScrollTrigger.min.js", "lenis.min.js"))
    emit("js/landing.js", "/*! GSAP + ScrollTrigger (GreenSock standard license), Lenis (MIT) */\n" + vendor + "\n" + minify(landing, "js"), "js")
    search = (SITE / "assets" / "docs-search.json")
    emit("docs-search.json", search.read_bytes(), "json")
    search.unlink()
    docs = (ASSETS / "js" / "docs.js").read_text().replace("/assets/docs-search.json", URL["docs-search.json"])
    emit("js/docs.js", minify(docs, "js"), "js")


def images():
    return json.loads(IMG_MANIFEST.read_text()) if IMG_MANIFEST.exists() else {"slots": {}, "credit": ""}


def picture(slot, cls="", sizes="100vw", loading="lazy"):
    m = images()["slots"][slot]
    base = "/design/ouro/img/"
    def srcset(lst):
        return ", ".join(f"{base}{n} {w}w" for n, w in lst)
    out = ["<picture>"]
    if "portrait" in m:
        p = m["portrait"]
        out.append(f'<source media="{p["media"]}" type="image/avif" srcset="{srcset(p["avif"])}" sizes="100vw">')
        out.append(f'<source media="{p["media"]}" type="image/webp" srcset="{srcset(p["webp"])}" sizes="100vw">')
    mm = m["main"]
    out.append(f'<source type="image/avif" srcset="{srcset(mm["avif"])}" sizes="{sizes}">')
    out.append(f'<source type="image/webp" srcset="{srcset(mm["webp"])}" sizes="{sizes}">')
    w, h = mm["size"]
    c = f' class="{cls}"' if cls else ""
    out.append(f'<img{c} src="{base}{mm["jpg"]}" width="{w}" height="{h}" alt="{html.escape(m["alt"])}" loading="{loading}" decoding="async">')
    out.append("</picture>")
    return "".join(out)


def fill(t):
    """Replace {{ASSET:x}}, {{IMG:slot|class|sizes|loading}}, {{IMGURL:slot}} and {{CREDIT}}."""
    t = re.sub(r"\{\{ASSET:([^}]+)\}\}", lambda m: URL[m.group(1)], t)
    t = re.sub(r"\{\{IMG:([^}]+)\}\}", lambda m: picture(*m.group(1).split("|")), t)
    t = re.sub(r"\{\{IMGURL:([^}]+)\}\}", lambda m: "https://multisix.net/design/ouro/img/" + images()["slots"][m.group(1)]["main"]["jpg"], t)
    return t.replace("{{CREDIT}}", html.escape(images().get("credit", "")))


def href(slug):
    return "/docs" if slug == "index" else f"/docs/{slug}"


def logo_paths():
    s = (ROOT / "design/plus-a/logo/multisix-logo.svg").read_text()
    multi = re.search(r'<path d="([^"]+)" fill="url\(#branco\)"', s).group(1)
    six = re.search(r'<path d="([^"]+)" fill="url\(#ouro\)"', s).group(1)
    return multi, six


def build_landing():
    multi, six = logo_paths()
    t = (SRC / "landing.html").read_text()
    t = fill(t.replace("{{MULTI_D}}", multi).replace("{{SIX_D}}", six))
    assert "{{" not in t
    (SITE / "index.html").write_text(t)


def slugify(value, sep):
    value = re.sub(r"<[^>]+>", "", value)
    value = re.sub(r"[^\w\s.-]", "", value).strip().lower()
    value = value.replace(".", "-")
    return re.sub(r"[\s_]+", sep, value).strip("-")


def render_md(text):
    md = markdown.Markdown(extensions=[
        "tables", "fenced_code", "admonition", "attr_list", "def_list", "sane_lists",
        "codehilite", "toc"],
        extension_configs={
            "codehilite": {"css_class": "hl", "guess_lang": False},
            "toc": {"slugify": slugify, "toc_depth": "2-3", "permalink": False},
    })
    body = md.convert(text)
    return body, md.toc_tokens


def parse_front(text):
    meta = {}
    if text.startswith("---\n"):
        head, text = text[4:].split("\n---\n", 1)
        for line in head.splitlines():
            if ":" in line:
                k, v = line.split(":", 1)
                meta[k.strip()] = v.strip()
    return meta, text


def sidebar(current):
    out = []
    for group, items in NAV:
        out.append(f'<div class="sb-group"><p class="sb-title">{html.escape(group)}</p><ul>')
        for slug, title in items:
            cur = ' aria-current="page"' if slug == current else ""
            out.append(f'<li><a href="{href(slug)}"{cur}>{html.escape(title)}</a></li>')
        out.append("</ul></div>")
    return "\n".join(out)


def toc_html(tokens):
    items = []
    for t in tokens:  # level 2 (h1 is the page title)
        if t["level"] == 1:
            tokens2 = t["children"]
        else:
            tokens2 = [t]
        for h in tokens2:
            items.append(f'<li><a href="#{h["id"]}">{h["name"]}</a></li>')
            for c in h.get("children", []):
                items.append(f'<li class="l3"><a href="#{c["id"]}">{c["name"]}</a></li>')
    if not items:
        return ""
    return '<p class="toc-title">On this page</p><ul>' + "".join(items) + "</ul>"


def plain(body):
    t = re.sub(r"<pre.*?</pre>", " ", body, flags=re.S)
    t = re.sub(r"<[^>]+>", " ", t)
    return re.sub(r"\s+", " ", html.unescape(t)).strip()


def build_docs(prepass=False):
    tpl = (SRC / "docs-template.html").read_text()
    out_dir = SITE / "docs"
    out_dir.mkdir(parents=True, exist_ok=True)
    if not prepass:
        for old in out_dir.glob("*.html"):
            old.unlink()
    search = []
    for i, slug in enumerate(ORDER):
        src = SRC / "docs" / f"{slug}.md"
        meta, text = parse_front(src.read_text())
        body, tokens = render_md(text)
        title = meta.get("title") or TITLES[slug]
        desc = meta.get("description", "")
        prev_s = ORDER[i - 1] if i > 0 else None
        next_s = ORDER[i + 1] if i + 1 < len(ORDER) else None
        pager = '<nav class="pager" aria-label="Previous and next page">'
        pager += (f'<a class="prev" href="{href(prev_s)}"><small>Previous</small><span>{html.escape(TITLES[prev_s])}</span></a>'
                  if prev_s else "<span></span>")
        pager += (f'<a class="next" href="{href(next_s)}"><small>Next</small><span>{html.escape(TITLES[next_s])}</span></a>'
                  if next_s else "<span></span>")
        pager += "</nav>"
        page = (tpl.replace("{{TITLE}}", html.escape(title))
                .replace("{{DESC}}", html.escape(desc))
                .replace("{{CANON}}", "https://multisix.net" + href(slug))
                .replace("{{GROUP}}", html.escape(GROUP_OF[slug]))
                .replace("{{SIDEBAR}}", sidebar(slug))
                .replace("{{TOC}}", toc_html(tokens))
                .replace("{{PAGER}}", pager)
                .replace("{{BODY}}", body))
        if not prepass:
            page = fill(page)
            assert "{{" not in page, slug
            (out_dir / f"{slug}.html").write_text(page)
        heads = []
        for t in tokens:
            for h in ([t] if t["level"] > 1 else t["children"]):
                heads.append({"id": h["id"], "t": html.unescape(h["name"])})
                for c in h.get("children", []):
                    heads.append({"id": c["id"], "t": html.unescape(c["name"])})
        search.append({"s": href(slug), "t": title, "g": GROUP_OF[slug], "d": desc, "h": heads, "x": plain(body)[:6000]})
    if prepass:
        (SITE / "assets" / "docs-search.json").write_text(json.dumps(search, ensure_ascii=False, separators=(",", ":")))


def build_404():
    (SITE / "404.html").write_text(fill((SRC / "404.html").read_text()))


if __name__ == "__main__":
    # docs first writes the search index, then assets hash everything, then pages are filled with hashed URLs
    BUILT.mkdir(parents=True, exist_ok=True)
    build_docs(prepass=True)
    build_assets()
    build_docs()
    build_landing()
    build_404()
    print("built:", SITE)
