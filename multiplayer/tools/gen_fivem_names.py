# Gera crates/client/src/fivem_nomes.rs: nomes das nativas do catálogo VISE (GTA VI 1.0.2.1) no formato do FiveM.
# Uso: python3 tools/gen_fivem_names.py /caminho/VISE/profiles/natives.1.0.2.1.json
import json, re, sys
d = json.load(open(sys.argv[1]))["natives"]
names = set()
for e in d:
    n = e["name"].split("::")[-1]
    if n.startswith("_") or not re.match(r"^[A-Z0-9_]+$", n):
        continue
    names.add("".join(w.capitalize() for w in n.lower().split("_") if w))
names = sorted(n for n in names if re.match(r"^[A-Z][A-Za-z0-9]+$", n))
out = "// GERADO por multiplayer/tools/gen_fivem_names.py a partir do catálogo VISE (1.0.2.1): nomes das nativas do GTA VI\n// no formato do FiveM. Só serve para avisar \"ainda não existe no multiSIX\" em vez de \"attempt to call a nil value\".\npub const NOMES: &str = \"" + " ".join(names) + "\";\n"
open("crates/client/src/fivem_nomes.rs", "w").write(out)
