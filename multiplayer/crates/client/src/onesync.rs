//! OneSync do cliente (protocolo lv): entidades em rede com dono, que o servidor guarda e repassa.
//! Formato no fio: `online/net/sync.h` (manter os dois iguais). Lógica do servidor: `online/server/onesync.h`.
//!
//! DESLIGADO por padrão: `onesync = 1` no `sixm.ini` E `"onesync": true` no server.json. Com um dos dois
//! desligado, nada muda (o cliente não manda nada novo; o servidor não manda nada novo).
//!
//! O que faz (tudo aqui é lógica pura, sem jogo; `lv.rs` liga isto na sessão):
//! - o carro que dirigimos (lido do `estado::Ext` que o `carro.rs` já monta, natives medidas) vira uma
//!   entidade em rede: `SyncCreate` -> o servidor devolve o netId (`Created`); a gente manda o estado dele
//!   (`SyncState`) enquanto for o dono, também depois de descer (carro estacionado continua existindo).
//! - entrar num carro que veio da rede (mesmo modelo, até 4 m) pede a posse (`SyncClaim`).
//! - entidades dos outros (Spawn/Update/Despawn/Owner) viram `link::Remote` de tipo 1 (veículo) junto com
//!   o snapshot; o `carro.rs` já cria/move/apaga veículos do servidor com as natives medidas
//!   (`carros_remotos = 1` no sixm.ini).
//! - confirma cada pacote Sync (seq + 32 bits) para o servidor mandar só o que mudou.
//!
//! NÃO FEITO (precisa de medição no jogo; nada inventado aqui):
//! - ler a física de um carro que migrou para nós sem estarmos dentro: o `carro.rs` não expõe a leitura das
//!   coordenadas de um veículo remoto; até lá o novo dono repete o último estado (o carro fica parado no
//!   servidor, igual ao que o jogo dele mostra, porque o `carro.rs` só o move quando o estado muda).
//! - peds em rede: o protocolo aceita (kind 3), mas o cliente não cria peds de rede.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const MSG_ACK: u8 = 15;
pub const MSG_CREATE: u8 = 16;
pub const MSG_STATE: u8 = 17;
pub const MSG_CLAIM: u8 = 18;
pub const MSG_DELETE: u8 = 19;
pub const MSG_SYNC: u8 = 20;
const OP_SPAWN: u8 = 1;
const OP_DESPAWN: u8 = 2;
const OP_UPDATE: u8 = 3;
const OP_OWNER: u8 = 4;
const OP_CREATED: u8 = 5;
const BIT_POS: u8 = 1;
const BIT_POS16: u8 = 2;
const BIT_ROT: u8 = 4;
const BIT_VEL: u8 = 8;
const BIT_FLAGS: u8 = 16;
pub const NO_OWNER: u16 = 0xFFFF;
pub const FLAG_OCCUPIED: u8 = 1;
pub const KIND_VEHICLE: u8 = 1;
const RING: usize = 32;

/// `onesync` e `onesync_*` do sixm.ini.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Config {
    /// `onesync = 1`: liga (padrão 0).
    pub ligado: bool,
    /// `onesync_ocupados = 1`: também cria pela rede carros com motorista. Padrão 0: o carro de quem dirige
    /// já aparece pelo caminho antigo (extensão do jogador, `carros_jogadores`), e criar os dois duplicaria.
    pub ocupados: bool,
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        match k {
            "onesync" => self.ligado = v == "1",
            "onesync_ocupados" => self.ocupados = v == "1",
            _ => return false,
        }
        true
    }
}

static CONFIG: Mutex<Config> = Mutex::new(Config { ligado: false, ocupados: false });

/// Chamado pelo `net::parse_ini`: a sessão lv lê daqui ao conectar.
pub fn publish(cfg: Config) {
    if let Ok(mut c) = CONFIG.lock() {
        *c = cfg;
    }
}
pub fn config() -> Config {
    CONFIG.lock().map(|c| *c).unwrap_or_default()
}

/// Estado como vai no fio: posição em cm, rotação rad × 10000, velocidade m/s × 50 (igual ao `estado::Ext`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetState {
    pub pos: [i32; 3],
    pub rot: [i16; 3],
    pub vel: [i16; 3],
    pub flags: u8,
}

fn q16(v: f32, escala: f32) -> i16 {
    if !v.is_finite() {
        return 0;
    }
    (v * escala).round().clamp(-32767.0, 32767.0) as i16
}

