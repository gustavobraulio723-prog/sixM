import os, random, unittest
from exe import Exe
from descramble import descramble, make_scrambler, Codec

E = Exe()


def ref_simd(raw8, xor16, mul, shuf16):
    """modelo independente, lane por lane, das 4 instrucoes SIMD (sem atalhos)"""
    xmm = bytearray(16); xmm[:8] = raw8                    # vmovq zera a metade alta
    xmm = bytearray(a ^ b for a, b in zip(xmm, xor16))      # vpxor 128 bits
    w = [xmm[i] for i in range(8)]                          # vpmovzxbw: 8 bytes baixos
    w = [(v * mul) & 0xFFFF for v in w]                     # vpmullw: 16 bits baixos
    b = bytearray()
    for v in w: b += v.to_bytes(2, 'little')
    r = bytearray(16)
    for i in range(16):                                     # vpshufb
        r[i] = 0 if shuf16[i] & 0x80 else b[shuf16[i] & 15]
    return bytes(r[:8])


class T(unittest.TestCase):
    def test_constants_from_exe(self):
        c = E.vm_consts
        self.assertEqual(c['xor_at'], 0x06178EE0)
        self.assertEqual(c['mul_at'], 0x0615957C)
        self.assertEqual(c['shuf_at'], 0x0615C660)
        self.assertEqual(c['table'], 0x06553900)
        self.assertEqual(c['imul_k'], 0x3315)

    def test_descramble_matches_simd_model(self):
        c = E.vm_consts; rnd = random.Random(1)
        for _ in range(2000):
            raw = bytes(rnd.randrange(256) for _ in range(8))
            self.assertEqual(descramble(raw, c['xor'], c['mul'], c['shuf']),
                             ref_simd(raw, c['xor'], c['mul'], c['shuf']))

    def test_second_block(self):
        k = Codec(E)
        self.assertEqual(E.vm_consts['xor2_at'], 0x06178EF0)
        d = bytes(range(16, 32))
        self.assertEqual(k.decode16(k.encode(d[:8]) + k.encode2(d[8:])), d)

    def test_roundtrip(self):
        k = Codec(E); rnd = random.Random(2)
        for _ in range(1000):
            d = bytes(rnd.randrange(256) for _ in range(8))
            self.assertEqual(k.decode(k.encode(d)), d)

    def test_table(self):
        self.assertEqual(len(E.table), 530)
        self.assertEqual(len(E.op_of_slot), 530)
        self.assertEqual(E.op_of_slot[0], 0)

    def test_native_key_recipe(self):
        from natives import key_recipe, native_key, native_rva, ror32
        r = key_recipe(E)
        self.assertEqual((r['ror'], r['off_a'], r['off_b'], r['slot_rva']), (12, 0x24, 0x10, 0x098C1810))
        self.assertEqual(r['base_rva'], 0x01D109B0)
        pb = bytearray(0x40); pb[0x24:0x28] = (0x12345678).to_bytes(4, 'little'); pb[0x10:0x14] = (0x0F0F0F0F).to_bytes(4, 'little')
        k = native_key(r, bytes(pb))
        self.assertEqual(k, ror32(0x12345678, 12) ^ 0x0F0F0F0F)
        self.assertEqual(native_rva(r, k, k + 0x100), 0x01D109B0 + 0x100)


HJ = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'handlers.json')


