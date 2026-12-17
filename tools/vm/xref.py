"""Procura referencias rip-relativas a um RVA no .text (varredura vetorizada de disp32)."""
import sys, numpy as np
from exe import Exe


def xrefs(e, target, extra=(0, 1, 2, 4)):
    s = [s for s in e.pe.sections if s.Name.startswith(b'.text')][0]
    raw = np.frombuffer(e.data[s.PointerToRawData:s.PointerToRawData + s.Misc_VirtualSize], dtype=np.uint8)
    n = len(raw) - 4
    d = (raw[:n].astype(np.int64) | (raw[1:n + 1].astype(np.int64) << 8) | (raw[2:n + 2].astype(np.int64) << 16)
         | (raw[3:n + 3].astype(np.int64) << 24))
    d = np.where(d >= 2**31, d - 2**32, d)
    pos = np.arange(n, dtype=np.int64) + s.VirtualAddress
    out = []
    for k in extra:
        hit = np.nonzero(pos + 4 + k + d == target)[0]
        for h in hit:
            rva = int(pos[h])
            # acha a instrucao que contem esse disp: tenta comecos 1..10 bytes antes
            for back in range(1, 11):
                ins = next(e.md.disasm(e.read(rva - back, 16), rva - back), None)
                if ins and ins.size == back + 4 + k and e.riprel(ins) == target:
                    out.append(ins); break
    return out


if __name__ == '__main__':
    e = Exe()
    for a in sys.argv[1:]:
        for i in xrefs(e, int(a, 16)):
            print(f'{i.address:08X} {i.mnemonic} {i.op_str}')