impl NetState {
    /// Do carro do `estado::Ext` (metros, radianos, m/s). None se a posição não for finita/plausível.
    pub fn from_carro(c: &crate::estado::Carro) -> Option<NetState> {
        let mut s = NetState::default();
        for i in 0..3 {
            let cm = (c.pos[i] * 100.0).round();
            if !cm.is_finite() || cm.abs() > 100_000_000.0 {
                return None;
            }
            s.pos[i] = cm as i32;
            s.rot[i] = q16(c.rot[i], 10000.0);
            s.vel[i] = q16(c.vel[i], 50.0);
        }
        s.flags = if c.motorista { FLAG_OCCUPIED } else { 0 };
        Some(s)
    }
    pub fn pos_m(&self) -> [f32; 3] {
        [self.pos[0] as f32 / 100.0, self.pos[1] as f32 / 100.0, self.pos[2] as f32 / 100.0]
    }
    pub fn heading_deg(&self) -> f32 {
        (self.rot[2] as f32 / 10000.0).to_degrees().rem_euclid(360.0)
    }
    pub fn vel_mps(&self) -> [f32; 3] {
        [self.vel[0] as f32 / 50.0, self.vel[1] as f32 / 50.0, self.vel[2] as f32 / 50.0]
    }
    pub fn dist_m(&self, o: &NetState) -> f32 {
        let d: f64 = (0..3).map(|i| ((self.pos[i] as f64 - o.pos[i] as f64) / 100.0).powi(2)).sum();
        d.sqrt() as f32
    }
    pub fn write(&self, o: &mut Vec<u8>) {
        for v in self.pos {
            o.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.rot {
            o.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.vel {
            o.extend_from_slice(&v.to_le_bytes());
        }
        o.push(self.flags);
    }
    fn read(r: &mut R) -> NetState {
        NetState {
            pos: [r.i32(), r.i32(), r.i32()],
            rot: [r.i16(), r.i16(), r.i16()],
            vel: [r.i16(), r.i16(), r.i16()],
            flags: r.u8(),
        }
    }
}

/// Bits de um delta (mesma regra do `deltaBits` em sync.h).
pub fn delta_bits(base: &NetState, cur: &NetState) -> u8 {
    let mut b = 0;
    if base.pos != cur.pos {
        let small = (0..3).all(|i| (cur.pos[i] as i64 - base.pos[i] as i64).abs() <= 32767);
        b |= if small { BIT_POS16 } else { BIT_POS };
    }
    if base.rot != cur.rot {
        b |= BIT_ROT;
    }
    if base.vel != cur.vel {
        b |= BIT_VEL;
    }
    if base.flags != cur.flags {
        b |= BIT_FLAGS;
    }
    b
}

/// Escreve um delta (usado nos testes de ida e volta; o servidor C++ é quem escreve de verdade).
pub fn write_delta(o: &mut Vec<u8>, base: &NetState, cur: &NetState) {
    let bits = delta_bits(base, cur);
    o.push(bits);
    if bits & BIT_POS != 0 {
        for v in cur.pos {
            o.extend_from_slice(&v.to_le_bytes());
        }
    }
    if bits & BIT_POS16 != 0 {
        for i in 0..3 {
            o.extend_from_slice(&((cur.pos[i] - base.pos[i]) as i16).to_le_bytes());
        }
    }
    if bits & BIT_ROT != 0 {
        for v in cur.rot {
            o.extend_from_slice(&v.to_le_bytes());
        }
    }
    if bits & BIT_VEL != 0 {
        for v in cur.vel {
            o.extend_from_slice(&v.to_le_bytes());
        }
    }
    if bits & BIT_FLAGS != 0 {
        o.push(cur.flags);
    }
}

fn read_delta(r: &mut R, base: &NetState) -> NetState {
    let mut s = *base;
    let bits = r.u8();
    if bits & BIT_POS != 0 {
        s.pos = [r.i32(), r.i32(), r.i32()];
    }
    if bits & BIT_POS16 != 0 {
        for i in 0..3 {
            s.pos[i] = base.pos[i].wrapping_add(r.i16() as i32);
        }
    }
    if bits & BIT_ROT != 0 {
        s.rot = [r.i16(), r.i16(), r.i16()];
    }
    if bits & BIT_VEL != 0 {
        s.vel = [r.i16(), r.i16(), r.i16()];
    }
    if bits & BIT_FLAGS != 0 {
        s.flags = r.u8();
    }
    s
}

/// Guarda (seq, estado) no anel, em ordem de seq (pacotes chegam fora de ordem), no máximo RING.
fn push_ring(ring: &mut Vec<(u16, NetState)>, seq: u16, st: NetState) {
    if ring.iter().any(|x| x.0 == seq) {
        return;
    }
    let at = ring.iter().position(|x| seq_newer(x.0, seq)).unwrap_or(ring.len());
    ring.insert(at, (seq, st));
    if ring.len() > RING {
        ring.remove(0);
    }
}

/// Wrap-aware: `a` é mais novo que `b`.
pub fn seq_newer(a: u16, b: u16) -> bool {
    (a.wrapping_sub(b) as i16) > 0
}

/// Janela de confirmação (igual a `AckWindow` em sync.h).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AckWindow {
    pub newest: u16,
    pub bits: u32,
    any: bool,
}

impl AckWindow {
    /// False se já foi visto ou é velho demais.
    pub fn receive(&mut self, seq: u16) -> bool {
        if !self.any {
            *self = AckWindow { newest: seq, bits: 0, any: true };
            return true;
        }
        if seq == self.newest {
            return false;
        }
        if seq_newer(seq, self.newest) {
            let shift = seq.wrapping_sub(self.newest) as u32;
            self.bits = if shift >= 32 { 0 } else { self.bits << shift };
            if shift <= 32 {
                self.bits |= 1 << (shift - 1);
            }
            self.newest = seq;
            return true;
        }
        let back = self.newest.wrapping_sub(seq) as u32;
        if back > 32 {
            return false;
        }
        let m = 1u32 << (back - 1);
        if self.bits & m != 0 {
            return false;
        }
        self.bits |= m;
        true
    }
}

struct R<'a> {
    b: &'a [u8],
    i: usize,
    ok: bool,
}
impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> &'a [u8] {
        if !self.ok || self.b.len() - self.i < n {
            self.ok = false;
            return &[];
        }
        let s = &self.b[self.i..self.i + n];
        self.i += n;
        s
    }
    fn u8(&mut self) -> u8 {
        self.take(1).first().copied().unwrap_or(0)
    }
    fn u16(&mut self) -> u16 {
        let s = self.take(2);
        if s.len() == 2 { u16::from_le_bytes([s[0], s[1]]) } else { 0 }
    }
    fn i16(&mut self) -> i16 {
        self.u16() as i16
    }
    fn i32(&mut self) -> i32 {
        let s = self.take(4);
        if s.len() == 4 { i32::from_le_bytes([s[0], s[1], s[2], s[3]]) } else { 0 }
    }
    fn u64(&mut self) -> u64 {
        let s = self.take(8);
        if s.len() == 8 { u64::from_le_bytes(s.try_into().unwrap()) } else { 0 }
    }
}

