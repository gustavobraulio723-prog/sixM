"""Extrai os streams zlib (78 DA / 78 9C / 78 01) de um RPF9 sem abrir o TOC (que e criptografado;
os dados dos arquivos nao sao: dados-do-jogo.md). Grava <saida>/<offset>.bin."""
import sys, os, zlib


def streams(data):
    i = 0
    n = len(data)
    while True:
        j = min([x for x in (data.find(b'\x78\xda', i), data.find(b'\x78\x9c', i), data.find(b'\x78\x01', i)) if x >= 0], default=-1)
        if j < 0: return
        d = zlib.decompressobj()
        try:
            chunk = data[j:j + 0x400000]
            out = d.decompress(chunk)
            if d.eof and len(out) >= 16:
                yield j, out
                i = j + len(chunk) - len(d.unused_data)
                continue
        except zlib.error:
            pass
        i = j + 1


if __name__ == '__main__':
    src, dst = sys.argv[1], sys.argv[2]
    os.makedirs(dst, exist_ok=True)
    data = open(src, 'rb').read()
    k = 0
    for off, b in streams(data):
        open(os.path.join(dst, f'{off:08x}.bin'), 'wb').write(b); k += 1
    print(k, 'streams')
