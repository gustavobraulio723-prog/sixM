"""Descreve o efeito de um manipulador como lista de acessos simbolicos com deslocamentos
expressos em funcao dos campos de operando (f0, f1, ...).

Duas execucoes com operandos diferentes (DEC_A, DEC_B) e a mesma pilha; os acessos sao alinhados
pela ordem; cada numero que muda entre as duas e resolvido como a*campo + b."""
import re
from emu import Emu, R, VPTR_OBJ

DEC_A = bytes([3, 5, 2, 7, 6, 1, 9, 4, 0x0E, 0x21, 0x0C, 0x2F, 0x19, 0x33, 0x0A, 0x45])          # byte5 = 1: nativa com 1 retorno (caminho sem AVX2)
DEC_B = bytes([0x13, 0x0B, 0x29, 0x17, 0x31, 1, 0x1D, 0x2A, 0x5D, 0x12, 0x63, 0x08, 0x71, 0x26, 0x3B, 0x14])
PTRS = lambda i: R['VPTR'] + i * VPTR_OBJ

BOOK = {('CTX', 0x48), ('CTX', 0x90)}


def fields(t):
    f = {}
    for rip, rw, lab, o, z, v in t['mem']:
        if lab == 'OPND' and rw == 'R':
            f[o] = max(f.get(o, 0), z)
    out = []
    for o in sorted(f):
        if out and o < out[-1][0] + out[-1][1]:
            continue
        out.append((o, f[o]))
    return out


def fval(dec, off, size, signed=False):
    v = int.from_bytes(dec[off:off + size], 'little')
    if signed and v >> (8 * size - 1): v -= 1 << (8 * size)
    return v


def solve(va, vb, flds):
    """acha 'a*f + b' com va (DEC_A) e vb (DEC_B); devolve string ou None"""
    if va == vb:
        return None
    for i, (off, sz) in enumerate(flds):
        fa, fb = fval(DEC_A, off, sz), fval(DEC_B, off, sz)
        if fa == fb: continue
        a, r = divmod(vb - va, fb - fa)
        if r == 0 and a != 0:
            b = va - a * fa
            if a * fa + b == va:
                return f'f{i}' if a == 1 and b == 0 else (f'{a}*f{i}' if b == 0 else f'{a}*f{i}{b:+#x}')
    return '?'


def interesting(rec):
    rip, rw, lab, o, z, v = rec
    if (lab, o) in BOOK: return False
    if lab in ('CODE', 'OPND', 'IMG', 'TLS', 'NSTK'): return False
    if lab == 'FRAME' and o == 0 and rw == 'W': return False  # salva pc (chamadas)
    return True


def norm_label(la, lb, flds):
    """compara rotulos 'PROG.148.18' das duas execucoes, resolvendo numeros que mudaram"""
    pa, pb = la.split('.'), lb.split('.')
    if len(pa) != len(pb): return la
    out = [pa[0]]
    for x, y in zip(pa[1:], pb[1:]):
        if x == y: out.append(x)
        else:
            s = solve(int(x, 16), int(y, 16), flds)
            out.append(f'({s})' if s else x)
    return '.'.join(out)


def describe(m, slot, cell=PTRS):
    ta = m.run(slot, DEC_A, cell=cell)
    ea = [r for r in ta['mem'] if interesting(r)]
    fa = fields(ta)
    lena, spa, calls_a = ta.get('len'), ta['sp_delta'], ta['calls']
    spa_ = ta['sp_delta']
    tb = m.run(slot, DEC_B, cell=cell)
    eb = [r for r in tb['mem'] if interesting(r)]
    flds = fields(tb) if len(fields(tb)) >= len(fa) else fa
    out = []
    for i, ra in enumerate(ea):
        rb = eb[i] if i < len(eb) and eb[i][1] == ra[1] else None
        rip, rw, lab, o, z, v = ra
        lab2 = norm_label(lab, rb[2], flds) if rb else lab
        if rb and isinstance(o, int) and isinstance(rb[3], int) and o != rb[3]:
            s = solve(o, rb[3], flds)
            off = f'{s}' if s else f'{o:#x}'
        else:
            off = f'{o:#x}' if isinstance(o, int) and lab != 'stk' else f'{o}'
        out.append((rw, lab2, off, z))
    # dedup consecutivos
    ded = []
    for x in out:
        if not ded or ded[-1] != x: ded.append(x)
    spf = str(spa) if spa == tb['sp_delta'] else (solve(spa, tb['sp_delta'], flds) if spa is not None and tb['sp_delta'] is not None else None)
    return dict(emu=m, spf=spf, len=lena, len_b=tb.get('len'), sp=spa, fields=flds, eff=ded, end=ta['end'],
                calls=[(c['kind'], c['tgt']) for c in calls_a], ta=ta, tb=tb)