#[derive(Clone, Debug)]
pub struct Ent {
    pub kind: u8,
    pub model: u64,
    pub owner: u16,
    last_op: u16,
    /// (seq do pacote, estado), mais novo no fim.
    ring: Vec<(u16, NetState)>,
    /// Posição mostrada enquanto somos o dono de uma cópia remota (o `carro.rs` não a move).
    frozen: Option<NetState>,
}

impl Ent {
    pub fn state(&self) -> NetState {
        self.ring.last().map(|r| r.1).unwrap_or_default()
    }
}

/// O carro que estamos dirigindo agora.
#[derive(Clone, Copy, Debug)]
struct Local {
    local_id: u16,
    net_id: Option<u16>,
    model: u64,
    state: NetState,
    asked_at: Option<Instant>,
    /// Pedindo a posse deste netId (entrei num carro que veio da rede).
    claim: Option<u16>,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub sync_packets: u64,
    pub sync_bytes: u64,
    pub spawns: u64,
    pub despawns: u64,
    pub updates: u64,
    pub missing_base: u64,
    pub created: u64,
    pub denied: u64,
    pub states_sent: u64,
}

pub struct Sync {
    pub cfg: Config,
    /// O servidor já mandou algum Sync (tem OneSync ligado).
    pub server_on: bool,
    pub ents: BTreeMap<u16, Ent>,
    win: AckWindow,
    next_local: u16,
    local: Option<Local>,
    /// Entidades que nós criamos (o carro existe no nosso jogo pelo `carro.rs`; nunca vira remoto aqui).
    mine: Vec<u16>,
    /// localId -> netId recebidos.
    created: BTreeMap<u16, u16>,
    /// Último estado que mandamos de cada entidade nossa: (seq, estado, quando).
    out: BTreeMap<u16, (u16, NetState, Instant)>,
    /// Estado das entidades nossas que não estamos dirigindo (repetido como batimento).
    parked: BTreeMap<u16, NetState>,
    last_ack: Option<Instant>,
    pub stats: Stats,
    /// Linhas para o chat/log (uma vez cada).
    pub notes: Vec<String>,
}

