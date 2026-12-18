#!/usr/bin/env python3
"""Checks that every local href/src (and #fragment) in out/**/*.html points to a file that exists in out/.
Mirrors Vercel cleanUrls: /docs/x -> out/docs/x.html, /docs -> out/docs/index.html.  Usage: python3 site-src/check_links.py [out]"""
import re, sys
from pathlib import Path
from html.parser import HTMLParser
OUT = Path(sys.argv[1] if len(sys.argv) > 1 else "out").resolve()

class P(HTMLParser):
    def __init__(s):
        super().__init__(); s.refs = []; s.ids = set()
    def handle_starttag(s, tag, attrs):
        a = dict(attrs)
        if "id" in a: s.ids.add(a["id"])
        for k in ("href", "src"):
            if a.get(k): s.refs.append(a[k])
        if a.get("srcset"):
            s.refs += [p.strip().split()[0] for p in a["srcset"].split(",")]

def resolve(page, url):
    path = url.split("#")[0].split("?")[0]
    if not path: return page
    base = OUT if path.startswith("/") else page.parent
    t = (base / path.lstrip("/")).resolve()
    for c in (t, t.with_name(t.name + ".html"), t / "index.html"):
        if c.is_file(): return c
    return None

pages = sorted(OUT.rglob("*.html"))
parsed = {}
for f in pages:
    p = P(); p.feed(f.read_text(errors="replace")); parsed[f] = p
bad = 0; n = 0
for f, p in parsed.items():
    for r in p.refs:
        if re.match(r"^(https?:|mailto:|data:|javascript:)", r): continue
        n += 1
        tgt = resolve(f, r)
        if not tgt:
            print("MISSING", f.relative_to(OUT), "->", r); bad += 1; continue
        if "#" in r and tgt.suffix == ".html":
            frag = r.split("#", 1)[1]
            if frag and frag not in parsed.get(tgt, P()).ids:
                print("NO ANCHOR", f.relative_to(OUT), "->", r); bad += 1
# assets referenced from CSS (url(...)) and JS (fetch/import of /assets/...)
for f in list(OUT.rglob("*.css")) + list(OUT.rglob("*.js")):
    if "vendor" in f.parts: continue
    txt = f.read_text(errors="replace")
    refs = re.findall(r"url\((?!['\"]?data:)['\"]?([^)'\"]+)", txt) + re.findall(r"['\"](/assets/[^'\"]+)['\"]", txt)
    for r in refs:
        if r.startswith(('#', '%23')): continue
        n += 1
        base = OUT if r.startswith("/") else f.parent
        if not (base / r.lstrip("/")).resolve().is_file():
            print("MISSING", f.relative_to(OUT), "->", r); bad += 1
print(f"{len(pages)} pages, {n} local references checked, {bad} problems")
for must in ["index.html", "hosting/6M-Setup.exe", "design/ouro/ouro.css", "docs/index.html", "404.html"]:
    print(("ok      " if (OUT / must).is_file() else "MISSING ") + must)
sys.exit(1 if bad else 0)
