//! Network side of the client: config file, session with the server, and the
//! conversion from a game position to a wire state. No game or Windows code here.

pub mod idioma;

use sixm_proto::{self as proto, ClientPacket, PlayerState, ServerPacket};
use std::io;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub server: Option<SocketAddr>,
    pub name: String,
    pub probe: bool,
    /// Show remote players by moving nearby ambient peds (experimental).
    pub puppets: bool,
    /// Create a new ped for each remote player instead of borrowing an ambient one (experimental).
    pub spawn: bool,
    /// Puppets walk to their target with a game task instead of being slid there (experimental).
    pub walk: bool,
    /// Which server protocol to speak: `lv` (the repository's `online/` server) or `sixm`.
    pub protocol: crate::link::Protocol,
    /// `entrada = 0|1|2`: direct map entry (see `entrada.rs`). Off by default.
    pub entrada: crate::entrada::Mode,
    /// `entrada_pos = x, y, z`: where `entrada = 2` puts the player once.
    pub entrada_pos: Option<[f32; 3]>,
    /// `entrada_sessao = 0|1|2|3`: session start (see `entrada::SessionMode`). Off by default.
    pub entrada_sessao: crate::entrada::SessionMode,
    /// `cru = 0|1` and the `cru_*` keys: the "raw game" switches (see `cru.rs`). Off by default.
    pub cru: crate::cru::Config,
    /// `mundo_branco = 0|1` and `mundo_branco_*`: blank world preset (see `branco.rs`). Off by default.
    pub branco: crate::branco::Config,
    /// Lines `branco::aplicar` wrote, logged at start.
    pub branco_log: Vec<String>,
    /// Report the local player's death to the server and obey the server's respawn position
    /// (experimental; uses only natives that were called live, see `game::combat`).
    pub combat: bool,
    /// PvP (`combate_*` keys, pvp.rs). All off by default.
    pub pvp: crate::pvp::Config,
    /// `personagem = Nome`: personagem escolhido no launcher (o `sixm-play` escreve). Com licença,
    /// o cliente carrega (ou cria) esse personagem no servidor `lv` depois de conectar (`conta.rs`).
    pub personagem: Option<String>,
    /// `auto_continuar = 0|1`: aperta SHIFT sozinho na tela "aperte para continuar" (`continuar.rs`). Desligado por padrão.
    pub auto_continuar: bool,
    /// Puppets that look like the remote player (`look.rs`), each off by default:
    /// `aparencia_ler = 1` reads our model + outfit items and sends them (event `6m:aparencia`);
    /// `aparencia = 1` creates each puppet with the remote's model; `aparencia_vestir = 1` dresses
    /// it with the remote's items; `boneco_calmo = 1` makes created puppets ignore events;
    /// `nomes = 1` draws names above puppets, `nomes_altura` metres above the entity coordinates.
    pub look: LookConfig,
    /// `blips = 0|1` and the `blip_*` keys: map icons and GPS asked by the server (see `blip.rs`). Off by default.
    pub blip: crate::blip::Config,
    /// `icones` and `icones_*`: hide story blips (see `icones.rs`). Off by default.
    pub icones: crate::icones::Config,
    /// v140 `historia_save = 0|1|2` (padrão 1 = só log): o script 0x02FF4AE9 (história de save pós-prólogo); see `historia_save.rs`.
    pub historia_save: crate::historia_save::Config,
    /// v140 `mundo_vazio = 0|1` (padrão 1, com cru_transito >= 1): estradas/geradores sem carros do jogo; see `mundo_vazio.rs`.
    pub mundo_vazio: crate::mundo_vazio::Config,
    /// v147 `mapa_inteiro = 0|1` (padrão 1), `mapa_inteiro_hide_fow = 0|1` (padrão 1): tira a névoa do mapa; see `mapa_inteiro.rs`.
    pub mapa_inteiro: crate::mapa_inteiro::Config,
    /// `clima = 0|1`, `hora_fixa`, `clima_fixo`: hora e clima do servidor (see `clima.rs`). Off by default.
    pub clima: crate::clima::Config,
    /// `camera = 0|1`, `camera_tipo`: câmera de script da entrada (cinema + descida; see `camera.rs`). Off by default.
    pub camera: crate::camera::Config,
    /// `hud = 0|1` + `hud_*`: HUD limpo de RP (see `hud.rs`). Off by default.
    pub hud: crate::hud::Config,
    /// `menu_sem_pausa = 0..3`, `menu_sem_pausa_foco`: menu de pausa sem parar o mundo (see `pausa.rs`). Off by default.
    pub pausa: crate::pausa::Config,
    /// `sem_autosave = 0..2`: tentar desligar o salvamento automático (see `autosave.rs`). Off by default.
    pub autosave: crate::autosave::Config,
    /// `primeira_vez_auto = 0|1` (padrão 1): solta o jogador preso na primeira entrada (`primeira.rs`).
    pub primeira: crate::primeira::Config,
    /// `thread_proprio = 0|1` (padrão 0): nosso próprio thread de script (`proprio.rs`).
    pub proprio: crate::proprio::Config,
    /// `auto_update = 0..2`, `auto_update_intervalo`: o cliente se atualiza pelo GitHub (crate `sixm-update`). Off by default. `versao_obrigatoria` (default ON): only the official build may play (win.rs `portao_versao`).
    pub atualizar: crate::atualizar::Config,
    /// `scripts_natives = 0|1|2`: Citizen.InvokeNative nos client_script. 0 (padrão) desligado; 1 só nativas
    /// já chamadas no jogo; 2 também as só conferidas no arquivo. Tabela: natives_table.rs / docs/NATIVES.md.
    pub scripts_natives: u8,
    /// `menu_limpo = 0|1`: comandos de teste do uiConditionStore (see `menu.rs`). Off by default.
    pub menu_limpo: bool,
    /// `perf = 0|1` (default 1): one `perf:` line every 10 s in the log (loop and script-hook times).
    pub perf: bool,
    /// `dev = 0|1` and `dev_tecla`, `noclip_*`: developer tools of the local player (see `dev.rs`). Off by default.
    pub dev: crate::dev::Config,
    /// `zerado = 0|1` and `zerado_*`: blank FiveM-like player each spawn (see `zerado.rs`). Off by default.
    pub zerado: crate::zerado::Config,
    /// `morte_instantanea = 0|1` e `morte_*`: morri, revivi sem tela de morte (`morte.rs`). Desligado por padrão.
    pub morte: crate::morte::Config,
    /// `carros`, `carros_remotos`, `carro_trancar`: vehicles in the game (see `carro.rs`). Off by default.
    pub carro: crate::carro::Config,
    /// `armas`, `arma_*`: armas pelo servidor (`armas.rs`). Off by default.
    pub armas: crate::armas::Config,
    /// `objetos = 1`: props criados pelos scripts de cliente (objeto.rs).
    pub objetos: bool,
    /// `modelo = 0|1` e `modelo_*`: personagem próprio no lugar do protagonista (`modelo.rs`). Desligado por padrão.
    pub modelo: crate::modelo::Config,
    /// `spawn_padrao`, `spawn_espera`, `spawn_pontos`: nascer freemode sem ponto do servidor (`freemode.rs`).
    pub nascer: crate::freemode::Config,
    /// `onesync = 0|1`, `onesync_ocupados`: entidades em rede com dono (`onesync.rs`). Desligado por padrão.
    pub onesync: crate::onesync::Config,
    /// `discord = 0|1` (default 1), `discord_app`: Rich Presence while playing (`discord.rs`).
    pub discord: crate::discord::Config,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LookConfig {
    pub ler: bool,
    pub modelo: bool,
    pub vestir: bool,
    pub calmo: bool,
    /// `boneco_invencivel = 1`: puppets can't be damaged/knocked down by the game (PvP).
    pub invencivel: bool,
    pub nomes: bool,
    pub nomes_altura: f32,
    /// `boneco_suave = 1`: smoothed puppet following (jitter buffer + teleport snap). Off by default.
    pub suave: bool,
}