/// De quanto em quanto tempo repetir Create/Claim sem resposta, e o batimento de carro estacionado.
const ASK_EVERY: Duration = Duration::from_millis(500);
const PARKED_EVERY: Duration = Duration::from_millis(1000);
const DRIVE_EVERY: Duration = Duration::from_millis(50);

impl Sync {
    pub fn new(cfg: Config) -> Sync {
        Sync {
            cfg,
            server_on: false,
            ents: BTreeMap::new(),
            win: AckWindow::default(),
            next_local: 1,
            local: None,
            mine: Vec::new(),
            created: BTreeMap::new(),
            out: BTreeMap::new(),
            parked: BTreeMap::new(),
            last_ack: None,
            stats: Stats::default(),
            notes: Vec::new(),
        }
    }

    /// Corpo de uma mensagem Sync (depois do tipo e do tamanho). `my_id` = nosso id na sessão.
    pub fn on_message(&mut self, body: &[u8], my_id: u16) {
        self.stats.sync_packets += 1;
        self.stats.sync_bytes += body.len() as u64 + 3;
        if !self.server_on {
            self.server_on = true;
            self.notes.push("[onesync] servidor com OneSync: entidades em rede ligadas".into());
        }
        let mut r = R { b: body, i: 0, ok: true };
        let seq = r.u16();
        let n = r.u8();
        if !r.ok || !self.win.receive(seq) {
            return;
        }
        for _ in 0..n {
            let op = r.u8();
            match op {
                OP_SPAWN => {
                    let (id, kind, model, owner) = (r.u16(), r.u8(), r.u64(), r.u16());
                    let st = NetState::read(&mut r);
                    if !r.ok {
                        return;
                    }
                    if self.ents.get(&id).is_some_and(|e| seq_newer(e.last_op, seq)) {
                        continue;
                    }
                    self.stats.spawns += 1;
                    // Spawn repetido (reenvio ou estado inteiro de novo) entra no anel sem apagar os outros:
                    // o servidor pode estar mandando deltas contra um estado anterior que confirmamos.
                    let mut ring = self.ents.remove(&id).map(|e| (e.ring, e.frozen)).unwrap_or_default();
                    push_ring(&mut ring.0, seq, st);
                    let e = Ent { kind, model, owner, last_op: seq, ring: ring.0, frozen: ring.1 };
                    self.ents.insert(id, e);
                    self.owner_changed(id, owner, my_id);
                }
                OP_DESPAWN => {
                    let id = r.u16();
                    if self.ents.get(&id).is_some_and(|e| !seq_newer(e.last_op, seq)) {
                        self.ents.remove(&id);
                        self.stats.despawns += 1;
                    }
                }
                OP_UPDATE => {
                    let (id, base) = (r.u16(), r.u16());
                    let b = self.ents.get(&id).and_then(|e| e.ring.iter().find(|x| x.0 == base).map(|x| x.1));
                    let st = read_delta(&mut r, &b.unwrap_or_default());
                    if !r.ok {
                        return;
                    }
                    let (Some(_), Some(e)) = (b, self.ents.get_mut(&id)) else {
                        self.stats.missing_base += 1;
                        continue;
                    };
                    self.stats.updates += 1;
                    push_ring(&mut e.ring, seq, st);
                }
                OP_OWNER => {
                    let (id, owner) = (r.u16(), r.u16());
                    if let Some(e) = self.ents.get_mut(&id) {
                        e.owner = owner;
                    }
                    self.owner_changed(id, owner, my_id);
                }
                OP_CREATED => {
                    let (local, id, reason) = (r.u16(), r.u16(), r.u8());
                    if !r.ok {
                        return;
                    }
                    if let Some(l) = self.local.as_mut().filter(|l| l.local_id == local && l.net_id.is_none()) {
                        if id == 0 {
                            self.stats.denied += 1;
                            self.notes.push(format!("[onesync] servidor recusou o carro (motivo {reason})"));
                            l.net_id = Some(0); // não pede de novo para este carro
                        } else {
                            l.net_id = Some(id);
                        }
                    }
                    if id != 0 && !self.created.contains_key(&local) {
                        self.created.insert(local, id);
                        self.mine.push(id);
                        self.stats.created += 1;
                    }
                }
                _ => return,
            }
            if !r.ok {
                return;
            }
        }
    }

