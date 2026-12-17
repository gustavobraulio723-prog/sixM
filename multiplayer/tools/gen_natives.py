#!/usr/bin/env python3
"""Gera crates/client/src/natives_table.rs e docs/NATIVES.md.

Fonte: os RVAs que já estão em crates/client/src/game.rs (medidos/documentados lá) cruzados com o
catálogo do VISE (profiles/natives.1.0.2.1.json: hash -> nome -> RVA). Só entra o que tem o MESMO RVA
nos dois. Nada é inventado: um RVA de game.rs sem par no catálogo fica de fora.

Nível: 1 = chamada no jogo de verdade (anotação [runtime] em game.rs), argumentos só em células simples;
       2 = só conferida no arquivo, argumentos simples; liberada apenas com scripts_natives = 2.
Bloqueadas (nunca chamáveis por script): criam/apagam entidade, mudam o modo de jogo, usam ponteiro/struct
ou já derrubaram o jogo.
Uso: gen_natives.py <game.rs> <natives.1.0.2.1.json> <saida.rs> <saida.md>
"""
import json, re, sys

LEVEL1 = {"PLAYER_PED_ID", "GET_ENTITY_COORDS", "SET_ENTITY_COORDS_NO_OFFSET_DEFERRED", "GET_ENTITY_HEADING",
          "DOES_ENTITY_EXIST", "SET_BLOCKING_OF_NON_TEMPORARY_EVENTS", "IS_PED_HUMAN", "IS_ENTITY_DEAD",
          "IS_PED_IN_ANY_VEHICLE"}
BLOCKED = {
    "CREATE_PED_WITH_FLAGS": "cria ped: tarefa assíncrona que precisa ser fixada (crash se não for)",
    "CREATE_PED_OUTFIT_VARIANT": "cria ped: tarefa assíncrona",
    "DELETE_PED": "usa o handler do script chamador, nulo no nosso gancho",
    "SET_ENTITY_AS_MISSION_ENTITY": "derrubou o jogo num ped criado",
    "GET_CLOSEST_PED": "escreve num ponteiro de saída",
    "TASK_GO_STRAIGHT_TO_COORD": "recebe struct de 80 bytes",
    "CHANGE_PLAYER_TO_PED": "troca o personagem do jogador (módulo modelo)",
    "SHUTDOWN_LOADING_SCREEN": "efeito no jogo não observado",
    "STOP_PLAYER_SWITCH": "efeito no jogo não observado",
    "START_NEW_STORY_MODE": "muda o modo de jogo",
    "CONTINUE_STORY_MODE": "muda o modo de jogo",
    "REQUEST_OUTFIT_COLLECTION": "coleção de roupas: ciclo de vida próprio",
    "RELEASE_OUTFIT_COLLECTION": "coleção de roupas: ciclo de vida próprio",
    "COPY_PED_OUTFIT_TO_COLLECTION": "coleção de roupas: ciclo de vida próprio",
    "INSERT_OUTFIT_COLLECTION_ITEM": "coleção de roupas: ciclo de vida próprio",
    "FETCH_OUTFIT_COLLECTION_KITS_ASYNC": "assíncrona com token",
    "ADD_INVENTORY_ITEM_TO_PED": "coleção de roupas: ciclo de vida próprio",
    "GET_SCREEN_COORD_FROM_WORLD_COORD": "formato de resultado próprio (use pelo módulo look)",
}

def main():
    game, cat, out_rs, out_md = sys.argv[1:5]
    src = open(game, encoding="utf-8").read()
    rvas = {}
    for m in re.finditer(r"pub const ([A-Z0-9_]+): u32 = 0x([0-9A-F_]+);", src):
        rvas.setdefault(m.group(1), int(m.group(2).replace("_", ""), 16))
    by_rva = {}
    for n in json.load(open(cat, encoding="utf-8"))["natives"]:
        by_rva.setdefault(int(n["rva"], 16), []).append(n)
    rows = []
    for const, rva in sorted(rvas.items()):
        cands = by_rva.get(rva, [])
        if len(cands) != 1:
            continue
        n = cands[0]
        full = n["name"]
        short = full.split("::")[-1].lstrip("_")
        if short != const:
            continue  # o nome do catálogo tem que bater com a constante de game.rs
        if const in BLOCKED:
            level, why = 0, BLOCKED[const]
        elif const in LEVEL1:
            level, why = 1, "chamada no jogo ([runtime] em game.rs)"
        else:
            level, why = 2, "só conferida no arquivo"
        rows.append((full, int(n["hash"], 16), rva, level, why))
    with open(out_rs, "w", encoding="utf-8") as f:
        f.write("// GERADO por multiplayer/tools/gen_natives.py — não edite à mão.\n")
        f.write("// (nome do catálogo, hash, RVA do handler, nível: 0 bloqueada, 1 medida no jogo, 2 só no arquivo, motivo)\n")
        f.write("pub const NATIVES: &[(&str, u64, u32, u8, &str)] = &[\n")
        for full, h, rva, lvl, why in rows:
            f.write(f'    ("{full}", 0x{h:016X}, 0x{rva:08X}, {lvl}, "{why}"),\n')
        f.write("];\n")
    with open(out_md, "w", encoding="utf-8") as f:
        f.write("# Nativas do jogo disponíveis para client_script (gerado)\n\n")
        f.write("Gerado por `multiplayer/tools/gen_natives.py` a partir de `crates/client/src/game.rs` + catálogo VISE 1.0.2.1.\n")
        f.write("Só existem as nativas que o projeto já mediu. Qualquer outro hash devolve erro claro.\n\n")
        f.write("Nível 1: liberada com `scripts_natives = 1` (ou 2) no `sixm.ini`. Nível 2: só com `scripts_natives = 2`. Nível 0: nunca.\n\n")
        f.write("| Nativa | Hash | Nível | Observação |\n|---|---|---|---|\n")
        for full, h, rva, lvl, why in rows:
            f.write(f"| `{full}` | `0x{h:016X}` | {lvl} | {why} |\n")
    print(f"{len(rows)} nativas")

main()
