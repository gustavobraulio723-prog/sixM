//! Discord Rich Presence while playing ("Playing GTA VI online" on the player's Discord profile).
//!
//! Talks to the Discord desktop app over its local IPC pipe (`\\.\pipe\discord-ipc-0..9` on Windows),
//! no SDK and no internet. Everything runs on its own thread: the game loop only stores atomics
//! (`set_carregando`) and drains log lines (`drenar`). Discord not running: tries again every 15 s,
//! quietly. The launcher uses the same Discord application and clears its own presence while the game
//! window is open (src/ui.cpp `updatePresence`), so only this one shows while playing.
//!
//! `sixm.ini`: `discord = 0` turns it off; `discord_app = <id>` changes the Discord application
//! (default: the official multiSIX one).
//!
//! NOT run against a real Discord yet: the frame format and the JSON are tested here (pure functions).

use std::io::{self, Read, Write};
use std::net::SocketAddr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// The official multiSIX application on Discord (art asset `logo`).
pub const APP_PADRAO: &str = "1583578304621969410";
pub const SITE: (&str, &str) = ("multisix.net", "https://multisix.net");
pub const CONVITE: (&str, &str) = ("Join the Discord", "https://discord.gg/T4jbvQJPBG");

pub const OP_HANDSHAKE: u32 = 0;
pub const OP_FRAME: u32 = 1;
pub const OP_CLOSE: u32 = 2;
pub const OP_PING: u32 = 3;
pub const OP_PONG: u32 = 4;
const MAX_FRAME: u32 = 64 * 1024;

const RETRY: Duration = Duration::from_secs(15);
/// Discord accepts 5 activity updates per 20 s; one every 4 s stays inside it.
const MIN_ENTRE_ENVIOS: Duration = Duration::from_secs(4);
const INFO_A_CADA: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// `discord = 0|1` (default 1).
    pub ligado: bool,
    /// `discord_app = <application id>` (only digits).
    pub app: String,
}

impl Default for Config {
    fn default() -> Self {
        Config { ligado: true, app: APP_PADRAO.into() }
    }
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) {
        match k {
            "discord" => self.ligado = v != "0",
            "discord_app" if (15..=22).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit()) => self.app = v.to_string(),
            _ => {}
        }
    }
}

// ---------- frames ----------

/// One IPC frame: op (u32 LE), payload length (u32 LE), payload.
pub fn encode_frame(op: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// (op, length) from the 8-byte header.
pub fn decode_header(h: [u8; 8]) -> (u32, u32) {
    (u32::from_le_bytes([h[0], h[1], h[2], h[3]]), u32::from_le_bytes([h[4], h[5], h[6], h[7]]))
}

/// Reads one whole frame. Refuses payloads above 64 KiB (Discord's answers are a few KiB).
pub fn read_frame<R: Read>(r: &mut R) -> io::Result<(u32, Vec<u8>)> {
    let mut h = [0u8; 8];
    r.read_exact(&mut h)?;
    let (op, len) = decode_header(h);
    if len > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("frame of {len} bytes")));
    }
    let mut p = vec![0u8; len as usize];
    r.read_exact(&mut p)?;
    Ok((op, p))
}

pub fn handshake_json(app: &str) -> String {
    serde_json::json!({ "v": 1, "client_id": app }).to_string()
}

// ---------- activity ----------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Atividade {
    pub details: String,
    pub state: String,
    /// Unix seconds; 0 = no timer.
    pub inicio: u64,
    /// (players, max): shown as "(3 of 64)".
    pub party: Option<(u32, u32)>,
    pub party_id: String,
}

/// What the presence is built from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Estado {
    pub carregando: bool,
    pub servidor: Option<String>,
    pub jogadores: u32,
    pub max: u32,
    pub inicio: u64,
    /// Hash of the server address (party id; the address itself is not sent to Discord).
    pub servidor_id: u64,
}