    fn owner_changed(&mut self, id: u16, owner: u16, my_id: u16) {
        let Some(e) = self.ents.get_mut(&id) else { return };
        if owner == my_id {
            if e.frozen.is_none() {
                e.frozen = Some(e.state());
            }
            if !self.parked.contains_key(&id) && self.local.and_then(|l| l.net_id) != Some(id) {
                let mut st = e.state();
                st.flags &= !FLAG_OCCUPIED;
                self.parked.insert(id, st);
            }
        } else {
            e.frozen = None;
            self.parked.remove(&id);
            self.out.remove(&id);
            if let Some(l) = self.local.as_mut().filter(|l| l.net_id == Some(id)) {
                // perdemos a posse do carro em que estamos (outro pediu e ganhou): paramos de mandar
                l.net_id = Some(0);
            }
        }
        if let Some(l) = self.local.as_mut().filter(|l| l.claim == Some(id) && owner == my_id) {
            l.claim = None;
            l.net_id = Some(id);
            self.parked.remove(&id);
        }
    }

    /// O carro do jogador local (da extensão que o `carro.rs` lê). None/sem motorista = a pé ou passageiro.
    pub fn set_local(&mut self, ext: Option<&crate::estado::Ext>) {
        let car = ext.and_then(|e| e.carro).filter(|c| c.motorista && c.modelo != 0);
        let st = car.as_ref().and_then(NetState::from_carro);
        match (car, st) {
            (Some(c), Some(st)) => {
                let same = self.local.is_some_and(|l| l.model == c.modelo && l.state.dist_m(&st) < 15.0);
                if same {
                    if let Some(l) = self.local.as_mut() {
                        l.state = st;
                    }
                    return;
                }
                self.park_local();
                let local_id = self.next_local;
                self.next_local = self.next_local.wrapping_add(1).max(1);
                self.local = Some(Local { local_id, net_id: None, model: c.modelo, state: st, asked_at: None, claim: None });
            }
            _ => self.park_local(),
        }
    }

    /// Descemos (ou trocamos de carro): o carro fica estacionado e continua nosso até o servidor migrar.
    fn park_local(&mut self) {
        if let Some(l) = self.local.take() {
            if let Some(id) = l.net_id.filter(|id| *id != 0) {
                let mut st = l.state;
                st.flags &= !FLAG_OCCUPIED;
                self.parked.insert(id, st);
            }
        }
    }

