#!/usr/bin/env python3
"""Procura, SÓ PARA LEITURA, dados de UI (menu de pausa / layout) dentro de um RPF9 do GTA VI.

NÃO escreve no RPF (abre com 'rb'; recusa pasta de saída que não esteja vazia ou que fique ao lado do RPF).
NÃO precisa da chave do TOC: os dados dos arquivos são streams zlib comuns no meio do RPF (docs/dados-do-jogo.md),
então varre o arquivo atrás de cabeçalhos zlib (78 01 / 78 5E / 78 9C / 78 DA), descomprime os que fecham certo e guarda
os que contêm marcas de UI. O NOME do arquivo dentro do RPF não é conhecido (TOC criptografado): o índice dá o
deslocamento e as marcas achadas.

Uso (Python 3.8+, só biblioteca padrão):
    python3 -I rpf_ui_scan.py <arquivo.rpf> <pasta_de_saida_vazia> [--marca TEXTO ...] [--max 400] [--so-contar]

Marcas padrão: rage__fwui, rage__fwuiStackPanel, uiCondition, uiConditionStore, visibilityConditions, helpDataset,
PAUSE, pause, Settings, SETTINGS, Children.

Saída: <saida>/NNNN_<offset hex>.bin (conteúdo descomprimido) e <saida>/indice.tsv (offset, tamanho zlib, tamanho
descomprimido, marcas). Para o menu de pausa o alvo é uma lista com 7 filhos terminando em `rage__fwuiStackPanel`
(ver docs/menu-esc.md).

Observação do tamanho: `data.rpf` do jogo tem ~481 MB; a ferramenta lê por mmap e não carrega tudo na memória.
"""
import mmap
import os
import re
import sys
import zlib

MARCAS_PADRAO = [
    b"rage__fwui", b"rage__fwuiStackPanel", b"uiCondition", b"uiConditionStore", b"visibilityConditions",
    b"helpDataset", b"PAUSE", b"pause", b"Settings", b"SETTINGS", b"Children",
]
CABECALHO = re.compile(rb"\x78[\x01\x5e\x9c\xda]")
JANELA = 16 * 1024 * 1024  # máximo lido de cada stream


def cabecalho_rpf(m):
    if m[:4] != b"9FPR":  # u32 little-endian 0x52504639
        return "magia %r (esperado 9FPR = RPF9)" % bytes(m[:4])
    tam_toc = int.from_bytes(m[4:8], "little")
    return "RPF9, cabecalho+TOC %d bytes (criptografado a partir de 0x60; nao usado aqui)" % tam_toc


def varrer(m, marcas, so_contar, maximo, saida):
    achados = []
    total = 0
    for h in CABECALHO.finditer(m):
        ini = h.start()
        d = zlib.decompressobj()
        try:
            dados = d.decompress(m[ini:ini + JANELA])
        except zlib.error:
            continue
        if not d.eof or len(dados) < 16:
            continue
        total += 1
        usadas = [x.decode() for x in marcas if x in dados]
        if not usadas:
            continue
        comp = JANELA - len(d.unused_data) if len(m) - ini > JANELA else len(m) - ini - len(d.unused_data)
        achados.append((ini, comp, len(dados), usadas))
        if not so_contar:
            nome = "%04d_%x.bin" % (len(achados), ini)
            with open(os.path.join(saida, nome), "wb") as f:
                f.write(dados)
        if len(achados) >= maximo:
            break
    return total, achados


def main(argv):
    args = argv[1:]
    marcas = list(MARCAS_PADRAO)
    maximo = 400
    so_contar = False
    pos = []
    i = 0
    while i < len(args):
        a = args[i]
        if a == "--marca" and i + 1 < len(args):
            marcas.append(args[i + 1].encode())
            i += 2
        elif a == "--max" and i + 1 < len(args):
            maximo = int(args[i + 1])
            i += 2
        elif a == "--so-contar":
            so_contar = True
            i += 1
        else:
            pos.append(a)
            i += 1
    if len(pos) != 2:
        print(__doc__)
        return 2
    rpf, saida = pos
    if not os.path.isfile(rpf):
        print("arquivo nao existe:", rpf)
        return 2
    if os.path.exists(saida) and os.listdir(saida):
        print("a pasta de saida precisa estar vazia:", saida)
        return 2
    if os.path.dirname(os.path.abspath(saida)) == os.path.dirname(os.path.abspath(rpf)):
        print("a saida nao pode ficar na mesma pasta do RPF (nao mexer na pasta do jogo):", saida)
        return 2
    if not so_contar:
        os.makedirs(saida, exist_ok=True)
    with open(rpf, "rb") as f:
        with mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as m:
            print(os.path.basename(rpf), len(m), "bytes;", cabecalho_rpf(m))
            total, achados = varrer(m, marcas, so_contar, maximo, saida)
    print("streams zlib validos:", total, "| com marcas de UI:", len(achados))
    linhas = ["offset\tzlib\tdescomprimido\tmarcas"]
    for ini, comp, tam, usadas in achados:
        linhas.append("%#x\t%d\t%d\t%s" % (ini, comp, tam, ",".join(usadas)))
    print("\n".join(linhas[:60]))
    if not so_contar:
        with open(os.path.join(saida, "indice.tsv"), "w") as f:
            f.write("\n".join(linhas) + "\n")
        print("gravado em", saida)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
