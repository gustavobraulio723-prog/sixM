"""Desmontador da VM de script do GTA VI (build Xbox 1.0.2.1, exe e95020b2...).

Uso:
  python3 disasm.py dumpscript-XXXXXXXX.txt [--sem] [--max N] > story000.asm
  python3 disasm.py --raw codigo.bin [--base 0]          (buffer cru de codigo)

Le handlers.json (gerado por classify.py) para tamanho, campos e nome de cada slot.
--sem: para cada instrucao, executa o manipulador no emulador com os operandos reais e imprime
o efeito (pseudo-codigo com os numeros reais). Mais lento; usa cache."""
import os, sys, json, re, struct, argparse
from exe import Exe
from descramble import Codec
import natives as NT

HERE = os.path.dirname(os.path.abspath(__file__))
SWITCH_HANDLER = 0x03DE58D7   # pop v; se v < f0: destino = inicio + 2 + s32(pool[f1 + 4*v]); senao segue (0x03DE58D7..0x03DE590D)


class Ins:
    __slots__ = ('off', 'op', 'slot', 'len', 'dec', 'fields', 'h', 'text', 'target', 'targets', 'note')

    def __init__(self, **k):
        for s in self.__slots__: setattr(self, s, k.get(s))


class Disasm:
    def __init__(self, exe=None, handlers=None):
        self.e = exe or Exe()
        self.codec = Codec(self.e)
        js = json.load(open(handlers or os.path.join(HERE, 'handlers.json')))
        self.slots = {h['slot']: h for h in js['slots']}
        self.op_for_slot = self.e.op_of_slot
        self.slot_of_op = {op: s for s, op in self.e.op_of_slot.items()}
        self.recipe = NT.key_recipe(self.e)
        self.natives = NT.repo_natives()
        self.native_key = None
        self.pool = None       # bytes de [prog+0xF0] (tabelas de switch)
        self._emu = None
        self._semcache = {}

    # --------------------------------------------------------------- decodificacao
    def decode(self, code, start=0, stop=None):
        stop = len(code) if stop is None else stop
        pc = start
        out = []
        while pc + 2 <= stop:
            op = int.from_bytes(code[pc:pc + 2], 'little')
            slot = self.slot_of_op.get(op)
            h = self.slots.get(slot) if slot is not None else None
            raw = code[pc + 2:pc + 18].ljust(16, b'\0')
            dec = self.codec.decode16(raw)
            if h is None or not h.get('len'):
                n = 2 if h is None else self._len_unknown(h)
                ins = Ins(off=pc, op=op, slot=slot, len=n, dec=dec, fields=[], h=h)
                out.append(ins)
                pc += n
                continue
            ins = Ins(off=pc, op=op, slot=slot, len=h['len'], dec=dec, h=h,
                      fields=[int.from_bytes(dec[o:o + z], 'little') for o, z in h['fields']])
            self._annotate(ins)
            out.append(ins)
            pc += h['len']
        return out

    def _len_unknown(self, h):
        # 'ret' e outros sem tamanho fixo: o fluxo nao continua na proxima instrucao; tamanho 2
        return 2

    def _annotate(self, ins):
        h = ins.h
        j = h.get('jump')
        if j:
            rel = int.from_bytes(ins.dec[j['off']:j['off'] + j['size']], 'little', signed=True)
            ins.target = ins.off + j['base'] + rel
        if h.get('cat') == 'native' and self.native_key is not None:
            rva = NT.native_rva(self.recipe, self.native_key, ins.fields[0])
            nm = self.natives.get(rva)
            ins.note = f'native rva {rva:#010x}' + (f' {nm[0]} ({nm[1]:#018x})' if nm else '') + f' args={ins.fields[1]} rets={ins.fields[2]}'
        elif h.get('cat') == 'native':
            ins.note = f'native campo {ins.fields[0]:#x} args={ins.fields[1]} rets={ins.fields[2]} (sem prog+0x10/+0x24: rode com dump)'
        if h['handler'] == SWITCH_HANDLER and self.pool is not None:
            n, off = int.from_bytes(ins.dec[0:4], 'little'), int.from_bytes(ins.dec[4:8], 'little')
            ts = []
            for v in range(min(n, 4096)):
                b = self.pool[off + 4 * v: off + 4 * v + 4]
                if len(b) < 4: break
                ts.append(ins.off + 2 + struct.unpack('<i', b)[0])
            ins.targets = ts

    # --------------------------------------------------------------- semantica concreta
    def sem(self, ins):
        if ins.h is None: return ''
        key = (ins.slot, bytes(ins.dec))
        if key in self._semcache: return self._semcache[key]
        import effects
        from emu import Emu
        if self._emu is None: self._emu = Emu(self.e)
        m = self._emu
        old = effects.DEC_A
        try:
            effects.DEC_A = bytes(ins.dec)
            d = effects.describe(m, ins.slot)
            d['eff'] = []      # sem comparacao simbolica: numeros reais
            s = effects.render(d)
        finally:
            effects.DEC_A = old
        self._semcache[key] = s
        return s

    # --------------------------------------------------------------- texto
    def fmt(self, ins, with_sem=False):
        h = ins.h
        if h is None:
            return f'{ins.off:08x}  {ins.op:04x}        .dw {ins.op:#06x}    ; opcode invalido (slot >= {len(self.slots)})'
        name = h.get('name') or f"op{ins.slot}"
        flds = ' '.join(f'{v:#x}' if v > 9 else str(v) for v in ins.fields)
        s = f'{ins.off:08x}  {ins.op:04x} s{ins.slot:<3} {name:<22} {flds}'
        extra = []
        if ins.target is not None: extra.append(f'-> {ins.target:08x}')
        if ins.targets: extra.append('casos ' + ' '.join(f'{t:08x}' for t in ins.targets[:32]) + (' ...' if len(ins.targets) > 32 else ''))
        if ins.note: extra.append(ins.note)
        if with_sem:
            p = self.sem(ins)
            if p: extra.append(p)
        if h.get('cat') == 'call':
            extra.append(f'[{h["name"]}: ' + ('modulo f0, deslocamento f1' if h['name'] == 'call' and len(ins.fields) >= 2 else 'quadro anterior') + ']')
        return s + ('   ; ' + ' | '.join(extra) if extra else '')

    def listing(self, code, with_sem=False, base=0, stop=None):
        ins = self.decode(code, 0, stop)
        labels = {i.target for i in ins if i.target is not None}
        for i in ins:
            for t in (i.targets or []): labels.add(t)
        out = []
        for i in ins:
            if i.off in labels: out.append(f'L_{i.off:08x}:')
            out.append(self.fmt(i, with_sem))
        return out


