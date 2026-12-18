# Entrada sem telas do jogo (v140)

Pedido do dono: clicar Conectar -> caixinha "Conectando" no launcher -> o jogo abre direto na NOSSA tela de
carregamento -> tela de personagem. A tela "aperte SHIFT" e a tela de brilho da primeira vez nunca aparecem.

## Launcher (`src/ui.cpp` doPlay, `src/platform.cpp` gameHandoff)
- Sempre (antes era a opção `smoothStart`, desligada): o launcher fica na tela com a caixinha
  (`res/launcher-ui` `#join`) até: janela do `vodka.exe` existir (3 min) -> camada do 6M
  (`Local\6M-overlay-<pid>`) com imagem publicada (byte 24 = 1) e +2 presents do VODKA (byte 40).
- Pronto: launcher some por trás da cortina preta, jogo vai para a frente, launcher FECHA.
- Erro na mesma caixinha: jogo não abriu (3 min), jogo fechou, cliente não respondeu (120 s sem camada).
- As opções "Fechar o launcher ao jogar" e "Abertura sem cortes" saíram da tela de Configurações.

## Cliente (`win.rs`, `net.rs`, `continuar.rs`)
- A tela de carregamento cobre desde o primeiro quadro (antes: só depois da 1ª tecla e nunca na 1ª vez no PC).
- Servidor sem `loadscreen` de recurso: fica a tela nativa (info.json) até a tela de personagem.
- `auto_continuar` LIGADO por padrão: SHIFT (A no `bindings.ini` do VODKA = `Shift, Enter`) a cada 1,5 s com a
  janela do jogo na frente, até o jogador existir (40 toques / 150 s). O toque roda numa linha de execução à parte.
- Saída de segurança: `auto_continuar` parou sem o jogador existir -> a tela de carregamento sai (log
  `carregando: auto_continuar parou sem o jogador existir`).

## O que NÃO foi achado (não inventar)
Não há, no nosso repositório nem nos de referência (vi-mp, revived-mp, vicehook, VISE, kerosene), o arquivo nem a
chave em que o GTA VI 1.0.2.1 guarda "brilho já calibrado". O que se sabe: o VODKA guarda dados em
`%APPDATA%\app.skuza.vodka\data` (saves em `data\7952987A\saves`, `SARC*`; `settings.ini` é do VODKA, gráficos
e controles da camada, não do jogo) e passa `-skipToIIS` (pula logos e vídeos, não a tela de título).
Para pré-instalar: comparar a pasta `data` (tudo, não só `saves`) antes e depois de confirmar a tela de brilho
numa instalação limpa, achar o arquivo/bytes que mudam, e só então gravar (com cópia do original).
Até lá a tela de brilho é confirmada pelo `auto_continuar` (brilho padrão) por baixo da nossa tela.

## Não verificado no jogo
- se o SHIFT injetado confirma a tela de brilho (a "aperte SHIFT" foi vista: `parou (jogador no mundo) depois de 14 toques`);
- se a tela de brilho tem mais de uma etapa (o toque repete a cada 1,5 s até o jogador existir).

## Linhas do log (`VODKA\mods\sixm-client.log`)
`auto_continuar: ligado`, `auto_continuar: SHIFT mandado (toque 1)`, `auto_continuar: parou (jogador no mundo)`,
`carregando: primeira vez neste PC (a tela de brilho ...)`, `carregando: servidor sem loadscreen de recurso`,
`carregando: tela de carregamento saiu, jogador no servidor`.
