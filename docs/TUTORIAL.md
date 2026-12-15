# Tutorial: abrir um servidor e entrar para jogar

Este guia mostra como colocar um servidor do **Leonida VI Online** no ar e como um jogador entra nele pelo launcher.

> **Hoje o cliente é de teste.** O `LeonidaClient.exe` mostra o mapa visto de cima, com você e os outros jogadores sincronizados em tempo real, mas ainda não entra no GTA VI. A parte de dentro do jogo depende de uma integração (o `IGameAdapter`, descrito em `online/README.md`) que este projeto não inclui. Servidor, rede, launcher e verificação do GTA VI já funcionam de verdade.

## Como as peças se encaixam

| Peça | Onde roda | O que faz |
|---|---|---|
| `leonida-server` | Seu PC ou uma VPS (Windows ou Linux) | Recebe os jogadores e sincroniza todos em tempo real (porta **30120**, UDP e TCP) |
| Arquivos do cliente | Qualquer hospedagem com HTTPS | `manifest.json`, `gamecheck.json` e o cliente que o launcher baixa |
| `LeonidaVI-Online.exe` | PC do jogador | Confere o GTA VI, instala o cliente, lista os servidores e conecta |
| `LeonidaClient.exe` | PC do jogador (baixado pelo launcher) | Entra no servidor (hoje: cliente de teste) |

Os arquivos prontos ficam no GitHub do projeto, em **Actions → último build → Artifacts**:

- `LeonidaVI-Online-Windows`: launcher, cliente de teste e servidor para Windows.
- `LeonidaVI-Online-Servidor-Linux`: servidor para Linux.

---

## Parte 1 — Abrir o servidor

### 1.1 No Windows

1. Crie uma pasta, por exemplo `C:\LeonidaServer`, e coloque nela o `leonida-server.exe` e o `server.json`.
2. Abra o **Prompt de Comando** nessa pasta e rode:

```
leonida-server.exe
```

3. Se aparecer `servidor "..." ouvindo na porta 30120`, o servidor está no ar. Deixe essa janela aberta.

### 1.2 No Linux (VPS)

1. Envie o `leonida-server` e o `server.json` para a VPS, numa pasta como `/opt/leonida`.
2. Dê permissão de execução:

```
chmod +x /opt/leonida/leonida-server
```

3. Teste rodando direto:

```
cd /opt/leonida && ./leonida-server
```

4. Para deixar rodando 24 horas e voltar sozinho depois de reiniciar, use o serviço que vem junto (`leonida-server.service`). Crie o usuário do serviço:

```
sudo useradd -r -s /usr/sbin/nologin leonida && sudo chown -R leonida /opt/leonida
```

5. Copie o arquivo do serviço:

```
sudo cp /opt/leonida/leonida-server.service /etc/systemd/system/
```

6. Ative e inicie:

```
sudo systemctl daemon-reload && sudo systemctl enable --now leonida-server
```

7. Para ver o que está acontecendo (entradas, saídas, chat):

```
journalctl -u leonida-server -f
```

### 1.3 Configurar o servidor (`server.json`)

Na primeira execução o servidor cria o `server.json` com os padrões. Edite e reinicie o servidor.

| Campo | Para que serve | Padrão |
|---|---|---|
| `name` | Nome que aparece na lista do launcher | `Meu servidor Leonida VI` |
| `description` | Texto do painel de detalhes | — |
| `motd` | Mensagem mostrada a quem entra | — |
| `tags` | Etiquetas da busca (ex.: `rp`, `pt-br`) | `freeroam`, `pt-br` |
| `port` | Porta do jogo (UDP) e do status (TCP) | `30120` |
| `master` | Endereço `host:porta` da lista pública (`leonida-master`). Vazio = o servidor não aparece na lista pública | vazio |
| `maxPlayers` | Limite de jogadores | `64` |
| `tickRate` | Atualizações por segundo enviadas a cada jogador | `30` |
| `cullRadius` | Raio, em metros, em que um jogador enxerga os outros | `424` |
| `maxSpeed` | Velocidade máxima aceita (m/s); acima disso o movimento é recusado | `150` |
| `timeoutSeconds` | Tempo sem resposta até derrubar um jogador | `15` |

