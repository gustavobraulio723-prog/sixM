"""Executa cada manipulador da VM isolado no unicorn, com um estado falso marcado, e registra o que
ele faz: tamanho da instrucao, delta da pilha da VM, leituras/escritas por objeto, chamadas.

Objetos: CTX (contexto da VM, rcx do interpretador), FRAME (quadro, [CTX+0x48]), PROG (programa,
[FRAME+0x08] = [rsp+0x50]), REGS ([FRAME+0x10]), CODE, celulas da pilha da VM (s1 = topo) e, para
qualquer ponteiro de 8 bytes lido de memoria zerada de um objeto, um objeto novo "pai.+off" criado na
hora (grafo preguicoso). Assim cada acesso tem um caminho simbolico (ex.: PROG.148.18 +0x10).
Base da classificacao automatica (classify.py)."""
import struct
import unicorn as U
from unicorn import x86_const as X
from exe import Exe, INTERP

NEXT = 0x03DE266B        # "movzx eax, word ptr [rsi]": despacho comum (jmp [r12+rbx*8] em 0x03DE267A)
INTERP_END = 0x03DE9BAB  # fim da funcao 0x03DE2550 (.pdata)

R = dict(CTX=0x10000000, FRAME=0x11000000, CODE=0x12000000, REGS=0x13000000, VSTK=0x14000000,
         PROG=0x15000000, NSTK=0x16000000, TLS=0x17000000, VPTR=0x18000000, CALLRET=0x19000000)
RSIZE = 0x1000000
LAZY = 0x40000000
LAZY_OBJ = 0x80000
LAZY_N = 512
VSTK_TOP = R['VSTK'] + 0x8000
CODE_AT = R['CODE'] + 0x1000
VPTR_OBJ = 0x10000      # celula i (1 = topo) aponta para VPTR + i*VPTR_OBJ quando o teste pede ponteiros
FAKE32 = 0x40000000     # dword lido de memoria zerada de objeto: valor grande (passa checagens de limite)


