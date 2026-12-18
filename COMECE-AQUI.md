# multiSIX: comece aqui

Este repositório é o **multiSIX**: um multiplayer no estilo FiveM para o GTA VI (rodando pelo VODKA).
Aqui tem a plataforma inteira (launcher, cliente, servidor) e a **base RP** do nosso servidor.

## Onde está cada coisa

- `server-data/base-rp/`: a **base RP do servidor** (é nela que a gente mexe no dia a dia).
  - `LIGAR-SERVIDOR.bat`: liga o servidor.
  - `server.json`: configuração do dono (admins, regras do mundo, versão do cliente).
  - `resources/[rp]/rp-base/`: o script principal (personagens, HUD, inventário, banco, admin, chat).
    - `config.lua`: itens, pontos do mapa, valores. **Comece mexendo aqui.**
    - `server/`: regras no servidor (dinheiro, inventário, whitelist...).
    - `client/main.lua`: o lado do jogador.
    - `html/`: as telas (HTML/CSS/JS), no visual aprovado (dourado, estilo "plus-a").
  - `README.md`: comandos de admin e como ligar.
- `server-data/base-6m/`: a base antiga/simples (referência).
- `design/plus-a/`: o visual aprovado (cores, fontes, logo). Toda tela nova deve usar isso.
- `docs/dev/`: como escrever scripts (API parecida com a do FiveM).
- `multiplayer/`, `online/`, `src/`: a plataforma (cliente, servidor, launcher). **Não mexa aqui sem combinar.**

## Como testar

1. Instale o multiSIX pelo `multiSIX-Setup.exe` (precisa ter o GTA VI instalado).
2. Copie `server-data/base-rp/` para `%LOCALAPPDATA%\VODKA\6M-launcher\base-rp\`.
3. Rode `LIGAR-SERVIDOR.bat` e entre pelo launcher (JOGAR no seu servidor local).
4. Admins entram direto; outros jogadores precisam de `/aprovar <nº>` (ou `aprovar <nº>` na janela do servidor).

## Regras de ouro

- Trabalhe numa **branch sua** (ex.: `reflexo/garagem`) e abra um Pull Request. Não mande direto na `main`.
- Nunca invente endereços de memória, offsets ou "natives" do jogo: só use o que já existe e está medido no repositório.
- Não suba senhas, chaves ou arquivos de dados dos jogadores (`dados/`).
- Telas novas: sempre no visual `design/plus-a/`. Textos para o jogador em inglês (padrão), português e francês: veja `docs/IDIOMAS.md`.

## Prompt para a sua IA (cole isto no Claude/ChatGPT antes de pedir qualquer coisa)

```
Você vai me ajudar a desenvolver a base RP de um servidor multiSIX (multiplayer estilo FiveM para GTA VI).
O repositório está aberto na pasta atual. Antes de qualquer coisa:
1. Leia COMECE-AQUI.md, server-data/base-rp/README.md e docs/dev/README.pt.md.
2. Leia server-data/base-rp/resources/[rp]/rp-base/ inteiro (config.lua, server/, client/main.lua, html/) para entender como o núcleo funciona (contas, personagens, dinheiro, inventário, exports).

Regras:
- Trabalhe só em server-data/base-rp/ (e em resources novos dentro dela), a não ser que eu peça outra coisa.
- Use apenas a API e as natives que já existem no repositório (veja multiplayer/crates/client/src/scripts.rs e os exemplos em docs/). Nunca invente natives, offsets ou endereços. Se algo não existir, me diga o que falta em vez de inventar.
- Telas (NUI) sempre no visual aprovado: importe design/plus-a/ (copie para html/plus-a/ do recurso, como o rp-base faz). Escuro, dourado metálico, letra condensada itálica, animações suaves, nada com cara de IA.
- Textos para o jogador por chave de idioma (inglês padrão, português do Brasil e francês): siga docs/IDIOMAS.md (locale.lua + locales/en.lua, pt.lua, fr.lua).
- Rode os testes antes de dizer que terminou (build-linux.sh e o teste baserp_tests; veja CMakeLists.txt) e me diga o resultado de verdade.
- Trabalhe numa branch e faça commits pequenos com mensagem clara. Não faça push na main.
- Explique o que fez em linguagem simples no final: o que mudou, como testar no jogo, o que ainda falta.

Minha tarefa agora é:
<escreva aqui o que você quer>
```

## Problema aberto agora (prioridade)

**As telas do jogo (NUI) piscam.** Desde a v113c (commit 35b59d1) o desenho das páginas HTML foi trocado
(captura pela placa de vídeo, thread `overlay.rs`, `online/sim/nui_gpu.h`, retângulos sujos). Desde então tudo
pisca no jogo, até a tela de carregamento. A v118c voltou o CapturePreview como padrão, mas continuou piscando.
Na **v112c** (commit 3d35090) as telas funcionavam sem piscar (só eram lentas, ~15 quadros/s).

Caminho sugerido: voltar o caminho das telas para o da v112c (`online/nui/nui_host.cpp`, `online/sim/nui_win.*`,
`multiplayer/crates/client/src/nui_html.rs`, `tela.rs`, `win.rs`, sem a thread do `overlay.rs`), mantendo o resto
que veio depois (atualizador, launcher, telas plus-a, `SetCharacterSelect`). Depois deixar mais rápido aos poucos,
com um teste garantindo que nenhum quadro sai sem a página enquanto ela está aberta.
O log do jogo fica em `%LOCALAPPDATA%\VODKA\mods\sixm-client.log` (linhas `perf nui` e `nui-host`).

v140 (branch agente-ui60): causa provável do piscar achada no consumidor do VODKA (`port/patches/0002`): com uma imagem
só, quando a leitura dele pegava uma escrita nossa no meio, ele não desenhava NADA naquele quadro (piscava tudo,
inclusive a tela de carregamento; quanto mais rápido a gente escrevia, mais piscava — por isso a v113c piorou).
Agora: troca tripla (modlayer v2, precisa do vodka.exe novo do workflow 6m-port), o v1 desenha a última imagem boa,
e com VODKA antigo o cliente escreve no máximo uma vez por quadro, longe do começo do present. Páginas HTML: captura
WGC da janela (`multisix_nuicap.dll`) e troca tripla com retângulo (protocolo 4).
