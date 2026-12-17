"""Resolucao de nativas.

O manipulador de nativa (slot 139, 0x03DE7411) chama `call r15` com
    r15 = campo_dword_0 + [0x098C1810]                       (0x03DE741C / 0x03DE745C)
e [0x098C1810] e gravado uma vez em 0x01C1839D, ao carregar o programa:
    chave = ror32(u32 prog+0x24, 12) xor u32 prog+0x10       (0x01C18379 rorx / 0x01C18380 / 0x01C18391)
    [0x098C1810] = (base + 0x01D109B0) - chave               (0x01C18393 lea / 0x01C1839A sub)
so se ainda estiver zero (0x01C18387) e so se a chave nao for zero (0x01C18383 cmp/je).
Logo: RVA da nativa = (0x01D109B0 - chave + campo) mod 2^32... (64 bits: chave e u32 sem sinal).
As constantes sao relidas do exe aqui (nao digitadas)."""
import os, re, glob, capstone
from exe import Exe

KEY_AT = 0x01C18379


def key_recipe(e):
    ins = e.dis(KEY_AT, 12)
    r = {}
    for i in ins:
        if i.mnemonic == 'rorx':
            r['ror'] = i.operands[2].imm; r['off_a'] = i.operands[1].mem.disp
        elif i.mnemonic == 'mov' and i.op_str.startswith('ebp'):
            r['off_b'] = i.operands[1].mem.disp
        elif i.mnemonic == 'lea' and i.op_str.startswith('rcx'):
            r['base_rva'] = e.riprel(i)
        elif i.mnemonic == 'mov' and 'rip' in i.op_str and i.op_str.startswith('qword'):
            r['slot_rva'] = e.riprel(i)
    assert set(r) >= {'ror', 'off_a', 'off_b', 'base_rva', 'slot_rva'}, r
    return r


def ror32(x, n):
    x &= 0xFFFFFFFF
    return ((x >> n) | (x << (32 - n))) & 0xFFFFFFFF


def native_key(recipe, prog_bytes):
    a = int.from_bytes(prog_bytes[recipe['off_a']:recipe['off_a'] + 4], 'little')
    b = int.from_bytes(prog_bytes[recipe['off_b']:recipe['off_b'] + 4], 'little')
    return ror32(a, recipe['ror']) ^ b


def native_rva(recipe, key, field):
    return (recipe['base_rva'] - key + field) & 0xFFFFFFFFFFFFFFFF


def repo_natives(root=None):
    """{rva: nome} a partir das tabelas do cliente (crates/client/src/*.rs: nome, hash, rva)"""
    root = root or os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', 'multiplayer', 'crates')
    out = {}
    pat = re.compile(r'"([A-Za-z0-9_]+(?:::[A-Za-z0-9_]+)?)"\s*,\s*hash:\s*(0x[0-9A-Fa-f_]+)\s*,\s*rva:\s*(0x[0-9A-Fa-f_]+)')
    for f in glob.glob(os.path.join(root, '**', '*.rs'), recursive=True):
        for m in pat.finditer(open(f, encoding='utf-8', errors='replace').read()):
            rva = int(m.group(3).replace('_', ''), 16)
            if rva not in out or '::' in m.group(1):
                out[rva] = (m.group(1), int(m.group(2).replace('_', ''), 16))
    return out


if __name__ == '__main__':
    e = Exe()
    print({k: hex(v) for k, v in key_recipe(e).items()})
    print(len(repo_natives()), 'nativas com RVA no repo')
