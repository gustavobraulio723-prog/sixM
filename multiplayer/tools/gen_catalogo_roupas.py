#!/usr/bin/env python3
"""Gera server-data/base-rp/resources/[rp]/rp-roupas/catalogo.lua a partir do catálogo de roupas do Kerosene.

Fonte (MIT): Kerosene (https://github.com/ACDevkit/Kerosene) src/wardrobe_catalog.inc, gerado por eles do catálogo
de itens do próprio jogo (catalog_sp, 6311 itens de roupa/cosmético) com os nomes em inglês do jogo.
Copyright (c) 2026 ACDevkit and the Kerosene contributors. Licença MIT (texto completo no cabeçalho do arquivo gerado).

Uso: python3 -I tools/gen_catalogo_roupas.py <kerosene>/src/wardrobe_catalog.inc <kerosene>/LICENSE <saida.lua>
Só entram as categorias de ROUPA (grupo 0, sem "Other") e itens sem a marca 16 ("never unlocked").
"""
import re
import sys

# nome em português (texto de tela nosso) para cada categoria do Kerosene, na ordem de kCats
PT = {
    "T-Shirts & Tops": "Camisetas e regatas", "Shirts": "Camisas", "Sweatshirts": "Moletons e suéteres",
    "Hoodies": "Moletons com capuz", "Jackets & Coats": "Jaquetas e casacos", "Vests & Gilets": "Coletes",
    "Bras & Bikini Tops": "Tops e sutiãs", "Bodysuits & Swimsuits": "Bodies e maiôs",
    "Dresses & Jumpsuits": "Vestidos e macacões", "Coveralls & Unitards": "Macacões de trabalho", "Pants": "Calças",
    "Shorts": "Shorts e bermudas", "Skirts": "Saias", "Bikini Bottoms & Leggings": "Biquínis e sungas",
    "Leggings": "Leggings", "Shoes": "Calçados", "Socks": "Meias", "Hats & Caps": "Chapéus e bonés",
    "Helmets": "Capacetes", "Masks": "Máscaras e bandanas", "Glasses": "Óculos",
    "Headphones & Earbuds": "Fones", "Necklaces & Chains": "Correntes e colares", "Watches": "Relógios",
    "Bracelets": "Pulseiras", "Rings": "Anéis", "Gloves": "Luvas", "Bags": "Bolsas e mochilas",
    "Body Armor": "Coletes à prova de bala", "Outfits & Uniforms": "Roupas completas e uniformes",
}


def lua_str(s):
    return "'" + s.replace("\\", "\\\\").replace("'", "\\'").replace("\n", " ") + "'"


def main(inc, lic, out):
    src = open(inc, encoding="utf-8").read()
    cats = re.findall(r'\{"([^"]*)", (\d), "([^"]*)", "([^"]*)"\},', src.split("static const char* const kStr")[0])
    strs_block = src.split("static const char* const kStr[] = {", 1)[1].split("\n};", 1)[0]
    strs = [bytes(m, "utf-8").decode("unicode_escape").encode("latin-1").decode("utf-8") for m in re.findall(r'^\s*"((?:[^"\\]|\\.)*)",\s*$', strs_block, re.M)]
    items_block = src.split("static const CatItem kItems[] = {", 1)[1].split("\n};", 1)[0]
    items = re.findall(r"\{0x([0-9A-F]{8})u, (\d+), (\d+), (\d+), (\d), (\d+), (\d+)\}", items_block)
    assert len(cats) == 43 and len(items) == 6311, (len(cats), len(items))
    usar = [i for i, c in enumerate(cats) if c[1] == "0" and c[0] != "Other"]
    por = {i: [] for i in usar}
    for h, cat, name, var, gender, flags, _parts in items:
        cat, flags = int(cat), int(flags)
        if cat in por and not flags & 16:
            por[cat].append((h, strs[int(name)], strs[int(var)], int(gender), flags))
    licenca = open(lic, encoding="utf-8").read().strip()
    o = []
    o.append("-- GERADO por multiplayer/tools/gen_catalogo_roupas.py. Não editar à mão.")
    o.append("-- Itens de roupa do GTA VI (build 1.0.2.1) por HASH DE ITEM, agrupados por categoria e protagonista.")
    o.append("-- Fonte: Kerosene src/wardrobe_catalog.inc (https://github.com/ACDevkit/Kerosene), tirado por eles do")
    o.append("-- catálogo de itens do jogo (catalog_sp) com os nomes em inglês do jogo. Usado sob a licença MIT:")
    o.extend("--   " + l if l else "--" for l in licenca.splitlines())
    o.append("--")
    o.append("-- item = { hash (hex do item, sem pacote: o padrão 0x44E21C90 entra no cliente), nome, variante,")
    o.append("--          sexo (0 os dois, 1 Jason, 2 Lucia), marcas (1 travado por prêmio, 2 dado por prêmio, 4 sem loja,")
    o.append("--          8 de roupa da história) }")
    o.append("RoupasCatalogo = {")
    o.append("    fonte = 'Kerosene wardrobe_catalog.inc (MIT)',")
    o.append("    categorias = {")
    total = 0
    for i in usar:
        nome, _g, homem, mulher = cats[i]
        o.append("        { id = %d, chave = %s, nome = %s, jason = %s, lucia = %s, itens = {" % (i, lua_str(nome), lua_str(PT.get(nome, nome)), lua_str(homem), lua_str(mulher)))
        for h, n, v, g, f in por[i]:
            o.append("            { '%s', %s, %s, %d, %d }," % (h, lua_str(n), lua_str(v), g, f))
            total += 1
        o.append("        } },")
    o.append("    },")
    o.append("    total = %d," % total)
    o.append("}")
    open(out, "w", encoding="utf-8").write("\n".join(o) + "\n")
    print("categorias", len(usar), "itens", total)


if __name__ == "__main__":
    main(*sys.argv[1:4])
