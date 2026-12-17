"""Leitura do game_scarlett_master.exe (build Xbox 1.0.2.1, SHA-256 e95020b2...).

Tudo que o desmontador usa sai daqui: nada de constante digitada a mao, exceto os
enderecos (RVA) das instrucoes do interpretador 0x03DE2550, de onde as constantes
sao lidas (os operandos rip-relativos sao recalculados com capstone).
"""
import os, struct, hashlib, functools
import pefile, capstone

EXE_SHA_PREFIX = 'e95020b2'
DEFAULT_EXE = os.environ.get('SIXM_EXE', '/tmp/claude-0/s/640895962675/scratchpad/gc/game_scarlett_master.exe')

INTERP = 0x03DE2550          # interpretador (thread-proprio.md v83t)
DESCR_AT = 0x03DE2576        # bloco de descodificacao do 1o operando (0x03DE258D..BA)
DISPATCH_AT = 0x03DE25D7     # lea r12,[tabela] ... imul 0x3315 ... jmp [r12+rbx*8]


class Exe:
    def __init__(self, path=DEFAULT_EXE, check=True):
        self.path = path
        self.data = open(path, 'rb').read()
        if check:
            h = hashlib.sha256(self.data).hexdigest()
            if not h.startswith(EXE_SHA_PREFIX):
                raise SystemExit(f'exe errado: sha256 {h[:16]} (esperado {EXE_SHA_PREFIX}...)')
        self.pe = pefile.PE(path, fast_load=True)
        self.base = self.pe.OPTIONAL_HEADER.ImageBase
        self.md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
        self.md.detail = True

    def off(self, rva):
        for s in self.pe.sections:
            if s.VirtualAddress <= rva < s.VirtualAddress + max(s.Misc_VirtualSize, s.SizeOfRawData):
                return rva - s.VirtualAddress + s.PointerToRawData
        raise ValueError(hex(rva))

    def read(self, rva, n):
        o = self.off(rva)
        return self.data[o:o + n]

    def q(self, rva):
        return struct.unpack('<Q', self.read(rva, 8))[0]

    def dis(self, rva, n=40):
        return list(self.md.disasm(self.read(rva, n * 15), rva))[:n]

    @staticmethod
    def riprel(ins):
        """endereco efetivo de um operando [rip+disp] (RVA)"""
        for op in ins.operands:
            if op.type == capstone.x86.X86_OP_MEM and op.mem.base == capstone.x86.X86_REG_RIP:
                return ins.address + ins.size + op.mem.disp
        return None

    @functools.cached_property
    def vm_consts(self):
        """Le as constantes da descodificacao de operandos e do despacho direto das instrucoes."""
        r = {}
        for ins in self.dis(DESCR_AT, 30):
            m = ins.mnemonic
            if m == 'vpbroadcastw': r['mul_at'] = self.riprel(ins)
            elif m == 'vpxor': r['xor_at'] = self.riprel(ins)
            elif m == 'vpshufb': r['shuf_at'] = self.riprel(ins)
            elif m == 'imul' and len(ins.operands) == 3 and 'imul_k' not in r:
                r['imul_k'] = ins.operands[2].imm   # imul eax, edi, K (indice do despacho)
            elif m == 'lea' and ins.op_str.startswith('r12'):
                r['table'] = self.riprel(ins)
            elif m == 'jmp':
                break
        r['xor'] = self.read(r['xor_at'], 16)
        # instrucoes com mais de 8 bytes de operando: o 2o bloco de 8 (pc+10) usa outro xor (ex.: 0x03DE6BCE,
        # manipulador do slot 50); acha todos os vpxor rip-relativos do interpretador
        xs = set()
        for ins in self.md.disasm(self.read(INTERP, 0x7700), INTERP):
            if ins.mnemonic == 'vpxor':
                a = self.riprel(ins)
                if a is not None: xs.add(a)
        others = sorted(xs - {r['xor_at']})
        if len(others) == 1:
            r['xor2_at'] = others[0]
            r['xor2'] = self.read(others[0], 16)
        r['mul'] = struct.unpack('<H', self.read(r['mul_at'], 2))[0]
        r['shuf'] = self.read(r['shuf_at'], 16)
        return r

    @functools.cached_property
    def table(self):
        """tabela de despacho: entradas validas = as que apontam para dentro do interpretador"""
        c = self.vm_consts
        out = []
        i = 0
        while True:
            v = self.q(c['table'] + 8 * i) - self.base
            if not (INTERP <= v < INTERP + 0x10000):
                break
            out.append(v)
            i += 1
        return out

    def slot_of(self, op):
        return (op * self.vm_consts['imul_k']) & 0xFFFF

    @functools.cached_property
    def op_of_slot(self):
        n = len(self.table)
        return {self.slot_of(op): op for op in range(65536) if self.slot_of(op) < n}