SIZEN = {1: 'u8', 2: 'u16', 4: 'u32', 8: ''}


def loc_name(lab, off):
    """nome legivel de um lugar"""
    def idx(o, k=8):
        if isinstance(o, str) and re.fullmatch(r'-?0x[0-9a-f]+|-?\d+', o):
            o = int(o, 0)
        if isinstance(o, str):
            mm = re.fullmatch(r'(?:(-?\d+)\*)?f(\d)([+-]0x[0-9a-f]+)?', o)
            if mm:
                a = int(mm.group(1) or 1); b = int(mm.group(3) or '0', 16)
                if a % k == 0 and b % k == 0:
                    a //= k; b //= k
                    return (f'f{mm.group(2)}' if a == 1 else f'{a}*f{mm.group(2)}') + (f'{b:+d}' if b else '')
            return o if k == 1 else (o[2:] if o.startswith(f'{k}*') else f'({o})/{k}')
        return f'{o // k}' if o % k == 0 else f'{o:#x}/{k}'
    if lab == 'stk':
        return None
    if lab == 'REGS': return f'L[{idx(off)}]'
    if lab == 'FRAME.18': return f'V[{idx(off)}]'
    m = re.fullmatch(r's(\d+)', lab)
    if m: return f'[t{m.group(1)}+{off}]'
    m = re.fullmatch(r's(\d+)\.(.*)', lab)
    if m: return f'[t{m.group(1)}->{m.group(2)}+{off}]'
    m = re.fullmatch(r'PROG\.148\.(.+?)(\..*)?', lab)
    if m: return f'MOD[{idx(m.group(1).strip("()"), 24)}]{m.group(2) or ""}+{off}'
    return f'{lab}+{off}'


def render(d):
    """pseudo-codigo por fluxo de valores na execucao A (pilha = ponteiros marcados)"""
    t = d['ta']
    eff = [r for r in t['mem'] if interesting(r)]
    seen = []   # (valor, nome)
    out = []
    names = {}
    for i, (rip, rw, lab, o, z, v) in enumerate(eff):
        sym = d['eff'][i] if i < len(d['eff']) else None
        offs = sym[2] if sym else (f'{o:#x}' if isinstance(o, int) else str(o))
        lab2 = sym[1] if sym else lab
        if lab == 'stk':
            nm = f't{-o}' if isinstance(o, int) and o < 0 else f'push{o}'
        else:
            if lab2 in ('FRAME', 'CTX', 'PROG') and rw == 'R' and z == 8:
                continue
            nm = loc_name(lab2, offs)
            if z != 8: nm = f'{SIZEN.get(z, z)}{nm}' if nm.startswith('[') else f'{nm}:{SIZEN.get(z, z)}'
        if rw == 'R':
            seen.append((v, z, nm))
            continue
        # escrita: de onde veio o valor?
        src = None
        for sv, sz, sn in reversed(seen):
            if sv & ((1 << 8 * min(z, sz)) - 1) == v & ((1 << 8 * min(z, sz)) - 1) and sv != 0:
                src = sn; break
        if src is None:
            m = Emu.where(d['emu'], v) if v else None
            if m and m[0] not in ('OTHER', 'NULL', 'IMG'):
                ln = loc_name(*m) if m[0] != 'stk' else None
                src = f'&{ln}' if ln else None
        if src is None:
            src = f'{v:#x}' if v < 0x10000 else 'f(...)'
        out.append(f'{nm} = {src}')
    return '; '.join(out)


def fmt(eff):
    return ' '.join(f"{rw}{lab}[{off}]/{z}" for rw, lab, off, z in eff)


if __name__ == '__main__':
    import sys
    m = Emu()
    for s in (map(int, sys.argv[1:]) if len(sys.argv) > 1 else range(len(m.e.table))):
        d = describe(m, s)
        print(f"{s:3} len={d['len']}/{d['len_b']} sp={d['sp']} f={d['fields']} calls={[(k, hex(t) if isinstance(t, int) else t) for k, t in d['calls']]} | {render(d)[:200]}")
