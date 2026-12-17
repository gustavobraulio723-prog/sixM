"""Descodificacao dos 8 bytes de operando (reproduz 0x03DE258D..0x03DE25BA byte a byte).

    vmovq      xmm0, [pc+2]          ; 8 bytes crus
    vpxor      xmm0, xmm0, [XOR]     ; 16 bytes em 0x06178EE0 (so os 8 baixos importam)
    vpmovzxbw  xmm0, xmm0            ; 8 bytes -> 8 palavras de 16 bits
    vpmullw    xmm0, xmm0, MUL       ; MUL = palavra em 0x0615957C, difundida (vpbroadcastw)
    vpshufb    xmm0, xmm0, [SHUF]    ; mascara em 0x0615C660
    vmovq      [rsp+0x30], xmm0      ; 8 bytes descodificados
"""


def descramble(raw8, xor16, mul, shuf16):
    raw8 = bytes(raw8[:8]).ljust(8, b'\0')
    x = bytes(a ^ b for a, b in zip(raw8, xor16[:8]))          # vpxor (metade baixa)
    words = [(b * mul) & 0xFFFF for b in x]                      # vpmovzxbw + vpmullw
    prod = b''.join(w.to_bytes(2, 'little') for w in words)      # xmm de 16 bytes
    out = bytes(0 if s & 0x80 else prod[s & 0x0F] for s in shuf16)  # vpshufb
    return out[:8]                                               # vmovq


def make_scrambler(xor16, mul, shuf16):
    """inverso (para testes e para montar codigo de teste): so existe se a mascara pega o byte
    baixo de cada palavra (bytes 0,2,4,..,14) e mul e impar."""
    assert list(shuf16[:8]) == [0, 2, 4, 6, 8, 10, 12, 14] and mul & 1
    inv = pow(mul & 0xFF, -1, 256)
    return lambda dec8: bytes((((d * inv) & 0xFF) ^ x) for d, x in zip(dec8, xor16[:8]))


class Codec:
    def __init__(self, exe):
        c = exe.vm_consts
        self.xor, self.mul, self.shuf = c['xor'], c['mul'], c['shuf']
        self.encode = make_scrambler(self.xor, self.mul, self.shuf)

        self.xor2 = c.get('xor2')
        self.encode2 = make_scrambler(self.xor2, self.mul, self.shuf) if self.xor2 else None

    def decode(self, raw8):
        return descramble(raw8, self.xor, self.mul, self.shuf)

    def decode16(self, raw16):
        """operando de 16 bytes: 2o bloco com o xor de 0x06178EF0"""
        return self.decode(raw16[:8]) + descramble(raw16[8:16], self.xor2, self.mul, self.shuf)