@unittest.skipUnless(os.path.exists(HJ), 'rode classify.py antes')
class TH(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        import json
        cls.H = {h['slot']: h for h in json.load(open(HJ))['slots']}

    def test_known_semantics(self):
        H = self.H
        # conferidos a mao no disassembly (ver docs/script-vm.md)
        self.assertEqual(H[139]['cat'], 'native')            # 0x03DE7411: call r15 = f0 + [0x098C1810]
        self.assertEqual(H[139]['len'], 8)                   # 0x03DE7636: add rsi, 6
        self.assertEqual(H[156]['name'], 'jmp')              # 0x03DE6FF6: rsi += s32 f0
        self.assertEqual(H[156]['jump']['base'], 2)
        self.assertEqual(H[1]['pseudo'], 'push0 = L[f0]')    # 0x03DE2616: [[frame+0x10] + 8*f0]
        self.assertEqual(H[9]['pseudo'], 'L[f0] = t1')
        self.assertEqual(H[250]['name'], 'iadd')
        self.assertEqual(H[253]['name'], 'dadd')
        self.assertEqual(H[201]['name'], 'ieq')
        self.assertEqual(H[34]['name'], 'push 1')

    def test_len_static_vs_emulated(self):
        """o tamanho medido no emulador bate com a leitura estatica [rsi+K] onde as duas existem"""
        from classify import static_len
        bad = []
        n = 0
        for s, h in self.H.items():
            if not h['len'] or h.get('jump') or h.get('len_note'): continue
            k = static_len(E, h['handler'])
            if k is None: continue
            n += 1
            if k != h['len']: bad.append((s, h['len'], k))
        self.assertGreater(n, 300)
        self.assertLess(len(bad), n // 20, bad[:20])

    def test_disasm_synthetic(self):
        from disasm import Disasm
        d = Disasm(E)
        # programa sintetico com todos os slots de tamanho fixo; o desmontador tem de reler a mesma sequencia
        prog = b''; want = []
        for slot, h in sorted(d.slots.items()):
            if not h.get('len') or h.get('cat') == 'call' and h['name'] == 'ret': continue
            op = d.op_for_slot[slot]
            dec = bytes([3, 5, 2, 7, 6, 1, 9, 4])
            body = d.codec.encode(dec) + d.codec.encode2(dec)
            prog += op.to_bytes(2, 'little') + body[:h['len'] - 2]
            want.append(slot)
        got = [i.slot for i in d.decode(prog + b'\0' * 16, stop=len(prog))]
        self.assertEqual(got, want)
        # o operando decodificado tem de ser o que foi codificado
        i = d.decode(d.op_for_slot[1].to_bytes(2, 'little') + d.codec.encode(bytes([7] * 8)))[0]
        self.assertEqual(i.fields, [7])

    def test_dumpscript_end_to_end(self):
        """dumpscript sintetico no formato de proprio.rs -> listagem com salto e nativa resolvidos"""
        import io, tempfile, contextlib, struct
        from disasm import Disasm, main
        from natives import key_recipe, ror32
        d = Disasm(E)
        enc = lambda slot, dec, n: d.op_for_slot[slot].to_bytes(2, 'little') + d.codec.encode(dec)[:n - 2]
        prog_addr, code_addr, pool_addr = 0x7ff600000000, 0x7ff610000000, 0x7ff620000000
        pb = bytearray(0x400)
        struct.pack_into('<Q', pb, 0xE8, code_addr); struct.pack_into('<Q', pb, 0xF0, pool_addr)
        struct.pack_into('<I', pb, 0x24, 0x11111111); struct.pack_into('<I', pb, 0x10, 0x22222222)
        key = ror32(0x11111111, 12) ^ 0x22222222
        rva = 0x04504480                                       # PLAYER::PLAYER_PED_ID (tabela do cliente)
        f0 = (rva - 0x01D109B0 + key) & 0xFFFFFFFF
        code = enc(34, bytes(8), 2)                                         # push 1
        code += enc(139, struct.pack('<IBB', f0, 0, 1) + b'\0\0', 8)      # native
        code += enc(156, struct.pack('<i', -12) + bytes(4), 6)               # jmp para 0
        def hexblk(a, b):
            return ''.join(f'{a + i:016x}: ' + b[i:i + 32].hex() + '\n' for i in range(0, len(b), 32))
        txt = f'# multiSIX dumpscript 0x1234abcd thread 0x1 programa {prog_addr:#x} base 0x140000000\n'
        txt += '## programa (0x400)\n' + hexblk(prog_addr, bytes(pb))
        txt += f'## codigo [programa+0xe8] -> {code_addr:#x}\n' + hexblk(code_addr, code)
        with tempfile.NamedTemporaryFile('w', suffix='.txt', delete=False) as f:
            f.write(txt)
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            main([f.name])
        s = out.getvalue()
        self.assertIn('push 1', s)
        self.assertIn(f'native rva {rva:#010x}', s)
        self.assertIn('PLAYER::PLAYER_PED_ID', s)
        self.assertIn('-> 00000000', s)


if __name__ == '__main__':
    unittest.main()