impl Default for LookConfig {
    fn default() -> Self {
        LookConfig { ler: false, modelo: false, vestir: false, calmo: false, invencivel: false, nomes: false, nomes_altura: 1.0, suave: false }
    }
}

impl Default for Config {
    fn default() -> Self {
        Config { server: None, name: "player".into(), probe: false, puppets: false, spawn: false, walk: false, protocol: crate::link::Protocol::Lv, entrada: crate::entrada::Mode::Off, entrada_pos: None, entrada_sessao: crate::entrada::SessionMode::Off, cru: crate::cru::Config::default(), branco: crate::branco::Config::default(), branco_log: Vec::new(), combat: false, pvp: crate::pvp::Config::default(), personagem: None, auto_continuar: false, look: LookConfig::default(), blip: crate::blip::Config::default(), icones: crate::icones::Config::padrao(), historia_save: crate::historia_save::Config::default(), mundo_vazio: crate::mundo_vazio::Config::default(), mapa_inteiro: crate::mapa_inteiro::Config::default(), clima: crate::clima::Config::default(), camera: crate::camera::Config::default(), hud: crate::hud::Config::default(), pausa: crate::pausa::Config::default(), autosave: crate::autosave::Config::default(), primeira: crate::primeira::Config::default(), proprio: crate::proprio::Config::default(), atualizar: crate::atualizar::Config::default(), scripts_natives: 0, menu_limpo: false, perf: true, dev: crate::dev::Config::default(), carro: crate::carro::Config::default(), armas: crate::armas::Config::default(), objetos: false, modelo: crate::modelo::Config::default(), nascer: crate::freemode::Config::default(), zerado: crate::zerado::Config::default(), morte: crate::morte::Config::default(),onesync: crate::onesync::Config::default(), discord: crate::discord::Config::default() }
    }
}