/// Discord wants 2..=128 characters. FiveM-style colour codes (`^1`) are removed.
pub fn texto(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '^' && it.peek().is_some_and(|d| d.is_ascii_digit()) {
            it.next();
            continue;
        }
        if !c.is_control() {
            out.push(c);
        }
    }
    let t = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.chars().take(128).collect();
    (t.chars().count() >= 2).then_some(t)
}

pub fn montar(e: &Estado) -> Atividade {
    let details = if e.carregando { "Loading…" } else { "Playing GTA VI online" };
    let state = e.servidor.as_deref().and_then(texto).unwrap_or_else(|| "multiSIX".into());
    let party = (e.servidor.is_some() && e.max > 0).then(|| {
        let n = e.jogadores.clamp(1, e.max);
        (n, e.max)
    });
    Atividade { details: details.into(), state, inicio: e.inicio, party, party_id: format!("sixm-{:016x}", e.servidor_id) }
}

/// The SET_ACTIVITY command. `None` clears the presence.
pub fn activity_json(a: Option<&Atividade>, pid: u32, nonce: &str) -> String {
    use serde_json::{Value, json};
    let mut args = json!({ "pid": pid });
    if let Some(a) = a {
        let mut act = json!({
            "assets": { "large_image": "logo", "large_text": "multiSIX" },
            "buttons": [
                { "label": SITE.0, "url": SITE.1 },
                { "label": CONVITE.0, "url": CONVITE.1 },
            ],
        });
        if let Some(d) = texto(&a.details) {
            act["details"] = Value::String(d);
        }
        if let Some(s) = texto(&a.state) {
            act["state"] = Value::String(s);
        }
        if a.inicio > 0 {
            act["timestamps"] = json!({ "start": a.inicio });
        }
        if let Some((n, max)) = a.party {
            act["party"] = json!({ "id": a.party_id, "size": [n, max] });
        }
        args["activity"] = act;
    }
    json!({ "cmd": "SET_ACTIVITY", "args": args, "nonce": nonce }).to_string()
}

/// "ERROR" answers carry a message; anything else is fine.
pub fn erro_da_resposta(payload: &[u8]) -> Option<String> {
    let j: serde_json::Value = serde_json::from_slice(payload).ok()?;
    if j.get("evt").and_then(|v| v.as_str()) != Some("ERROR") {
        return None;
    }
    Some(j.pointer("/data/message").and_then(|v| v.as_str()).unwrap_or("unknown").chars().take(200).collect())
}

// ---------- connection ----------

pub trait Fluxo: Read + Write + Send {}
impl<T: Read + Write + Send> Fluxo for T {}

pub struct Conexao<S: Fluxo> {
    s: S,
    nonce: u64,
}

impl<S: Fluxo> Conexao<S> {
    /// Handshake; waits for READY. Err = not usable (wrong app id, Discord refused).
    pub fn abrir(mut s: S, app: &str) -> io::Result<Conexao<S>> {
        s.write_all(&encode_frame(OP_HANDSHAKE, handshake_json(app).as_bytes()))?;
        let (op, p) = read_frame(&mut s)?;
        let ready = op == OP_FRAME
            && serde_json::from_slice::<serde_json::Value>(&p).ok().and_then(|j| j.get("evt").and_then(|v| v.as_str()).map(|e| e == "READY")) == Some(true);
        if !ready {
            let why = String::from_utf8_lossy(&p).chars().take(200).collect::<String>();
            return Err(io::Error::new(io::ErrorKind::ConnectionRefused, format!("handshake refused (op {op}): {why}")));
        }
        Ok(Conexao { s, nonce: 0 })
    }

    /// Sends SET_ACTIVITY and reads its answer (answers PINGs on the way). Ok(Some(msg)) = Discord said ERROR.
    pub fn enviar(&mut self, a: Option<&Atividade>, pid: u32) -> io::Result<Option<String>> {
        self.nonce += 1;
        let msg = activity_json(a, pid, &self.nonce.to_string());
        self.s.write_all(&encode_frame(OP_FRAME, msg.as_bytes()))?;
        for _ in 0..8 {
            let (op, p) = read_frame(&mut self.s)?;
            match op {
                OP_FRAME => return Ok(erro_da_resposta(&p)),
                OP_PING => self.s.write_all(&encode_frame(OP_PONG, &p))?,
                OP_CLOSE => return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "Discord closed the pipe")),
                _ => {}
            }
        }
        Ok(None)
    }
}