class Emu:
    def __init__(self, exe=None):
        self.e = exe or Exe()
        e = self.e
        self.uc = uc = U.Uc(U.UC_ARCH_X86, U.UC_MODE_64)
        img = 0xB070000
        uc.mem_map(e.base, img)
        for s in e.pe.sections:
            raw = e.data[s.PointerToRawData:s.PointerToRawData + s.SizeOfRawData]
            uc.mem_write(e.base + s.VirtualAddress, raw[:min(len(raw), img - s.VirtualAddress)])
        for b in R.values():
            uc.mem_map(b, RSIZE)
        uc.mem_map(LAZY, LAZY_OBJ * LAZY_N)
        uc.mem_map(0, 0x100000)
        self.inscache = {}
        self.dirty = set()
        self.img_restore = {}
        uc.hook_add(U.UC_HOOK_CODE, self._code)
        uc.hook_add(U.UC_HOOK_MEM_READ | U.UC_HOOK_MEM_WRITE, self._mem)
        uc.hook_add(U.UC_HOOK_MEM_UNMAPPED, self._unmapped)
        uc.hook_add(U.UC_HOOK_INTR, self._intr)

    # ------------------------------------------------------------ objetos
    def where(self, addr):
        """(rotulo, deslocamento) de um endereco"""
        if LAZY <= addr < LAZY + LAZY_OBJ * LAZY_N:
            i, o = divmod(addr - LAZY, LAZY_OBJ)
            if i < len(self.lazy):
                return self.lazy[i], o
        for k, b in R.items():
            if b <= addr < b + RSIZE:
                o = addr - b
                if k == 'VPTR':
                    i, o = divmod(o, VPTR_OBJ)
                    return f's{i}', o
                if k == 'VSTK':
                    return 'stk', (o - (VSTK_TOP - b)) // 8 if o % 8 == 0 else (o - (VSTK_TOP - b)) / 8
                if k == 'CODE':
                    return 'CODE', o - (CODE_AT - b)
                return k, o
        if self.e.base <= addr < self.e.base + 0xB070000:
            return 'IMG', addr - self.e.base
        if addr < 0x100000:
            return 'NULL', addr
        return 'OTHER', addr

    LAZY_PARENTS = ('CTX', 'FRAME', 'PROG')

    def _lazy_parent(self, label):
        return label in self.LAZY_PARENTS or label.startswith('s') and label[1:].isdigit() or label.startswith(self.LAZY_PARENTS + ('s',)) and '.' in label

    # ------------------------------------------------------------ hooks
    def _ins(self, a):
        i = self.inscache.get(a)
        if i is None:
            i = next(self.e.md.disasm(bytes(self.uc.mem_read(a, 16)), a), None)
            self.inscache[a] = i
        return i

    def _code(self, uc, addr, size, _):
        t = self.t
        t['n'] += 1
        rva = addr - self.e.base
        if t['n'] > 4000:
            t['end'] = 'limit'; uc.emu_stop(); return
        if rva == NEXT and t['n'] > 1:
            t['end'] = 'next'; t['next'] = uc.reg_read(X.UC_X86_REG_RSI); uc.emu_stop(); return
        if not (INTERP <= rva < INTERP_END):
            t['end'] = 'out'; t['out'] = rva; uc.emu_stop(); return
        i = self._ins(addr)
        if i is None:
            return
        m = i.mnemonic
        if m == 'ret':
            t['end'] = 'ret'; uc.emu_stop(); return
        if m == 'call':
            op = i.operands[0]
            if op.type == 2:
                tgt = op.imm - self.e.base; kind = 'direct'
            elif op.type == 1:
                tgt = uc.reg_read(self._reg(i.reg_name(op.reg))); kind = 'reg'
            else:
                kind = 'mem'; tgt = self._ea(i, op)
            regs = [uc.reg_read(r) for r in (X.UC_X86_REG_RCX, X.UC_X86_REG_RDX, X.UC_X86_REG_R8, X.UC_X86_REG_R9)]
            t['calls'].append(dict(at=rva, kind=kind, tgt=tgt, args=regs))
            uc.reg_write(X.UC_X86_REG_RAX, 0 if self.ret0 else R['CALLRET'] + 0x100 * len(t['calls']))
            uc.reg_write(X.UC_X86_REG_RIP, addr + size)
        if m in ('ud2', 'int3'):
            t['end'] = m; uc.emu_stop()

    @staticmethod
    def _reg(name):
        return getattr(X, 'UC_X86_REG_' + name.upper())

    def _mem(self, uc, access, addr, size, value, _):
        lab, o = self.where(addr)
        if lab == 'NSTK':
            o2 = addr - self.rsp0
            if not (0x30 <= o2 < 0x40):
                return
            lab, o = 'OPND', o2 - 0x30
        if lab in ('TLS',):
            return
        w = access == U.UC_MEM_WRITE
        rip = uc.reg_read(X.UC_X86_REG_RIP) - self.e.base
        if w:
            value &= (1 << (8 * size)) - 1 if size <= 8 else -1
            if lab == 'IMG':
                # escrita em global do exe: guarda o original para restaurar depois
                self.img_restore.setdefault(addr, bytes(uc.mem_read(addr, size)))
            else:
                self.dirty.add(addr & ~0xFFF)
                self.dirty.add((addr + size - 1) & ~0xFFF)
        else:
            cur = bytes(uc.mem_read(addr, size))
            if self._lazy_parent(lab) and not any(cur) and (addr, size) not in self.written:
                if size == 8 and addr % 8 == 0 and len(self.lazy) < LAZY_N:
                    p = LAZY + LAZY_OBJ * len(self.lazy)
                    self.lazy.append(f'{lab}.{o:x}')
                    uc.mem_write(addr, struct.pack('<Q', p)); self.dirty.add(addr & ~0xFFF)
                    cur = struct.pack('<Q', p)
                elif size == 4 and self.fake32:
                    uc.mem_write(addr, struct.pack('<I', FAKE32)); self.dirty.add(addr & ~0xFFF)
                    cur = struct.pack('<I', FAKE32)
            value = int.from_bytes(cur, 'little')
        if w:
            self.written.add((addr, size))
        self.t['mem'].append((rip, 'W' if w else 'R', lab, o, size, value))

    def _intr(self, uc, intno, _):
        # excecao da CPU (ex.: divisao por zero): para limpo, sem deixar o unicorn em estado ruim
        self.t['end'] = f'intr{intno}'
        uc.emu_stop()

    def _unmapped(self, uc, access, addr, size, value, _):
        base = addr & ~0xFFFF
        try:
            uc.mem_map(base, 0x10000)
        except Exception:
            return False
        self.t['wild'].append(addr)
        return True

    # instrucoes AVX/FMA que o unicorn 2.1 nao tem: emuladas aqui (so as que os manipuladores usam)
    def _soft(self, rip):
        import struct as S
        uc = self.uc
        i = self._ins(rip)
        if i is None:
            return False
        m = i.mnemonic
        ops = i.operands

        def rd(op, n):
            if op.type == 3:
                a = self._ea(i, op)
                b = bytes(uc.mem_read(a, n))
                lab, o = self.where(a)
                if lab not in ('IMG', 'NSTK'):
                    self.t['mem'].append((rip - self.e.base, 'R', lab, o, n, int.from_bytes(b[:8], 'little')))
                return b
            v = uc.reg_read(self._xreg(i.reg_name(op.reg)))
            return int(v).to_bytes(32, 'little')[:n]

        def wr(op, b):
            name = i.reg_name(op.reg)
            n = 32 if name.startswith('ymm') else 16
            b = b.ljust(n, b'\0')
            uc.reg_write(self._xreg(name), int.from_bytes(b[:n], 'little'))
        dst = ops[0]
        wide = i.reg_name(dst.reg).startswith('ymm') if dst.type == 1 else False
        n = 32 if wide else 16
        f = lambda b: list(S.unpack('<%df' % (len(b) // 4), b))
        pk = lambda l: S.pack('<%df' % len(l), *l)
        if m in ('vmovups', 'vmovaps', 'vmovdqu', 'vmovdqa') and dst.type == 1:
            wr(dst, rd(ops[1], n))
        elif m in ('vmovups', 'vmovaps', 'vmovdqu', 'vmovdqa') and dst.type == 3:
            src = rd(ops[1], 32)[:32 if i.reg_name(ops[1].reg).startswith('ymm') else 16]
            uc.mem_write(self._ea(i, dst), src)
        elif m == 'vbroadcastss':
            wr(dst, rd(ops[1], 4) * (n // 4))
        elif m == 'vpbroadcastq':
            wr(dst, rd(ops[1], 8) * (n // 8))
        elif m.startswith('vfmadd') or m.startswith('vfmsub') or m.startswith('vfnmadd') or m.startswith('vfnmsub'):
            order = m[-5:-2] if m[-2:] in ('ss', 'ps') else None
            sc = m.endswith('ss')
            a, b, c = (f(rd(o, 4 if sc else n)) for o in ops)
            regs = {'1': a, '2': b, '3': c}
            x, y, z = regs[order[0]], regs[order[1]], regs[order[2]]
            neg = 'nm' in m; sub = 'sub' in m
            res = [(-(p * q) if neg else p * q) + (-r if sub else r) for p, q, r in zip(x, y, z)]
            if sc:
                res = res[:1] + a[1:4] if len(a) >= 4 else res
                wr(dst, pk(res) + rd(dst, 16)[4 * len(res):16])
            else:
                wr(dst, pk(res))
        else:
            return False
        uc.reg_write(X.UC_X86_REG_RIP, rip + i.size)
        return True

    def _ea(self, i, op):
        uc = self.uc
        a = op.mem.disp
        if op.mem.base == 41:
            return i.address + i.size + a
        if op.mem.base: a += uc.reg_read(self._reg(i.reg_name(op.mem.base)))
        if op.mem.index: a += uc.reg_read(self._reg(i.reg_name(op.mem.index))) * op.mem.scale
        return a & 0xFFFFFFFFFFFFFFFF

    @staticmethod
    def _xreg(name):
        return getattr(X, 'UC_X86_REG_' + name.upper())

    # ---------------------------------------------------------------- run
    def run(self, slot, dec=bytes(range(1, 9)), cell=lambda i: 0, fake32=True, code_tail=b'', ret0=False):
        """executa o manipulador do slot; cell(i) = valor da celula i da pilha (1 = topo)"""
        e, uc = self.e, self.uc
        for a, b in self.img_restore.items():
            uc.mem_write(a, b)
        self.img_restore = {}
        for a in self.dirty:
            uc.mem_write(a & ~0xFFF, b'\0' * 0x1000)
            if R['VPTR'] <= a < R['VPTR'] + RSIZE:
                uc.mem_write(a & ~0xFFF, b'\0' * 0x2000)
        self.dirty = set()
        for k in ('CTX', 'FRAME', 'PROG', 'REGS', 'TLS'):
            uc.mem_write(R[k], b'\0' * 0x2000)
        self.lazy = []
        self.written = set()
        self.fake32 = fake32
        self.ret0 = ret0
        q = lambda a, v: uc.mem_write(a, struct.pack('<Q', v & 0xFFFFFFFFFFFFFFFF))
        q(R['CTX'] + 0x48, R['FRAME'])
        q(R['FRAME'] + 0x00, CODE_AT)
        q(R['FRAME'] + 0x08, R['PROG'])
        q(R['FRAME'] + 0x10, R['REGS'])
        q(R['CTX'] + 0x10, 1)
        for i in range(0, 0x2000, 8):
            q(R['REGS'] + i, 0xC0000000 + i // 8)
        sp = VSTK_TOP
        uc.mem_write(sp - 0x4000, b'\0' * 0x8000)
        for i in range(1, 300):
            q(sp - 8 * i, cell(i))
        # objetos apontados pelas celulas (quando a celula e ponteiro marcado): bytes com padrao
        # nao nulo, para o fluxo de valores achar a origem de cada leitura
        for i in range(1, 9):
            b = R['VPTR'] + i * VPTR_OBJ
            uc.mem_write(b, bytes(((k * 37 + i * 11 + 1) & 0x7F) | 0x80 for k in range(0x2000)))
            self.dirty.add(b)
        q(R['CTX'] + 0x90, sp)
        tls = R['TLS']
        q(tls + 0x58, tls + 0x1000)
        uc.mem_write(tls + 0x1000, struct.pack('<Q', tls + 0x10000) * 0x200)
        uc.mem_write(tls + 0x10000, b'\0' * 0x4000)
        uc.mem_write(tls + 0x10000 + 8, b'\1')
        uc.msr_write(0xC0000101, tls)
        from descramble import Codec
        codec = Codec(e)
        op = e.op_of_slot[slot]
        dec = bytes(dec).ljust(16, b'\0')
        raw = codec.encode(dec[:8]) + (codec.encode2(dec[8:16]) if codec.encode2 else bytes(8))
        uc.mem_write(CODE_AT, op.to_bytes(2, 'little') + raw + code_tail + b'\0' * 64)
        rsp = R['NSTK'] + 0x80000
        self.rsp0 = rsp
        uc.mem_write(rsp, b'\0' * 0x1000)
        uc.mem_write(rsp + 0x30, dec[:8])
        q(rsp + 0x50, R['PROG'])
        q(rsp + 0x58, R['CTX'])
        q(rsp + 0x70, R['CTX'] + 0x90)
        q(rsp + 0x88, tls + 0x1270)
        q(rsp + 0x90, tls + 0x1470)
        regs = dict(RBP=R['CTX'], R13=R['CTX'] + 0x90, R12=e.base + e.vm_consts['table'], RSI=CODE_AT + 2,
                    RBX=slot, RSP=rsp, RDI=op, RAX=0, RCX=0, RDX=0, R8=0, R9=0, R10=0, R11=0, R14=0,
                    R15=CODE_AT + 2)
        for k, v in regs.items():
            uc.reg_write(getattr(X, 'UC_X86_REG_' + k), v)
        uc.reg_write(X.UC_X86_REG_XMM6, int.from_bytes(struct.pack('<H', e.vm_consts['mul']) * 8, 'little'))
        self.t = t = dict(n=0, end=None, calls=[], mem=[], wild=[], slot=slot)
        pc = e.base + e.table[slot]
        for _ in range(64):
            try:
                uc.emu_start(pc, e.base + 0xB000000, count=6000)
                if t['end'] is None:
                    rip = uc.reg_read(X.UC_X86_REG_RIP)
                    if self._soft(rip):
                        t['soft'] = t.get('soft', 0) + 1
                        pc = uc.reg_read(X.UC_X86_REG_RIP)
                        continue
                break
            except U.UcError as ex:
                rip = uc.reg_read(X.UC_X86_REG_RIP)
                if ex.errno == U.UC_ERR_INSN_INVALID and self._soft(rip):
                    t['soft'] = t.get('soft', 0) + 1
                    pc = uc.reg_read(X.UC_X86_REG_RIP)
                    continue
                t['end'] = 'err:' + str(ex); t['err_rip'] = rip - e.base
                break
        top = struct.unpack('<Q', uc.mem_read(R['CTX'] + 0x90, 8))[0]
        t['sp_delta'] = (top - sp) // 8 if (top - sp) % 8 == 0 else None
        t['top'] = top
        t['frame'] = struct.unpack('<Q', uc.mem_read(R['CTX'] + 0x48, 8))[0]
        if t.get('next') is not None:
            t['len'] = t['next'] - CODE_AT
        return t

    def cells_after(self, n=4):
        t = self.t
        return [struct.unpack('<Q', self.uc.mem_read(t['top'] - 8 * i, 8))[0] for i in range(1, n + 1)]
