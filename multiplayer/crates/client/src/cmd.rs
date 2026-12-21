//! Live console: commands written to `sixm-cmd.txt` while the game runs, so
//! investigation does not need a game restart. One line: `<seq> <command> [args]`.
//! A command runs once, when its sequence number is higher than the last one run.
//! Numbers are hexadecimal with or without `0x`, except `seq`, seconds and hz (decimal).

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Dump `len` bytes at an absolute address.
    Read { addr: u64, len: u32 },
    /// Dump `len` bytes at image base + rva.
    Rva { rva: u64, len: u32 },
    /// List every ped in the pool with its position.
    Peds,
    /// List the ECS components of a ped handle.
    Comps { handle: u32 },
    /// Record the local ped (probe format) for `seconds` at `hz` samples per second.
    Probe { seconds: u32, hz: u32 },
    /// Write bytes at an absolute address. Changes the game.
    Write { addr: u64, bytes: Vec<u8> },
    /// Call a native handler (image-relative address) on a script thread with raw 64-bit
    /// argument cells, `runs` times at most `hz` per second. Installs the script hook on first use.
    Native { rva: u32, runs: u32, hz: u32, args: Vec<u64> },
    /// How many script ticks the hook has seen (0 when not installed).
    Ticks,
    /// Create a test ped 2 m from the local player and hold it there for a minute.
    Spawn,
    /// Send a chat line to the server (`N say texto` or `N /comando args`).
    Say { text: String },
    /// Blip / GPS pedido pelo console, igual aos eventos do servidor (`blip.rs`):
    /// `blip <id> <x> <y> <z> [estilo hex]`, `blipoff <id>`, `gps <x> <y> <z>`, `gps off`. Números decimais
    /// (o estilo em hex).
    Blip(crate::blip::Pedido),
    /// `blips`: lista todos os blips do pool (`icones.rs`) no sixm-out e no log.
    Blips,
    /// `blip aqui <estilo hex> [id]`: blip na posição do jogador (id padrão 900).
    BlipAqui { id: u32, estilo: u32, sprite: u32, nome: u32, cores: Option<(u32, u32)> },
    /// `estilos`: tabela de estilos de blip do jogo (`icones.rs`).
    Estilos,
    /// `blipcampo <handle hex> <off hex> <u32 hex>`: escreve 4 bytes num blip NOSSO, off 0x80..=0x14C menos ponteiros/handle (`icones::campo_permitido`) (`icones.rs`).
    BlipCampo { handle: i32, off: u32, valor: u32 },
    /// `blipdump <handle hex> [handle2 hex]`: bytes crus do blip e dos objetos apontados (`icones.rs`).
    BlipDump(Vec<i32>),
    /// `estilo <hash>`: um estilo, os pais e as listas (`icones.rs`).
    Estilo(u32),
    /// Hora / clima pelo console, igual aos eventos `__lv:clock` / `__lv:weather` (`clima.rs`):
    /// `hora <h> <m> [s]` (hora parada), `hora off`, `clima <NOME|0xHASH> [segundos]`, `clima off`.
    Clima(crate::clima::Pedido),
    /// HUD limpo (`hud.rs`, só com `hud = 1`): `hud`, `radar 0|1|off`, `hudmsg <tipos>|todos|off`, `hudmissao 0|1`.
    Hud(crate::hud::Pedido),
    /// Ferramentas de desenvolvedor (`dev.rs`, só com `dev = 1`): `noclip|god|invis|freeze [on|off]`, `heal`, `tpm`, `dev`.
    Dev(crate::dev::Pedido),
    /// Carros (`carro.rs`): `carro <modelo|0xHASH>`, `apagarcarro`, `trancarcarro <n>`.
    Carro(crate::carro::Pedido),
    /// Personagem próprio (`modelo.rs`): `modelo <nome|0xhash>`, `modelo volta`, `modelos`, `vestir 0xITEM ...`.
    Modelo(crate::modelo::Pedido),
    /// Armas (`armas.rs`, só com `armas = 1`): `arma <nome|0xHASH> [municao]`, `tirararmas`, `armas [todas]`, `municao <nome> <n>`.
    Arma(crate::armas::Pedido),
    /// v47: `scripts` lists the game's script threads; `permitir <nome|0xhash>` widens the allowlist.
    Scripts,
    /// `zerar`: zera o personagem agora (`zerado.rs`, só com `zerado = 1`).
    Zerar,
    Permitir(String),
    /// v49d: despejos da memória (só leitura, `despejo.rs`): `dumpscripts`, `dumpui`, `dumparquivos`.
    Despejo(crate::despejo::Tipo),
    /// v83t: `dumpscript <hash|nome>`: programa carregado de um thread vivo (proprio.rs).
    DumpScript(u32),
    /// `menuler`, `menutroca a b`, `menucopia a b d`, `menuvolta` (`menu.rs`, só com `menu_limpo = 1`).
    Menu(crate::menu::Pedido),
    /// `pvpteste [vida|morte|mira|raio]`: mede no jogo o que falta do PvP e despeja no log (`pvp.rs`, só com `combate_teste = 1`).
    PvpTeste(crate::pvp::ModoTeste),
    /// `esc` (com o ESC aberto): despeja as linhas-widget vivas; `esc volta` devolve os ponteiros (`esc.rs`).
    Esc(crate::esc::Pedido),
    /// Stop this client and let the loader start the newest `sixm-core.bin`.
    Reload,
    /// `textoachar <texto>`: procura o texto (UTF-8 e UTF-16) na memória do jogo, em segundo plano.
    TextoAchar(String),
    /// v196: todos os textos (ASCII, terminados em zero) da memória do jogo que CONTÊM o pedaço (ex. nomes de animação).
    TextoParte(String),
    /// `textohash <hash hex>`: pergunta ao jogo o texto de um hash (como DOES_TEXT_LABEL_EXIST, mas devolve o ponteiro).
    TextoHash(u32),
    /// `textoobj <hash hex>`: o objeto de texto que a tabela guarda para o hash (0x037580D0), com a vtable.
    TextoObj(u32),
    /// `textohashtroca <hash hex> <texto>`: troca no lugar o texto que o jogo devolve para o hash (se couber).
    TextoHashTroca { hash: u32, novo: String },
    /// `textolayout <hash hex> [teste]`: mede o objeto de texto do hash (nomelongo.rs); com `teste`, troca/reler/devolve um texto de teste.
    TextoLayout { hash: u32, teste: bool },
    /// `textohashvolta <hash hex>`: desfaz o `textohashtroca`.
    TextoHashVolta(u32),
    /// `blipcor <handle hex> <rgba icone> <rgba fundo>`: cores (RRGGBBAA) de um blip NOSSO (+0xF0 / +0xF4).
    BlipCor { handle: i32, icone: u32, fundo: u32 },
    /// `blipmundo [raio_m]`: com o jogador parado perto de um blip, despeja (log) o resumo do pool por canal de exibição
    /// (+0xA9), os blips mais próximos e os bytes completos do nosso e dos 3 mais próximos do jogo (`canais.rs`, só leitura).
    BlipMundo { raio: f32 },
    /// `blipcanal <handle hex|todos> <canais hex 0..1f>`: troca os bits 0..4 de +0xA9 de um blip NOSSO (`canais.rs`).
    BlipCanal { handle: Option<i32>, canais: u8 },
    /// `blipcanalteste [segundos]`: teste automático, um canal por vez nos blips NOSSOS, com devolução (`canais.rs`).
    BlipCanalTeste { seg: u32 },
    /// `textotroca <addr hex> <texto novo>`: troca um texto ACHADO pelo último `textoachar` (mesmo tamanho ou menor).
    TextoTroca { addr: u64, novo: String },
}