    /// Mensagens a mandar agora: (tipo, corpo). Chamar a cada envio de posição.
    pub fn outgoing(&mut self, now: Instant, my_id: u16) -> Vec<(u8, Vec<u8>)> {
        let mut msgs = Vec::new();
        // confirmação (também abre o OneSync no servidor)
        if self.last_ack.is_none_or(|t| now.duration_since(t) >= DRIVE_EVERY) {
            let mut b = Vec::with_capacity(6);
            b.extend_from_slice(&self.win.newest.to_le_bytes());
            b.extend_from_slice(&self.win.bits.to_le_bytes());
            msgs.push((MSG_ACK, b));
            self.last_ack = Some(now);
        }
        if !self.server_on {
            return msgs;
        }
        // o carro que dirigimos: adotar um nosso, pedir a posse de um da rede, ou criar
        if let Some(mut l) = self.local {
            if l.net_id.is_none() && l.claim.is_none() {
                let ours = self.ents.iter().find(|(id, e)| e.owner == my_id && e.model == l.model && self.shown(**id, e).dist_m(&l.state) < 10.0).map(|(id, _)| *id);
                let ours = ours.or_else(|| self.parked.iter().find(|(_, s)| s.dist_m(&l.state) < 10.0).map(|(id, _)| *id));
                if let Some(id) = ours {
                    l.net_id = Some(id);
                    self.parked.remove(&id);
                } else if let Some(id) = self.ents.iter().find(|(_, e)| e.owner != my_id && e.model == l.model && e.state().dist_m(&l.state) < 4.0).map(|(id, _)| *id) {
                    l.claim = Some(id);
                }
            }
            let ask = l.asked_at.is_none_or(|t| now.duration_since(t) >= ASK_EVERY);
            if let (Some(id), true) = (l.claim, ask) {
                msgs.push((MSG_CLAIM, id.to_le_bytes().to_vec()));
                l.asked_at = Some(now);
            } else if l.net_id.is_none() && l.claim.is_none() && ask {
                let mut b = Vec::with_capacity(40);
                b.extend_from_slice(&l.local_id.to_le_bytes());
                b.push(KIND_VEHICLE);
                b.extend_from_slice(&l.model.to_le_bytes());
                l.state.write(&mut b);
                msgs.push((MSG_CREATE, b));
                l.asked_at = Some(now);
            }
            self.local = Some(l);
        }
        // estados das entidades nossas
        let mut states: Vec<(u16, NetState, Duration)> = Vec::new();
        if let Some(id) = self.local.and_then(|l| l.net_id).filter(|id| *id != 0) {
            states.push((id, self.local.unwrap().state, DRIVE_EVERY));
        }
        for (id, st) in &self.parked {
            if self.ents.get(id).is_none_or(|e| e.owner == my_id) {
                states.push((*id, *st, PARKED_EVERY));
            }
        }
        let mut body = vec![0u8];
        for (id, st, every) in states {
            let due = match self.out.get(&id) {
                None => true,
                Some((_, last, at)) => now.duration_since(*at) >= every || (every == DRIVE_EVERY && *last != st && now.duration_since(*at) >= DRIVE_EVERY),
            };
            if !due || body[0] >= 40 {
                continue;
            }
            let seq = self.out.get(&id).map_or(1, |o| o.0.wrapping_add(1));
            body.extend_from_slice(&id.to_le_bytes());
            body.extend_from_slice(&seq.to_le_bytes());
            st.write(&mut body);
            body[0] += 1;
            self.out.insert(id, (seq, st, now));
            self.stats.states_sent += 1;
        }
        if body[0] > 0 {
            msgs.push((MSG_STATE, body));
        }
        msgs
    }

    fn shown(&self, _id: u16, e: &Ent) -> NetState {
        e.frozen.unwrap_or_else(|| e.state())
    }

    /// Veículos da rede para o `carro.rs` (como `link::Remote` de tipo 1).
    pub fn remotes(&self, my_id: u16) -> Vec<crate::link::Remote> {
        let driving = self.local.and_then(|l| l.net_id.or(l.claim));
        self.ents
            .iter()
            .filter(|(id, e)| e.kind == KIND_VEHICLE && !self.mine.contains(id))
            .filter(|(id, e)| {
                // o carro em que estamos fica na lista (senão o carro.rs o apaga), parado onde estava
                Some(**id) == driving || e.owner == my_id || self.cfg.ocupados || e.state().flags & FLAG_OCCUPIED == 0
            })
            .map(|(id, e)| {
                let st = if Some(*id) == driving || e.owner == my_id { e.frozen.unwrap_or_else(|| e.state()) } else { e.state() };
                crate::link::Remote {
                    id: *id,
                    pos: st.pos_m(),
                    vel: st.vel_mps(),
                    name: crate::carro::nome_do_modelo(e.model),
                    kind: KIND_VEHICLE,
                    heading_deg: st.heading_deg(),
                    ext: None,
                }
            })
            .collect()
    }

