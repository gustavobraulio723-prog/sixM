# VM de script do GTA VI (build Xbox 1.0.2.1) — desmontador offline

Ferramentas em `tools/vm/`. Tudo medido no `game_scarlett_master.exe` (SHA-256 `e95020b2…`); nenhuma
constante foi digitada sem vir do exe (cada uma diz de onde saiu). Nada roda no jogo.

## 1. O que foi medido (e como)

| coisa | valor | de onde |
|---|---|---|
| interpretador | `0x03DE2550`, fim `0x03DE9BAB` | `.pdata` |
| despacho | `jmp [0x06553900 + ((op*0x3315)&0xFFFF)*8]` | `lea r12` 0x03DE25D7, `imul` 0x03DE2601 (lidos por `exe.py`) |
| **tabela de despacho** | **530 entradas** (slots 0..529), **487 manipuladores distintos** | lida até a 1ª entrada que não aponta para o interpretador; com 0x3315 ímpar, cada slot tem exatamente 1 opcode u16 |
| despacho comum | `0x03DE266B` (`movzx eax, word [rsi]` → `jmp [r12+rbx*8]` em 0x03DE267A) | só há 2 `jmp [r12+rbx*8]` no interpretador |
| operandos | 8 bytes em pc+2: `xor` com 16 bytes de 0x06178EE0, `vpmovzxbw`, `vpmullw` pela palavra de 0x0615957C (=0x006D), `vpshufb` com 0x0615C660 (=bytes 0,2,4..14) → `dec[i] = ((raw[i] ^ X[i]) * 0x6D) & 0xFF` | 0x03DE258D..BA; `descramble.py` reproduz as 4 instruções; teste contra um modelo lane-a-lane independente |
| tamanho da instrução | o manipulador soma K a `rsi` (rsi = pc+2) e lê o próximo operando em `[rsi+K]` | emulado e conferido estaticamente (teste `test_len_static_vs_emulated`) |
| pilha da VM | cresce para cima; `[ctx+0x90]` = próxima célula livre; topo = `[ctx+0x90]-8`; células de 8 bytes | manipuladores de push (0x03DE2616) |
| quadro | `[ctx+0x48]`; +0x00 pc, +0x08 programa (= `[rsp+0x50]`), **+0x10 base das locais na pilha (`L[i]`)**, **+0x18 bloco alocado do quadro (`V[i]`)** | o retorno (slot 144) põe o topo em `[quadro+0x10]`; os slots 131/132 alocam `[quadro+0x18]` em `[ctx+0x70]` |
| programa | +0xE8 base do código (pc salvo = pc − [prog+0xE8]); +0xF0 pool de dados (tabelas de switch, `push.pool`); +0x144/+0x148 tabela de módulos (0x18 cada); +0x10/+0x24 chave das nativas | 0x03DE74CB, 0x03DE58FA, 0x03DE76A7, 0x01C18379 |

**Correção do que estava no HANDOFF:** `[quadro+0x10]` **não** é tabela de constantes. É a base das variáveis
locais na pilha da VM: os slots 9/23 gravam nela, 259/263 incrementam, e o retorno desce o topo da pilha para lá.
Constantes pequenas são empurradas por opcodes próprios (slots 33..44: 0..9, −1, 1.0f) ou vêm no operando.

### Nativas
Slot 139 (0x03DE7411): `f0` u32, `f1` = nº de argumentos, `f2` = nº de retornos, tamanho 8.
Chama `call r15` com `r15 = f0 + [0x098C1810]` (0x03DE741C/0x03DE745C). `[0x098C1810]` é gravado uma vez ao
carregar um programa (0x01C1839D):

```
chave  = ror32(u32 [prog+0x24], 12) ^ u32 [prog+0x10]        ; 0x01C18379 rorx, 0x01C18380, 0x01C18391
[0x098C1810] = (base_do_exe + 0x01D109B0) - chave            ; 0x01C18393 lea, 0x01C1839A sub
=> RVA da nativa = 0x01D109B0 - chave + f0
```
`natives.py` relê essas constantes do exe. O nome sai das tabelas `nome/hash/rva` do cliente (`crates/client/src`,
92 RVAs com nome hoje). Nativa sem nome aparece com o RVA (dá para abrir no disassembler do exe).

### Saltos
Relativos ao início da instrução: `destino = pc + 2 + s32(f0)` (0x03DE6FF6). Os condicionais foram identificados
por teste de valores (ex.: `jz`, `jieq`, `jdlt`…). Switch (slot 158, 0x03DE58D7): `f0` = quantidade, `f1` = posição
no pool; se `v < f0`, destino = `pc + 2 + s32(pool[f1 + 4v])`, senão segue (tamanho 10).

### Chamadas
Slots 133/134/135/136/137/505 chamam a rotina 0x03DE2390 (empilha quadro): `f0` = índice na tabela de módulos
(`[prog+0x148] + 0x18*f0`), `f1` = deslocamento no código desse módulo (`[entrada+0x18]+0xE8`). Retorno: slots
144/145/146 (0, 1 ou 3 valores devolvidos — pelo que gravam em `L[0..]`).

## 2. Classificação dos 530 slots (`classify.py` → `handlers.json`)

Cada slot é executado **isolado no unicorn** (`emu.py`) com um estado falso marcado: contexto, quadro e programa
em regiões conhecidas; todo ponteiro de 8 bytes lido de memória zerada vira um objeto novo com nome do caminho
(ex.: `PROG.148.(24*f0)` = entrada f0 da tabela de módulos). Instruções AVX/FMA que o unicorn não tem são emuladas
em Python (`_soft`). Por slot:

