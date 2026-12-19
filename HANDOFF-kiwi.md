# Handoff: FasterMP/SixM e servidor Kiwi -> multiSIX (19/12/2026)

## Pedido do Ian
Entender como o SixM faz o multiplayer, pegar os scripts de cliente do servidor em que ele entrou e fazer o
multiSIX ter **tudo que o servidor RP Kiwi tem** (como servidor de exemplo do multiSIX). Ele topou usar código do
FasterMP (GPL-3.0), o que deixaria o multiSIX GPL. Falta o amigo (Reflexo?) confirmar GPL e mexer na plataforma
(`COMECE-AQUI.md` pede para combinar antes de mexer em `multiplayer/`, `online/`, `src/`).

## Fatos medidos
- SixM = **FasterMP** (README deles: "FasterMP (previously SixM)"). Código aberto: github.com/traidy2222/FasterMP,
  GPL-3.0-or-later. Rust. Arquivos: `sixm_host.dll` (ponte pequena, carrega `sixm.dll`) + `sixm.dll` (cliente).
- Carregam como mod comum do larp/Vodka (export `larp_mod_main`, pasta `mods` ao lado do `vodka.exe`).
- Peças do FasterMP: rede QUIC (quinn) com fingerprint do servidor; outros jogadores = "puppets" (ped/carro local
  movido pelas posições da rede, só de quem está perto); scripts Luau com camada FiveM (`fivem.rs`); NUI via
  WebView2 num processo separado, capturado e desenhado no jogo; voz Opus + filtro de ruído, 30 m, tecla N;
  login opcional pelo Fluxer; lista de servidores em sixm-servers.vercel.app; atualiza sozinho pelo GitHub.
- Modo livre (o Kiwi usa): mod `mods/larp-freemode` deixa o script `story000` vivo e recusa as missões depois que
  o mundo carrega; save próprio, nunca toca no save do jogador. Modo história: não bloqueia nada.
- Chave de carro: `mods/sixm/src/car_keys.rs` (`car.key_locked`, `car.unlock_keys`, `car.lock_keys`): a trava são
  dois bits no carro; hashes vindos do Kerosene (ACDevkit, MIT).

## No PC do Ian (Windows, usuário Oliveira)
- FasterMP instalado pelo launcher deles em `%LOCALAPPDATA%\VODKA\mods` (`sixm.dll`, `sixm_host.dll`).
- Os arquivos do multiSIX que estavam nessa pasta foram movidos pelo Ian com `guardar-mods-multisix.bat` para
  `C:\Users\Oliveira\multiSIX-mods-guardados`. Para voltar: `devolver-mods-multisix.bat` (tira o FasterMP para
  `C:\Users\Oliveira\FasterMP-tirado-dos-mods`). Esses .bat não foram testados num Windows.
- **Não abrir pelo launcher do FasterMP**: ele inicia o `vodka.exe` sem `LARP_CACHE_DIR`, o jogo usa
  `%LOCALAPPDATA%\larp\cache` (vazio) e recompila tudo. O cache certo é
  `%APPDATA%\app.skuza.vodka\cache` (do `launcher-config.json` do Vodka). Abrir pelo launcher do Vodka.
- Scripts de cliente do servidor ficam em `%LOCALAPPDATA%\larp\mods-data\sixm\resources\<hash>.json`.

## Servidor Kiwi (KiwiRP, francês) — `cried-bobby.tun.ply.gg:14684`
15 resources de cliente: kiwi (empregos, aparência, ilegal, estoque, admin, celular/contratos), kiwi_cles (chave),
kiwi_vol (roubo/clonar chave), kiwi_jauges (fome/sede), kiwi_rideau (tela de entrada), chat, voice, roster,
weapons, waypoint, playerblips, god, peds, car-tools, moderation. Extraídos no zip `scripts-cliente-Kiwi.zip`
que o Ian recebeu. O lado do servidor não vem para o jogador. O código e a arte do Kiwi não têm licença aberta:
refazer cada sistema do nosso jeito, não copiar.

## No repo multiSIX (gustavobraulio723-prog/sixm)
- Branch `ian/kiwi-paridade`: `docs/KIWI-PARIDADE.md` (tabela sistema por sistema do que falta e onde está no
  FasterMP) e este arquivo.
- base-rp já tem: personagem, dinheiro, banco, inventário, fome/sede, chat, admin, roupas, emotes, 3 idiomas.
- A API de scripts do multiSIX tem ~35 funções (`scripts.rs`) e 40 nativas medidas (`docs/NATIVES.md`); o Kiwi
  usa ~150 funções da API do FasterMP. O trabalho grande é na plataforma.

## Próximo passo
Com o sim do amigo: **bloco carro** na plataforma (trava de chave, portas, motor, criar carro do jogador,
consertar, achar carro perto), depois `rp-chaves`, `rp-garagem` e oficina na base-rp. Medir no jogo antes de usar
qualquer nativa. Juntar tudo para um teste só no jogo.
