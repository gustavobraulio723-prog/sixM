//! Client side of the `online/` protocol of this repository ("LV", protocol 1): the
//! dedicated server in `online/server` and the launcher speak it. Wire format mirrors
//! `online/net/protocol.h` and `online/net/client.cpp`; keep the two in step.
//!
//! Packet: magic u16 'LV' | protocol u8 | reserved u8 | token u32 | messages...
//! Message: type u8 | length u16 | body. Everything little-endian.

use crate::combat::{Loadout, Shot, Vitals};
use crate::link::{Events, Link, Remote};
use std::collections::BTreeMap;
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

pub const MAGIC: u16 = 0x564C;
pub const PROTOCOL: u8 = 1;
pub const VERSION: &str = "1.0.0";

static BUILD_OFICIAL: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Guarda o SHA-256 do `sixm-core` em execução (conferido pela versão obrigatória): vai no Hello depois do `+`,
/// o servidor mostra no log de entrada ("cliente 1.0.0+<12 hex>") e pode recusar build diferente.
pub fn definir_build(sha256: &str) {
    let _ = BUILD_OFICIAL.set(sha256.to_string());
}

/// Texto de versão do Hello: `1.0.0` ou `1.0.0+<12 primeiros hex do SHA-256 do cliente>`.
pub fn versao_do_hello(build: Option<&str>) -> String {
    match build {
        Some(sha) if sha.len() >= 12 && sha.bytes().all(|b| b.is_ascii_hexdigit()) => format!("{VERSION}+{}", &sha[..12].to_ascii_lowercase()),
        _ => VERSION.to_string(),
    }
}
pub const MAX_PACKET: usize = 1200;

const MSG_HELLO: u8 = 1;
const MSG_WELCOME: u8 = 2;
const MSG_REJECT: u8 = 3;
const MSG_STATE: u8 = 4;
const MSG_SNAPSHOT: u8 = 5;
const MSG_CHAT: u8 = 6;
const MSG_REL_ACK: u8 = 7;
const MSG_BYE: u8 = 8;
const MSG_EVENT: u8 = 9;
/// C->S seq u16, range u8 (m), Opus...; S->C speaker u16, seq u16, range u8, Opus... (unreliable).
/// `Msg::Voice` in `online/net/protocol.h`; audio is done by `sixm_voice.dll` (`voz.rs`).
const MSG_VOICE: u8 = 10;
const MSG_ACCOUNT: u8 = 11;
const MSG_VITALS: u8 = 12;
const MSG_LOADOUT: u8 = 13;
const MSG_SHOT: u8 = 14;
/// S->C nonce u32, texto str16: `deferrals.update` enquanto o servidor segura a entrada.
const MSG_CONNECTING: u8 = 30;

/// Último texto de `deferrals.update` recebido (win.rs mostra na tela e escreve no log para o launcher).
pub static CONNECT_TEXT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
/// Nonce da entrada em andamento: reusado entre tentativas, senão o servidor recomeçaria os deferrals.
static PENDING_NONCE: std::sync::Mutex<Option<(SocketAddr, u32, Instant)>> = std::sync::Mutex::new(None);

const ENT_REMOVED: u8 = 1;
const ENT_NAME: u8 = 2;
const ENT_POS: u8 = 4;
const ENT_HEADING: u8 = 8;
const ENT_VEL: u8 = 16;
const ENT_MODEL: u8 = 32;
const ENT_ANIM: u8 = 64;
/// Player extension (`estado::Ext` bytes, str8): `kExt` in `online/net/protocol.h`.
const ENT_EXT: u8 = 128;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entity {
    pub pos: [f32; 3],
    /// 0..65535 maps to 0..360 degrees.
    pub heading: u16,
    /// Velocity in 1/50 m/s.
    pub vel: [i16; 3],
    pub model: u32,
    pub anim: u16,
    pub flags: u16,
    pub name: String,
    /// Raw `estado::Ext` bytes (empty = the sender has none).
    pub ext: Vec<u8>,
}

pub type View = BTreeMap<u16, Entity>;

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
    ok: bool,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Reader { buf, pos: 0, ok: true }
    }
    fn take(&mut self, n: usize) -> &'a [u8] {
        if !self.ok || n > self.buf.len() - self.pos {
            self.ok = false;
            return &[];
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        s
    }
    fn left(&self) -> usize {
        if self.ok { self.buf.len() - self.pos } else { 0 }
    }
    fn u8(&mut self) -> u8 {
        self.take(1).first().copied().unwrap_or(0)
    }
    fn u16(&mut self) -> u16 {
        self.take(2).try_into().map(u16::from_le_bytes).unwrap_or(0)
    }
    fn i16(&mut self) -> i16 {
        self.take(2).try_into().map(i16::from_le_bytes).unwrap_or(0)
    }
    fn u32(&mut self) -> u32 {
        self.take(4).try_into().map(u32::from_le_bytes).unwrap_or(0)
    }
    fn f32(&mut self) -> f32 {
        self.take(4).try_into().map(f32::from_le_bytes).unwrap_or(0.0)
    }
    fn str8(&mut self) -> String {
        let n = self.u8() as usize;
        String::from_utf8_lossy(self.take(n)).into_owned()
    }
    fn str16(&mut self) -> String {
        let n = self.u16() as usize;
        String::from_utf8_lossy(self.take(n)).into_owned()
    }
}

fn header(out: &mut Vec<u8>, token: u32) {
    out.extend_from_slice(&MAGIC.to_le_bytes());
    out.push(PROTOCOL);
    out.push(0);
    out.extend_from_slice(&token.to_le_bytes());
}

fn message(out: &mut Vec<u8>, kind: u8, body: &[u8]) {
    out.push(kind);
    out.extend_from_slice(&(body.len() as u16).to_le_bytes());
    out.extend_from_slice(body);
}

fn put_str8(out: &mut Vec<u8>, s: &str) {
    let b = &s.as_bytes()[..s.len().min(255)];
    out.push(b.len() as u8);
    out.extend_from_slice(b);
}

/// `Msg::Voice` C->S, laid out like `Client::sendVoice` in `online/net/client.cpp`.
pub fn encode_voice(token: u32, seq: u16, range_m: u8, opus: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(opus.len() + 3);
    body.extend_from_slice(&seq.to_le_bytes());
    body.push(range_m);
    body.extend_from_slice(opus);
    let mut out = Vec::with_capacity(body.len() + 12);
    header(&mut out, token);
    message(&mut out, MSG_VOICE, &body);
    out
}

