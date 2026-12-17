"""Classificacao automatica dos 530 slots da tabela de despacho (0x06553900).

Cada slot e executado isolado no unicorn (emu.py) varias vezes, com operandos e pilha diferentes.
Do que ele faz sai: tamanho da instrucao, campos de operando lidos (bytes de [rsp+0x30..]),
efeito na pilha, regioes lidas/escritas, chamadas. Operacoes so-de-pilha sao identificadas por
teste de valores contra uma lista de candidatos (soma, comparacao, conversao...).
Saida: handlers.json (lido pelo desmontador)."""
import re, json, math, struct, sys, collections, os
from emu import Emu, R, VSTK_TOP, CODE_AT, VPTR_OBJ
import effects
from effects import DEC_A, DEC_B, describe, render, fval
from exe import Exe

M32 = 0xFFFFFFFF
M64 = 0xFFFFFFFFFFFFFFFF


def s32(x): x &= M32; return x - (1 << 32) if x >> 31 else x
def s64(x): x &= M64; return x - (1 << 64) if x >> 63 else x
def f32(x): return struct.unpack('<f', struct.pack('<I', x & M32))[0]
def f64(x): return struct.unpack('<d', struct.pack('<Q', x & M64))[0]
def bf32(v): return struct.unpack('<I', struct.pack('<f', v))[0]
def bf64(v): return struct.unpack('<Q', struct.pack('<d', v))[0]




class Probe:
    def __init__(self):
        self.m = Emu()
        self.e = self.m.e

    def run(self, slot, dec=DEC_A, cells=None, fill=None):
        cells = cells or {}
        def cell(i):
            if i in cells: return cells[i]
            return fill(i) if fill else 0
        return self.m.run(slot, dec=dec, cell=cell)

    def out_cells(self, t, n=4):
        """celulas da pilha da VM depois da execucao (1 = topo)"""
        return self.m.cells_after(n)


# ---------------------------------------------------------------- candidatos de valor
def _div(a, b): return int(a / b) if b else None
def _mod(a, b): return int(math.fmod(a, b)) if b else None
def _fdiv(a, b): return a / b if b else None
def _fmod(a, b): return math.fmod(a, b) if b else None


BIN_INT = {
    'iadd': lambda a, b: a + b, 'isub': lambda a, b: a - b, 'imul': lambda a, b: a * b,
    'idiv': _div, 'imod': _mod, 'iand': lambda a, b: a & b, 'ior': lambda a, b: a | b,
    'ixor': lambda a, b: a ^ b, 'ishl': lambda a, b: a << (b & 31), 'isar': lambda a, b: a >> (b & 31),
    'ieq': lambda a, b: int(a == b), 'ine': lambda a, b: int(a != b), 'ilt': lambda a, b: int(a < b),
    'ile': lambda a, b: int(a <= b), 'igt': lambda a, b: int(a > b), 'ige': lambda a, b: int(a >= b),
    'imin': min, 'imax': max, 'icmp3': lambda a, b: (a > b) - (a < b),
}
BIN_U = {'umin': min, 'umax': max, 'ult': lambda a, b: int(a < b), 'ule': lambda a, b: int(a <= b), 'ugt': lambda a, b: int(a > b),
         'uge': lambda a, b: int(a >= b), 'udiv': lambda a, b: a // b if b else None,
         'umod': lambda a, b: a % b if b else None, 'ushr': lambda a, b: a >> (b & 31)}
BIN_F = {'add': lambda a, b: a + b, 'sub': lambda a, b: a - b, 'mul': lambda a, b: a * b, 'div': _fdiv,
         'mod': _fmod, 'eq': lambda a, b: int(a == b), 'ne': lambda a, b: int(a != b),
         'lt': lambda a, b: int(a < b), 'le': lambda a, b: int(a <= b), 'gt': lambda a, b: int(a > b),
         'ge': lambda a, b: int(a >= b), 'min': min, 'max': max, 'cmp3': lambda a, b: (a > b) - (a < b),
         'pow': lambda a, b: a ** b if a > 0 else None, 'atan2': math.atan2}
