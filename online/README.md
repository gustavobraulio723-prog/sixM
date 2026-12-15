# Online: rede, servidor e cliente de teste

Para abrir um servidor e entrar para jogar, veja o [tutorial](../docs/TUTORIAL.md). Este arquivo explica como o online funciona por dentro.

## Peças

- `net/`: protocolo, sockets (Windows e Linux) e a biblioteca do cliente (`Client` + `IGameAdapter`).
- `server/`: `leonida-server`, o servidor dedicado (Windows e Linux).
- `sim/`: `LeonidaClient.exe` (cliente de teste com mapa 2D), `leonida-bots` (jogadores falsos) e `bot.h` (adaptador de exemplo).
- `tests/`: testes da rede com servidor e clientes reais conversando por UDP.

## Sincronização (no estilo do OneSync)

- **Servidor autoritativo**: ele decide quem está conectado e o que cada jogador recebe. O cliente envia o próprio estado 20 vezes por segundo; o servidor envia snapshots `tickRate` vezes por segundo (padrão 30).
- **Culling por raio**: cada jogador só recebe quem está dentro de `cullRadius` (padrão 424 m), do mais perto para o mais longe, até `maxEntitiesPerPlayer`.
- **Delta**: cada snapshot vai em relação ao último que o cliente confirmou. Só vão os campos que mudaram (posição, direção, velocidade, modelo, animação). Quem sai do raio recebe um "removido". Se um pacote se perder, o próximo delta vem do último confirmado, então nada fica dessincronizado.
- **Pacotes de até 1200 bytes**: se não couber todo mundo, os mais próximos têm prioridade; os outros continuam como estavam e atualizam no próximo tick.
- **Interpolação**: o cliente mostra os outros jogadores cerca de 100 ms atrás do servidor, interpolando posição e direção; se faltar pacote, extrapola pela velocidade por até 250 ms.
- **Confiável quando precisa**: chat e avisos do servidor são reenviados até a confirmação; o resto vai sem confirmação (UDP), como em qualquer jogo online.
- **Proteções básicas**: token por sessão, nomes limpos e únicos, limite de jogadores, recusa de movimento acima de `maxSpeed` (exceto teleporte avisado pela flag `2`), tempo limite e tamanho máximo de mensagens.

Medido nos testes (40 jogadores juntos, localhost): todos se veem, até ~210 kbps de download por jogador, 0% de perda.

## Protocolo (UDP)

Pacote: `magic u16 ("LV") | protocolo u8 | reservado u8 | token u32 | mensagens…`; mensagem: `tipo u8 | tamanho u16 | dados`.

| Tipo | Direção | Conteúdo |
|---|---|---|
| Hello | C→S | nonce, nome, versão, licença (opcional) |
| Welcome | S→C | nonce, id, token, tickRate, cullRadius, maxPlayers, nome final, nome do servidor, motd |
| Reject | S→C | nonce, motivo |
| State | C→S | tempo do cliente, último tick recebido, ping, estado do jogador |
| Snapshot | S→C | tick, tick base, eco do tempo, tempo de espera, online, entidades (delta) |
| Chat | ambos | id da mensagem, remetente, texto (confiável) |
| RelAck | ambos | confirmação do chat |
| Bye | ambos | motivo |
| Account | ambos | id da mensagem, operação, JSON (confiável) — contas e personagens |

O servidor também responde HTTP na mesma porta, em TCP: `/info.json` (nome, descrição, jogadores, tags, versão) e `/players.json` (id, nome, ping). O launcher usa os dois.

## Contas e personagens (sem save do jogo)

O servidor guarda conta, personagens, última posição, dinheiro e inventário num banco local (`accounts.json`, na pasta onde o servidor roda). Assim o jogador entra sem depender do save do jogo.

- **Licença**: o launcher gera uma vez (`net/license.h`, `loadOrCreateLicense(arquivo)`) e o cliente manda no Hello (`Client::license`). É a chave da conta. O banco guarda só o SHA-256 dela. Sem licença o jogador entra como visitante (sem conta), a não ser que `requireLicense` esteja ligado. A mesma licença não entra duas vezes ao mesmo tempo.
- **Mensagem Account** (`Client::sendAccount(op, json)`, resposta em `IGameAdapter::onAccount`): `List` (lista os personagens), `Create {name, model?}`, `Load {id}` (devolve o personagem completo e teleporta para a última posição, ou para um spawnpoint se for novo), `Save {}` (grava a posição atual), `Delete {id}`. Toda resposta tem `ok` e, em erro, `error`.
- **Dinheiro e inventário são do servidor**: o cliente não consegue mudar. Console: `money <id> <+/-valor>`, `give <id> <item> <+/-qtd>`, `save`, `accounts`.
- **Quando salva**: a cada `saveIntervalSeconds` (padrão 60), quando o jogador sai (ou cai) e quando o servidor fecha. A gravação é atômica (`.tmp` + troca) e a versão anterior fica em `accounts.json.bak`; se o arquivo principal estragar, o servidor abre pelo `.bak`, e se os dois estiverem ruins ele não inicia (para não apagar o banco).
- **server.json**: `accountsFile` (`""` = só em memória), `saveIntervalSeconds`, `requireLicense`, `maxCharacters`, `startMoney`.
- Evento de script no servidor: `characterLoaded` (id do jogador, id do personagem, nome).

## Integração com um jogo (`IGameAdapter`)

```cpp
class IGameAdapter {
    virtual bool getLocalPlayer(PlayerState& out) = 0;                 // ler o jogador local
    virtual void onPlayerJoined(uint16_t id, const std::string& name, const PlayerState&) = 0; // criar
    virtual void onPlayerUpdate(uint16_t id, const PlayerState& interpolated) = 0;            // mover (todo frame)
    virtual void onPlayerLeft(uint16_t id) = 0;                        // remover
    virtual void onChat(uint16_t from, const std::string& name, const std::string& text) {}
    virtual void onDisconnected(const std::string& reason) {}
};
```

O cliente de teste implementa isso com o teclado e um mapa 2D (`sim/viewer.cpp`), e os bots com movimento automático (`sim/bot.h`). Um cliente de jogo real precisaria implementar essas funções dentro do jogo. Isso **não está incluído**: depende das funções internas do GTA VI, que não são públicas, e modificar o jogo vai contra os termos da Rockstar e pode levar a banimento.
