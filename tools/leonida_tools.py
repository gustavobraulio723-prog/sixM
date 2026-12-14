#!/usr/bin/env python3
"""Ferramentas do operador do Leonida VI Online (Windows, Linux ou macOS, só precisa de Python 3).

  python leonida_tools.py gamecheck <pasta-do-GTA-VI> <versao> <executavel> [--hash exe,dll] > gamecheck.json
  python leonida_tools.py manifest  <pasta-do-cliente> <baseUrl> <versao> <executavel>        > manifest.json

O gamecheck deve ser gerado a partir de uma instalação ORIGINAL e íntegra do jogo (a sua própria cópia).
"""
import hashlib, json, os, sys

def walk(root):
    for base, _, files in os.walk(root):
        for f in files:
            full = os.path.join(base, f)
            yield os.path.relpath(full, root).replace(os.sep, '/'), full

def sha256(path):
    h = hashlib.sha256()
    with open(path, 'rb') as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b''):
            h.update(chunk)
    return h.hexdigest()

def fail(msg):
    print(msg, file=sys.stderr)
    sys.exit(1)

def main(a):
    if len(a) >= 4 and a[0] == 'gamecheck':
        root, version, exe = a[1], a[2], a[3]
        exts = {'.exe', '.dll'}
        if '--hash' in a:
            exts = {('.' + e.strip('.')).lower() for e in a[a.index('--hash') + 1].split(',') if e}
        files = []
        for rel, full in sorted(walk(root)):
            item = {'path': rel, 'size': os.path.getsize(full)}
            if os.path.splitext(rel)[1].lower() in exts:
                item['sha256'] = sha256(full)
            files.append(item)
        if not any(f['path'] == exe for f in files):
            fail(f'Executável "{exe}" não encontrado em {root}')
        print(f'{len(files)} arquivos, {sum("sha256" in f for f in files)} com hash.', file=sys.stderr)
        json.dump({'gameVersion': version, 'executable': exe, 'files': files}, sys.stdout, indent=2, ensure_ascii=False)
    elif len(a) >= 5 and a[0] == 'manifest':
        root, base, version, exe = a[1], a[2], a[3], a[4]
        files = [{'path': rel, 'size': os.path.getsize(full), 'sha256': sha256(full)} for rel, full in sorted(walk(root))]
        if not any(f['path'] == exe for f in files):
            fail(f'Executável "{exe}" não encontrado em {root}')
        json.dump({'version': version, 'executable': exe, 'baseUrl': base, 'files': files}, sys.stdout, indent=2, ensure_ascii=False)
    else:
        fail(__doc__)
    print()

if __name__ == '__main__':
    main(sys.argv[1:])