def _sx(b): return lambda a: ((a & ((1 << b) - 1)) ^ (1 << (b - 1))) - (1 << (b - 1))


UN_INT = {'sx8': _sx(8), 'sx16': _sx(16), 'zx8': lambda a: a & 0xFF, 'zx16': lambda a: a & 0xFFFF, 'ineg': lambda a: -a, 'inot': lambda a: int(a == 0), 'ibnot': lambda a: ~a, 'iabs': abs,
          'isign': lambda a: (a > 0) - (a < 0), 'tobool': lambda a: int(a != 0)}
UN_F = {'neg': lambda a: -a, 'abs': abs, 'sqrt': lambda a: math.sqrt(a) if a >= 0 else None,
        'sin': math.sin, 'cos': math.cos, 'floor': math.floor, 'ceil': math.ceil, 'trunc': math.trunc,
        'round': lambda a: math.floor(a + 0.5), 'sign': lambda a: (a > 0) - (a < 0), 'tan': math.tan,
        'exp': math.exp, 'log': lambda a: math.log(a) if a > 0 else None, 'rcp': lambda a: 1 / a if a else None,
        'notf': lambda a: int(a == 0), 'asin': lambda a: math.asin(a) if -1 <= a <= 1 else None,
        'acos': lambda a: math.acos(a) if -1 <= a <= 1 else None, 'atan': math.atan}

NOISE = 0xDEAD0000_00000000


def enc(kind, v, salt=0):
    junk = (0x5A5A5A5A + 0x01010101 * salt) << 32          # lixo em cima, diferente por posicao
    if kind in ('i32', 'u32'): return (v & M32) | junk
    if kind == 'i64': return v & M64
    if kind == 'f32': return bf32(v) | junk
    return bf64(v)


def dec_in(kind, x):
    return {'i32': s32(x), 'u32': x & M32, 'i64': s64(x), 'u64': x & M64, 'f32': f32(x), 'f64': f64(x)}[kind]


def dec_out(kind, x):
    return {'i32': s32(x), 'i64': s64(x), 'u32': x & M32, 'f32': f32(x), 'f64': f64(x)}[kind]


def close(a, b):
    if a is None or b is None: return False
    if isinstance(a, float) or isinstance(b, float):
        if math.isnan(a) or math.isnan(b): return False
        return abs(a - b) <= 1e-4 * max(1.0, abs(b))
    return a == b


VECS = {
    'i32': [(7, 3), (-7, 3), (3, 7), (5, 5), (100, -9), (-1, 2), (12, 2), (0x40000001, 3), (2, -1), (0, 0)],
    'i64': [(7, 3), (-7, 3), (3, 7), (5, 5), (1 << 40, 3), (-1, 2), (3, 1 << 40), (5 << 33, 5), (2, -1), (9 << 32, 4 << 32)],
    'f64': [(7.5, 2.0), (-3.25, 0.5), (2.0, 7.5), (4.0, 4.0), (0.6, -0.3), (1.5, 3.0), (0.0, -0.0), (-1.0, 2.0)],
    'f32': [(7.5, 2.0), (-3.25, 0.5), (2.0, 7.5), (4.0, 4.0), (0.6, -0.3), (1.5, 3.0), (0.0, -0.0), (-1.0, 2.0)],
}
UVECS = {'i32': [7, -7, 0, 5, 123456, -1], 'i64': [7, -7, 0, 5, 1 << 40, -1, 3 << 32],
         'f64': [2.25, -0.5, 0.0, 3.7, -2.5, 0.3, -0.0], 'f32': [2.25, -0.5, 0.0, 3.7, -2.5, 0.3]}
PRE = {'i32': 'i', 'i64': 'q', 'f64': 'd', 'f32': 'f'}
CMP = ('eq', 'ne', 'lt', 'le', 'gt', 'ge', 'cmp3', 'not', 'tobool', 'notf')