#[cfg(windows)]
fn conectar_pipe() -> Option<Box<dyn Fluxo>> {
    (0..10).find_map(|i| {
        std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")).ok().map(|f| Box::new(f) as Box<dyn Fluxo>)
    })
}

#[cfg(unix)]
fn conectar_pipe() -> Option<Box<dyn Fluxo>> {
    let dir = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().find_map(|k| std::env::var(k).ok()).unwrap_or_else(|| "/tmp".into());
    (0..10).find_map(|i| std::os::unix::net::UnixStream::connect(format!("{dir}/discord-ipc-{i}")).ok().map(|s| Box::new(s) as Box<dyn Fluxo>))
}

#[cfg(not(any(windows, unix)))]
fn conectar_pipe() -> Option<Box<dyn Fluxo>> {
    None
}

// ---------- worker ----------

static GERACAO: AtomicU32 = AtomicU32::new(0);
static CARREGANDO: AtomicBool = AtomicBool::new(true);
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log(l: String) {
    if let Ok(mut v) = LOG.lock() {
        if v.len() < 50 {
            v.push(l);
        }
    }
}

/// Log lines of the presence thread (the game loop writes them to sixm-client.log).
pub fn drenar() -> Vec<String> {
    LOG.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
}

/// The in-game loading screen is up (details "Loading…").
pub fn set_carregando(v: bool) {
    CARREGANDO.store(v, Ordering::Relaxed);
}