1. tamanho (onde o despacho comum é atingido) e campos de operando (bytes lidos em `[rsp+0x30..]`);
2. duas execuções com operandos diferentes → cada deslocamento vira `a*fN+b` (ex.: `L[f0]`, `[t1+f0+8]`);
3. fluxo de valores → pseudo-código (`push0 = L[f0]`, `u32[t2+f0+0x18] = t1`, `push0 = &V[f0]`);
4. operações só de pilha: **teste de valores** contra candidatos (soma, comparação, divisão, conversão, mín/máx…)
   em i32/i64/f32/f64 — cada candidato é uma função dos **bits crus** das células e tem de acertar todos os vetores
   de todos os tipos, o que separa i32 de i64 e com/sem sinal;
5. saltos: o destino muda com o operando → relativo; com pilhas diferentes → condicional, e o predicado é
   identificado do mesmo jeito.

Cobertura: **530/530 slots e 487/487 manipuladores** com categoria; 214 slots com semântica exata (aritmética/comparação identificada por valores, saltos, nativa, chamada/retorno, push de constante, nop/drop); o resto (load/store de local, V[], módulo, memória, helpers) tem o efeito simbólico no `pseudo`. Tamanho: 523 slots por emulação + 3 estáticos (laços com tabela de execução) + retornos; 404 de 409 batem com a leitura estática `[rsi+K]` (as 5 diferenças são esperadas: 50/236/489 leem um 2º bloco de operando em `[rsi+8]`; 141/142 dividem o manipulador e o tamanho depende do slot).

Categorias: `arith`, `jump`, `native`, `call` (call/ret), `push` (imediatos, `push.pool`), `local` (`L[]`),
`framevar` (`V[]`), `module` (variáveis de outro módulo via `[prog+0x148]`), `memory` (load/store por ponteiro
da pilha, com deslocamento e largura), `helper` (chama função do exe — cópia de bloco, string, etc.; o RVA
chamado fica em `calls`), `stack` (dup/drop/swap/nop…), `frame` (aloca/libera `V`).

## 3. script.rpf

Os 1057 streams zlib do `script.rpf` saem sem abrir o TOC (`rpf_streams.py`). **Nenhum deles é bytecode no
formato da memória**: varrendo com os 530 opcodes válidos (sem o 0x0000), a melhor taxa de opcodes válidos foi
3,8% (código real dá ~100%). Ou seja, o arquivo guarda o código num formato que o carregador transforma, ou
estes streams não são as páginas de código. O TOC continua criptografado (dados-do-jogo.md). **Não deu para
tirar o story000 do arquivo hoje.** O caminho é o dump da memória (seção 4).

## 4. Como rodar no story000

1. No jogo (cliente v83u+): `N dumpscript story000`. Agora o dump inclui o código inteiro (`## codigo
   [programa+0xe8]`) e o pool (`## pool [programa+0xf0]`), lidos em blocos de 0x1000 até a 1ª página ilegível
   (`proprio.rs`, `PROG_CODIGO`/`PROG_POOL`).
2. No PC/servidor:
   ```
   pip install pefile capstone unicorn numpy
   cd tools/vm
   python3 classify.py            # só uma vez (gera handlers.json; ~3 min) — já vem no repo
   python3 disasm.py dumpscript-0xXXXXXXXX.txt > story000.asm
   python3 disasm.py dumpscript-0xXXXXXXXX.txt --sem > story000-sem.asm   # + efeito de cada instrução
   ```
   `SIXM_EXE=/caminho/game_scarlett_master.exe` se o exe estiver em outro lugar.
3. Para buffer cru de código: `python3 disasm.py --raw codigo.bin [--key 0xCHAVE]`.

Formato da linha: `deslocamento  opcode sSLOT  nome  campos ; -> destino | nativa | efeito`.

## 5. "Continuar com zero saves"

Ainda não localizado: depende do código do story000 (seção 4). O que procurar no `story000.asm`:
- chamadas de nativa (`native rva …`) para as nativas de save/carregamento que o cliente já conhece
  (`cru.rs`); o RVA de cada uma está na linha;
- `push.pool` com o texto `&NEWGAME` (o `sem_save` atual troca essa string);
- o primeiro `jz`/`jieq` depois dessas chamadas: é o desvio "tem save?". A neutralização proposta será trocar
  esse salto por `jmp` (mesmo tamanho: slot 156 tem 6 bytes como os condicionais de 6) ou gravar a variável
  `V[]`/módulo que ele testa. Isso precisa do dump para ser dito com número exato.

## 6. Arquivos

- `exe.py` — leitura do exe, constantes do despacho/descodificação lidas por capstone.
- `descramble.py` — descodificação dos operandos (função pura) e o inverso (para testes).
- `emu.py` — execução isolada de um manipulador (unicorn), objetos marcados, AVX/FMA em Python.
- `effects.py` — acessos simbólicos (`a*fN+b`) e pseudo-código por fluxo de valores.
- `classify.py` — classificação dos 530 slots → `handlers.json`.
- `natives.py` — chave/RVA de nativa e nomes do repo.
- `disasm.py` — desmontador (dumpscript ou cru), `--sem` para o efeito concreto.
- `rpf_streams.py`, `xref.py` — auxiliares (streams zlib do RPF; xrefs rip-relativos).
- `test_vm.py` — `python3 -m unittest test_vm` (precisa do exe).
