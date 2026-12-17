#!/usr/bin/env python3
# Gera a página única do 6M-Setup (embutida no .exe como recurso): o splash aprovado (res/launcher-ui/splash.html)
# + as telas do instalador (res/setup-ui/screens.html) + as fontes plus-a em data URI. Uso: gen-setup-ui.py SAIDA
import base64, pathlib, sys
root = pathlib.Path(__file__).resolve().parent.parent
splash = (root / "res/launcher-ui/splash.html").read_text(encoding="utf-8")
extra = (root / "res/setup-ui/screens.html").read_text(encoding="utf-8")
b64 = lambda p: base64.b64encode((root / p).read_bytes()).decode()
extra = extra.replace("__ARCHIVO_ITALIC__", b64("design/plus-a/fonts/Archivo-Italic.woff")).replace("__ARCHIVO__", b64("design/plus-a/fonts/Archivo.woff"))
def once(s, a, b):
    assert s.count(a) >= 1, a
    return s.replace(a, b, 1)
splash = once(splash, '<g id="logo">', '<g id="palco"><g id="logo">')
i = splash.rindex("</svg>")
j = splash.rindex("</g>", 0, i)
splash = splash[:j] + "</g></g>" + splash[j + 4:]
splash = once(splash, "<title>multiSIX · carregando (teste)</title>", "<title>multiSIX · instalador</title>")
i = splash.rindex("</body>")
out = splash[:i] + extra + "\n" + splash[i:]
pathlib.Path(sys.argv[1]).parent.mkdir(parents=True, exist_ok=True)
pathlib.Path(sys.argv[1]).write_text(out, encoding="utf-8")