/// Stops the thread; it clears the presence on its way out. Closing the game also clears it
/// (Discord drops the activity when the pipe closes).
pub fn parar() {
    GERACAO.fetch_add(1, Ordering::AcqRel);
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Starts the presence thread. Returns the line for the log.
pub fn iniciar(cfg: &Config, server: Option<SocketAddr>) -> String {
    if !cfg.ligado {
        return "discord: presenca desligada (discord = 0 no sixm.ini)".into();
    }
    let geracao = GERACAO.fetch_add(1, Ordering::AcqRel) + 1;
    CARREGANDO.store(server.is_some(), Ordering::Relaxed);
    let app = cfg.app.clone();
    let inicio = unix_now();
    let r = std::thread::Builder::new().name("sixm-discord".into()).spawn(move || trabalhar(geracao, app, server, inicio));
    match r {
        Ok(_) => format!("discord: presenca ligada (app {})", cfg.app),
        Err(e) => format!("discord: thread nao abriu: {e}"),
    }
}

fn trabalhar(geracao: u32, app: String, server: Option<SocketAddr>, inicio: u64) {
    let vivo = || GERACAO.load(Ordering::Acquire) == geracao;
    let pid = std::process::id();
    let mut conn: Option<Conexao<Box<dyn Fluxo>>> = None;
    let mut proxima_tentativa = Instant::now();
    let mut avisou_sem_discord = false;
    let mut enviado: Option<Atividade> = None;
    let mut ultimo_envio: Option<Instant> = None;
    let mut ultimo_erro = String::new();
    let mut info: Option<(String, u32, u32)> = None;
    let mut proxima_info = Instant::now();
    let servidor_id = server.map_or(0, |s| hash(&s.to_string()));
    while vivo() {
        let agora = Instant::now();
        if conn.is_none() && agora >= proxima_tentativa {
            proxima_tentativa = agora + RETRY;
            match conectar_pipe() {
                None => {
                    if !avisou_sem_discord {
                        avisou_sem_discord = true;
                        log("discord: app do Discord nao esta aberto; tento de novo a cada 15 s".into());
                    }
                }
                Some(s) => match Conexao::abrir(s, &app) {
                    Ok(c) => {
                        log("discord: conectado ao Discord".into());
                        conn = Some(c);
                        enviado = None;
                        avisou_sem_discord = false;
                    }
                    Err(e) => log(format!("discord: {e}")),
                },
            }
        }
        if let (Some(_), Some(addr)) = (conn.as_ref(), server) {
            if agora >= proxima_info {
                proxima_info = agora + INFO_A_CADA;
                if let Some(i) = crate::carregando::fetch_info(addr) {
                    info = Some((i.name, i.players, i.max_players));
                }
            }
        }
        if let Some(c) = conn.as_mut() {
            let estado = Estado {
                carregando: CARREGANDO.load(Ordering::Relaxed),
                servidor: server.map(|_| info.as_ref().map(|i| i.0.clone()).unwrap_or_default()),
                jogadores: info.as_ref().map_or(0, |i| i.1),
                max: info.as_ref().map_or(0, |i| i.2),
                inicio,
                servidor_id,
            };
            let a = montar(&estado);
            let pode = ultimo_envio.is_none_or(|t| agora.duration_since(t) >= MIN_ENTRE_ENVIOS);
            if enviado.as_ref() != Some(&a) && pode {
                ultimo_envio = Some(agora);
                match c.enviar(Some(&a), pid) {
                    Ok(None) => enviado = Some(a),
                    Ok(Some(e)) => {
                        enviado = Some(a); // do not insist on something Discord refused
                        if e != ultimo_erro {
                            log(format!("discord: SET_ACTIVITY recusado: {e}"));
                            ultimo_erro = e;
                        }
                    }
                    Err(e) => {
                        log(format!("discord: conexao caiu ({e}); tento de novo em 15 s"));
                        conn = None;
                        proxima_tentativa = agora + RETRY;
                    }
                }
            }
        }
        for _ in 0..4 {
            if !vivo() {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    if let Some(mut c) = conn {
        let _ = c.enviar(None, pid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn frame_ida_e_volta() {
        let f = encode_frame(OP_FRAME, b"{\"a\":1}");
        assert_eq!(&f[..8], &[1, 0, 0, 0, 7, 0, 0, 0]);
        let (op, p) = read_frame(&mut Cursor::new(f)).unwrap();
        assert_eq!((op, p.as_slice()), (OP_FRAME, &b"{\"a\":1}"[..]));
        assert_eq!(decode_header([4, 0, 0, 0, 0x10, 0x27, 0, 0]), (OP_PONG, 10000));
    }

    #[test]
    fn frame_grande_ou_cortado_recusado() {
        let mut big = encode_frame(OP_FRAME, b"");
        big[4..8].copy_from_slice(&(MAX_FRAME + 1).to_le_bytes());
        assert!(read_frame(&mut Cursor::new(big)).is_err());
        let mut cut = encode_frame(OP_FRAME, b"abcdef");
        cut.truncate(10);
        assert!(read_frame(&mut Cursor::new(cut)).is_err());
    }

    #[test]
    fn handshake() {
        let j: serde_json::Value = serde_json::from_str(&handshake_json(APP_PADRAO)).unwrap();
        assert_eq!(j, serde_json::json!({ "v": 1, "client_id": "1583578304621969410" }));
    }

    #[test]
    fn ini() {
        let mut c = Config::default();
        assert!(c.ligado && c.app == APP_PADRAO);
        c.set("discord_app", "12ab");
        assert_eq!(c.app, APP_PADRAO);
        c.set("discord_app", "123456789012345678");
        assert_eq!(c.app, "123456789012345678");
        c.set("discord", "0");
        assert!(!c.ligado);
        let cfg = crate::net::parse_ini("discord = 0\ndiscord_app = 999999999999999999\n");
        assert_eq!(cfg.discord, Config { ligado: false, app: "999999999999999999".into() });
        assert_eq!(crate::net::parse_ini("").discord, Config::default());
    }

    #[test]
    fn texto_limpo() {
        assert_eq!(texto("^1Base ^7RP\n  BR").as_deref(), Some("Base RP BR"));
        assert_eq!(texto("x"), None);
        assert_eq!(texto(&"é".repeat(300)).unwrap().chars().count(), 128);
    }

    #[test]
    fn jogando_json() {
        let e = Estado { carregando: false, servidor: Some("^2Base 6M".into()), jogadores: 3, max: 64, inicio: 1_700_000_000, servidor_id: 0xab };
        let j: serde_json::Value = serde_json::from_str(&activity_json(Some(&montar(&e)), 4242, "7")).unwrap();
        assert_eq!(
            j,
            serde_json::json!({
                "cmd": "SET_ACTIVITY",
                "nonce": "7",
                "args": { "pid": 4242, "activity": {
                    "details": "Playing GTA VI online",
                    "state": "Base 6M",
                    "timestamps": { "start": 1_700_000_000u64 },
                    "assets": { "large_image": "logo", "large_text": "multiSIX" },
                    "party": { "id": "sixm-00000000000000ab", "size": [3, 64] },
                    "buttons": [
                        { "label": "multisix.net", "url": "https://multisix.net" },
                        { "label": "Join the Discord", "url": "https://discord.gg/T4jbvQJPBG" }
                    ]
                }}
            })
        );
    }

    #[test]
    fn carregando_e_sem_info() {
        let e = Estado { carregando: true, servidor: Some(String::new()), ..Estado::default() };
        let a = montar(&e);
        assert_eq!((a.details.as_str(), a.state.as_str(), a.party), ("Loading…", "multiSIX", None));
        let j: serde_json::Value = serde_json::from_str(&activity_json(Some(&a), 1, "1")).unwrap();
        assert!(j["args"]["activity"].get("timestamps").is_none() && j["args"]["activity"].get("party").is_none());
        // 0 players in the info.json while we are in it: at least 1
        let a = montar(&Estado { servidor: Some("S1".into()), jogadores: 0, max: 32, ..Estado::default() });
        assert_eq!(a.party, Some((1, 32)));
    }

    #[test]
    fn limpar_json() {
        let j: serde_json::Value = serde_json::from_str(&activity_json(None, 9, "bye")).unwrap();
        assert_eq!(j, serde_json::json!({ "cmd": "SET_ACTIVITY", "args": { "pid": 9 }, "nonce": "bye" }));
    }

    /// A fake Discord: canned answers in, everything written kept.
    struct Falso {
        entrada: Cursor<Vec<u8>>,
        saida: Vec<u8>,
    }
    impl Read for Falso {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            self.entrada.read(b)
        }
    }
    impl Write for Falso {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.saida.write(b)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn frames(v: &[(u32, &str)]) -> Vec<u8> {
        v.iter().flat_map(|(op, p)| encode_frame(*op, p.as_bytes())).collect()
    }

    #[test]
    fn conversa_completa() {
        let entrada = frames(&[
            (OP_FRAME, r#"{"cmd":"DISPATCH","evt":"READY","data":{"v":1}}"#),
            (OP_PING, "x"),
            (OP_FRAME, r#"{"cmd":"SET_ACTIVITY","evt":null,"nonce":"1"}"#),
            (OP_FRAME, r#"{"cmd":"SET_ACTIVITY","evt":"ERROR","data":{"code":4000,"message":"bad"}}"#),
        ]);
        let mut c = Conexao::abrir(Falso { entrada: Cursor::new(entrada), saida: Vec::new() }, APP_PADRAO).unwrap();
        assert_eq!(c.enviar(Some(&Atividade::default()), 5).unwrap(), None);
        assert_eq!(c.enviar(None, 5).unwrap().as_deref(), Some("bad"));
        let mut out = Cursor::new(std::mem::take(&mut c.s.saida));
        let ops: Vec<u32> = std::iter::from_fn(|| read_frame(&mut out).ok().map(|f| f.0)).collect();
        assert_eq!(ops, vec![OP_HANDSHAKE, OP_FRAME, OP_PONG, OP_FRAME]);
    }

    #[test]
    fn handshake_recusado() {
        let entrada = frames(&[(OP_CLOSE, r#"{"code":4000,"message":"Invalid Client ID"}"#)]);
        let e = Conexao::abrir(Falso { entrada: Cursor::new(entrada), saida: Vec::new() }, "1").err().unwrap();
        assert!(e.to_string().contains("Invalid Client ID"));
    }
}
