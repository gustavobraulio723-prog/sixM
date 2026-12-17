# Auditoria de scripts — mundo branco

Fonte: linhas `cru: largada` e `cru: scripts rodando` de /home/claude/crash1 e teste41 (contagem = linhas de log).
Registro do jogo: 746 scripts. Só tem nome quem já foi identificado.

| Script | Visto | Decisão | Por quê |
|---|---|---|---|
| story000 (0x5b5eeffe) | todas | liberado sempre | nosso tick roda nele |
| 0xf024c932 | 36 largadas | liberado, depois encerrado | abertura; sem ela tela preta (v89c–v92c) |
| regions (0x2f44071a) | 172 | liberado | roda no boot em toda sessão |
| 0x9866af61, 0x9055121a, 0x8e304ce4, 0xa84e304a | 57–67 | liberados | rodam no boot em toda sessão (v47); nome desconhecido |
| nieauthored | 127k linhas, 11 recusas | **recusado desde o boot** | eventos do mundo |
| billionaireprecinctassault | 5 | **recusado desde o boot** | missão |
| vehicleracing | 21 | **recusado desde o boot** | atividade de corrida |
| drivethrumeltdown | 7 | **recusado desde o boot** | missão |
| storyhubs | 20 | **recusado desde o boot** | hubs da história |
| acthub | 5 | **recusado desde o boot** | hub de atividades |
| 0xca62933d, 0x12aa79d2, 0xab797626, 0xe236abc5, 0x9513bb24, 0x5a4d41dc, 0xd65ed092 e outros 0x… | 5–24 | recusado depois que o jogador fica livre | fora da lista; nome desconhecido, recusar antes não foi medido |

Antes do jogador ficar livre só os nomes em negrito são recusados (`cru::SEMPRE_RECUSADOS`); o resto
segue a porta do v90c para não voltar a tela preta. Lista branca padrão: `cru::PERMITIR_PADRAO`
(o `server-data/base-6m/server.json` não define `cru_permitir`, então usa ela).