/// `key = value` lines; `#` starts a comment. Unknown keys and bad values are ignored.
pub fn parse_ini(text: &str) -> Config {
    let mut cfg = Config::default();
    let mut esc = crate::esc::Config::default();
    let mut continuar_dito = false;
    let mut protagonista = true;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        match k.as_str() {
            "server" => cfg.server = v.to_socket_addrs().ok().and_then(|mut a| a.next()),
            "name" if proto::name_is_valid(v) => cfg.name = v.to_string(),
            "probe" => cfg.probe = v == "1",
            "puppets" => cfg.puppets = v == "1",
            "spawn" => cfg.spawn = v == "1",
            k @ ("spawn_padrao" | "spawn_espera" | "spawn_pontos") => {
                cfg.nascer.set(k, v);
            }
            "walk" => cfg.walk = v == "1",
            "entrada" => cfg.entrada = crate::entrada::Mode::parse(v).unwrap_or(cfg.entrada),
            "entrada_pos" => cfg.entrada_pos = crate::entrada::parse_pos(v),
            "entrada_sessao" => cfg.entrada_sessao = crate::entrada::SessionMode::parse(v).unwrap_or(cfg.entrada_sessao),
            "combat" => cfg.combat = v == "1",
            "scripts_natives" => cfg.scripts_natives = v.parse::<u8>().unwrap_or(0).min(2),
            "auto_continuar" => {
                cfg.auto_continuar = v == "1";
                continuar_dito = true;
            }
            "primeira_vez_auto" => cfg.primeira.ligado = v != "0",
            "thread_proprio" | "sem_save" | "thread_proprio_story" => cfg.proprio.set(&k, v),
            k if k == "modelo" || k.starts_with("modelo_") => {
                cfg.modelo.set(k, v);
            }
            "aparencia_ler" => cfg.look.ler = v == "1",
            "aparencia" | "appearance" => cfg.look.modelo = v == "1",
            "aparencia_vestir" => cfg.look.vestir = v == "1",
            "boneco_calmo" => cfg.look.calmo = v == "1",
            "boneco_invencivel" => cfg.look.invencivel = v == "1",
            "nomes" => cfg.look.nomes = v == "1",
            "boneco_suave" => cfg.look.suave = v == "1",
            "nomes_altura" => {
                if let Ok(h) = v.parse::<f32>() {
                    if (0.0..=3.0).contains(&h) {
                        cfg.look.nomes_altura = h;
                    }
                }
            }
            "personagem" if !v.is_empty() && v.chars().count() <= 40 => cfg.personagem = Some(v.to_string()),
            "protocol" => match v.to_ascii_lowercase().as_str() {
                "lv" => cfg.protocol = crate::link::Protocol::Lv,
                "sixm" => cfg.protocol = crate::link::Protocol::Sixm,
                _ => {}
            },
            k if k == "armas" || k.starts_with("arma_") => {
                cfg.armas.set(k, v);
            }
            k if k.starts_with("combate_") => {
                cfg.pvp.set(k, v);
            }
            k @ ("carros" | "carros_remotos" | "carro_trancar" | "carros_jogadores" | "corpo" | "boneco_pulo" | "carro_rot" | "carro_vel"
            | "carro_atraso") => {
                cfg.carro.set(k, v);
            }
            k if k == "icones" || k.starts_with("icones_") => {
                cfg.icones.set(k, v);
            }
            "historia_save" => {
                cfg.historia_save.set("historia_save", v);
            }
            "mundo_vazio" => {
                cfg.mundo_vazio.set("mundo_vazio", v);
            }
            "mapa_inteiro" | "mapa_inteiro_hide_fow" => {
                cfg.mapa_inteiro.set(&k, v);
            }
            "blip_nome_longo" => {
                crate::nomelongo::set("blip_nome_longo", v);
            }
            // idioma do jogador (en padrão, pt, fr): o launcher grava; vale para a sessão toda (net/idioma.rs)
            "idioma" => idioma::definir_texto(v),
            k if k == "blips" || k.starts_with("blip_") => {
                cfg.blip.set(k, v);
            }
            "objetos" => cfg.objetos = v == "1",
            // v189: vida no padrão do GTA V para os scripts FiveM (100 = morto, 200 = cheio); global, lida pelo Lua
            "vida_escala_gta5" => crate::scripts::VIDA_GTA5.store(v == "1", std::sync::atomic::Ordering::Relaxed),
            "boneco_arma" => crate::armas::BONECO_ARMA.store(v == "1", std::sync::atomic::Ordering::Relaxed),
            "boneco_mira" => crate::estado::BONECO_MIRA.store(v == "1", std::sync::atomic::Ordering::Relaxed),
            "boneco_morte" => crate::estado::BONECO_MORTE.store(v == "1", std::sync::atomic::Ordering::Relaxed),
            "menu_limpo" => cfg.menu_limpo = v == "1",
            k if k.starts_with("menu_esc_") => esc.set(k, v),
            "perf" => cfg.perf = v != "0",
            "protagonista" => protagonista = v != "0",
            k @ ("menu_sem_pausa" | "menu_sem_pausa_foco") => {
                cfg.pausa.set(k, v);
            }
            "sem_autosave" => cfg.autosave.set("sem_autosave", v),
            k @ ("auto_update" | "auto_update_intervalo" | "versao_obrigatoria") => {
                cfg.atualizar.set(k, v);
            }
            k if k == "hud" || k.starts_with("hud_") => {
                cfg.hud.set(k, v);
            }
            k @ ("clima" | "hora_fixa" | "clima_fixo") => {
                cfg.clima.set(k, v);
            }
            k @ ("camera" | "camera_tipo") => {
                cfg.camera.set(k, v);
            }
            k if k == "zerado" || k.starts_with("zerado_") => {
                cfg.zerado.set(k, v);
            }
            k if k.starts_with("morte_") => {
                cfg.morte.set(k, v);
            }
            k if k == "dev" || k.starts_with("dev_") || k.starts_with("noclip_") => {
                cfg.dev.set(k, v);
            }
            k if k == "mundo_branco" || k.starts_with("mundo_branco_") => {
                cfg.branco.set(k, v);
            }
            k if k == "cru" || k.starts_with("cru_") => {
                cfg.cru.set(k, v);
            }
            k if k == "onesync" || k.starts_with("onesync_") => {
                cfg.onesync.set(k, v);
            }
            k @ ("discord" | "discord_app") => cfg.discord.set(k, v),
            _ => {}
        }
    }
    // primeira_vez_auto NÃO liga o SHIFT automático: a tela de brilho/calibração é do jogador (obrigatória).
    let _ = continuar_dito;
    // mundo_branco (branco.rs): preset sobre cru/zerado/autosave, depois de ler todas as chaves
    let b = cfg.branco;
    cfg.branco_log = crate::branco::aplicar(&b, &mut cfg.cru, &mut cfg.zerado, &mut cfg.autosave);
    // a sessão lv (lv.rs) lê daqui ao conectar
    crate::onesync::publish(cfg.onesync);
    crate::esc::publish(esc);
    crate::protagonista::publicar_config(protagonista);
    cfg
}

