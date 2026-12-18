#!/usr/bin/env python3
"""Confere cada chamada de nativa do cliente contra o NativeDB do ViceHook.

Para cada `chamar(NOME, &[...])` / `call_native(base, X::NOME, &[...])` / `run_native(base, X::NOME, &[...]`
em crates/client/src, acha o RVA de NOME nas nossas constantes e compara:
  - o número de células que passamos com `args` do NativeDB (células da VM, 1 por valor; entidade e vetor contam como 2/3?
    não: o NativeDB já dá o total de células);
  - o nome que nós damos com o nome do NativeDB (diferente = alguém nomeou errado: conferir);
  - a confiança do NativeDB (verified-*, corroborated, inferred-*, guide, unnamed).
Chamadas com células montadas em variável (&args, &e) aparecem como "?" e não são conferidas.

Fonte dos dados: tools/data/vicehook-nativedb-1794606036.json, o GTA VI NativeDB do ScriptHook VI como o ViceHook
(github.com/0x000NULL/vicehook, data/natives-1794606036.json) publica, licença CC BY 4.0
(tools/data/LICENSE-vicehook-nativedb). Uso: python3 tools/conferir_args.py [--tudo]
"""
import glob, json, os, re, sys

AQUI = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(AQUI, "..", "crates", "client", "src")
DB = json.load(open(os.path.join(AQUI, "data", "vicehook-nativedb-1794606036.json")))["natives"]
POR_RVA = {int(v["rva"], 16): (k, v) for k, v in DB.items()}


def constantes():
    """NOME -> RVA de todas as formas que o cliente usa."""
    out = {}
    for f in glob.glob(os.path.join(SRC, "*.rs")):
        s = open(f, encoding="utf-8").read()
        for m in re.finditer(r'pub const ([A-Z0-9_]+): Nat = Nat \{ nome: "[A-Z0-9_]+", hash: 0x[0-9A-Fa-f_]+, rva: (0x[0-9A-Fa-f_]+)', s):
            out[m.group(1)] = int(m.group(2).replace("_", ""), 16)
        for m in re.finditer(r"pub const ([A-Z0-9_]+): Nat = \((0x[0-9A-Fa-f_]+),", s):
            out.setdefault(m.group(1), int(m.group(2).replace("_", ""), 16))
        for m in re.finditer(r"pub const ([A-Z0-9_]+): u32 = (0x0[0-9A-Fa-f_]+);", s):
            out.setdefault(m.group(1), int(m.group(2).replace("_", ""), 16))
        for m in re.finditer(r"pub const ([A-Z0-9_]+): Nat = (?:crate::)?[a-z_:]*::([A-Z0-9_]+);", s):
            out.setdefault(m.group(1), ("alias", m.group(2)))
    for k, v in list(out.items()):
        if isinstance(v, tuple):
            out[k] = out.get(v[1])
    return {k: v for k, v in out.items() if isinstance(v, int)}


def celulas(txt):
    """Conta os itens de um `&[a, b, c]` (vírgulas no nível de cima)."""
    txt = txt.strip()
    if not txt:
        return 0
    nivel, n = 0, 1
    for c in txt:
        if c in "([{":
            nivel += 1
        elif c in ")]}":
            nivel -= 1
        elif c == "," and nivel == 0:
            n += 1
    return n - (1 if txt.endswith(",") else 0)


def main():
    tudo = "--tudo" in sys.argv
    const = constantes()
    pad = re.compile(r"(?:chamar|call_native|run_native)\(\s*(?:base,\s*)?(?:[a-z_]+::)*([A-Z][A-Z0-9_]+)\s*,\s*&\[")
    vistos, ruins = 0, 0
    for f in sorted(glob.glob(os.path.join(SRC, "*.rs"))):
        linhas = open(f, encoding="utf-8").read().split("\n")
        corpo = "\n".join(linhas)
        for m in pad.finditer(corpo):
            nome = m.group(1)
            # o array até o "]" que fecha (pode ter p[0], v[1] dentro)
            i, nivel = m.end(), 1
            while i < len(corpo) and nivel:
                nivel += {"[": 1, "]": -1}.get(corpo[i], 0)
                i += 1
            args = corpo[m.end() : i - 1]
            if "#[cfg(test)]" in corpo[: m.start()] and corpo[: m.start()].rfind("mod tests") > corpo[: m.start()].rfind("\npub mod vivo"):
                continue  # chamadas dos testes
            rva = const.get(nome)
            if rva is None or rva not in POR_RVA:
                continue
            vistos += 1
            k, v = POR_RVA[rva]
            n = celulas(args)
            linha = corpo[: m.start()].count("\n") + 1
            problema = []
            if n != v["args"]:
                problema.append(f"passamos {n} celula(s), o NativeDB diz {v['args']} ({', '.join(v['params']) or 'nada'})")
            if k.lstrip("_") != nome.lstrip("_") and not k.startswith("_0x"):
                problema.append(f"o NativeDB chama de {k}")
            if problema or tudo:
                ruins += bool(problema)
                print(f"{os.path.basename(f)}:{linha} {nome} [{v['confidence']}]: " + ("; ".join(problema) or "ok"))
    print(f"{vistos} chamadas conferidas, {ruins} com diferenca")


if __name__ == "__main__":
    main()