def cands(nin):
    out = []
    for kind in ('i32', 'i64', 'f64', 'f32'):
        if nin == 2:
            src = {**BIN_INT, **BIN_U} if kind[0] == 'i' else BIN_F
            if kind == 'i64':
                src = dict(src, ishl=lambda a, b: a << (b & 63), isar=lambda a, b: a >> (b & 63),
                           ushr=lambda a, b: a >> (b & 63))
        else:
            src = dict(UN_INT) if kind[0] == 'i' else dict(UN_F)
            if kind[0] == 'i': src.update({'2d': float, '2f': float})
            else: src.update({'2i': math.trunc, '2q': math.trunc, '2d': float, '2f': float})
        for name, fn in src.items():
            base = name[1:] if name[0] == 'i' else name
            unsigned = name[0] == 'u' and name in BIN_U
            if unsigned: base = name
            ink = kind
            if unsigned: ink = 'u32' if kind == 'i32' else 'u64'
            if name in ('2d',): rk = 'f64'
            elif name in ('2f',): rk = 'f32'
            elif name in ('2i',): rk = 'i32'
            elif name in ('2q',): rk = 'i64'
            elif any(base.endswith(c) for c in CMP) or base in ('ult', 'ule', 'ugt', 'uge'): rk = 'i32'
            elif base in ('sign', 'isign', 'cmp3'): rk = 'i32'
            elif kind[0] == 'i': rk = kind
            else: rk = kind
            if name == '2d' and kind == 'f64' or name == '2f' and kind == 'f32': continue
            out.append((PRE[kind] + base, ink, rk, fn))
    return out


def ident(p, slot, nin, getter):
    """Cada candidato e uma funcao dos BITS crus das celulas: decodifica no tipo dele, calcula e compara
    com o que o manipulador escreveu. Os vetores de todos os tipos valem para todos os candidatos;
    so fica quem acerta todos (assim i32/i64/f32/f64 e com/sem sinal se separam)."""
    runs = []
    for kind in ('i32', 'i64', 'f64', 'f32'):
        if nin == 2:
            for a, b in VECS[kind]:
                ra, rb = enc(kind, a, 1), enc(kind, b, 2)
                runs.append(((ra, rb), getter(p.run(slot, cells={1: rb, 2: ra}))))
        else:
            for a in UVECS[kind]:
                ra = enc(kind, a, 1)
                runs.append(((ra,), getter(p.run(slot, cells={1: ra}))))
    if sum(o is not None for _, o in runs) < 4:
        return None
    for name, ink, rk, fn in cands(nin):
        ok = True; used = 0
        for raw, o in runs:
            vals = [dec_in(ink, r) for r in raw]
            if any(isinstance(v, float) and (math.isnan(v) or math.isinf(v) or abs(v) > 1e30 or (v != 0 and abs(v) < 1e-30)) for v in vals):
                continue
            try: want = fn(*vals)
            except Exception: want = None
            if want is None: continue
            if o is None: ok = False; break
            if isinstance(o, bool):
                if isinstance(want, float) and rk not in ('i32',): ok = False; break
                if bool(want) != o: ok = False; break
                used += 1; continue
            if rk[0] == 'i' and isinstance(want, float):
                if name.endswith('2i') or name.endswith('2q'): want = int(want)
                else: ok = False; break
            if rk == 'i32': want = s32(int(want))
            elif rk == 'i64': want = s64(int(want))
            else:
                want = float(want)
                if rk == 'f32':
                    if abs(want) > 3e38: continue
                    want = f32(bf32(want))
            got = dec_out(rk, o)
            if not close(got, want): ok = False; break
            used += 1
        if ok and used >= 6:
            return name
    return None