### 1.4 Liberar a porta

O jogo usa **UDP** e o launcher consulta o status por **TCP**, ambos na mesma porta (30120).

**Windows (Prompt de Comando como administrador):**

```
netsh advfirewall firewall add rule name="Leonida UDP" dir=in action=allow protocol=UDP localport=30120
```

```
netsh advfirewall firewall add rule name="Leonida TCP" dir=in action=allow protocol=TCP localport=30120
```

**Linux com ufw:**

```
sudo ufw allow 30120/udp && sudo ufw allow 30120/tcp
```

Na VPS, libere também a porta 30120 (UDP e TCP) no painel de firewall do provedor, se houver. Se o servidor estiver na sua casa, faça o redirecionamento de porta (port forwarding) da 30120, UDP e TCP, no roteador para o IP do PC.

**Teste rápido:** num navegador, abra `http://IP-DO-SERVIDOR:30120/info.json`. Se aparecer um texto com o nome do servidor, a porta TCP está liberada.

### 1.5 Comandos do console

Digite na janela do servidor:

| Comando | O que faz |
|---|---|
| `status` | Lista quem está online, com ping e posição |
| `say Bem-vindos!` | Mensagem para todos no chat |
| `kick 3 motivo` | Expulsa o jogador de id 3 |
| `quit` | Desliga o servidor avisando os jogadores |
| `resources` · `ensure/start/stop/restart <recurso>` · `refresh` · `entities` | Recursos e scripts ([SCRIPTS.md](SCRIPTS.md)) |
| `anunciar texto` (e outros) | Comandos criados pelos scripts com `RegisterCommand` |

### 1.6 Testar com jogadores falsos

Para ver o servidor funcionando antes de chamar alguém, coloque bots nele:

```
leonida-bots --host IP-DO-SERVIDOR --port 30120 --count 20
```

A cada 2 segundos ele mostra quantos estão conectados, quantos cada um enxerga, o ping e a banda usada.

---

## Parte 2 — Publicar o cliente e configurar o launcher

O launcher só baixa por **HTTPS**. Você precisa de uma hospedagem que sirva arquivos com HTTPS (de preferência com suporte a retomar downloads).

### 2.1 Lista de arquivos do GTA VI (`gamecheck.json`)

Gere a partir de uma instalação **original e íntegra** do jogo (a sua própria cópia). Troque a pasta, a versão e o nome do executável pelos reais:

```
python tools/leonida_tools.py gamecheck "C:\Caminho\do\GTA VI" 1.0 NOME_DO_EXE.exe > gamecheck.json
```

Refaça o arquivo a cada atualização do jogo. Ele guarda só nomes, tamanhos e hashes, nenhum arquivo do jogo.

### 2.2 Cliente para download (`manifest.json`)

Coloque numa pasta o que o jogador deve baixar (hoje, o `LeonidaClient.exe`) e gere o manifest. O endereço é onde essa pasta vai ficar na internet:

```
python tools/leonida_tools.py manifest pasta-do-cliente https://SEU-DOMINIO.com/leonida/cliente/1.0.0/ 1.0.0 LeonidaClient.exe > manifest.json
```

### 2.3 Hospedar com HTTPS (exemplo com Caddy na VPS)

Com um domínio apontando para a VPS, o Caddy cria o certificado HTTPS sozinho. Coloque `manifest.json`, `gamecheck.json` e a pasta `cliente/1.0.0/` em `/srv/leonida/leonida/` e rode:

```
sudo caddy file-server --domain SEU-DOMINIO.com --root /srv/leonida
```

### 2.4 Configurar o launcher (`launcher.config.json`, ao lado do .exe)

