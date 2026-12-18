#!/usr/bin/env python3
"""Builds the static multisix.net pages into site/.

  site-src/landing.html  -> site/index.html   (logo paths injected from design/plus-a/logo/multisix-logo.svg)
  site-src/docs/*.md     -> site/docs/<slug>.html + site/assets/docs-search.json
  site-src/404.html      -> site/404.html

Run from anywhere:  python3 site-src/build_site.py
Needs: python-markdown, pygments.  Vercel only copies site/ (see vercel.json); it does not run this script,
so commit the generated files.
"""
import html
import json
import re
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
    t = t.replace("{{MULTI_D}}", multi).replace("{{SIX_D}}", six)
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


def build_docs():
    tpl = (SRC / "docs-template.html").read_text()
    out_dir = SITE / "docs"
    out_dir.mkdir(parents=True, exist_ok=True)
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
        assert "{{" not in page, slug
        (out_dir / f"{slug}.html").write_text(page)
        heads = []
        for t in tokens:
            for h in ([t] if t["level"] > 1 else t["children"]):
                heads.append({"id": h["id"], "t": html.unescape(h["name"])})
                for c in h.get("children", []):
                    heads.append({"id": c["id"], "t": html.unescape(c["name"])})
        search.append({"s": href(slug), "t": title, "g": GROUP_OF[slug], "d": desc, "h": heads, "x": plain(body)[:6000]})
    (SITE / "assets" / "docs-search.json").write_text(json.dumps(search, ensure_ascii=False, separators=(",", ":")))


def build_404():
    (SITE / "404.html").write_text((SRC / "404.html").read_text())


if __name__ == "__main__":
    build_landing()
    build_docs()
    build_404()
    print("built:", SITE)
