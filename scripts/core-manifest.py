#!/usr/bin/env python3
"""Gera o core-update.json que o cliente (multiplayer/crates/client/src/atualizar.rs) le.
Uso: scripts/core-manifest.py <sixm-core.bin> <build>
Campos: build, size, sha256, arquivo (nome do arquivo ao lado do manifesto). O cliente recusa o que nao bater."""
import hashlib, json, os, sys

if len(sys.argv) != 3:
    sys.exit(__doc__)
path, build = sys.argv[1], sys.argv[2]
with open(path, "rb") as f:
    data = f.read()
if data[:2] != b"MZ" or b"sixm_run\0" not in data:
    sys.exit(f"{path}: nao parece o cliente (sem MZ ou sem o export sixm_run)")
print(json.dumps({"build": build, "size": len(data), "sha256": hashlib.sha256(data).hexdigest(), "arquivo": os.path.basename(path)}, indent=2))