```json
{
  "name": "Leonida VI Online",
  "manifestUrl": "https://SEU-DOMINIO.com/leonida/manifest.json",
  "servers": [
    { "name": "Meu servidor", "host": "IP-OU-DOMINIO-DO-SERVIDOR", "port": 30120 }
  ],
  "game": {
    "name": "Grand Theft Auto VI",
    "path": "",
    "checkUrl": "https://SEU-DOMINIO.com/leonida/gamecheck.json"
  }
}
```

O launcher lê sozinho o nome, os jogadores e as tags direto do servidor (`/info.json` e `/players.json`). Distribua o `LeonidaVI-Online.exe` junto com esse `launcher.config.json`.

### 2.5 Presença no Discord (opcional, como no FiveM)

Com isso, o perfil do jogador no Discord mostra **"Jogando Leonida VI Online"**: o nome do servidor, quantos estão jogando (ex.: "15 de 64"), há quanto tempo e botões para o Discord e o site do servidor. No launcher aparece "No launcher · Escolhendo servidor".

1. Entre em [discord.com/developers/applications](https://discord.com/developers/applications) e clique em **New Application**. O nome que você der é o que aparece em "Jogando …" (ex.: `Leonida VI Online`).
2. Copie o **Application ID** (em General Information).
3. Em **Rich Presence → Art Assets**, envie a imagem `res/discord-logo.png` do projeto com o nome **`logo`**. Pode levar alguns minutos para aparecer.
4. No `launcher.config.json`, preencha:

```json
"discord": {
  "applicationId": "COLE_O_APPLICATION_ID_AQUI",
  "largeImage": "logo",
  "downloadUrl": "https://link-para-baixar-o-launcher"
}
```

5. Para ter os botões do servidor, preencha no `server.json` do servidor (só endereços `https://`):

```json
"website": "https://seu-site.com",
"discord": "https://discord.gg/SEU-CONVITE"
```

O jogador pode desligar em **Configurações → Mostrar no Discord o que estou jogando**. O Discord precisa estar aberto no PC (o app, não o navegador).

---

## Parte 3 — Entrar para jogar ("logar")

Não existe conta nem senha: você entra com um **nome de jogador**. Se o nome já estiver em uso no servidor, ele vira `Nome (2)`.

1. **Abra o `LeonidaVI-Online.exe`.** Na primeira vez, se ele não achar o GTA VI sozinho, aparece **"Onde está o GTA VI?"**. Clique em **Selecionar pasta** e escolha a pasta onde o jogo está instalado. Dá para mudar depois em Configurações → Localizar.
2. **Espere a verificação.** O chip no topo fica **"GTA VI verificado"**. Se aparecer problema, repare o jogo na Steam, Epic ou Rockstar (verificar integridade) e clique em **Verificar**.
3. **Defina seu nome.** Clique no chip do jogador (topo) ou vá em **Configurações → Perfil**. Use de 3 a 20 caracteres: letras, números, espaço, `-` ou `_`.
4. **Instale o cliente.** Clique em **Instalar cliente**. Se a internet cair, clique de novo: ele continua de onde parou.
5. **Escolha o servidor.** Em **Servidores**, clique num servidor e veja quem está jogando agora no painel da direita. Clique em **Conectar** (ou dê duplo clique no servidor).
6. **Ou conecte direto.** Digite `IP:porta` no campo **conexão direta** (ex.: `203.0.113.10:30120`) e clique em **Conectar**.
7. **No cliente:** WASD ou setas para andar, Shift para correr, roda do mouse para zoom, **T** ou **Enter** para o chat.
8. **Console F8 (igual ao FiveM).** Aperte **F8** no launcher ou no cliente e digite `connect 203.0.113.10:30120`. No cliente, o F8 também roda os comandos dos scripts sem a barra (`car adder`, `pos`, `dv`…) e mostra os `print` dos client_scripts. Para jogar com um amigo pelo **Radmin VPN**, use o IP `26.x.x.x` que aparece no Radmin de quem hospeda (passo a passo em [SCRIPTS.md](SCRIPTS.md#jogar-com-um-amigo-pelo-radmin-vpn)).

---

## Parte 3.5 — Chat de voz 3D (proximidade)

Como o pma-voice dos servidores de FiveM: você ouve quem está perto, mais alto quanto mais perto e do
lado em que a pessoa está (esquerda/direita), e só o servidor decide quem recebe a sua voz.

**No launcher → Configurações → Chat de voz:**

| Opção | O que faz |
|---|---|
| Ativar o chat de voz | liga/desliga tudo |
| Pressionar para falar / Automático | segurar uma tecla para falar, ou abrir o microfone sozinho quando você fala |
| Falar (segurar) | tecla do push-to-talk (padrão **N**, igual ao FiveM); clique e aperte a tecla nova |
| Trocar alcance | alterna entre **Sussurrar 3 m**, **Normal 8 m** e **Gritar 20 m** (padrão **F11**) |
| Mutar microfone | atalho opcional para mutar/desmutar |
| Microfone / Saída de som | qual dispositivo usar (ou o padrão do Windows) |
| Volume do microfone / das vozes | 0 a 200% |
| Nível do microfone + sensibilidade | no modo automático, arraste a marca amarela: acima dela o microfone abre |
| Desativar microfone / Desativar som | como no Discord (sem som você também não transmite) |
| Testar microfone | você se ouve na saída escolhida (use fone) |

As mudanças valem na hora, mesmo com o jogo aberto (ficam em `%LOCALAPPDATA%\LeonidaVI\voice.json`).
No jogo, a barra embaixo da tela mostra o alcance e a tecla, e acende em azul quando você fala;
quem está falando perto de você ganha um anel azul. No F8, `voz` mostra o estado.

**No `server.json`:**

```json
"voiceEnabled": true,
"voiceRanges": [3, 8, 20]
```

Os alcances valem para todo mundo; o servidor nunca manda voz para quem está fora do alcance (nem
gasta banda com isso). Cada pessoa falando usa ~25 kbps (Opus, 20 ms por pacote). Nos scripts:
`SetPlayerVoiceMuted(id, true)` e `IsPlayerTalking(id)` no servidor, `NetworkIsPlayerTalking(id)` no cliente.

---

## Parte 4 — Problemas comuns

| O que aparece | Causa provável | O que fazer |
|---|---|---|
| Servidor **offline** no launcher | Porta TCP 30120 fechada ou servidor desligado | Libere a porta (1.4) e teste `http://IP:30120/info.json` |
| Servidor online, mas o cliente diz **"O servidor não respondeu"** | Porta **UDP** fechada | Libere a UDP 30120 no firewall, no provedor e no roteador |
| **"Recusado: Servidor cheio"** | `maxPlayers` atingido | Aumente `maxPlayers` no `server.json` |
| **"Recusado: Nome inválido"** | Nome com menos de 3 caracteres ou símbolos | Ajuste o nome em Configurações → Perfil |
| **"Configure manifestUrl e game.checkUrl"** | `launcher.config.json` com os endereços de exemplo | Preencha com os seus endereços HTTPS (2.4) |
| **GTA VI: N problemas** | Arquivos do jogo ausentes ou alterados | Repare o jogo na loja e clique em Verificar |
| **"Conexão perdida com o servidor"** | Internet caiu ou servidor reiniciou | Conecte de novo pelo launcher |
| Não aparece nada no Discord | Discord fechado, aberto só no navegador, `applicationId` errado ou a opção "Exibir atividade atual" desligada no Discord | Abra o app do Discord, confira o ID e ative em Discord → Configurações → Privacidade da atividade |
| A porta 30120 **já está em uso** | Outro programa (ou outro servidor) nela | Feche o outro ou use `--port 30121` e ajuste o launcher |