/// Builds the wire state from a position in meters. Velocity comes from the
/// previous position.
pub fn make_state(pos: [f64; 3], prev: Option<([f64; 3], f64)>) -> Option<PlayerState> {
    make_state_with_heading(pos, prev, None)
}

/// Same, with the heading in degrees when the adapter could read it (0 otherwise).
pub fn make_state_with_heading(pos: [f64; 3], prev: Option<([f64; 3], f64)>, heading_deg: Option<f32>) -> Option<PlayerState> {
    let mut s = PlayerState::default();
    s.yaw = heading_deg.and_then(proto::quantize_yaw_deg).unwrap_or(0);
    for i in 0..3 {
        s.pos[i] = proto::quantize_meters(pos[i] as f32)?;
    }
    if let Some((p, dt)) = prev {
        if dt > 0.001 {
            for i in 0..3 {
                s.vel[i] = proto::quantize_velocity(((pos[i] - p[i]) / dt) as f32)?;
            }
        }
    }
    Some(s)
}

pub struct Session {
    sock: UdpSocket,
    pub session: u8,
    seq: u16,
    pub snapshot_hz: u8,
    pub last_rx: Instant,
}

impl Session {
    /// Sends Connect every 200 ms until Accept, Reject or `timeout`.
    pub fn connect(server: SocketAddr, name: &str, timeout: Duration) -> io::Result<Session> {
        let bind: SocketAddr = if server.is_ipv4() { "0.0.0.0:0".parse().unwrap() } else { "[::]:0".parse().unwrap() };
        let sock = UdpSocket::bind(bind)?;
        sock.connect(server)?;
        sock.set_read_timeout(Some(Duration::from_millis(200)))?;
        let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
        let nonce = clock ^ std::process::id().rotate_left(13) ^ 0x6D36_0001;
        let mut out = Vec::new();
        proto::encode_client(&ClientPacket::Connect { nonce, name: name.to_string() }, &mut out)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid player name"))?;
        let end = Instant::now() + timeout;
        let mut buf = [0u8; 2048];
        while Instant::now() < end {
            // A send error here usually means nothing is listening (ICMP port unreachable); keep trying.
            let _ = sock.send(&out);
            let Ok(n) = sock.recv(&mut buf) else { continue };
            match proto::decode_server(&buf[..n]) {
                Ok(ServerPacket::Accept { nonce: n2, session, snapshot_hz, .. }) if n2 == nonce => {
                    sock.set_nonblocking(true)?;
                    return Ok(Session { sock, session, seq: 0, snapshot_hz, last_rx: Instant::now() });
                }
                Ok(ServerPacket::Reject { nonce: n2, reason }) if n2 == nonce => {
                    return Err(io::Error::new(io::ErrorKind::ConnectionRefused, format!("server rejected: reason {reason}")));
                }
                _ => {}
            }
        }
        Err(io::Error::new(io::ErrorKind::TimedOut, "no answer from server"))
    }

