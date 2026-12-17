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
- Telas novas: sempre no visual `design/plus-a/` e em português.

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
- Textos para o jogador em português do Brasil.
- Rode os testes antes de dizer que terminou (build-linux.sh e o teste baserp_tests; veja CMakeLists.txt) e me diga o resultado de verdade.
- Trabalhe numa branch e faça commits pequenos com mensagem clara. Não faça push na main.
- Explique o que fez em linguagem simples no final: o que mudou, como testar no jogo, o que ainda falta.

Minha tarefa agora é:
<escreva aqui o que você quer>
```