def ident3(p, slot):
    """3 entradas (a = celula 3, b = 2, c = topo) -> 1 resultado"""
    fns = {'iclamp': (lambda a, b, c: min(max(a, b), c), 'i32'), 'fclamp': (lambda a, b, c: min(max(a, b), c), 'f32'),
           'dclamp': (lambda a, b, c: min(max(a, b), c), 'f64'), 'flerp': (lambda a, b, c: a + (b - a) * c, 'f32'),
           'dlerp': (lambda a, b, c: a + (b - a) * c, 'f64'), 'fmadd': (lambda a, b, c: a * b + c, 'f32'),
           'iclamp2': (lambda a, b, c: max(min(a, c), b), 'i32')}
    vec = [(5, 1, 9), (-3, 1, 9), (20, 1, 9), (2, -4, 7), (0, 0, 3)]
    fvec = [(0.5, 2.0, 0.25), (3.0, 1.0, 2.0), (-1.5, 0.5, 4.0), (1.0, 1.0, 0.5)]
    for name, (fn, k) in fns.items():
        ok = True
        for v in (vec if k[0] == 'i' else fvec):
            if k[0] == 'i': v = tuple(float(x) for x in v) if False else v
            t = p.run(slot, cells={3: enc(k, v[0], 1), 2: enc(k, v[1], 2), 1: enc(k, v[2], 3)})
            if t.get('end') != 'next' or t['sp_delta'] != -2: ok = False; break
            got = dec_out(k, p.out_cells(t, 1)[0])
            want = fn(*v)
            if k == 'f32': want = f32(bf32(want))
            if not close(got, want): ok = False; break
        if ok: return name.rstrip('2')
    return None


def ident_binary(p, slot):
    def g(t):
        return p.out_cells(t, 1)[0] if t.get('end') == 'next' and t['sp_delta'] == -1 else None
    return ident(p, slot, 2, g)


def ident_unary(p, slot):
    def g(t):
        return p.out_cells(t, 1)[0] if t.get('end') == 'next' and t['sp_delta'] == 0 else None
    return ident(p, slot, 1, g)


def ident_branch(p, slot, nin, target_len):
    def g(t):
        if t.get('end') != 'next': return None
        return t.get('len') == target_len
    return ident(p, slot, nin, g)


# ---------------------------------------------------------------- classificacao
CALL_ROUTINE = 0x03DE2390   # chamado pelos manipuladores de chamada (empilha quadro); ver docs


def jump_info(p, slot):
    """destino depende do operando? -> salto relativo a (inicio + base + rel)"""
    pats = [{}, {1: 1, 2: 1}, {1: 0, 2: 1}, {1: 1, 2: 0}, {1: bf64(2.5), 2: bf64(-1.0)}, {1: bf64(-1.0), 2: bf64(2.5)}]
    variants = {(d, i): p.run(slot, d, cells=c).get('len') for d in (DEC_A, DEC_B) for i, c in enumerate(pats)}
    for off, sz in ((0, 4), (0, 2), (0, 1), (4, 4), (1, 4), (2, 4), (1, 2), (2, 2)):
        ra, rb = fval(DEC_A, off, sz, True), fval(DEC_B, off, sz, True)
        hits = {k for k, l in variants.items() if l == 2 + off + (ra if k[0] == DEC_A else rb)}
        if any(k[0] == DEC_A for k in hits) and any(k[0] == DEC_B for k in hits):
            falls = {l for k, l in variants.items() if l is not None and k not in hits}
            return dict(off=off, size=sz, base=2 + off, cond=bool(falls), falls=sorted(falls))
    return None


def static_len(e, rva, limit=400):
    """segue o codigo do manipulador (jmp diretos, ramos em largura) ate a primeira leitura do proximo
    operando 'vmov{q,sd} xmm0, qword ptr [rsi + K]': o tamanho da instrucao e K. So para lacos que o
    emulador nao termina (contadores vindos de tabelas preenchidas em tempo de execucao)."""
    seen, todo, ks = set(), [rva], set()
    while todo and len(seen) < limit:
        a = todo.pop(0)
        if a in seen: continue
        for i in e.dis(a, 30):
            seen.add(i.address)
            if i.mnemonic in ('vmovq', 'vmovsd') and i.op_str.startswith('xmm0, qword ptr [rsi + '):
                ks.add(int(i.op_str.split('+ ')[1].rstrip(']'), 0)); break
            if i.mnemonic == 'jmp':
                if i.operands[0].type == 2: todo.append(i.operands[0].imm)
                break
            if i.mnemonic.startswith('j') and i.operands[0].type == 2:
                todo.append(i.operands[0].imm)
            if i.mnemonic == 'ret': break
    return ks.pop() if len(ks) == 1 else None


