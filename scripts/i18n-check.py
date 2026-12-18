#!/usr/bin/env python3
"""Confere os idiomas do multiSIX (en padrão, pt, fr). Uso: python3 scripts/i18n-check.py

1. Launcher/6M-Setup (C++): todo tr("...") / trf("...") em src/ tem linha em src/core/i18n_table.inc,
   e cada linha tem inglês e francês com os mesmos {n} e %x do português.
2. Launcher (página HTML): res/launcher-ui/i18n.js tem en, pt e fr com as mesmas chaves e os mesmos {n}.
3. Recursos Lua: cada pasta locales/ tem en.lua, pt.lua e fr.lua com as mesmas chaves e os mesmos {n}/%s,
   e toda cópia de locale.lua é igual a docs/dev/locale.lua.
Sai com 1 se algo estiver faltando.
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
bad = []


def marks(s):
    return sorted(re.findall(r'\{\d\}|%[sdif0-9.]', s))


# ---------------------------------------------------------------- C++
tab = open(os.path.join(ROOT, 'src/core/i18n_table.inc'), encoding='utf-8').read()
LIT = r'"((?:[^"\\]|\\.)*)"'
rows = re.findall(r'^\{' + LIT + r',\s*' + LIT + r',\s*' + LIT + r'\},', tab, re.M)
keys = {}
for pt, en, fr in rows:
    if pt in keys:
        bad.append(f'i18n_table.inc: chave repetida: {pt}')
    keys[pt] = (en, fr)
    if not en or not fr:
        bad.append(f'i18n_table.inc: falta inglês ou francês: {pt}')
    if marks(pt) != marks(en) or marks(pt) != marks(fr):
        bad.append(f'i18n_table.inc: parâmetros diferentes: {pt}')
used = 0
for dirpath, _, files in os.walk(os.path.join(ROOT, 'src')):
    for f in files:
        if not f.endswith(('.cpp', '.h')):
            continue
        p = os.path.join(dirpath, f)
        for n, line in enumerate(open(p, encoding='utf-8'), 1):
            if line.lstrip().startswith('//'):
                continue
            for m in re.finditer(r'\btrf?\(\s*(?:[^"()]*\?\s*)?' + LIT + r'(?:\s*:\s*' + LIT + r')?', line):
                for k in (m.group(1), m.group(2)):
                    if k is None:
                        continue
                    used += 1
                    if k not in keys and k.split('##')[0] not in keys:
                        bad.append(f'{os.path.relpath(p, ROOT)}:{n}: sem tradução: {k}')

# ---------------------------------------------------------------- página do launcher
js_path = os.path.join(ROOT, 'res/launcher-ui/i18n.js')
js_keys = 0
if os.path.exists(js_path):
    js = open(js_path, encoding='utf-8').read()
    blocks = {}
    for lang in ('en', 'pt', 'fr'):
        m = re.search(r'^  ' + lang + r': \{\n(.*?)^  \},', js, re.M | re.S)
        if not m:
            bad.append(f'i18n.js: falta o bloco {lang}')
            continue
        blocks[lang] = dict(re.findall(r"^    '?([A-Za-z0-9_.]+)'?: '((?:[^'\\]|\\.)*)',?$", m.group(1), re.M))
    if len(blocks) == 3:
        js_keys = len(blocks['en'])
        for lang in ('pt', 'fr'):
            for k in blocks['en']:
                if k not in blocks[lang]:
                    bad.append(f'i18n.js: {lang} sem a chave {k}')
                elif marks(blocks['en'][k]) != marks(blocks[lang][k]):
                    bad.append(f'i18n.js: {lang}.{k} com parâmetros diferentes')
            for k in blocks[lang]:
                if k not in blocks['en']:
                    bad.append(f'i18n.js: {lang} tem a chave {k} que não existe em en')
        used_js = set()
        for f in ('app.js', 'index.html'):
            src = open(os.path.join(ROOT, 'res/launcher-ui', f), encoding='utf-8').read()
            used_js |= set(re.findall(r"\bt\('([A-Za-z0-9_.]+)'", src))
            used_js |= set(re.findall(r'data-i18n(?:-[a-z]+)?="([A-Za-z0-9_.]+)"', src))
        for k in sorted(used_js - set(blocks['en'])):
            bad.append(f'launcher-ui: chave {k} usada mas não existe em i18n.js')

# ---------------------------------------------------------------- recursos Lua
lua_dirs = 0
for dirpath, dirs, files in os.walk(os.path.join(ROOT, 'server-data')):
    if os.path.basename(dirpath) != 'locales':
        continue
    lua_dirs += 1
    tabs = {}
    for lang in ('en', 'pt', 'fr'):
        p = os.path.join(dirpath, lang + '.lua')
        if not os.path.exists(p):
            bad.append(f'{os.path.relpath(p, ROOT)}: falta')
            continue
        tabs[lang] = dict(re.findall(r'^\s*\[?[\'"]?([A-Za-z0-9_.]+)[\'"]?\]?\s*=\s*"((?:[^"\\]|\\.)*)",?\s*$',
                                     open(p, encoding='utf-8').read(), re.M))
    if len(tabs) == 3:
        for lang in ('pt', 'fr'):
            for k, v in tabs['en'].items():
                if k not in tabs[lang]:
                    bad.append(f'{os.path.relpath(dirpath, ROOT)}/{lang}.lua: falta {k}')
                elif marks(v) != marks(tabs[lang][k]):
                    bad.append(f'{os.path.relpath(dirpath, ROOT)}/{lang}.lua: {k} com parâmetros diferentes')

# cópias do helper Lua iguais à oficial (docs/dev/locale.lua)
oficial = open(os.path.join(ROOT, 'docs/dev/locale.lua'), encoding='utf-8').read()
for dirpath, dirs, files in os.walk(os.path.join(ROOT, 'server-data')):
    if 'locale.lua' in files and open(os.path.join(dirpath, 'locale.lua'), encoding='utf-8').read() != oficial:
        bad.append(f'{os.path.relpath(dirpath, ROOT)}/locale.lua diferente de docs/dev/locale.lua (copie de novo)')

for b in bad:
    print(b)
print(f'C++: {len(keys)} linhas, {used} usos · página: {js_keys} chaves · Lua: {lua_dirs} pastas locales · {len(bad)} problema(s)')
sys.exit(1 if bad else 0)