pub const MAX_READ: u32 = 16 * 1024 * 1024;

fn hex(s: &str) -> Option<u64> {
    u64::from_str_radix(s.trim_start_matches("0x").trim_start_matches("0X"), 16).ok()
}

pub fn parse(line: &str) -> Option<(u64, Command)> {
    // Chat keeps its spaces, so it is taken from the raw line.
    let trimmed = line.trim_start();
    let (seq_text, rest) = trimmed.split_once(char::is_whitespace).unwrap_or((trimmed, ""));
    let rest = rest.trim_start();
    if let Ok(seq) = seq_text.parse::<u64>() {
        let say = rest.get(..4).filter(|w| w.eq_ignore_ascii_case("say ")).map(|_| &rest[4..]);
        let text = say.or_else(|| rest.starts_with('/').then_some(rest));
        if let Some(text) = text {
            let text = crate::chat::clean(text);
            return (!text.is_empty()).then_some((seq, Command::Say { text }));
        }
    }
    if let Ok(seq) = seq_text.parse::<u64>() {
        let low = rest.to_ascii_lowercase();
        if low.starts_with("textoparte ") {
            let t = rest["textoparte ".len()..].trim();
            return (t.len() >= 3 && t.len() <= 64 && t.is_ascii()).then(|| (seq, Command::TextoParte(t.to_ascii_lowercase())));
        }
        if let Some(t) = low.strip_prefix("textoachar ").map(|_| rest["textoachar ".len()..].trim()) {
            return (!t.is_empty() && t.len() <= 200).then(|| (seq, Command::TextoAchar(t.to_string())));
        }
        if low.starts_with("textohashtroca ") {
            let r = rest["textohashtroca ".len()..].trim_start();
            let (h, novo) = r.split_once(char::is_whitespace)?;
            let novo = novo.trim();
            return (!novo.is_empty() && novo.len() <= crate::nomelongo::LIMITE_COMANDO)
                .then_some((seq, Command::TextoHashTroca { hash: u32::try_from(hex(h)?).ok()?, novo: novo.to_string() }));
        }
        if low.starts_with("textotroca ") {
            let r = rest["textotroca ".len()..].trim_start();
            let (a, novo) = r.split_once(char::is_whitespace)?;
            let novo = novo.trim();
            return (!novo.is_empty() && novo.len() <= 200).then_some((seq, Command::TextoTroca { addr: hex(a)?, novo: novo.to_string() }));
        }
    }
    let mut it = line.split_whitespace();
    let seq: u64 = it.next()?.parse().ok()?;
    let name = it.next()?.to_ascii_lowercase();
    let args: Vec<&str> = it.collect();
    let cmd = match (name.as_str(), args.as_slice()) {
        ("read", [a, l]) => Command::Read { addr: hex(a)?, len: u32::try_from(hex(l)?).ok().filter(|l| (1..=MAX_READ).contains(l))? },
        ("rva", [a, l]) => Command::Rva { rva: hex(a)?, len: u32::try_from(hex(l)?).ok().filter(|l| (1..=MAX_READ).contains(l))? },
        ("peds", []) => Command::Peds,
        ("comps", [h]) => Command::Comps { handle: u32::try_from(hex(h)?).ok()? },
        ("probe", [s, h]) => {
            let (seconds, hz): (u32, u32) = (s.parse().ok()?, h.parse().ok()?);
            if !(1..=600).contains(&seconds) || !(1..=20).contains(&hz) {
                return None;
            }
            Command::Probe { seconds, hz }
        }
        ("write", [a, b]) => {
            if b.len() % 2 != 0 || b.is_empty() || b.len() > 512 {
                return None;
            }
            let bytes = (0..b.len()).step_by(2).map(|i| u8::from_str_radix(&b[i..i + 2], 16).ok()).collect::<Option<Vec<u8>>>()?;
            Command::Write { addr: hex(a)?, bytes }
        }
        ("blip", [aqui, e, rest @ ..]) if aqui.eq_ignore_ascii_case("aqui") && (rest.len() <= 3 || rest.len() == 5) => Command::BlipAqui {
            estilo: u32::try_from(hex(e)?).ok().filter(|h| *h != 0)?,
            id: match rest.first() {
                Some(i) => i.parse().ok()?,
                None => 900,
            },
            sprite: match rest.get(1) {
                Some(s) => u32::try_from(hex(s)?).ok()?,
                None => 0,
            },
            nome: match rest.get(2) {
                Some(s) => u32::try_from(hex(s)?).ok()?,
                None => 0,
            },
            cores: match (rest.get(3), rest.get(4)) {
                (Some(i), Some(f)) => Some((u32::try_from(hex(i)?).ok()?, u32::try_from(hex(f)?).ok()?)),
                _ => None,
            },
        },
        ("blip", [id, x, y, z, rest @ ..]) if rest.len() <= 1 => {
            let n = |v: &str| v.parse::<f32>().ok().filter(|v| v.is_finite() && v.abs() < 100_000.0);
            let estilo = match rest.first() {
                Some(h) => Some(u32::try_from(hex(h)?).ok().filter(|h| *h != 0)?),
                None => None,
            };
            let b = crate::blip::Blip { pos: [n(x)?, n(y)?, n(z)?], sprite: 0, cor: None, escala: None, estilo, nome: 0, cores: None };
            Command::Blip(crate::blip::Pedido::Por(id.parse().ok()?, b))
        }
        ("blips", []) => Command::Blips,
        ("estilos", []) => Command::Estilos,
        ("textohashvolta", [h]) => Command::TextoHashVolta(u32::try_from(hex(h)?).ok()?),
        ("blipcor", [h, a, b]) => Command::BlipCor {
            handle: i32::try_from(hex(h)?).ok()?,
            icone: u32::try_from(hex(a)?).ok()?,
            fundo: u32::try_from(hex(b)?).ok()?,
        },
        ("textolayout", [h]) => Command::TextoLayout { hash: u32::try_from(hex(h)?).ok()?, teste: false },
        ("textolayout", [h, t]) if t.eq_ignore_ascii_case("teste") => Command::TextoLayout { hash: u32::try_from(hex(h)?).ok()?, teste: true },
        ("textoobj", [h]) => Command::TextoObj(u32::try_from(hex(h)?).ok()?),
        ("textohash", [h]) => Command::TextoHash(u32::try_from(hex(h)?).ok()?),
        ("blipcampo", [h, o, v]) => Command::BlipCampo {
            handle: i32::try_from(hex(h)?).ok()?,
            off: u32::try_from(hex(o)?).ok().filter(|o| crate::icones::campo_permitido(*o))?,
            valor: u32::try_from(hex(v)?).ok()?,
        },
        ("blipmundo", []) => Command::BlipMundo { raio: 80.0 },
        ("blipmundo", [r]) => Command::BlipMundo { raio: r.parse::<f32>().ok().filter(|r| (5.0..=2000.0).contains(r))? },
        ("blipcanal", [h, c]) => Command::BlipCanal {
            handle: if h.eq_ignore_ascii_case("todos") { None } else { Some(i32::try_from(hex(h)?).ok()?) },
            canais: u8::try_from(hex(c)?).ok().filter(|c| *c <= crate::canais::MASCARA_CANAIS)?,
        },
        ("blipcanalteste", []) => Command::BlipCanalTeste { seg: 12 },
        ("blipcanalteste", [s]) => Command::BlipCanalTeste { seg: s.parse::<u32>().ok().filter(|s| (4..=60).contains(s))? },
        ("blipdump", hs) if (1..=2).contains(&hs.len()) => Command::BlipDump(hs.iter().map(|h| hex(h).and_then(|v| i32::try_from(v).ok())).collect::<Option<Vec<i32>>>()?),
        ("estilo", [h]) => Command::Estilo(u32::try_from(hex(h)?).ok()?),
        ("blipoff", [id]) => Command::Blip(crate::blip::Pedido::Tirar(id.parse().ok()?)),
        ("gps", [off]) if off.eq_ignore_ascii_case("off") => Command::Blip(crate::blip::Pedido::Gps(None)),
        ("gps", [x, y, z]) => {
            let n = |v: &str| v.parse::<f32>().ok().filter(|v| v.is_finite() && v.abs() < 100_000.0);
            Command::Blip(crate::blip::Pedido::Gps(Some([n(x)?, n(y)?, n(z)?])))
        }
        (n @ ("hud" | "radar" | "hudmsg" | "hudmissao"), a) => Command::Hud(crate::hud::parse_cmd(n, a)?),
        ("hora", [off]) if off.eq_ignore_ascii_case("off") => Command::Clima(crate::clima::Pedido::Hora(None)),
        ("hora", [h, m, rest @ ..]) if rest.len() <= 1 => {
            let s = match rest.first() {
                Some(s) => s.parse().ok()?,
                None => 0,
            };
            Command::Clima(crate::clima::Pedido::Hora(Some(crate::clima::Hora::nova(h.parse().ok()?, m.parse().ok()?, s, 0)?)))
        }
        ("clima", [off]) if off.eq_ignore_ascii_case("off") => Command::Clima(crate::clima::Pedido::Clima(None)),
        ("clima", [nome, rest @ ..]) if rest.len() <= 1 => {
            let transicao = match rest.first() {
                Some(t) => t.parse::<f32>().ok().filter(|t| (0.0..=600.0).contains(t))?,
                None => 0.0,
            };
            Command::Clima(crate::clima::Pedido::Clima(Some(crate::clima::Clima { hash: crate::clima::hash_de(nome)?, transicao })))
        }
        (n @ ("noclip" | "god" | "invis" | "invisivel" | "freeze" | "congelar" | "heal" | "curar" | "tpm" | "dev" | "soltar" | "unstuck"), a) => {
            Command::Dev(crate::dev::parse_cmd(n, a)?)
        }
        ("carro", [m]) => Command::Carro(crate::carro::Pedido::Criar { model: crate::carro::modelo(m)? }),
        ("apagarcarro", []) => Command::Carro(crate::carro::Pedido::Apagar),
        ("trancarcarro", [n]) => Command::Carro(crate::carro::Pedido::Trancar(n.parse().ok()?)),
        ("modelo", [v]) if v.eq_ignore_ascii_case("volta") => Command::Modelo(crate::modelo::Pedido::Voltar),
        ("modelo", [m]) => Command::Modelo(crate::modelo::Pedido::Trocar { modelo: crate::modelo::parse_modelo(m)?, roupa: Vec::new() }),
        ("modelos", []) => Command::Modelo(crate::modelo::Pedido::Listar),
        ("vestir", itens) => Command::Modelo(crate::modelo::Pedido::Vestir(crate::modelo::parse_itens(itens)?)),
        ("zerar", []) => Command::Zerar,
        (n @ ("arma" | "tirararmas" | "armas" | "municao"), a) => Command::Arma(crate::armas::parse_cmd(n, a)?),
        ("ticks", []) => Command::Ticks,
        ("dumpscript", [h]) => Command::DumpScript(if h.starts_with("0x") { hex(h)? as u32 } else { crate::cru::joaat(h) }),
        ("dumpscripts", []) => Command::Despejo(crate::despejo::Tipo::Scripts),
        ("dumpui", []) => Command::Despejo(crate::despejo::Tipo::Ui),
        ("dumparquivos", []) => Command::Despejo(crate::despejo::Tipo::Arquivos),
        ("scripts", []) => Command::Scripts,
        ("permitir", [v]) => Command::Permitir(v.to_string()),
        ("spawn", []) => Command::Spawn,
        ("pvpteste", []) => Command::PvpTeste(crate::pvp::ModoTeste::Vida),
        ("pvpteste", [m]) => Command::PvpTeste(crate::pvp::ModoTeste::parse(m)?),
        (n @ ("menuler" | "menutroca" | "menucopia" | "menuvolta"), a) => Command::Menu(crate::menu::parse_cmd(n, a)?),
        ("esc", a) => Command::Esc(crate::esc::parse_cmd(a)?),
        ("reload", []) => Command::Reload,
        ("native", [rva, rest @ ..]) => {
            let args = rest.iter().map(|a| hex(a)).collect::<Option<Vec<u64>>>()?;
            if args.len() > 32 {
                return None;
            }
            Command::Native { rva: u32::try_from(hex(rva)?).ok()?, runs: 1, hz: 1, args }
        }
        ("nativeloop", [rva, runs, hz, rest @ ..]) => {
            let (runs, hz): (u32, u32) = (runs.parse().ok()?, hz.parse().ok()?);
            let args = rest.iter().map(|a| hex(a)).collect::<Option<Vec<u64>>>()?;
            if args.len() > 32 || !(1..=2000).contains(&runs) || !(1..=60).contains(&hz) {
                return None;
            }
            Command::Native { rva: u32::try_from(hex(rva)?).ok()?, runs, hz, args }
        }
        _ => return None,
    };
    Some((seq, cmd))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_commands() {
        assert_eq!(parse("1 read 0x100030100 800"), Some((1, Command::Read { addr: 0x1_0003_0100, len: 0x800 })));
        assert_eq!(parse("2 rva ab56e38 8"), Some((2, Command::Rva { rva: 0xab56e38, len: 8 })));
        assert_eq!(parse("  3   PEDS "), Some((3, Command::Peds)));
        assert_eq!(parse("4 comps 460001"), Some((4, Command::Comps { handle: 0x460001 })));
        assert_eq!(parse("5 probe 30 10"), Some((5, Command::Probe { seconds: 30, hz: 10 })));
        assert_eq!(parse("6 write 1000 0000803f"), Some((6, Command::Write { addr: 0x1000, bytes: vec![0, 0, 0x80, 0x3f] })));
        assert_eq!(parse("7 native 4504480"), Some((7, Command::Native { rva: 0x4504480, runs: 1, hz: 1, args: vec![] })));
        assert_eq!(
            parse("8 nativeloop 3cd7220 100 20 1 2 0xffffffffffffffff"),
            Some((8, Command::Native { rva: 0x3cd7220, runs: 100, hz: 20, args: vec![1, 2, u64::MAX] }))
        );
        assert_eq!(parse("9 ticks"), Some((9, Command::Ticks)));
        use crate::pvp::ModoTeste as M;
        assert_eq!(parse("30 pvpteste"), Some((30, Command::PvpTeste(M::Vida))));
        assert_eq!(parse("31 pvpteste MIRA"), Some((31, Command::PvpTeste(M::Mira))));
        assert_eq!(parse("32 pvpteste morte"), Some((32, Command::PvpTeste(M::Morte))));
        assert_eq!(parse("33 pvpteste raio"), Some((33, Command::PvpTeste(M::Raio))));
        assert_eq!(parse("35 pvpteste relacao"), Some((35, Command::PvpTeste(M::Relacao))));
        assert_eq!(parse("34 pvpteste tudo"), None);
        assert_eq!(parse("10 dumpui"), Some((10, Command::Despejo(crate::despejo::Tipo::Ui))));
        use crate::modelo::Pedido as P;
        assert_eq!(parse("20 modelo 0xfbf1dae41545b75d"), Some((20, Command::Modelo(P::Trocar { modelo: 0xfbf1_dae4_1545_b75d, roupa: vec![] }))));
        assert_eq!(parse("21 modelo VOLTA"), Some((21, Command::Modelo(P::Voltar))));
        assert_eq!(parse("22 modelos"), Some((22, Command::Modelo(P::Listar))));
        assert_eq!(parse("23 vestir 0x1 0xabc"), Some((23, Command::Modelo(P::Vestir(vec![1, 0xabc])))));
        assert_eq!(parse("24 vestir"), None);
        assert_eq!(parse("24 modelo"), None);
        use crate::blip::{Blip, Pedido};
        assert_eq!(parse("13 blip aqui c43f3a7c"), Some((13, Command::BlipAqui { id: 900, estilo: 0xc43f3a7c, sprite: 0, nome: 0, cores: None })));
        assert_eq!(parse("13 blip aqui ff09764c 901 6a226e4e"), Some((13, Command::BlipAqui { id: 901, estilo: 0xff09764c, sprite: 0x6a226e4e, nome: 0, cores: None })));
        assert_eq!(parse("13 blip aqui ff09764c 901 6a226e4e 0 ffffffff 1e90ffff"), Some((13, Command::BlipAqui { id: 901, estilo: 0xff09764c, sprite: 0x6a226e4e, nome: 0, cores: Some((0xffffffff, 0x1e90ffff)) })));
        assert_eq!(
            parse("13 blip 1 -2395.5 -3500 9.2 1234abcd"),
            Some((13, Command::Blip(Pedido::Por(1, Blip { pos: [-2395.5, -3500.0, 9.2], sprite: 0, cor: None, escala: None, estilo: Some(0x1234_abcd), nome: 0, cores: None }))))
        );
        assert_eq!(parse("15 textoachar Pães Torreri - Centro"), Some((15, Command::TextoAchar("Pães Torreri - Centro".into()))));
        assert_eq!(parse("16 textoparte @Roll"), Some((16, Command::TextoParte("@roll".into()))));
        assert_eq!(parse("17 textoparte ab"), None);
        assert_eq!(parse("16 textotroca 1a2b Garagem Central"), Some((16, Command::TextoTroca { addr: 0x1a2b, novo: "Garagem Central".into() })));
        assert_eq!(parse("17 textohashtroca 077428a0 Garagem"), Some((17, Command::TextoHashTroca { hash: 0x077428a0, novo: "Garagem".into() })));
        assert_eq!(parse("17 textolayout 077428a0"), Some((17, Command::TextoLayout { hash: 0x077428a0, teste: false })));
        assert_eq!(parse("17 textolayout 077428a0 teste"), Some((17, Command::TextoLayout { hash: 0x077428a0, teste: true })));
        assert_eq!(parse("17 textolayout 077428a0 outra"), None);
        assert_eq!(parse("17 textolayout"), None);
        let longo = "x".repeat(600);
        assert_eq!(parse(&format!("17 textohashtroca 077428a0 {longo}")), Some((17, Command::TextoHashTroca { hash: 0x077428a0, novo: longo.clone() })));
        assert_eq!(parse(&format!("17 textohashtroca 077428a0 {}", "x".repeat(1025))), None);
        assert_eq!(parse("18 blipcor 1a ff0000ff 00ff00ff"), Some((18, Command::BlipCor { handle: 0x1a, icone: 0xff0000ff, fundo: 0x00ff00ff })));
        assert_eq!(parse("19 blipcampo 1a b0 0"), None);
        assert_eq!(parse("40 blipmundo"), Some((40, Command::BlipMundo { raio: 80.0 })));
        assert_eq!(parse("40 blipmundo 150"), Some((40, Command::BlipMundo { raio: 150.0 })));
        assert_eq!(parse("40 blipmundo 1"), None);
        assert_eq!(parse("41 blipcanal todos 13"), Some((41, Command::BlipCanal { handle: None, canais: 0x13 })));
        assert_eq!(parse("41 blipcanal 1a 1b"), Some((41, Command::BlipCanal { handle: Some(0x1a), canais: 0x1b })));
        assert_eq!(parse("41 blipcanal todos ff"), None);
        assert_eq!(parse("42 blipcanalteste"), Some((42, Command::BlipCanalTeste { seg: 12 })));
        assert_eq!(parse("42 blipcanalteste 20"), Some((42, Command::BlipCanalTeste { seg: 20 })));
        assert_eq!(parse("42 blipcanalteste 1"), None);
        assert!(parse("19 blipcampo 1a 90 0").is_some());
        assert_eq!(parse("14 blipoff 1"), Some((14, Command::Blip(Pedido::Tirar(1)))));
        assert_eq!(parse("20 hora 12 0"), Some((20, Command::Clima(crate::clima::Pedido::Hora(crate::clima::Hora::nova(12, 0, 0, 0))))));
        assert_eq!(parse("30 radar 0"), Some((30, Command::Hud(crate::hud::Pedido::Radar(0)))));
        assert_eq!(parse("31 hudmsg todos"), Some((31, Command::Hud(crate::hud::Pedido::Parar(crate::hud::Parar::Todos)))));
        assert_eq!(parse("21 hora off"), Some((21, Command::Clima(crate::clima::Pedido::Hora(None)))));
        assert_eq!(parse("22 hora 25 0"), None);
        assert_eq!(
            parse("23 clima 0xB677829F 10"),
            Some((23, Command::Clima(crate::clima::Pedido::Clima(Some(crate::clima::Clima { hash: 0xB677829F, transicao: 10.0 })))))
        );
        assert_eq!(parse("24 clima off"), Some((24, Command::Clima(crate::clima::Pedido::Clima(None)))));
        assert_eq!(parse("15 gps off"), Some((15, Command::Blip(Pedido::Gps(None)))));
        assert_eq!(parse("16 gps 1 2 3"), Some((16, Command::Blip(Pedido::Gps(Some([1.0, 2.0, 3.0]))))));
        use crate::dev::Pedido as D;
        assert_eq!(parse("30 noclip"), Some((30, Command::Dev(D::Noclip(None)))));
        assert_eq!(parse("31 god off"), Some((31, Command::Dev(D::God(Some(false))))));
        assert_eq!(parse("32 tpm"), Some((32, Command::Dev(D::Tpm))));
        assert_eq!(parse("33 heal"), Some((33, Command::Dev(D::Curar))));
        assert_eq!(parse("34 tpm agora"), None);
        use crate::carro::Pedido as C;
        assert_eq!(parse("20 carro akane"), Some((20, Command::Carro(C::Criar { model: 0x81C1_7FD1_616D_25F4 }))));
        assert_eq!(parse("21 carro 0x81C17FD1616D25F4"), Some((21, Command::Carro(C::Criar { model: 0x81C1_7FD1_616D_25F4 }))));
        assert_eq!(parse("22 apagarcarro"), Some((22, Command::Carro(C::Apagar))));
        assert_eq!(parse("23 trancarcarro 2"), Some((23, Command::Carro(C::Trancar(2)))));
        assert_eq!(parse("24 carro"), None);
        assert_eq!(parse("24 trancarcarro x"), None);
        assert_eq!(parse("17 blip 1 1 2"), None);
        assert_eq!(parse("17 blip 1 1 2 3 0"), None);
        assert_eq!(parse("10 say  bora  na orla "), Some((10, Command::Say { text: "bora  na orla".into() })));
        assert_eq!(parse("11 /car adder"), Some((11, Command::Say { text: "/car adder".into() })));
        assert_eq!(parse("12 SAY oi"), Some((12, Command::Say { text: "oi".into() })));
    }

    #[test]
    fn rejects_bad_commands() {
        for bad in [
            "", "peds", "x peds", "1 nope", "1 read 10", "1 read zz 10", "1 read 10 0", "1 read 10 2000000",
            "1 probe 0 10", "1 probe 10 100", "1 write 10 abc", "1 write 10 zz", "1 write 10", "1 peds extra", "1 comps 1ffffffff", "1 native", "1 native zz", "1 native 1ffffffff", "1 nativeloop 10 0 20", "1 nativeloop 10 5 100", "1 say ", "1 say", "x say oi",
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn lines_written_by_6m_chat() {
        // online/chat/chat_core.h commandLine(): "N say texto\r\n" / "N /comando\r\n"; win.rs reads lines().next()
        let t = "1797307635060 say oi galera, chegando\r\n";
        assert_eq!(parse(t.lines().next().unwrap()), Some((1797307635060, Command::Say { text: "oi galera, chegando".into() })));
        let t = "1797307635061 /car infernus\r\n";
        assert_eq!(parse(t.lines().next().unwrap()), Some((1797307635061, Command::Say { text: "/car infernus".into() })));
    }
}