/// `Msg::Loadout`: weapon in hand plus the health/armour the game shows (-1 = cannot read).
pub fn encode_loadout(token: u32, l: &Loadout) -> Vec<u8> {
    let mut body = l.weapon.to_le_bytes().to_vec();
    body.extend_from_slice(&l.health.max(-1).to_le_bytes());
    body.extend_from_slice(&l.armor.max(-1).to_le_bytes());
    let mut out = Vec::new();
    header(&mut out, token);
    message(&mut out, MSG_LOADOUT, &body);
    out
}

/// `Msg::Shot`: seq, weapon, origin, direction, target (0xFFFF = none), zone (0 body, 1 head, 2 limb).
pub fn encode_shot(token: u32, seq: u16, shot: &Shot) -> Vec<u8> {
    let mut body = seq.to_le_bytes().to_vec();
    body.extend_from_slice(&shot.weapon.to_le_bytes());
    for c in shot.origin.iter().chain(shot.dir.iter()) {
        body.extend_from_slice(&c.to_le_bytes());
    }
    body.extend_from_slice(&shot.target.to_le_bytes());
    body.push(shot.zone);
    let mut out = Vec::new();
    header(&mut out, token);
    message(&mut out, MSG_SHOT, &body);
    out
}

/// What identifies the player beyond the name: the launcher's licence (`online/net/license.h`)
/// and the server password. Both optional; both secret (never logged).
#[derive(Clone, Default, PartialEq)]
pub struct Credentials {
    pub license: String,
    pub password: String,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Credentials {{ license: {}, password: {} }}", if self.license.is_empty() { "none" } else { "set" }, if self.password.is_empty() { "none" } else { "set" })
    }
}