# --------------------------------------------------------------- dumpscript (proprio.rs)
def parse_dump(path):
    """devolve (cabecalho dict, secoes {titulo: (endereco, bytes)}, mapa de memoria [(addr, bytes)])"""
    head = {}
    secs = {}
    cur = None
    for line in open(path, encoding='utf-8', errors='replace'):
        line = line.rstrip('\n')
        if line.startswith('# multiSIX dumpscript'):
            for k, v in re.findall(r'(thread|programa|base) (0x[0-9a-f]+)', line):
                head[k] = int(v, 16)
            m = re.search(r'dumpscript (0x[0-9a-f]+)', line)
            if m: head['hash'] = int(m.group(1), 16)
        elif line.startswith('## '):
            cur = line[3:]
            secs[cur] = [None, bytearray()]
        elif cur and re.match(r'^[0-9a-f]{16}: ', line):
            a, hx = line.split(': ', 1)
            if secs[cur][0] is None: secs[cur][0] = int(a, 16)
            secs[cur][1] += bytes.fromhex(hx.strip())
    return head, {k: (v[0], bytes(v[1])) for k, v in secs.items()}


class Mem:
    def __init__(self, secs):
        self.blocks = sorted((a, b) for a, b in secs.values() if a is not None)

    def read(self, addr, n):
        for a, b in self.blocks:
            if a <= addr and addr + n <= a + len(b):
                return b[addr - a:addr - a + n]
        return None

    def block_at(self, addr):
        best = None
        for a, b in self.blocks:
            if a <= addr < a + len(b) and (best is None or len(b) - (addr - a) > len(best)):
                best = b[addr - a:]
        return best

    def q(self, addr):
        b = self.read(addr, 8)
        return int.from_bytes(b, 'little') if b else None


PROG_CODE = 0xE8   # [prog+0xE8] = base do codigo (pc - [prog+0xE8] em 0x03DE74CB / 0x03DE581B)
PROG_POOL = 0xF0   # [prog+0xF0] = tabelas (switch 0x03DE58FA)


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument('arquivo')
    ap.add_argument('--raw', action='store_true', help='arquivo e o codigo cru')
    ap.add_argument('--sem', action='store_true', help='efeito concreto por instrucao (emulador)')
    ap.add_argument('--max', type=int, default=None, help='maximo de bytes de codigo')
    ap.add_argument('--key', type=lambda s: int(s, 0), default=None, help='chave de nativa (se nao vier do dump)')
    a = ap.parse_args(argv)
    d = Disasm()
    if a.raw:
        code = open(a.arquivo, 'rb').read()
        d.native_key = a.key
    else:
        head, secs = parse_dump(a.arquivo)
        mem = Mem(secs)
        prog = head['programa']
        pb = secs.get('programa (0x400)', (None, b''))[1]
        d.native_key = NT.native_key(d.recipe, pb) if pb else a.key
        cb = mem.q(prog + PROG_CODE)
        pool = mem.q(prog + PROG_POOL)
        code = mem.block_at(cb) if cb else None
        if pool: d.pool = mem.block_at(pool)
        print(f'; dumpscript hash {head.get("hash", 0):#010x} programa {prog:#x} codigo {cb:#x} ({len(code) if code else 0} bytes no dump) pool {pool or 0:#x}')
        print(f'; chave de nativa {d.native_key:#010x} (ror32(u32 prog+0x24,12) ^ u32 prog+0x10)')
        if not code:
            sys.exit('codigo nao esta no dump (precisa do dumpscript v83u+, que despeja [prog+0xE8] inteiro)')
    if a.max: code = code[:a.max]
    for line in d.listing(code, a.sem):
        print(line)


if __name__ == '__main__':
    main()