    pub fn send_state(&mut self, state: PlayerState) {
        self.seq = self.seq.wrapping_add(1);
        let mut out = Vec::with_capacity(40);
        if proto::encode_client(&ClientPacket::State { session: self.session, seq: self.seq, state }, &mut out).is_ok() {
            let _ = self.sock.send(&out);
        }
    }

    /// Drains everything the server sent since the last call.
    pub fn poll(&mut self) -> Vec<ServerPacket> {
        let mut packets = Vec::new();
        let mut buf = [0u8; 2048];
        while let Ok(n) = self.sock.recv(&mut buf) {
            if let Ok(p) = proto::decode_server(&buf[..n]) {
                self.last_rx = Instant::now();
                packets.push(p);
            }
            if packets.len() >= 256 {
                break;
            }
        }
        packets
    }

    pub fn disconnect(&self) {
        let mut out = Vec::new();
        if proto::encode_client(&ClientPacket::Disconnect { session: self.session }, &mut out).is_ok() {
            let _ = self.sock.send(&out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_parsing() {
        let c = parse_ini("# 6M\nserver = 127.0.0.1:7788\nname = Ana # me\nprobe=1\npuppets = 1\njunk\nname=\n");
        assert!(c.puppets && !c.spawn);
        assert!(parse_ini("spawn = 1").spawn);
        assert_eq!(c.protocol, crate::link::Protocol::Lv, "lv is the default");
        assert_eq!(parse_ini("protocol = SIXM").protocol, crate::link::Protocol::Sixm);
        assert_eq!(c.server, Some("127.0.0.1:7788".parse().unwrap()));
        assert_eq!(c.name, "Ana");
        assert!(c.probe);
        let c = parse_ini("server = not-an-address\nname = this-name-is-way-too-long-for-the-protocol");
        assert_eq!(c, Config::default());
        assert_eq!(Config::default().look, LookConfig::default());
        let l = parse_ini("aparencia_ler = 1\naparencia=1\naparencia_vestir=1\nboneco_calmo=1\nnomes=1\nnomes_altura=0.9").look;
        assert_eq!(l, LookConfig { ler: true, modelo: true, vestir: true, calmo: true, invencivel: false, nomes: true, nomes_altura: 0.9, suave: false });
        assert!(parse_ini("boneco_suave = 1").look.suave);
        assert_eq!(parse_ini("nomes_altura = 9").look.nomes_altura, 1.0, "out of range is ignored");
        assert!(!c.onesync.ligado, "onesync is off by default");
        assert!(parse_ini("onesync = 1").onesync.ligado);
        assert!(c.perf, "perf line is on by default");
        assert!(!parse_ini("perf = 0").perf);
    }

    #[test]
    fn state_from_position() {
        let s = make_state([-2754.8, -2917.39, 12.29], None).unwrap();
        assert_eq!(s.pos, [-275480, -291739, 1229]);
        assert_eq!(s.vel, [0, 0, 0]);
        let s = make_state([10.0, 0.0, 0.0], Some(([9.0, 0.0, 0.0], 0.5))).unwrap();
        assert_eq!(s.vel, [32, 0, 0]); // 2 m/s in 1/16 m/s units
        assert_eq!(make_state_with_heading([0.0; 3], None, Some(90.0)).unwrap().yaw, 16384);
        assert!(make_state([f64::NAN, 0.0, 0.0], None).is_none());
        assert!(make_state([5.0e7, 0.0, 0.0], None).is_none(), "outside the plausibility bound");
    }
}