/// Same rule as `isValidLicense` in `online/net/license.h`: "lv1-" + 64 lower-case hex digits.
pub fn is_valid_license(s: &str) -> bool {
    s.len() == 68 && s.starts_with("lv1-") && s[4..].bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// Hello: nonce, name, version, then the optional fields in order (as `online/net/client.cpp`):
/// licence str8 (sent, possibly empty, when there is a licence or a password), password str8.
pub fn encode_hello(nonce: u32, name: &str, creds: &Credentials) -> Vec<u8> {
    let mut body = nonce.to_le_bytes().to_vec();
    put_str8(&mut body, name);
    put_str8(&mut body, &versao_do_hello(BUILD_OFICIAL.get().map(String::as_str)));
    let license = if is_valid_license(&creds.license) { creds.license.as_str() } else { "" };
    if !license.is_empty() || !creds.password.is_empty() {
        put_str8(&mut body, license);
    }
    if !creds.password.is_empty() {
        put_str8(&mut body, &creds.password);
    }
    let mut out = Vec::new();
    header(&mut out, 0);
    message(&mut out, MSG_HELLO, &body);
    out
}

/// Account operations (`AccountOp` in `online/net/protocol.h`).
pub mod account_op {
    pub const LIST: u8 = 1;
    pub const CREATE: u8 = 2;
    pub const LOAD: u8 = 3;
    pub const SAVE: u8 = 4;
    pub const DELETE: u8 = 5;
}

/// `Msg::Account` (reliable): rid u16, op u8, JSON str16. The server answers with the same op.
pub fn encode_account(token: u32, rid: u16, op: u8, json: &str) -> Vec<u8> {
    let j = &json.as_bytes()[..json.len().min(4000)];
    let mut body = rid.to_le_bytes().to_vec();
    body.push(op);
    body.extend_from_slice(&(j.len() as u16).to_le_bytes());
    body.extend_from_slice(j);
    let mut out = Vec::new();
    header(&mut out, token);
    message(&mut out, MSG_ACCOUNT, &body);
    out
}

/// `Msg::Event` C->S (reliable, TriggerServerEvent): rid u16, name str8, JSON array str16.
/// Same limits as `Client::sendEvent` in `online/net/client.cpp` (name 1..255, args <= 4000).
pub fn encode_event(token: u32, rid: u16, name: &str, args_json: &str) -> Option<Vec<u8>> {
    if name.is_empty() || name.len() > 255 || args_json.len() > 4000 {
        return None;
    }
    let mut body = rid.to_le_bytes().to_vec();
    body.push(name.len() as u8);
    body.extend_from_slice(name.as_bytes());
    body.extend_from_slice(&(args_json.len() as u16).to_le_bytes());
    body.extend_from_slice(args_json.as_bytes());
    let mut out = Vec::new();
    header(&mut out, token);
    message(&mut out, MSG_EVENT, &body);
    Some(out)
}

fn quantize_vel(v: f32) -> i16 {
    if !v.is_finite() {
        return 0;
    }
    (v * 50.0).round().clamp(-32767.0, 32767.0) as i16
}

pub fn quantize_heading(deg: f32) -> u16 {
    if !deg.is_finite() {
        return 0;
    }
    ((deg.rem_euclid(360.0) / 360.0 * 65536.0).round() as u32 & 0xFFFF) as u16
}

#[allow(clippy::too_many_arguments)]
/// Client chat message (reliable): rid u16, from u16 (ignored by the server), text str16.
pub fn encode_chat(token: u32, rid: u16, from: u16, text: &str) -> Vec<u8> {
    let text = crate::chat::clean(text);
    let mut body = Vec::with_capacity(6 + text.len());
    body.extend_from_slice(&rid.to_le_bytes());
    body.extend_from_slice(&from.to_le_bytes());
    body.extend_from_slice(&(text.len() as u16).to_le_bytes());
    body.extend_from_slice(text.as_bytes());
    let mut out = Vec::new();
    header(&mut out, token);
    message(&mut out, MSG_CHAT, &body);
    out
}

/// Resend interval and attempts for reliable messages we send.
const REL_RESEND: Duration = Duration::from_millis(300);
const REL_TRIES: u8 = 20;

pub fn encode_state(token: u32, client_time: u32, ack_tick: u32, ping_ms: u16, pos: [f32; 3], heading_deg: f32, vel: [f32; 3], flags: u16) -> Vec<u8> {
    encode_state_ext(token, client_time, ack_tick, ping_ms, pos, heading_deg, vel, flags, None)
}

/// State with the optional extension (`estado::Ext` bytes, at most 64) after the PlayerState, as str8.
/// Servers from before the extension stop reading at the PlayerState and ignore it.
#[allow(clippy::too_many_arguments)]
pub fn encode_state_ext(
    token: u32,
    client_time: u32,
    ack_tick: u32,
    ping_ms: u16,
    pos: [f32; 3],
    heading_deg: f32,
    vel: [f32; 3],
    flags: u16,
    ext: Option<&[u8]>,
) -> Vec<u8> {
    let mut body = Vec::with_capacity(40);
    body.extend_from_slice(&client_time.to_le_bytes());
    body.extend_from_slice(&ack_tick.to_le_bytes());
    body.extend_from_slice(&ping_ms.to_le_bytes());
    for c in pos {
        body.extend_from_slice(&c.to_le_bytes());
    }
    body.extend_from_slice(&quantize_heading(heading_deg).to_le_bytes());
    for v in vel {
        body.extend_from_slice(&quantize_vel(v).to_le_bytes());
    }
    body.extend_from_slice(&0u32.to_le_bytes()); // model: not read from the game yet
    body.extend_from_slice(&0u16.to_le_bytes()); // anim: not read from the game yet
    body.extend_from_slice(&flags.to_le_bytes());
    if let Some(e) = ext.filter(|e| e.len() <= 64) {
        body.push(e.len() as u8);
        body.extend_from_slice(e);
    }
    let mut out = Vec::new();
    header(&mut out, token);
    message(&mut out, MSG_STATE, &body);
    out
}

/// Applies one entity entry of a snapshot to `view`. False when the packet is malformed.
fn read_entity_delta(r: &mut Reader, view: &mut View) -> bool {
    let id = r.u16();
    let mask = r.u8();
    if !r.ok {
        return false;
    }
    if mask & ENT_REMOVED != 0 {
        view.remove(&id);
        return true;
    }
    if !view.contains_key(&id) && mask & ENT_NAME == 0 {
        return false; // a new entity must arrive complete
    }
    let e = view.entry(id).or_default();
    if mask & ENT_NAME != 0 {
        e.name = r.str8();
    }
    if mask & ENT_POS != 0 {
        e.pos = [r.f32(), r.f32(), r.f32()];
    }
    if mask & ENT_HEADING != 0 {
        e.heading = r.u16();
    }
    if mask & ENT_VEL != 0 {
        e.vel = [r.i16(), r.i16(), r.i16()];
    }
    if mask & ENT_MODEL != 0 {
        e.model = r.u32();
    }
    if mask & ENT_ANIM != 0 {
        e.anim = r.u16();
        e.flags = r.u16();
    }
    if mask & ENT_EXT != 0 {
        let n = r.u8() as usize;
        e.ext = r.take(n).to_vec();
    }
    r.ok && e.pos.iter().all(|c| c.is_finite())
}

#[derive(Debug, PartialEq)]
pub struct Welcome {
    pub nonce: u32,
    pub id: u16,
    pub token: u32,
    pub tick_rate: u8,
    pub cull_radius: f32,
    pub max_players: u16,
    pub my_name: String,
    pub server_name: String,
    pub motd: String,
}

#[derive(Debug, PartialEq)]
pub enum Incoming {
    Welcome(Welcome),
    Reject { nonce: u32, reason: String },
    Connecting { nonce: u32, text: String },
    /// Raw snapshot body, applied by `Snapshots::apply`.
    Snapshot(Vec<u8>),
    Chat { rid: u16, from: u16, text: String },
    RelAck(u16),
    Bye(String),
    /// Reliable server event (`TriggerClientEvent`); `args` is a JSON array.
    Event { rid: u16, name: String, args: String },
    /// What the server holds for each player in view (always includes ourselves).
    Vitals(Vec<(u16, Vitals)>),
    /// Reply to `encode_account` (reliable): op and JSON `{"ok":…, …}`.
    Account { rid: u16, op: u8, json: String },
    /// 20 ms of someone's voice (Opus), relayed by the server only to players in range.
    Voice(Voice),
    /// OneSync entity ops (`onesync.rs`); only sent to clients that turned OneSync on.
    Sync(Vec<u8>),
    /// Sync v2: the server refused our position and says where we are (`sync2.rs`).
    V2Correct(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    pub speaker: u16,
    pub seq: u16,
    pub range: u8,
    pub opus: Vec<u8>,
}

/// Splits a datagram into messages. `None` when the header is not ours.
pub fn parse_packet(data: &[u8]) -> Option<(u32, Vec<Incoming>)> {
    let mut r = Reader::new(data);
    let (magic, proto) = (r.u16(), r.u8());
    r.u8();
    let token = r.u32();
    if !r.ok || magic != MAGIC || proto != PROTOCOL {
        return None;
    }
    let mut out = Vec::new();
    while r.left() >= 3 {
        let kind = r.u8();
        let len = r.u16() as usize;
        let body = r.take(len);
        if !r.ok {
            break;
        }
        let mut b = Reader::new(body);
        let msg = match kind {
            MSG_WELCOME => {
                let w = Welcome {
                    nonce: b.u32(),
                    id: b.u16(),
                    token: b.u32(),
                    tick_rate: b.u8(),
                    cull_radius: b.f32(),
                    max_players: b.u16(),
                    my_name: b.str8(),
                    server_name: b.str8(),
                    motd: b.str16(),
                };
                b.ok.then_some(Incoming::Welcome(w))
            }
            MSG_REJECT => {
                let (nonce, reason) = (b.u32(), b.str8());
                b.ok.then_some(Incoming::Reject { nonce, reason })
            }
            MSG_CONNECTING => {
                let (nonce, text) = (b.u32(), b.str16());
                b.ok.then_some(Incoming::Connecting { nonce, text })
            }
            MSG_SNAPSHOT => Some(Incoming::Snapshot(body.to_vec())),
            crate::onesync::MSG_SYNC => Some(Incoming::Sync(body.to_vec())),
            crate::sync2::MSG_CORRECT => Some(Incoming::V2Correct(body.to_vec())),
            MSG_CHAT => {
                let (rid, from, text) = (b.u16(), b.u16(), b.str16());
                b.ok.then_some(Incoming::Chat { rid, from, text })
            }
            MSG_REL_ACK => {
                let rid = b.u16();
                b.ok.then_some(Incoming::RelAck(rid))
            }
            MSG_BYE => {
                let why = b.str8();
                b.ok.then_some(Incoming::Bye(why))
            }
            MSG_EVENT => {
                let (rid, name, args) = (b.u16(), b.str8(), b.str16());
                b.ok.then_some(Incoming::Event { rid, name, args })
            }
            MSG_ACCOUNT => {
                let (rid, op, json) = (b.u16(), b.u8(), b.str16());
                b.ok.then_some(Incoming::Account { rid, op, json })
            }
            MSG_VOICE => {
                let (speaker, seq, range) = (b.u16(), b.u16(), b.u8());
                (b.ok && b.left() > 0).then(|| Incoming::Voice(Voice { speaker, seq, range, opus: b.take(b.left()).to_vec() }))
            }
            MSG_VITALS => {
                let n = b.u8();
                let mut list = Vec::with_capacity(n as usize);
                for _ in 0..n {
                    let id = b.u16();
                    let v = Vitals { health: b.u16(), armor: b.u16(), weapon: b.u32(), flags: b.u8() };
                    if !b.ok {
                        break;
                    }
                    list.push((id, v));
                }
                Some(Incoming::Vitals(list))
            }
            _ => None,
        };
        out.extend(msg);
    }
    Some((token, out))
}

/// Delta-snapshot state: the last 32 views, indexed by tick like the reference client.
pub struct Snapshots {
    history: Vec<(u32, View)>,
    pub last_tick: u32,
    pub online: u16,
}

impl Default for Snapshots {
    fn default() -> Self {
        Snapshots { history: vec![(0, View::new()); 32], last_tick: 0, online: 0 }
    }
}

impl Snapshots {
    /// Name of player `id` in the newest view, when known.
    pub fn name_of(&self, id: u16) -> Option<String> {
        let view = &self.history[self.last_tick as usize % self.history.len()].1;
        view.get(&id).map(|e| e.name.clone()).filter(|n| !n.is_empty())
    }

    /// Applies a snapshot body. Returns the new view, or `None` when it is old, malformed,
    /// or based on a tick we no longer have (the server then resends from our last ack).
    pub fn apply(&mut self, body: &[u8]) -> Option<&View> {
        let mut r = Reader::new(body);
        let (tick, base_tick, _echo) = (r.u32(), r.u32(), r.u32());
        let (_hold, online, count) = (r.u16(), r.u16(), r.u16());
        if !r.ok || tick <= self.last_tick {
            return None;
        }
        let mut view = View::new();
        if base_tick != 0 {
            let (t, v) = &self.history[base_tick as usize % self.history.len()];
            if *t != base_tick {
                return None;
            }
            view = v.clone();
        }
        for _ in 0..count {
            if !read_entity_delta(&mut r, &mut view) {
                return None;
            }
        }
        self.last_tick = tick;
        self.online = online;
        let slot = tick as usize % self.history.len();
        self.history[slot] = (tick, view);
        Some(&self.history[slot].1)
    }
}

pub struct Session {
    sock: UdpSocket,
    pub id: u16,
    token: u32,
    /// Our name as the server registered it (it may add " (2)" to a repeated name).
    pub my_name: String,
    pub server_name: String,
    pub tick_rate: u8,
    snaps: Snapshots,
    start: Instant,
    last_rx: Instant,
    seen_chat: Vec<u16>,
    next_rid: u16,
    /// Reliable messages waiting for RelAck: (rid, packet, last send, tries).
    rel_out: Vec<(u16, Vec<u8>, Instant, u8)>,
    seen_events: Vec<u16>,
    seen_account: Vec<u16>,
    shot_seq: u16,
    closed: Option<String>,
    /// Last position sent and when, to tell the server about legitimate jumps.
    last_sent: Option<([f32; 3], Instant)>,
    /// Packets that still carry the teleport flag (repeated because UDP can lose one).
    teleport_packets: u8,
    /// Extension sent with every State (`estado::Ext` bytes); always at least "on foot".
    ext: Vec<u8>,
    /// OneSync (`onesync = 1` in sixm.ini); None = off, nothing new is sent.
    sync: Option<crate::onesync::Sync>,
    /// Sync v2 confirmed by the server (`__v2:welcome`); until then every State carries a V2Hello.
    v2: bool,
    /// Vehicle seat we told the server about (v2).
    v2_seat: Option<u16>,
    /// The local player is in a car (from `estado::Ext`).
    in_car: bool,
    /// Bytes received / sent by this session (datagrams, without UDP/IP headers).
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

/// The server's `flags` bit for a legitimate jump (spawn, load, teleport): `kTeleportFlag` in `online/server/server.cpp`.
pub const FLAG_TELEPORT: u16 = 2;
/// The server ignores a move longer than `maxSpeed * dt + 5` (and removes the client after 60 of
/// them) unless the flag is set. Uses the server's default `maxSpeed` of 150 m/s with a margin,
/// so the flag is sent slightly more often than strictly needed.
pub fn is_jump(from: [f32; 3], to: [f32; 3], dt: f32) -> bool {
    let d = ((to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2) + (to[2] - from[2]).powi(2)).sqrt();
    d > 100.0 * dt.max(0.05) + 4.0
}

impl Session {
    /// Sends Hello every 500 ms until Welcome, Reject or `timeout`.
    pub fn connect(server: SocketAddr, name: &str, creds: &Credentials, timeout: Duration) -> io::Result<Session> {
        let bind: SocketAddr = if server.is_ipv4() { "0.0.0.0:0".parse().unwrap() } else { "[::]:0".parse().unwrap() };
        let sock = UdpSocket::bind(bind)?;
        sock.connect(server)?;
        sock.set_read_timeout(Some(Duration::from_millis(100)))?;
        let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
        let fresh = (clock ^ std::process::id().rotate_left(13) ^ 0x4C56_0001) | 1;
        let nonce = {
            let mut p = PENDING_NONCE.lock().unwrap_or_else(|e| e.into_inner());
            match *p {
                Some((s, n, at)) if s == server && at.elapsed() < Duration::from_secs(150) => n,
                _ => {
                    *p = Some((server, fresh, Instant::now()));
                    fresh
                }
            }
        };
        let forget = || *PENDING_NONCE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let hello = encode_hello(nonce, name, creds);
        let start = Instant::now();
        let mut deadline = start + timeout;
        let mut last_hello: Option<Instant> = None;
        let mut buf = [0u8; 2048];
        while Instant::now() < deadline {
            if last_hello.is_none_or(|t| t.elapsed() >= Duration::from_millis(500)) {
                let _ = sock.send(&hello);
                last_hello = Some(Instant::now());
            }
            let Ok(n) = sock.recv(&mut buf) else { continue };
            let Some((_, msgs)) = parse_packet(&buf[..n]) else { continue };
            for m in msgs {
                match m {
                    Incoming::Connecting { nonce: n2, text } if n2 == nonce => {
                        // o servidor está segurando a entrada (deferrals): espera mais um pouco nesta tentativa
                        *CONNECT_TEXT.lock().unwrap_or_else(|e| e.into_inner()) = text;
                        deadline = deadline.max(Instant::now() + timeout).min(start + Duration::from_secs(3));
                    }
                    Incoming::Welcome(w) if w.nonce == nonce => {
                        forget();
                        CONNECT_TEXT.lock().unwrap_or_else(|e| e.into_inner()).clear();
                        sock.set_nonblocking(true)?;
                        return Ok(Session {
                            sock,
                            id: w.id,
                            token: w.token,
                            my_name: w.my_name,
                            server_name: w.server_name,
                            tick_rate: w.tick_rate.max(1),
                            snaps: Snapshots::default(),
                            last_sent: None,
                            teleport_packets: 0,
                            ext: crate::estado::Ext::default().encode(),
                            sync: { let c = crate::onesync::config(); c.ligado.then(|| crate::onesync::Sync::new(c)) },
                            v2: { crate::sync2::reset(); false },
                            v2_seat: None,
                            in_car: false,
                            rx_bytes: 0,
                            tx_bytes: 0,
                            start: Instant::now(),
                            last_rx: Instant::now(),
                            seen_chat: Vec::new(),
                            next_rid: 1,
                            rel_out: Vec::new(),
                            seen_events: Vec::new(),
                            seen_account: Vec::new(),
                            shot_seq: 0,
                            closed: None,
                        });
                    }
                    Incoming::Reject { nonce: n2, reason } if n2 == nonce => {
                        forget();
                        CONNECT_TEXT.lock().unwrap_or_else(|e| e.into_inner()).clear();
                        return Err(io::Error::new(io::ErrorKind::ConnectionRefused, format!("server rejected: {reason}")));
                    }
                    _ => {}
                }
            }
        }
        Err(io::Error::new(io::ErrorKind::TimedOut, "no answer from server"))
    }

    /// OneSync state (None when `onesync = 0`). For logs, tests and bots.
    pub fn onesync(&self) -> Option<&crate::onesync::Sync> {
        self.sync.as_ref()
    }

    fn client_time(&self) -> u32 {
        (self.start.elapsed().as_millis() as u32).max(1)
    }
}

impl Link for Session {
    fn send_position(&mut self, pos: [f64; 3], vel: [f64; 3], heading_deg: Option<f32>) {
        let pos = [pos[0] as f32, pos[1] as f32, pos[2] as f32];
        if !pos.iter().all(|c| c.is_finite()) {
            return;
        }
        let vel = [vel[0] as f32, vel[1] as f32, vel[2] as f32];
        let now = Instant::now();
        if let Some((prev, at)) = self.last_sent {
            if is_jump(prev, pos, now.duration_since(at).as_secs_f32()) {
                self.teleport_packets = 10;
            }
        }
        self.last_sent = Some((pos, now));
        let mut flags = if self.teleport_packets > 0 { FLAG_TELEPORT } else { 0 };
        if self.v2 && self.in_car {
            flags |= 1; // v2: bit0 = em veículo; apagado, o servidor libera o assento
        }
        self.teleport_packets = self.teleport_packets.saturating_sub(1);
        let mut packet = encode_state_ext(self.token, self.client_time(), self.snaps.last_tick, 0, pos, heading_deg.unwrap_or(0.0), vel, flags, Some(&self.ext));
        if !self.v2 {
            // The server owner decides ("sync": 2); old servers skip unknown message types.
            message(&mut packet, crate::sync2::MSG_HELLO, &[crate::sync2::PROTO]);
        }
        let _ = self.sock.send(&packet);
        self.tx_bytes += packet.len() as u64;
        if let Some(sync) = self.sync.as_mut() {
            let msgs = sync.outgoing(now, self.id);
            if !msgs.is_empty() {
                let mut p = Vec::with_capacity(128);
                header(&mut p, self.token);
                for (kind, body) in msgs {
                    if p.len() + 3 + body.len() > MAX_PACKET {
                        let _ = self.sock.send(&p);
                        self.tx_bytes += p.len() as u64;
                        p.clear();
                        header(&mut p, self.token);
                    }
                    message(&mut p, kind, &body);
                }
                let _ = self.sock.send(&p);
                self.tx_bytes += p.len() as u64;
            }
        }
    }

    fn set_ext(&mut self, ext: &crate::estado::Ext) {
        self.ext = ext.encode();
        self.in_car = ext.carro.is_some();
        if let Some(sync) = self.sync.as_mut() {
            sync.set_local(Some(ext));
        }
    }

    fn poll(&mut self) -> Events {
        let mut events = Events::default();
        let mut buf = [0u8; 2048];
        let mut got_snapshot = false;
        for _ in 0..256 {
            let Ok(n) = self.sock.recv(&mut buf) else { break };
            let Some((token, msgs)) = parse_packet(&buf[..n]) else { continue };
            if token != 0 && token != self.token {
                continue;
            }
            self.rx_bytes += n as u64;
            self.last_rx = Instant::now();
            for m in msgs {
                match m {
                    Incoming::Snapshot(body) => got_snapshot |= self.snaps.apply(&body).is_some(),
                    Incoming::Chat { rid, from, text } => {
                        let mut ack = Vec::new();
                        header(&mut ack, self.token);
                        message(&mut ack, MSG_REL_ACK, &rid.to_le_bytes());
                        let _ = self.sock.send(&ack);
                        if !self.seen_chat.contains(&rid) {
                            self.seen_chat.push(rid);
                            if self.seen_chat.len() > 64 {
                                self.seen_chat.remove(0);
                            }
                            let who = if from == crate::chat::SERVER_ID {
                                "Servidor".to_string()
                            } else if from == self.id {
                                self.my_name.clone() // snapshots never list ourselves
                            } else {
                                self.snaps.name_of(from).unwrap_or_else(|| format!("#{from}"))
                            };
                            events.chat.push(format!("{who}: {text}"));
                        }
                    }
                    Incoming::RelAck(rid) => self.rel_out.retain(|(r, ..)| *r != rid),
                    Incoming::Bye(why) => self.closed = Some(why),
                    Incoming::Event { rid, name, args } => {
                        // Reliable: always acknowledge, deliver once.
                        let mut ack = Vec::new();
                        header(&mut ack, self.token);
                        message(&mut ack, MSG_REL_ACK, &rid.to_le_bytes());
                        let _ = self.sock.send(&ack);
                        if !self.seen_events.contains(&rid) {
                            self.seen_events.push(rid);
                            if self.seen_events.len() > 64 {
                                self.seen_events.remove(0);
                            }
                            if crate::sync2::on_event(&name, &args) {
                                if name == "__v2:welcome" && crate::sync2::ligado() {
                                    self.v2 = true;
                                    if self.sync.is_none() {
                                        // vehicles are server entities in v2: OneSync follows the server, occupied cars included
                                        self.sync = Some(crate::onesync::Sync::new(crate::onesync::Config { ligado: true, ocupados: true }));
                                    }
                                    events.chat.push("[sync] servidor autoritativo (v2) ligado pelo servidor".into());
                                }
                            } else {
                                events.server_events.push((name, args));
                            }
                        }
                    }
                    Incoming::Vitals(list) => events.vitals.extend(list),
                    Incoming::Sync(body) => {
                        if let Some(sync) = self.sync.as_mut() {
                            sync.on_message(&body, self.id);
                            events.chat.append(&mut sync.notes);
                        }
                    }
                    Incoming::V2Correct(body) => {
                        if let Some(c) = crate::sync2::parse_correcao(&body) {
                            // reconcile with the routine that already applies server teleports
                            crate::sync2::contar_correcao();
                            self.last_sent = None;
                            events.server_events.push((
                                "__lv:teleport".into(),
                                format!("[{},{},{},{}]", c.pos[0], c.pos[1], c.pos[2], c.heading),
                            ));
                        }
                    }
                    Incoming::Voice(v) => {
                        if events.voice.len() < 512 {
                            events.voice.push(v);
                        }
                    }
                    Incoming::Account { rid, op, json } => {
                        let mut ack = Vec::new();
                        header(&mut ack, self.token);
                        message(&mut ack, MSG_REL_ACK, &rid.to_le_bytes());
                        let _ = self.sock.send(&ack);
                        if !self.seen_account.contains(&rid) {
                            self.seen_account.push(rid);
                            if self.seen_account.len() > 64 {
                                self.seen_account.remove(0);
                            }
                            events.account.push((op, json));
                        }
                    }
                    _ => {}
                }
            }
        }
        let now = Instant::now();
        for (_, packet, sent, tries) in self.rel_out.iter_mut() {
            if now.duration_since(*sent) >= REL_RESEND {
                let _ = self.sock.send(packet);
                *sent = now;
                *tries += 1;
            }
        }
        self.rel_out.retain(|(.., tries)| *tries < REL_TRIES);
        if self.v2 {
            // only while really in a car: OneSync keeps owning a parked car, that is not a seat
            let driving = self.sync.as_ref().and_then(|s| s.driving()).filter(|id| *id >= 0x8000 && self.in_car);
            if driving != self.v2_seat {
                if let Some(old) = self.v2_seat {
                    self.send_event("__v2:seat", &format!("[{old},-1]"));
                }
                if let Some(new) = driving {
                    self.send_event("__v2:seat", &format!("[{new},0]"));
                }
                self.v2_seat = driving;
            }
        }
        if got_snapshot {
            let view = &self.snaps.history[self.snaps.last_tick as usize % self.snaps.history.len()].1;
            let remotes: Vec<Remote> = view
                .iter()
                .filter(|(id, _)| **id != self.id)
                .map(|(id, e)| Remote {
                    id: *id,
                    pos: e.pos,
                    vel: [e.vel[0] as f32 / 50.0, e.vel[1] as f32 / 50.0, e.vel[2] as f32 / 50.0],
                    name: e.name.clone(),
                    kind: (e.flags >> 12) as u8,
                    heading_deg: e.heading as f32 * 360.0 / 65536.0,
                    ext: crate::estado::Ext::decode(&e.ext),
                })
                .collect();
            let mut remotes = remotes;
            if let Some(sync) = self.sync.as_ref() {
                remotes.extend(sync.remotes(self.id));
            }
            events.remotes = Some(remotes);
        }
        events
    }

    fn send_chat(&mut self, text: &str) -> bool {
        if crate::chat::clean(text).is_empty() {
            return false;
        }
        let rid = self.next_rid;
        self.next_rid = self.next_rid.wrapping_add(1).max(1);
        let packet = encode_chat(self.token, rid, self.id, text);
        let _ = self.sock.send(&packet);
        // v157: `/car` -> o carro do servidor que aparecer perto recebe o jogador (carro.rs)
        #[cfg(windows)]
        crate::carro::vivo::chat_enviado(text);
        self.rel_out.push((rid, packet, Instant::now(), 1));
        true
    }

    fn send_account(&mut self, op: u8, json: &str) -> bool {
        let rid = self.next_rid;
        self.next_rid = self.next_rid.wrapping_add(1).max(1);
        let packet = encode_account(self.token, rid, op, json);
        let _ = self.sock.send(&packet);
        self.rel_out.push((rid, packet, Instant::now(), 1));
        true
    }

    fn send_event(&mut self, name: &str, args_json: &str) -> bool {
        let rid = self.next_rid;
        let Some(packet) = encode_event(self.token, rid, name, args_json) else { return false };
        self.next_rid = self.next_rid.wrapping_add(1).max(1);
        let _ = self.sock.send(&packet);
        self.rel_out.push((rid, packet, Instant::now(), 1));
        true
    }

    fn send_voice(&mut self, seq: u16, range_m: u8, opus: &[u8]) -> bool {
        if opus.is_empty() || opus.len() > 1000 {
            return false;
        }
        self.sock.send(&encode_voice(self.token, seq, range_m, opus)).is_ok()
    }

    fn send_loadout(&mut self, loadout: &Loadout) {
        let _ = self.sock.send(&encode_loadout(self.token, loadout));
    }

    fn send_shot(&mut self, shot: &Shot) -> Option<u16> {
        self.shot_seq = self.shot_seq.wrapping_add(1);
        self.sock.send(&encode_shot(self.token, self.shot_seq, shot)).ok().map(|_| self.shot_seq)
    }

    fn my_id(&self) -> Option<u16> {
        Some(self.id)
    }

    fn last_rx(&self) -> Instant {
        self.last_rx
    }

    fn closed(&self) -> Option<&str> {
        self.closed.as_deref()
    }

    fn label(&self) -> String {
        format!("\"{}\" as player {} ({} snapshots/s, protocol lv)", self.server_name, self.id, self.tick_rate)
    }

    fn close(&mut self) {
        let mut out = Vec::new();
        header(&mut out, self.token);
        let mut body = Vec::new();
        put_str8(&mut body, "saiu");
        message(&mut out, MSG_BYE, &body);
        let _ = self.sock.send(&out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot_body(tick: u32, base: u32, entries: &[Vec<u8>]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&tick.to_le_bytes());
        b.extend_from_slice(&base.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&3u16.to_le_bytes());
        b.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        for e in entries {
            b.extend_from_slice(e);
        }
        b
    }

    fn full_entity(id: u16, name: &str, pos: [f32; 3]) -> Vec<u8> {
        let mut e = id.to_le_bytes().to_vec();
        e.push(ENT_NAME | ENT_POS | ENT_HEADING | ENT_VEL | ENT_MODEL | ENT_ANIM);
        put_str8(&mut e, name);
        for c in pos {
            e.extend_from_slice(&c.to_le_bytes());
        }
        e.extend_from_slice(&16384u16.to_le_bytes());
        for v in [50i16, 0, -50] {
            e.extend_from_slice(&v.to_le_bytes());
        }
        e.extend_from_slice(&7u32.to_le_bytes());
        e.extend_from_slice(&2u16.to_le_bytes());
        e.extend_from_slice(&1u16.to_le_bytes());
        e
    }

    #[test]
    fn state_extension_and_snapshot_ext_bit() {
        let ext = crate::estado::Ext { corpo: 1, carro: None }.encode();
        let plain = encode_state(1, 2, 3, 0, [0.0; 3], 0.0, [0.0; 3], 0);
        let with = encode_state_ext(1, 2, 3, 0, [0.0; 3], 0.0, [0.0; 3], 0, Some(&ext));
        assert_eq!(with.len(), plain.len() + 1 + ext.len());
        assert_eq!(&with[plain.len()..], &[4, 1, 1, 0, 0]);
        assert_eq!(u16::from_le_bytes([with[9], with[10]]) as usize, with.len() - 11);
        let mut e = full_entity(5, "Ana", [1.0, 2.0, 3.0]);
        e[2] |= ENT_EXT;
        e.push(ext.len() as u8);
        e.extend_from_slice(&ext);
        let mut s = Snapshots::default();
        let view = s.apply(&snapshot_body(1, 0, &[e])).unwrap();
        assert_eq!(view[&5].ext, ext);
        assert_eq!(crate::estado::Ext::decode(&view[&5].ext).unwrap().corpo, 1);
    }

    #[test]
    fn jumps_are_flagged_but_fast_driving_is_not() {
        assert!(!is_jump([0.0; 3], [3.0, 0.0, 0.0], 0.05), "running");
        assert!(!is_jump([0.0; 3], [8.0, 0.0, 0.0], 0.1), "80 m/s vehicle");
        assert!(is_jump([0.0; 3], [200.0, 0.0, 0.0], 0.1), "position changed when the save loaded");
        assert!(is_jump([0.0; 3], [0.0, 0.0, 30.0], 0.0), "zero dt is clamped");
    }

    #[test]
    fn chat_layout_and_cut() {
        let p = encode_chat(0xAABBCCDD, 7, 3, &format!("{}é", "x".repeat(199)));
        assert_eq!(p[8], MSG_CHAT);
        let body = &p[11..];
        assert_eq!(&body[..4], &[7, 0, 3, 0]);
        let len = u16::from_le_bytes([body[4], body[5]]) as usize;
        assert_eq!(len, 199);
        assert_eq!(body.len(), 6 + len);
    }

    #[test]
    fn versao_do_hello_leva_o_build() {
        assert_eq!(versao_do_hello(None), "1.0.0");
        assert_eq!(versao_do_hello(Some("zz")), "1.0.0");
        assert_eq!(versao_do_hello(Some("5F20C664DFD420AB52D5FDC0B7E1ADAA9C30F68A74EDBE0BF90D84B919DA1946")), "1.0.0+5f20c664dfd4");
    }

    #[test]
    fn hello_and_state_layout() {
        let h = encode_hello(0x11223344, "Ian", &Credentials::default());
        assert_eq!(&h[..8], &[0x4C, 0x56, 1, 0, 0, 0, 0, 0]);
        assert_eq!(h[8], MSG_HELLO);
        let len = u16::from_le_bytes([h[9], h[10]]) as usize;
        assert_eq!(len, h.len() - 11);
        assert_eq!(&h[11..15], &0x11223344u32.to_le_bytes());
        assert_eq!(&h[15..19], &[3, b'I', b'a', b'n']);
        assert_eq!(&h[19..], &[5, b'1', b'.', b'0', b'.', b'0']);

        let s = encode_state(0xAABBCCDD, 1000, 42, 0, [1.0, 2.0, 3.0], 90.0, [2.0, 0.0, -1.0], 0);
        assert_eq!(&s[4..8], &0xAABBCCDDu32.to_le_bytes());
        assert_eq!(s[8], MSG_STATE);
        let body = &s[11..];
        assert_eq!(body.len(), 4 + 4 + 2 + 12 + 2 + 6 + 4 + 2 + 2);
        assert_eq!(&body[4..8], &42u32.to_le_bytes());
        assert_eq!(&body[22..24], &16384u16.to_le_bytes());
        assert_eq!(&body[24..26], &100i16.to_le_bytes());
        assert_eq!(&body[28..30], &(-50i16).to_le_bytes());
    }

    #[test]
    fn hello_optional_fields_like_the_cpp_client() {
        let lic = format!("lv1-{}", "ab".repeat(32));
        let base = encode_hello(1, "Ian", &Credentials::default()).len();
        // licence only
        let h = encode_hello(1, "Ian", &Credentials { license: lic.clone(), password: String::new() });
        assert_eq!(h.len(), base + 1 + 68);
        assert_eq!(h[base], 68);
        assert_eq!(&h[base + 1..], lic.as_bytes());
        // password without licence: empty licence string first
        let h = encode_hello(1, "Ian", &Credentials { license: String::new(), password: "abc".into() });
        assert_eq!(&h[base..], &[0, 3, b'a', b'b', b'c']);
        // invalid licence is not sent
        let h = encode_hello(1, "Ian", &Credentials { license: "lv1-XYZ".into(), password: String::new() });
        assert_eq!(h.len(), base);
        assert!(is_valid_license(&lic) && !is_valid_license("lv1-") && !is_valid_license(&lic.to_uppercase()));
        assert_eq!(format!("{:?}", Credentials { license: lic, password: "x".into() }), "Credentials { license: set, password: set }");
    }

    #[test]
    fn event_layout_matches_the_server_reader() {
        let p = encode_event(9, 5, "loja:comprar", "[1,\"a\"]").unwrap();
        // header 8, tipo 1, tamanho 2, rid 2, nome str8, args str16
        assert_eq!(&p[8..9], &[MSG_EVENT]);
        let body = &p[11..];
        assert_eq!(u16::from_le_bytes([p[9], p[10]]) as usize, body.len());
        assert_eq!(&body[..2], &5u16.to_le_bytes());
        assert_eq!(body[2] as usize, "loja:comprar".len());
        assert_eq!(&body[3..15], b"loja:comprar");
        assert_eq!(u16::from_le_bytes([body[15], body[16]]), 7);
        assert_eq!(&body[17..], b"[1,\"a\"]");
    }

    #[test]
    fn account_layout_and_reply() {
        let p = encode_account(0x01020304, 9, account_op::LOAD, r#"{"id":3}"#);
        assert_eq!(p[8], MSG_ACCOUNT);
        let body = &p[11..];
        assert_eq!(&body[..3], &[9, 0, 3]);
        assert_eq!(u16::from_le_bytes([body[3], body[4]]) as usize, 8);
        assert_eq!(&body[5..], br#"{"id":3}"#);
        // server reply: same layout
        let mut reply = Vec::new();
        header(&mut reply, 0x01020304);
        let mut b = 7u16.to_le_bytes().to_vec();
        b.push(account_op::LIST);
        let j = r#"{"ok":true,"characters":[]}"#;
        b.extend_from_slice(&(j.len() as u16).to_le_bytes());
        b.extend_from_slice(j.as_bytes());
        message(&mut reply, MSG_ACCOUNT, &b);
        let (_, msgs) = parse_packet(&reply).unwrap();
        assert!(matches!(&msgs[0], Incoming::Account { rid: 7, op: 1, json } if json == j));
    }

    #[test]
    fn snapshots_apply_full_then_delta_then_remove() {
        let mut s = Snapshots::default();
        let v = s.apply(&snapshot_body(10, 0, &[full_entity(5, "Ana", [1.0, 2.0, 3.0]), full_entity(6, "Bo", [9.0, 9.0, 9.0])])).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[&5].name, "Ana");
        assert_eq!(v[&5].vel, [50, 0, -50]);

        // delta on tick 10: only the position of 5 changes, 6 is removed
        let mut d = 5u16.to_le_bytes().to_vec();
        d.push(ENT_POS);
        for c in [4.0f32, 5.0, 6.0] {
            d.extend_from_slice(&c.to_le_bytes());
        }
        let mut rm = 6u16.to_le_bytes().to_vec();
        rm.push(ENT_REMOVED);
        let v = s.apply(&snapshot_body(11, 10, &[d.clone(), rm])).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[&5].pos, [4.0, 5.0, 6.0]);
        assert_eq!(v[&5].name, "Ana", "unchanged fields come from the base");
        assert_eq!(s.online, 3);

        assert!(s.apply(&snapshot_body(11, 10, &[])).is_none(), "repeated tick");
        assert!(s.apply(&snapshot_body(12, 7, &[])).is_none(), "base we do not have");
        assert!(s.apply(&snapshot_body(13, 11, &[d[..5].to_vec()])).is_none(), "truncated entity");
        let mut partial_new = 9u16.to_le_bytes().to_vec();
        partial_new.push(ENT_POS);
        partial_new.extend_from_slice(&[0u8; 12]);
        assert!(s.apply(&snapshot_body(14, 11, &[partial_new])).is_none(), "new entity without a name");
        assert_eq!(s.last_tick, 11);
    }

    #[test]
    fn packets_parse_and_reject_garbage() {
        let mut p = Vec::new();
        header(&mut p, 77);
        let mut w = Vec::new();
        w.extend_from_slice(&9u32.to_le_bytes());
        w.extend_from_slice(&4u16.to_le_bytes());
        w.extend_from_slice(&77u32.to_le_bytes());
        w.push(30);
        w.extend_from_slice(&424.0f32.to_le_bytes());
        w.extend_from_slice(&64u16.to_le_bytes());
        put_str8(&mut w, "Ian");
        put_str8(&mut w, "Servidor");
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(b"oi");
        message(&mut p, MSG_WELCOME, &w);
        message(&mut p, 200, &[1, 2, 3]); // unknown message types are skipped
        let mut bye = Vec::new();
        put_str8(&mut bye, "kick");
        message(&mut p, MSG_BYE, &bye);
        let (token, msgs) = parse_packet(&p).unwrap();
        assert_eq!(token, 77);
        assert_eq!(msgs.len(), 2);
        assert!(matches!(&msgs[0], Incoming::Welcome(w) if w.id == 4 && w.tick_rate == 30 && w.server_name == "Servidor" && w.motd == "oi"));
        assert_eq!(msgs[1], Incoming::Bye("kick".into()));

        // combat messages: byte layout of `online/net/protocol.h` (Loadout 8 bytes, Shot 33, Vitals 1 + 11 n)
        let l = encode_loadout(5, &Loadout { weapon: 0xAABBCCDD, health: -1, armor: 40 });
        assert_eq!(&l[8..], &[MSG_LOADOUT, 8, 0, 0xDD, 0xCC, 0xBB, 0xAA, 0xFF, 0xFF, 40, 0]);
        let sh = encode_shot(5, 3, &Shot { weapon: 7, origin: [1.0, 2.0, 3.0], dir: [0.0, 1.0, 0.0], target: 9, zone: 1 });
        assert_eq!(sh.len(), 8 + 3 + 33);
        assert_eq!((sh[8], sh[9], sh[11], sh[13]), (MSG_SHOT, 33, 3, 7));
        assert_eq!(&sh[sh.len() - 3..], &[9, 0, 1]);
        let mut v = Vec::new();
        header(&mut v, 5);
        let mut body = vec![2u8];
        for (id, hp, ar, wp, fl) in [(4u16, 150u16, 20u16, 7u32, 0u8), (9, 0, 0, 0xFFFF_FFFF, 1)] {
            body.extend_from_slice(&id.to_le_bytes());
            body.extend_from_slice(&hp.to_le_bytes());
            body.extend_from_slice(&ar.to_le_bytes());
            body.extend_from_slice(&wp.to_le_bytes());
            body.push(fl);
        }
        message(&mut v, MSG_VITALS, &body);
        let mut ev = 12u16.to_le_bytes().to_vec();
        put_str8(&mut ev, "__lv:death");
        ev.extend_from_slice(&12u16.to_le_bytes());
        ev.extend_from_slice(b"[9,4,7,5000]");
        message(&mut v, MSG_EVENT, &ev);
        let (_, msgs) = parse_packet(&v).unwrap();
        assert_eq!(
            msgs[0],
            Incoming::Vitals(vec![
                (4, Vitals { health: 150, armor: 20, weapon: 7, flags: 0 }),
                (9, Vitals { health: 0, armor: 0, weapon: 0xFFFF_FFFF, flags: 1 })
            ])
        );
        assert_eq!(msgs[1], Incoming::Event { rid: 12, name: "__lv:death".into(), args: "[9,4,7,5000]".into() });
        for n in 0..v.len() {
            let _ = parse_packet(&v[..n]);
        }

        assert!(parse_packet(&[]).is_none());
        assert!(parse_packet(&[0x4C, 0x56, 9, 0, 0, 0, 0, 0]).is_none(), "wrong protocol version");
        for n in 0..p.len() {
            let _ = parse_packet(&p[..n]); // truncation never panics
        }
        assert_eq!(quantize_heading(-90.0), quantize_heading(270.0));
        assert_eq!(quantize_heading(360.0), 0);
    }

    #[test]
    fn voice_layout_like_the_cpp_client() {
        let p = encode_voice(0x01020304, 0x0A0B, 8, &[1, 2, 3]);
        // header (8) + kind + len u16 + seq u16 + range + opus
        assert_eq!(&p[8..], &[MSG_VOICE, 6, 0, 0x0B, 0x0A, 8, 1, 2, 3]);
        let mut s2c = Vec::new();
        header(&mut s2c, 0x01020304);
        message(&mut s2c, MSG_VOICE, &[7, 0, 0x0B, 0x0A, 20, 9, 9]);
        message(&mut s2c, MSG_VOICE, &[7, 0, 1, 0, 20]); // no audio: dropped
        let (_, msgs) = parse_packet(&s2c).unwrap();
        assert_eq!(msgs, vec![Incoming::Voice(Voice { speaker: 7, seq: 0x0A0B, range: 20, opus: vec![9, 9] })]);
    }
}