    /// Para testes e bots: netId do carro que dirigimos.
    pub fn driving(&self) -> Option<u16> {
        self.local.and_then(|l| l.net_id).filter(|id| *id != 0)
    }
    pub fn owned_ids(&self, my_id: u16) -> Vec<u16> {
        self.ents.iter().filter(|(_, e)| e.owner == my_id).map(|(id, _)| *id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(x: i32) -> NetState {
        NetState { pos: [x, 0, 0], ..Default::default() }
    }

    fn sync_msg(seq: u16, ops: &[Vec<u8>]) -> Vec<u8> {
        let mut b = seq.to_le_bytes().to_vec();
        b.push(ops.len() as u8);
        for o in ops {
            b.extend_from_slice(o);
        }
        b
    }
    fn spawn(id: u16, owner: u16, s: NetState) -> Vec<u8> {
        let mut o = vec![OP_SPAWN];
        o.extend_from_slice(&id.to_le_bytes());
        o.push(KIND_VEHICLE);
        o.extend_from_slice(&0xABCDu64.to_le_bytes());
        o.extend_from_slice(&owner.to_le_bytes());
        s.write(&mut o);
        o
    }
    fn update(id: u16, base_seq: u16, base: NetState, cur: NetState) -> Vec<u8> {
        let mut o = vec![OP_UPDATE];
        o.extend_from_slice(&id.to_le_bytes());
        o.extend_from_slice(&base_seq.to_le_bytes());
        write_delta(&mut o, &base, &cur);
        o
    }

    #[test]
    fn delta_roundtrip_and_sizes() {
        let a = NetState { pos: [100, -200, 300], rot: [1, 2, 3], vel: [4, 5, 6], flags: 0 };
        let mut b = a;
        b.pos[0] += 500;
        b.flags = FLAG_OCCUPIED;
        assert_eq!(delta_bits(&a, &b), BIT_POS16 | BIT_FLAGS);
        let mut o = Vec::new();
        write_delta(&mut o, &a, &b);
        assert_eq!(o.len(), 1 + 6 + 1);
        assert_eq!(read_delta(&mut R { b: &o, i: 0, ok: true }, &a), b);
        b.pos[1] = 9_000_000;
        assert_eq!(delta_bits(&a, &b) & BIT_POS, BIT_POS);
        assert_eq!(delta_bits(&a, &a), 0);
    }

    #[test]
    fn ack_window() {
        let mut w = AckWindow::default();
        assert!(w.receive(10) && w.receive(12) && !w.receive(12) && w.receive(11) && !w.receive(10));
        assert_eq!((w.newest, w.bits), (12, 0b11));
        assert!(w.receive(50));
        assert_eq!(w.bits, 0, "salto maior que 32 zera");
        assert!(!w.receive(17), "velho demais");
        assert!(seq_newer(0, 65535));
    }

    #[test]
    fn spawn_update_despawn_and_out_of_order() {
        let mut s = Sync::new(Config { ligado: true, ocupados: false });
        s.on_message(&sync_msg(1, &[spawn(0x8000, 7, st(100))]), 3);
        assert!(s.server_on);
        s.on_message(&sync_msg(3, &[update(0x8000, 1, st(100), st(300))]), 3);
        s.on_message(&sync_msg(2, &[update(0x8000, 1, st(100), st(200))]), 3); // chegou atrasado
        assert_eq!(s.ents[&0x8000].state(), st(300), "o mais novo vence");
        s.on_message(&sync_msg(4, &[update(0x8000, 99, st(0), st(400))]), 3);
        assert_eq!(s.stats.missing_base, 1);
        assert_eq!(s.ents[&0x8000].state(), st(300));
        let r = s.remotes(3);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].id, r[0].kind, r[0].pos[0]), (0x8000, 1, 3.0));
        // despawn velho (seq 0) não apaga; o de seq 5 apaga
        s.on_message(&sync_msg(5, &[vec![OP_DESPAWN, 0x00, 0x80]]), 3);
        assert!(s.ents.is_empty());
        // ack reflete o que chegou
        let out = s.outgoing(Instant::now(), 3);
        assert_eq!(out[0].0, MSG_ACK);
        assert_eq!(out[0].1, [5, 0, 0b1111, 0, 0, 0]);
    }

    #[test]
    fn repeated_spawn_keeps_older_bases() {
        let mut s = Sync::new(Config { ligado: true, ocupados: false });
        s.on_message(&sync_msg(5, &[spawn(0x8000, 7, st(100))]), 3);
        s.on_message(&sync_msg(8, &[spawn(0x8000, 7, st(150))]), 3); // reenvio com estado novo
        // o servidor confirmou o 5 e manda delta contra ele
        s.on_message(&sync_msg(9, &[update(0x8000, 5, st(100), st(200))]), 3);
        assert_eq!(s.stats.missing_base, 0);
        assert_eq!(s.ents[&0x8000].state(), st(200));
    }

    #[test]
    fn occupied_cars_are_left_to_the_old_path_unless_asked() {
        let mut s = Sync::new(Config { ligado: true, ocupados: false });
        let mut occ = st(0);
        occ.flags = FLAG_OCCUPIED;
        s.on_message(&sync_msg(1, &[spawn(0x8001, 7, occ)]), 3);
        assert!(s.remotes(3).is_empty());
        s.cfg.ocupados = true;
        assert_eq!(s.remotes(3).len(), 1);
    }

    fn ext(x: f32, motorista: bool) -> crate::estado::Ext {
        crate::estado::Ext {
            corpo: 0,
            carro: Some(crate::estado::Carro { modelo: 0xABCD, assento: -1, motorista, pos: [x, 0.0, 0.0], rot: [0.0; 3], vel: [0.0; 3], estado: None }),
        }
    }

    #[test]
    fn local_car_create_state_park_and_reuse() {
        let mut s = Sync::new(Config { ligado: true, ocupados: false });
        let t0 = Instant::now();
        // sem servidor OneSync: só o ack
        s.set_local(Some(&ext(1.0, true)));
        assert_eq!(s.outgoing(t0, 3).len(), 1);
        s.on_message(&sync_msg(1, &[]), 3);
        let out = s.outgoing(t0 + Duration::from_millis(60), 3);
        assert!(out.iter().any(|m| m.0 == MSG_CREATE));
        // Created
        let mut created = vec![OP_CREATED];
        created.extend_from_slice(&1u16.to_le_bytes());
        created.extend_from_slice(&0x8005u16.to_le_bytes());
        created.push(0);
        s.on_message(&sync_msg(2, &[created]), 3);
        assert_eq!(s.driving(), Some(0x8005));
        s.set_local(Some(&ext(2.0, true)));
        let out = s.outgoing(t0 + Duration::from_millis(120), 3);
        let state = out.iter().find(|m| m.0 == MSG_STATE).expect("manda o estado");
        assert_eq!(state.1[0], 1);
        assert_eq!(u16::from_le_bytes([state.1[1], state.1[2]]), 0x8005);
        assert_eq!(i32::from_le_bytes(state.1[5..9].try_into().unwrap()), 200);
        assert_eq!(state.1[5 + 24], FLAG_OCCUPIED);
        // desce: estacionado, sem o bit de ocupado, batimento lento
        s.set_local(None);
        let out = s.outgoing(t0 + Duration::from_millis(1200), 3);
        let state = out.iter().find(|m| m.0 == MSG_STATE).expect("batimento do estacionado");
        assert_eq!(state.1[5 + 24], 0);
        assert!(s.outgoing(t0 + Duration::from_millis(1300), 3).iter().all(|m| m.0 != MSG_STATE));
        // volta para o mesmo carro: reusa o netId (não cria outro)
        s.set_local(Some(&ext(2.5, true)));
        let out = s.outgoing(t0 + Duration::from_millis(1400), 3);
        assert!(out.iter().all(|m| m.0 != MSG_CREATE));
        assert_eq!(s.driving(), Some(0x8005));
        // nosso carro nunca vira "remoto" (já existe no nosso jogo)
        s.on_message(&sync_msg(3, &[spawn(0x8005, 3, st(250))]), 3);
        assert!(s.remotes(3).is_empty());
    }

    #[test]
    fn entering_a_network_car_claims_it_and_keeps_it_still() {
        let mut s = Sync::new(Config { ligado: true, ocupados: false });
        let t0 = Instant::now();
        s.on_message(&sync_msg(1, &[spawn(0x8009, 7, st(100))]), 3); // carro estacionado de outro, x = 1 m
        s.set_local(Some(&ext(1.5, true)));
        let out = s.outgoing(t0, 3);
        assert!(out.iter().any(|m| m.0 == MSG_CLAIM && m.1 == 0x8009u16.to_le_bytes()));
        assert!(out.iter().all(|m| m.0 != MSG_CREATE));
        let mut owner = vec![OP_OWNER];
        owner.extend_from_slice(&0x8009u16.to_le_bytes());
        owner.extend_from_slice(&3u16.to_le_bytes());
        s.on_message(&sync_msg(2, &[owner]), 3);
        assert_eq!(s.driving(), Some(0x8009));
        // o carro.rs continua com a cópia no mesmo lugar (não puxa o carro que dirigimos)
        s.set_local(Some(&ext(9.0, true)));
        let r = s.remotes(3);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].pos[0], 1.0);
        let out = s.outgoing(t0 + Duration::from_millis(100), 3);
        let state = out.iter().find(|m| m.0 == MSG_STATE).unwrap();
        assert_eq!(i32::from_le_bytes(state.1[5..9].try_into().unwrap()), 900);
    }

    #[test]
    fn ini_keys() {
        let mut c = Config::default();
        assert!(!c.ligado);
        assert!(c.set("onesync", "1") && c.ligado);
        assert!(c.set("onesync_ocupados", "1") && c.ocupados);
        assert!(!c.set("outra", "1"));
    }
}
