# Base RP do multiSIX (fase 1)

Uma base de roleplay pronta para o GTA VI no multiSIX. Tudo em português, com telas próprias.
Foi feita do zero: a base "Bella" do GTA V só serviu de ideia do que uma base precisa ter.

## Como ligar

1. Deixe a pasta `base-rp` do lado da pasta `base-6m`.
2. Dê dois cliques em **LIGAR-SERVIDOR.bat**.
   Ele usa o `leonida-server.exe` desta pasta; se não tiver, usa o da `base-6m`.
3. Libere a porta **30120** (UDP e TCP) no roteador/firewall para outras pessoas entrarem.

## Primeira vez (whitelist)

A whitelist vem ligada. Quem entra pela primeira vez é recusado com um número, por exemplo
"seu pedido nº 1 está esperando aprovação".

- Para aprovar você mesmo: na **janela preta do servidor**, digite `aprovar 1` e Enter. Depois entre de novo.
- Depois disso, aprove os outros dentro do jogo com `/aprovar número`.
- Para desligar a whitelist: em `resources/[rp]/rp-base/config.lua` troque `Config.whitelist = true` por `false`.

Os admins estão em `server.json`, em `"admins": ["Oliveira", "Reflexo"]` (pelo nome do jogador).

## O que o jogador tem

- **Personagens**: escolher um ou criar (nome, sobrenome, idade, sexo). Até 3 por conta.
- Nasce onde saiu. Se esse lugar for ruim (caiu do mapa), nasce no ponto do `config.lua`.
- **HUD**: vida, colete, fome, sede, carteira, banco, hora e se a voz está falando.
- **Fome e sede** caem com o tempo. Zeradas, tiram vida.
- **Inventário** (tecla **I**): usar, largar no chão, pegar do chão, dar para quem está perto. Itens têm peso.
  Arraste os itens com o mouse: para outro quadrado, para o **acesso rápido** (teclas **1 a 5**, valem também com a
  mochila fechada), para o chão ou para a faixa "Dar a ...". Um clique no item abre as opções; dois cliques usam.
  A arte de cada item é um SVG em `rp-base/html/plus-a/itens/` com o mesmo nome do item no `Config.itens`
  (item sem arte aparece como uma caixa).
- **Telas**: tudo em `rp-base/html` (HTML/CSS/JS), na linguagem visual "plus A" do multiSIX (`html/plus-a/plus-a-jogo.css`).
  A tela de carregamento do servidor é `html/carregando.html`.
  Água e refrigerante matam a sede, sanduíche e hambúrguer a fome, bandagem dá vida.
- **Banco** (tecla **E** perto do banco): depositar, sacar, transferir e ver o extrato.
- **Chat**: `/me` e `/do` (só quem está perto), `/ooc` (todos).

## Comandos de admin

| Comando | O que faz |
|---|---|
| `/pendentes` | lista quem pediu whitelist |
| `/aprovar nº` · `/reprovar nº` | aprova ou apaga um pedido |
| `/expulsar id motivo` | tira o jogador do servidor |
| `/banir id horas motivo` | bane (0 horas = para sempre) |
| `/desbanir nºDaConta` · `/banidos` | tira o ban / lista os bans |
| `/daritem id item quantidade` | dá item (ex.: `/daritem 2 agua 3`) |
| `/dardinheiro id valor [banco]` | dá dinheiro (valor negativo tira) |
| `/grupo id grupo [tirar]` | põe ou tira de admin, policia, medico, mecanico |
| `/tp x y z` · `/tp id` · `/tpaqui id` | teleporta |
| `/car modelo` · `/dv` | cria um carro na sua frente / apaga o mais perto |
| `/curar [id]` · `/reviver [id]` | vida cheia (e fome/sede 100 no curar) |
| `/anunciar texto` | aviso grande na tela de todos |
| `/a texto` | chat só da staff |
| `/coords` | mostra onde você está (para pôr no config) |
| `/salvarbase` | grava tudo agora |
| `/tpm` · `/noclip` | ainda não dá pelo servidor: use `dev = 1` no `sixm.ini` e o console F8 |

O `id` é o número do jogador na sessão. Os comandos `/kick`, `/ban`, `/whitelist` em inglês são do
próprio servidor multiSIX e continuam funcionando.

## Onde mudar as coisas

Tudo fica em `resources/[rp]/rp-base/config.lua`: ponto de nascer, bancos, itens, grupos, dinheiro inicial,
fome/sede. Para pegar um lugar novo, fique nele no jogo e use `/coords`.

Os dados ficam em `resources/[rp]/rp-base/dados/` (um arquivo por tabela: contas, personagens, inventários,
bancos, veículos, grupos, bans, whitelist). Cada gravação é segura: se o PC desligar no meio, o arquivo antigo fica inteiro.
Uma posição abaixo de z -60 (caiu do mapa) nunca é gravada.

## Para outros scripts

Outros recursos usam `exports['rp-base']`: `GetUserId`, `GetCharId`, `GetSource`, `GetIdentity`, `HasGroup`,
`HasPermission`, `SetGroup`, `GetMoney`, `GiveMoney`, `TakeMoney`, `GiveItem`, `TakeItem`, `GetItemAmount`, `Notify`.
Exemplo pronto: `resources/[rp]/rp-exemplo` (comando `/meusdados`).

## O que ainda não tem (precisa medir coisas do GTA VI primeiro)

**Fase 2**
- Garagem (a tabela de veículos já existe), lojas, empregos com salário.
- Combustível, dano do carro, trancar carro.
- Animação ao comer/beber e objeto na mão.
- Ir até o marcador do mapa (`/tpm`) e voar (`/noclip`) pelo servidor.
- Reviver na hora (hoje o servidor renasce sozinho depois de alguns segundos).
- Rádio e canais de voz.

**Fase 3**
- Criador de aparência: rosto, cabelo, roupas, tatuagens, barbearia.
- Trocar o modelo do personagem (hoje é o do `modelo_jogador` do `server.json`).
- Câmeras de cena na criação de personagem.

## Testes

Na raiz do repositório: `./build-linux.sh && ./build-linux/baserp_tests`