def classify(p, slot):
    e = p.e
    d = describe(p.m, slot)
    pseudo = render(d)
    h = dict(slot=slot, op=e.op_of_slot[slot], handler=e.table[slot], len=d['len'], fields=d['fields'],
             sp=d['spf'], pseudo=pseudo, calls=[(k, t) for k, t in d['calls'] if k == 'direct' and isinstance(t, int)])
    ta = d['ta']
    calls = d['calls']
    regs_eff = d['eff']
    stk_r = [int(o) for rw, lab, o, z in regs_eff if lab == 'stk' and rw == 'R' and re.fullmatch(r'-?\d+', str(o))]
    nonstk = [(rw, lab) for rw, lab, o, z in regs_eff if lab != 'stk']
    j = jump_info(p, slot)
    if j:
        h['jump'] = j
        h['len'] = 2 + j['off'] + j['size']
        if not j['cond']:
            h['name'], h['cat'] = 'jmp', 'jump'
        else:
            nin = -int(h['sp']) if h['sp'] and h['sp'].lstrip('-').isdigit() else 0
            n = None
            if nin in (1, 2):
                n = ident_branch(p, slot, nin, j['base'] + fval(DEC_A, j['off'], j['size'], True))
            if n and nin == 1:
                n = {'inot': 'jz', 'qnot': 'jzq', 'dnotf': 'jzd', 'fnotf': 'jzf'}.get(n, 'jif.' + n)
            elif n:
                n = 'j' + n
            h['name'], h['cat'] = n or 'jcc', 'jump'
        return h
    if h['len'] is None and ta.get('end') == 'limit':
        # contador grande no operando (laco): repete com operandos pequenos so para medir o tamanho
        t2 = p.m.run(slot, bytes([2, 0, 1, 0, 1, 0, 1, 0]), ret0=True)
        if t2.get('end') == 'next' and 2 <= t2['len'] <= 64:
            h['len'] = t2['len']; h['len_note'] = 'medido com operandos pequenos'
    if h['len'] is None and ta.get('end') == 'limit':
        k = static_len(p.e, h['handler'])
        if k:
            h['len'] = k; h['len_note'] = 'estatico: 1a leitura [rsi+K] do proximo operando'
    if h['len'] is None or h['len'] > 64 or h['len'] < 2:
        # retorno: o quadro muda e o pc vem do quadro anterior
        if ta['frame'] != R['FRAME']:
            h['len'] = None
            h['name'], h['cat'] = 'ret', 'call'
            return h
        h['name'], h['cat'] = None, None
        return h
    # chamada de nativa: call via registrador com destino = campo dword + base (0x03DE745C)
    for c in calls:
        if c[0] == 'reg' and c[1] == fval(DEC_A, 0, 4):
            h['name'], h['cat'] = 'native', 'native'
            h['native'] = dict(fn_field=0, argc_field=1, retc_field=2)
            return h
    if any(c[0] == 'direct' and c[1] == CALL_ROUTINE for c in calls):
        h['name'], h['cat'] = 'call', 'call'
        return h
    onlystk = not [x for x in nonstk if x[1] not in ('NULL',)]
    pure = onlystk and not calls
    if onlystk and h['sp'] == '0' and not regs_eff and not calls:
        # nao toca nada: so avanca o pc (os bytes de operando sao enchimento)
        h['name'], h['cat'] = 'nop' if h['len'] == 2 else f'nop{h["len"]}', 'stack'
        return h
    if h['sp'] == '1' and any(lab == 'PROG' and o == '0xf0' for rw, lab, o, z in regs_eff) and d['fields']:
        h['name'], h['cat'] = 'push.pool', 'push'     # empilha [prog+0xF0] + f0 (0x03DE76A7..C9)
        h['pool_field'] = 0
        return h
    if onlystk and not d['fields']:
        if h['sp'] == '-1' and stk_r and min(stk_r) == -2:
            n = ident_binary(p, slot)
            if n: h['name'], h['cat'] = n, 'arith'; return h
        if h['sp'] == '-2' and stk_r and min(stk_r) == -3:
            n = ident3(p, slot)
            if n: h['name'], h['cat'] = n, 'arith'; return h
        if h['sp'] == '0' and stk_r and min(stk_r) == -1:
            n = ident_unary(p, slot)
            if n: h['name'], h['cat'] = n, 'arith'; return h
    if pure and h['sp'] == '-1' and not regs_eff and not d['fields']:
        h['name'], h['cat'] = 'drop', 'stack'
        return h
    if pure and not regs_eff and h['sp'] and re.fullmatch(r'-1?\*?f\d', h['sp']):
        h['name'], h['cat'] = 'dropn', 'stack'      # desce o topo f0 celulas
        return h
    if pure and h['sp'] == '1' and not stk_r:
        p.run(slot, DEC_A)
        v = p.out_cells(None, 1)[0]
        p.run(slot, DEC_B)
        vb = p.out_cells(None, 1)[0]
        if v == vb:
            h['imm'] = v
            h['name'] = f'push {s32(v) if v < 1 << 32 else s64(v)}' if v < 1 << 32 and abs(s32(v)) < 0x10000 else f'push {v:#x}'
        else:
            h['name'] = 'push.imm' + str(8 * d['fields'][0][1]) if d['fields'] else 'push.imm'
        h['cat'] = 'push'
        return h
    # generico, pelos objetos tocados
    ps = pseudo
    labs = [lab for rw, lab, o, z in regs_eff]
    wl = [(rw, lab, o) for rw, lab, o, z in regs_eff]
    cat = None
    if any(l == 'REGS' for l in labs) or '&L[' in ps: cat = 'local'
    elif any(l.startswith('FRAME.18') for l in labs) or '&V[' in ps: cat = 'framevar'
    elif any(l.startswith(('PROG.148', 'CTX.20', 'CTX.18')) for l in labs): cat = 'module'
    elif any(re.match(r's\d', l) for l in labs): cat = 'memory'
    elif any(rw == 'W' and (lab == 'CTX' and o == '0x70' or lab == 'FRAME' and o in ('0x10', '0x18')) for rw, lab, o in wl): cat = 'frame'
    elif calls: cat = 'helper'
    elif onlystk and regs_eff: cat = 'stack'
    h['cat'] = cat
    h['name'] = (cat + '.' + short(ps)) if cat else None
    return h


def short(ps):
    """apelido curto a partir do pseudo-codigo"""
    first = ps.split(';')[0].strip() if ps else ''
    if not first: return 'op'
    lhs, _, rhs = first.partition(' = ')
    if lhs.startswith('push'): return 'push(' + rhs + ')'
    if rhs.startswith('t') and rhs[1:].isdigit(): return 'store(' + lhs + ')'
    return lhs + '=' + rhs


def main(out='handlers.json'):
    p = Probe()
    allh = []
    for s in range(len(p.e.table)):
        h = classify(p, s)
        allh.append(h)
        print(f"{s:3} {h['handler']:#x} len={h['len']} sp={h['sp']} f={h['fields']} {h['name']} [{h['cat']}] | {h['pseudo'][:90]}", file=sys.stderr)
    meta = dict(exe_sha256_prefix='e95020b2', table_rva=p.e.vm_consts['table'], slots=len(allh),
                distinct_handlers=len(set(p.e.table)))
    json.dump(dict(meta=meta, slots=allh), open(os.path.join(os.path.dirname(os.path.abspath(__file__)), out), 'w'), indent=0)


if __name__ == '__main__':
    main()
