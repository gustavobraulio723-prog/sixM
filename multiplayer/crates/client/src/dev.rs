//! Ferramentas de desenvolvedor do jogador local: noclip, ir ao marcador do mapa (tpm), god mode,
//! curar, invisível, congelar. SÓ com `dev = 1` no `sixm.ini` (desligado por padrão). O servidor
//! ainda não decide quem pode usar (fica para depois).
//!
//! Estado 2026-12-15: NADA disto rodou no jogo. Tudo foi medido no arquivo
//! `game_scarlett_master.exe` (SHA-256 e95020b2...8993) com capstone; "cel" = célula de 8 bytes,
//! Entity = 2 células, Vector3 = 2 células (x | y<<32, z).
//!
//! [file] Células lidas no handler de cada nativa (catálogo VISE para RVA e hash; o hash de cada uma
//! está no próprio handler, `mov rcx, imm64`, e o cliente confere na imagem viva antes de ligar):
//! - FREEZE_ENTITY_POSITION 0x03C08A00: (Entity c0 c1, BOOL c2).
//! - SET_ENTITY_COLLISION 0x03C134D0: (Entity c0 c1, BOOL c2, BOOL c3, BOOL c4). c3/c4: significado
//!   NÃO medido (no GTA V: keepPhysics); mandamos 0.
//! - SET_ENTITY_INVINCIBLE 0x03C14370: (Entity c0 c1, BOOL c2).
//! - SET_ENTITY_ALPHA 0x03C12E30: (Entity c0 c1, int c2, BOOL c3). RESET_ENTITY_ALPHA 0x03C11D20: (Entity c0 c1).
//! - GET_GAMEPLAY_CAM_ROT 0x03CD1FC0: (int ordem c0) -> Vector3 no resultado (16 bytes). Com ordem 2 a
//!   conversão (0x01B4F1D0) usa só atan/±pi/±pi/2, nenhuma constante 57.29: RADIANOS. Qual componente é
//!   o giro (yaw) NÃO foi medido; usamos z (como no RAGE) e `noclip_giro` corrige no ini.
//! - IS_WAYPOINT_ACTIVE 0x044C0DE0: () -> BOOL (movzx al). _GET_WAYPOINT_COORDS 0x044BE440: () -> Vector3.
//! - GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD 0x03E85910: (Vector3 c0 c1, f32* c2, Vector3* c3) -> BOOL;
//!   z gravado com vmovss em [c2]; c3 é passado adiante como ponteiro de saída (damos um buffer).
//!   Só acha chão onde a colisão do mapa já carregou (NÃO medido quanto tempo leva).
//! - SET_ENTITY_HEALTH, GET_ENTITY_HEALTH, GET_ENTITY_MAX_HEALTH, SET_ENTITY_CAN_BE_DAMAGED: células em `pvp.rs`.
//! - _SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED / _NO_OFFSET_DEFERRED, GET_ENTITY_COORDS,
//!   PLAYER_PED_ID: já chamadas no jogo (`game::native`).
//!
//! [file] Caminho do crash (0x00A54D90, handler do script atual sem teste de nulo): busca de chamadas
//! diretas 4 níveis a partir de cada handler acima NÃO chega nele. FREEZE, SET_ENTITY_COLLISION e
//! SET_ENTITY_INVINCIBLE chegam (nível 3) em 0x011712A0 = id do thread de script atual (0x04F61E80),
//! usado como CHAVE de um mapa de pedidos por script (0x01A33B30 / 0x01171240; id 0 = pula). Não é
//! leitura de ponteiro nulo. Consequência (como o SET_ENTITY_VISIBLE dos bonecos): ligado por um script e
//! desligado por outro pode não desligar. Por isso: enquanto ligado, repetimos a cada tick; ao desligar,
//! mandamos o "desligado" por 3 s em todos os ticks (vários scripts diferentes).
//!
//! NÃO medido (receita de uma sessão em `multiplayer/HANDOFF.md`): se o deferred move o ped congelado; se
//! W anda para onde a câmera olha (sinal/eixo do yaw); se o god mode segura queda/explosão; se o alpha 0
//! some com o personagem inteiro (os outros jogadores veem o boneco do servidor de qualquer jeito).

use crate::blip::Nat;

pub const PLAYER_PED_ID: Nat = Nat { nome: "PLAYER_PED_ID", hash: 0x6471_F11F_F69D_8A77, rva: 0x0450_4480 };
pub const GET_ENTITY_COORDS: Nat = Nat { nome: "GET_ENTITY_COORDS", hash: 0x6C66_0BB2_5792_A0F9, rva: 0x03C0_9D00 };
pub const SET_COORDS_DEFERRED: Nat = Nat { nome: "_SET_ENTITY_COORDS_NO_OFFSET_DEFERRED", hash: 0x8A3B_B2FC_B350_7760, rva: 0x03CD_7220 };
pub const SET_COORDS_HEADING_DEFERRED: Nat =
    Nat { nome: "_SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED", hash: 0x15BC_F836_1608_42C5, rva: 0x03CD_7190 };
pub const FREEZE_ENTITY_POSITION: Nat = Nat { nome: "FREEZE_ENTITY_POSITION", hash: 0x294E_68AB_8261_0485, rva: 0x03C0_8A00 };
pub const SET_ENTITY_COLLISION: Nat = Nat { nome: "SET_ENTITY_COLLISION", hash: 0xF6BA_C473_0990_7DF6, rva: 0x03C1_34D0 };
pub const SET_ENTITY_INVINCIBLE: Nat = Nat { nome: "SET_ENTITY_INVINCIBLE", hash: 0x3BD9_0347_5A3C_78C9, rva: 0x03C1_4370 };
pub const SET_ENTITY_CAN_BE_DAMAGED: Nat = Nat { nome: "SET_ENTITY_CAN_BE_DAMAGED", hash: 0x46F1_79E0_F2F9_2ADD, rva: 0x03C1_3310 };
pub const SET_ENTITY_ALPHA: Nat = Nat { nome: "SET_ENTITY_ALPHA", hash: 0xE261_8458_F208_96D4, rva: 0x03C1_2E30 };
pub const RESET_ENTITY_ALPHA: Nat = Nat { nome: "RESET_ENTITY_ALPHA", hash: 0xB886_2654_8BB4_610B, rva: 0x03C1_1D20 };
pub const GET_ENTITY_HEALTH: Nat = Nat { nome: "GET_ENTITY_HEALTH", hash: 0x158C_3F08_7DC9_7878, rva: 0x03C0_9F50 };
pub const GET_ENTITY_MAX_HEALTH: Nat = Nat { nome: "GET_ENTITY_MAX_HEALTH", hash: 0x92E8_F3C3_EA28_A89F, rva: 0x03C0_A3E0 };
pub const SET_ENTITY_HEALTH: Nat = Nat { nome: "SET_ENTITY_HEALTH", hash: 0x7420_54EA_53D8_9812, rva: 0x03C1_3BE0 };
pub const GET_GAMEPLAY_CAM_ROT: Nat = Nat { nome: "GET_GAMEPLAY_CAM_ROT", hash: 0xA7D6_A859_FDAD_2D4A, rva: 0x03CD_1FC0 };
pub const IS_WAYPOINT_ACTIVE: Nat = Nat { nome: "IS_WAYPOINT_ACTIVE", hash: 0x3954_A11B_DFD4_E440, rva: 0x044C_0DE0 };
pub const GET_WAYPOINT_COORDS: Nat = Nat { nome: "_GET_WAYPOINT_COORDS", hash: 0x3C08_78C4_D64C_F2F8, rva: 0x044B_E440 };
pub const GET_GROUND_Z: Nat = Nat { nome: "GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD", hash: 0x9CE6_1954_D5D6_3565, rva: 0x03E8_5910 };

pub const TODAS: [Nat; 17] = [
    PLAYER_PED_ID,
    GET_ENTITY_COORDS,
    SET_COORDS_DEFERRED,
    SET_COORDS_HEADING_DEFERRED,
    FREEZE_ENTITY_POSITION,
    SET_ENTITY_COLLISION,
    SET_ENTITY_INVINCIBLE,
    SET_ENTITY_CAN_BE_DAMAGED,
    SET_ENTITY_ALPHA,
    RESET_ENTITY_ALPHA,
    GET_ENTITY_HEALTH,
    GET_ENTITY_MAX_HEALTH,
    SET_ENTITY_HEALTH,
    GET_GAMEPLAY_CAM_ROT,
    IS_WAYPOINT_ACTIVE,
    GET_WAYPOINT_COORDS,
    GET_GROUND_Z,
];

/// Por quanto tempo o "desligado" é repetido depois de desligar (ver o topo: pedidos por script).
pub const SOLTAR_MS: u64 = 10_000; // v42: era 3000; no jogo o boneco ficou congelado depois do F6
/// Altura de espera do tpm enquanto o chão do marcador carrega.
pub const TPM_ALTO: f32 = 800.0;
/// Altura de onde se procura o chão para baixo.
pub const TPM_SONDA: f32 = 1000.0;
pub const TPM_PRAZO_MS: u64 = 8000;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// `dev = 0|1`. Sem isso nada aqui roda.
    pub ligado: bool,
    /// `dev_tecla = F3` (F1..F12 ou código virtual em hex). Liga/desliga o noclip. F5..F10 são do VODKA
    /// (F5 a pé, F6 cursor, F7 1a pessoa, F8 câmera, F9 HUD, F10 menu) e T é do chat: recusados.
    pub tecla: u16,
    /// `noclip_vel` metros por segundo (padrão 10).
    pub vel: f32,
    /// `noclip_rapido` multiplicador com SHIFT (padrão 5).
    pub rapido: f32,
    /// `noclip_giro` graus somados ao giro da câmera (0, 90, 180, 270...): corrige se W não anda para a frente.
    pub giro: f32,
}

impl Default for Config {
    fn default() -> Self {
        Config { ligado: false, tecla: 0x72, vel: 10.0, rapido: 5.0, giro: 0.0 }
    }
}

pub fn tecla(v: &str) -> Option<u16> {
    let v = v.trim();
    let vk = if let Some(n) = v.strip_prefix('F').or_else(|| v.strip_prefix('f')).and_then(|n| n.parse::<u16>().ok()) {
        (1..=12).contains(&n).then(|| 0x6F + n)?
    } else {
        u16::from_str_radix(v.trim_start_matches("0x").trim_start_matches("0X"), 16).ok().filter(|v| (1..=0xFE).contains(v))?
    };
    // F5..F10 = teclas ao vivo do VODKA (README/bindings.ini); T = chat
    (!(0x74..=0x79).contains(&vk) && vk != 0x54).then_some(vk)
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        let num = |v: &str, lo: f32, hi: f32| v.trim().parse::<f32>().ok().filter(|x| x.is_finite() && (lo..=hi).contains(x));
        match k {
            "dev" => self.ligado = v.trim() == "1",
            "dev_tecla" => match tecla(v) {
                Some(t) => self.tecla = t,
                None => return false,
            },
            "noclip_vel" => match num(v, 0.5, 100.0) {
                Some(x) => self.vel = x,
                None => return false,
            },
            "noclip_rapido" => match num(v, 1.0, 20.0) {
                Some(x) => self.rapido = x,
                None => return false,
            },
            "noclip_giro" => match num(v, -360.0, 360.0) {
                Some(x) => self.giro = x,
                None => return false,
            },
            _ => return false,
        }
        true
    }
}

/// Pedido do console (`N noclip`, `N god on`...) ou da tecla. `None` = trocar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pedido {
    Noclip(Option<bool>),
    God(Option<bool>),
    Invisivel(Option<bool>),
    Congelar(Option<bool>),
    Curar,
    Tpm,
    Estado,
    /// `N soltar`: desliga noclip/freeze e manda descongelar + colisão em TODOS os scripts por 10 s, e põe no chão.
    Soltar,
}

/// `noclip`, `god`, `invis`, `freeze` aceitam `on|off|1|0` (sem nada = trocar); `heal`, `tpm`, `dev`.
pub fn parse_cmd(nome: &str, args: &[&str]) -> Option<Pedido> {
    let liga = match args {
        [] => Some(None),
        [a] => match a.to_ascii_lowercase().as_str() {
            "on" | "1" => Some(Some(true)),
            "off" | "0" => Some(Some(false)),
            _ => None,
        },
        _ => None,
    };
    match nome {
        "noclip" => Some(Pedido::Noclip(liga?)),
        "god" => Some(Pedido::God(liga?)),
        "invis" | "invisivel" => Some(Pedido::Invisivel(liga?)),
        "freeze" | "congelar" => Some(Pedido::Congelar(liga?)),
        "heal" | "curar" if args.is_empty() => Some(Pedido::Curar),
        "tpm" if args.is_empty() => Some(Pedido::Tpm),
        "dev" if args.is_empty() => Some(Pedido::Estado),
        "soltar" | "unstuck" if args.is_empty() => Some(Pedido::Soltar),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Teclas {
    pub w: bool,
    pub a: bool,
    pub s: bool,
    pub d: bool,
    pub q: bool,
    pub e: bool,
    pub shift: bool,
}

/// Um passo do noclip. `yaw` em radianos, convenção do RAGE (0 = +y, cresce para a esquerda):
/// frente = (-sin, cos), direita = (cos, sin). E sobe, Q desce.
pub fn passo(pos: [f32; 3], yaw: f32, t: Teclas, dt: f32, cfg: &Config) -> [f32; 3] {
    let v = cfg.vel * if t.shift { cfg.rapido } else { 1.0 } * dt.clamp(0.0, 0.1);
    let f = (t.w as i32 - t.s as i32) as f32;
    let r = (t.d as i32 - t.a as i32) as f32;
    let u = (t.e as i32 - t.q as i32) as f32;
    let (s, c) = yaw.sin_cos();
    let mut dx = -s * f + c * r;
    let mut dy = c * f + s * r;
    let n = (dx * dx + dy * dy).sqrt();
    if n > 1.0 {
        dx /= n;
        dy /= n;
    }
    [pos[0] + dx * v, pos[1] + dy * v, (pos[2] + u * v).clamp(-200.0, 2500.0)]
}

/// O jogo, visto pelo executor (falso nos testes). Ponteiros vão como células (endereços nossos).
pub trait Jogo {
    fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4];
    fn teclas(&mut self) -> Teclas;
    /// Apaga do boneco TODOS os pedidos de congelar (fila 0) e sem colisão (fila 2), de qualquer script
    /// (até de scripts que já acabaram). Devolve quantos apagou. Ver `limpar` em `vivo`.
    fn limpar_pedidos(&mut self, _e: [u64; 2]) -> usize {
        0
    }
}

fn f(v: f32) -> u64 {
    v.to_bits() as u64
}

fn vec(r: &[u64; 4]) -> [f32; 3] {
    [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)]
}

fn v3(p: [f32; 3]) -> [u64; 2] {
    [f(p[0]) | f(p[1]) << 32, f(p[2])]
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Tpm {
    x: f32,
    y: f32,
    z_marcador: f32,
    ate: u64,
    proxima: u64,
}

/// Uma chave liga/desliga com a janela de "soltar" (ver o topo).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Chave {
    on: bool,
    soltar_ate: u64,
}

impl Chave {
    fn por(&mut self, on: bool, agora: u64) {
        if self.on && !on {
            self.soltar_ate = agora + SOLTAR_MS;
        }
        if on {
            self.soltar_ate = 0;
        }
        self.on = on;
    }
    /// Some(true) = mandar ligado, Some(false) = mandar desligado, None = nada.
    fn mandar(&self, agora: u64) -> Option<bool> {
        if self.on {
            Some(true)
        } else if agora < self.soltar_ate {
            Some(false)
        } else {
            None
        }
    }
}

#[derive(Debug, Default)]
pub struct Dev {
    cfg: Config,
    noclip: bool,
    congelar: bool,
    god: Chave,
    invis: Chave,
    congelado: Chave,
    sem_colisao: Chave,
    curar: bool,
    tpm: Option<Tpm>,
    tpm_pedido: bool,
    pos: Option<[f32; 3]>,
    ultimo: Option<u64>,
    proximo_god: u64,
    proximo_alpha: u64,
    proximo_log: u64,
    alpha_resets: u8,
    /// Até quando o "soltar" roda em TODA chamada do gancho (todos os scripts, sem o limite de 15 ms).
    soltar_todos_ate: u64,
    chao_pedido: bool,
    pub log: Vec<String>,
}

fn liga(atual: bool, p: Option<bool>) -> bool {
    p.unwrap_or(!atual)
}

impl Dev {
    pub fn novo(cfg: Config) -> Dev {
        Dev { cfg, ..Default::default() }
    }

    pub fn estado(&self) -> String {
        format!(
            "dev: noclip={} god={} invisivel={} congelar={} tpm={}",
            self.noclip as u8,
            self.god.on as u8,
            self.invis.on as u8,
            self.congelar as u8,
            if self.tpm.is_some() || self.tpm_pedido { "procurando chao" } else { "-" }
        )
    }

    pub fn pedir(&mut self, p: Pedido) {
        match p {
            Pedido::Noclip(v) => {
                let antes = self.noclip;
                self.noclip = liga(self.noclip, v);
                self.pos = None;
                if antes && !self.noclip {
                    self.chao_pedido = true;
                    self.soltar_todos_ate = self.ultimo.unwrap_or(0) + SOLTAR_MS;
                }
                self.log.push(format!("dev: noclip {}", if self.noclip { "LIGADO (WASD anda, E sobe, Q desce, SHIFT rapido)" } else { "desligado" }));
            }
            Pedido::God(v) => {
                let on = liga(self.god.on, v);
                let agora = self.ultimo.unwrap_or(0);
                self.god.por(on, agora);
                self.log.push(format!("dev: god {}", if on { "LIGADO" } else { "desligado" }));
            }
            Pedido::Invisivel(v) => {
                let on = liga(self.invis.on, v);
                let agora = self.ultimo.unwrap_or(0);
                self.invis.por(on, agora);
                self.log.push(format!("dev: invisivel {}", if on { "LIGADO" } else { "desligado" }));
            }
            Pedido::Congelar(v) => {
                let antes = self.congelar;
                self.congelar = liga(self.congelar, v);
                if antes && !self.congelar {
                    self.soltar_todos_ate = self.ultimo.unwrap_or(0) + SOLTAR_MS;
                }
                self.log.push(format!("dev: congelar {}", if self.congelar { "LIGADO" } else { "desligado" }));
            }
            Pedido::Curar => self.curar = true,
            Pedido::Tpm => self.tpm_pedido = true,
            Pedido::Soltar => {
                self.noclip = false;
                self.congelar = false;
                self.tpm = None;
                self.tpm_pedido = false;
                self.pos = None;
                self.chao_pedido = true;
                self.soltar_todos_ate = self.ultimo.unwrap_or(0) + SOLTAR_MS;
                self.log.push("dev: soltar: descongelando e ligando colisao em todos os scripts por 10 s; pondo no chao".into());
            }
            Pedido::Estado => {
                let e = self.estado();
                self.log.push(e);
            }
        }
    }

    /// Um tick do gancho de scripts. `agora` em ms (relógio do cliente).
    pub fn tick(&mut self, j: &mut dyn Jogo, agora: u64) {
        let dt = self.ultimo.map_or(0.0, |u| agora.saturating_sub(u) as f32 / 1000.0);
        self.ultimo = Some(agora);
        let parado = self.noclip || self.congelar || self.tpm.is_some();
        self.congelado.por(parado, agora);
        self.sem_colisao.por(self.noclip, agora);

        let nada = !self.curar
            && !self.tpm_pedido
            && [self.god, self.invis, self.congelado, self.sem_colisao].iter().all(|c| c.mandar(agora).is_none())
            && self.alpha_resets == 0;
        if nada {
            return;
        }
        let me = j.chamar(PLAYER_PED_ID, &[]);
        if me[0] == 0 && me[1] == 0 {
            return;
        }
        let e = [me[0], me[1]];

        if let Some(b) = self.congelado.mandar(agora) {
            j.chamar(FREEZE_ENTITY_POSITION, &[e[0], e[1], b as u64]);
        }
        if let Some(b) = self.sem_colisao.mandar(agora) {
            // SET_ENTITY_COLLISION(entity, colisao, 0, 0): sem colisão = 0
            j.chamar(SET_ENTITY_COLLISION, &[e[0], e[1], !b as u64, 0, 0]);
        }
        if let Some(b) = self.god.mandar(agora) {
            if !b || agora >= self.proximo_god {
                j.chamar(SET_ENTITY_INVINCIBLE, &[e[0], e[1], b as u64]);
                j.chamar(SET_ENTITY_CAN_BE_DAMAGED, &[e[0], e[1], !b as u64]);
            }
            if b && agora >= self.proximo_god {
                self.proximo_god = agora + 250;
                let vida = j.chamar(GET_ENTITY_HEALTH, &[e[0], e[1]])[0] as u32 as i32;
                let max = j.chamar(GET_ENTITY_MAX_HEALTH, &[e[0], e[1]])[0] as u32 as i32;
                if max > 0 && vida > 0 && vida < max {
                    j.chamar(SET_ENTITY_HEALTH, &[e[0], e[1], max as u32 as u64, 0, 0, 0, 0]);
                }
            }
        }
        match self.invis.mandar(agora) {
            Some(true) if agora >= self.proximo_alpha => {
                self.proximo_alpha = agora + 500;
                j.chamar(SET_ENTITY_ALPHA, &[e[0], e[1], 0, 0]);
                self.alpha_resets = 3;
            }
            Some(false) | None if self.alpha_resets > 0 && agora >= self.proximo_alpha => {
                self.proximo_alpha = agora + 300;
                self.alpha_resets -= 1;
                j.chamar(RESET_ENTITY_ALPHA, &[e[0], e[1]]);
            }
            _ => {}
        }
        if self.curar {
            self.curar = false;
            let max = j.chamar(GET_ENTITY_MAX_HEALTH, &[e[0], e[1]])[0] as u32 as i32;
            if max > 0 {
                j.chamar(SET_ENTITY_HEALTH, &[e[0], e[1], max as u32 as u64, 0, 0, 0, 0]);
                self.log.push(format!("dev: curado (vida {max})"));
            } else {
                self.log.push(format!("dev: curar falhou (vida maxima lida = {max})"));
            }
        }
        if self.tpm_pedido {
            self.tpm_pedido = false;
            if j.chamar(IS_WAYPOINT_ACTIVE, &[])[0] & 0xFF == 0 {
                self.log.push("dev: tpm: nenhum marcador no mapa".into());
            } else {
                let w = vec(&j.chamar(GET_WAYPOINT_COORDS, &[]));
                if w.iter().all(|c| c.is_finite() && c.abs() < 100_000.0) {
                    self.log.push(format!("dev: tpm: marcador em {:.1} {:.1} {:.1}; esperando o chao carregar", w[0], w[1], w[2]));
                    self.mover(j, e, [w[0], w[1], TPM_ALTO]);
                    self.tpm = Some(Tpm { x: w[0], y: w[1], z_marcador: w[2], ate: agora + TPM_PRAZO_MS, proxima: agora + 300 });
                    j.chamar(FREEZE_ENTITY_POSITION, &[e[0], e[1], 1]);
                } else {
                    self.log.push(format!("dev: tpm: coordenadas do marcador estranhas {w:?}"));
                }
            }
        }
        if let Some(t) = self.tpm {
            if agora >= t.proxima {
                let mut z = 0f32;
                let mut normal = [0f32; 8];
                let p = v3([t.x, t.y, TPM_SONDA]);
                let r = j.chamar(GET_GROUND_Z, &[p[0], p[1], &mut z as *mut f32 as u64, normal.as_mut_ptr() as u64]);
                if r[0] & 0xFF != 0 && z.is_finite() && z > -200.0 && z < TPM_SONDA {
                    self.mover(j, e, [t.x, t.y, z + 1.0]);
                    self.log.push(format!("dev: tpm: chao em z {z:.1}; levado para {:.1} {:.1} {:.1}", t.x, t.y, z + 1.0));
                    self.tpm = None;
                } else if agora >= t.ate {
                    self.tpm = None;
                    if t.z_marcador.abs() > 1.0 {
                        self.mover(j, e, [t.x, t.y, t.z_marcador + 1.0]);
                        self.log.push(format!("dev: tpm: chao nao achado em {} s; usei o z do marcador ({:.1})", TPM_PRAZO_MS / 1000, t.z_marcador));
                    } else {
                        self.congelar = true;
                        self.log.push(format!(
                            "dev: tpm: chao nao achado em {} s; fiquei CONGELADO no alto (z {TPM_ALTO}). `N noclip` para descer ou `N freeze` para soltar",
                            TPM_PRAZO_MS / 1000
                        ));
                    }
                } else if let Some(tt) = self.tpm.as_mut() {
                    tt.proxima = agora + 100;
                }
            }
        }
        if self.noclip && self.tpm.is_none() {
            let pos = match self.pos {
                Some(p) => p,
                None => {
                    let p = vec(&j.chamar(GET_ENTITY_COORDS, &[e[0], e[1], 1]));
                    if !p.iter().all(|c| c.is_finite()) || p == [0.0; 3] {
                        return;
                    }
                    p
                }
            };
            let rot = vec(&j.chamar(GET_GAMEPLAY_CAM_ROT, &[2]));
            let yaw = rot[2] + self.cfg.giro.to_radians();
            let t = j.teclas();
            let novo = passo(pos, yaw, t, dt, &self.cfg);
            self.pos = Some(novo);
            let c = v3(novo);
            j.chamar(SET_COORDS_HEADING_DEFERRED, &[e[0], e[1], c[0], c[1], f(yaw), 1, 1, f(-1.0)]);
            if agora >= self.proximo_log {
                self.proximo_log = agora + 2000;
                self.log.push(format!(
                    "dev: noclip em {:.1} {:.1} {:.1}; camera (ordem 2) {:.3} {:.3} {:.3} rad",
                    novo[0], novo[1], novo[2], rot[0], rot[1], rot[2]
                ));
            }
        }
    }

    /// Precisa soltar em toda chamada do gancho agora?
    pub fn soltando(&self, agora: u64) -> bool {
        !self.noclip && !self.congelar && self.tpm.is_none() && agora < self.soltar_todos_ate
    }

    /// Roda em TODA chamada do gancho (cada script) enquanto `soltando`: o FREEZE/COLLISION guardam o pedido
    /// por script (ver o topo); o tick normal (limitado a 15 ms) pode nunca cair em alguns scripts.
    pub fn soltar_aqui(&mut self, j: &mut dyn Jogo) {
        let me = j.chamar(PLAYER_PED_ID, &[]);
        if me[0] == 0 && me[1] == 0 {
            return;
        }
        let e = [me[0], me[1]];
        j.chamar(FREEZE_ENTITY_POSITION, &[e[0], e[1], 0]);
        j.chamar(SET_ENTITY_COLLISION, &[e[0], e[1], 1, 0, 0]);
        if self.chao_pedido {
            self.chao_pedido = false;
            let n = j.limpar_pedidos(e);
            self.log.push(format!("dev: soltar: {n} pedidos presos (congelar/sem colisao) apagados direto no boneco"));
            let p = vec(&j.chamar(GET_ENTITY_COORDS, &[e[0], e[1], 1]));
            if p.iter().all(|c| c.is_finite()) && p != [0.0; 3] {
                let mut z = 0f32;
                let mut normal = [0f32; 8];
                let q = v3([p[0], p[1], p[2] + 2.0]);
                let r = j.chamar(GET_GROUND_Z, &[q[0], q[1], &mut z as *mut f32 as u64, normal.as_mut_ptr() as u64]);
                if r[0] & 0xFF != 0 && z.is_finite() && z > -200.0 && z <= p[2] + 2.0 {
                    self.mover(j, e, [p[0], p[1], z + 1.0]);
                    self.log.push(format!("dev: soltar: chao em z {z:.1}"));
                } else {
                    self.log.push("dev: soltar: chao nao achado embaixo; so descongelei".into());
                }
            }
        }
    }

    fn mover(&mut self, j: &mut dyn Jogo, e: [u64; 2], p: [f32; 3]) {
        let c = v3(p);
        j.chamar(SET_COORDS_DEFERRED, &[e[0], e[1], c[0], c[1], 0, 1, 1, f(-1.0)]);
        if self.pos.is_some() {
            self.pos = Some(p);
        }
    }
}

/// Roda do gancho do interpretador (como `blip::vivo`).
#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    /// Cerca de um por quadro: o gancho roda uma vez para cada script.
    const INTERVALO_MS: u64 = 15;

    struct Vivo {
        dev: Dev,
        inicio: Instant,
    }

    static LIGADO: AtomicBool = AtomicBool::new(false);
    static ULTIMO_MS: AtomicU64 = AtomicU64::new(0);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetAsyncKeyState(vk: i32) -> i16;
    }

    struct Real {
        base: u64,
    }

    impl Jogo for Real {
        fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4] {
            // SAFETY: handler conferido por `iniciar`; células como lidas do handler no arquivo; thread de script.
            unsafe { hook::call_native(self.base, n.rva, celulas) }
        }
        fn limpar_pedidos(&mut self, e: [u64; 2]) -> usize {
            // SAFETY: funções e layout medidos no exe (ver `limpar`); thread de script.
            unsafe { limpar(self.base, e) }
        }
        fn teclas(&mut self) -> Teclas {
            if !crate::tela::win::teclas_livres() {
                return Teclas::default();
            }
            // SAFETY: chamada simples do Win32.
            let k = |vk: i32| unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000 != 0;
            Teclas { w: k(0x57), a: k(0x41), s: k(0x53), d: k(0x44), q: k(0x51), e: k(0x45), shift: k(0x10) }
        }
    }

    /// [file] medido no exe e95020b2...8993 (capstone, v44):
    /// FREEZE_ENTITY_POSITION -> 0x03C32630 e SET_ENTITY_COLLISION -> 0x03C27BA0: entidade = 0x007BA630(&Entity);
    /// se byte [ent+0x30] == 3, obj = 0x051CCAF0(ent); fila = obj+0x10; congelar usa a fila 0, sem colisão a
    /// fila 2; chave u64 = id do script atual (lo, 0x011712A0) | 0x48391B87 << 32 (0x01171290).
    /// Ligar = inserir (0x01A33B30), desligar = 0x01171240 -> remover 0x019D0A70(fila, n, chave).
    /// Tabela n: [fila + n*16 + 8] u32 = nº de grupos, [fila + n*16 + 16] = ponteiro dos grupos; grupo = 0x90 bytes:
    /// 16 bytes de controle (>= 0 = ocupado) + 16 chaves u64 em +0x10. Um script que já acabou deixa o pedido
    /// para sempre (desligar só apaga a chave do script atual): aqui apagamos toda chave com 0x48391B87.
    unsafe fn limpar(base: u64, e: [u64; 2]) -> usize {
        type Ent = unsafe extern "win64" fn(*const u64) -> u64;
        type Obj = unsafe extern "win64" fn(u64) -> u64;
        type Rem = unsafe extern "win64" fn(u64, u32, u64) -> u64;
        const MARCA: u32 = 0x4839_1B87;
        unsafe {
            let ent_de: Ent = std::mem::transmute((base + 0x007B_A630) as usize);
            let obj_de: Obj = std::mem::transmute((base + 0x051C_CAF0) as usize);
            let rem: Rem = std::mem::transmute((base + 0x019D_0A70) as usize);
            let h = [e[0], e[1]];
            let ent = ent_de(h.as_ptr());
            if ent == 0 || *((ent + 0x30) as *const u8) != 3 {
                return 0;
            }
            let obj = obj_de(ent);
            if obj == 0 {
                return 0;
            }
            let fila = obj + 0x10;
            let mut n = 0;
            for slot in [0u32, 2] {
                let t = fila + slot as u64 * 16 + 8;
                let grupos = *(t as *const u32) as u64;
                let g = *((t + 8) as *const u64);
                if g == 0 || grupos == 0 || grupos > 256 {
                    continue;
                }
                let mut chaves = Vec::new();
                for gi in 0..grupos {
                    let gp = g + gi * 0x90;
                    for i in 0..16u64 {
                        if *((gp + i) as *const i8) >= 0 {
                            let k = *((gp + 0x10 + i * 8) as *const u64);
                            if (k >> 32) as u32 == MARCA {
                                chaves.push(k);
                            }
                        }
                    }
                }
                for k in chaves {
                    rem(fila, slot, k);
                    n += 1;
                }
            }
            n
        }
    }

    pub fn iniciar(cfg: &Config, mem: &dyn crate::mem::Mem, base: u64) -> (bool, Vec<String>) {
        LIGADO.store(false, Ordering::Release);
        if let Ok(mut e) = ESTADO.lock() {
            *e = None;
        }
        let mut linhas = vec![format!(
            "dev: ligado (experimental, nunca rodou no jogo): tecla do noclip {:#04x}, {} m/s, shift x{}, giro {} graus",
            cfg.tecla, cfg.vel, cfg.rapido, cfg.giro
        )];
        if let Some(n) = TODAS.iter().find(|n| !crate::blip::conferir(mem, base, n)) {
            linhas.push(format!("dev: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome));
            return (false, linhas);
        }
        crate::tela::win::set_dev_key(cfg.tecla);
        match ESTADO.lock() {
            Ok(mut e) => *e = Some(Vivo { dev: Dev::novo(cfg.clone()), inicio: Instant::now() }),
            Err(_) => return (false, linhas),
        }
        (true, linhas)
    }

    pub fn ligar(sim: bool) {
        LIGADO.store(sim, Ordering::Release);
    }

    pub fn pronto() -> bool {
        ESTADO.lock().map(|e| e.is_some()).unwrap_or(false)
    }

    pub fn pedir(p: Pedido) {
        if let Ok(mut e) = ESTADO.lock() {
            if let Some(v) = e.as_mut() {
                v.dev.pedir(p);
            }
        }
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|v| std::mem::take(&mut v.dev.log))).unwrap_or_default()
    }

    pub fn script_tick(base: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(v) = g.as_mut() else { return };
        let agora = v.inicio.elapsed().as_millis() as u64 + INTERVALO_MS;
        if v.dev.soltando(agora) {
            v.dev.soltar_aqui(&mut Real { base });
        }
        if agora < ULTIMO_MS.load(Ordering::Relaxed) + INTERVALO_MS {
            return;
        }
        ULTIMO_MS.store(agora, Ordering::Relaxed);
        for _ in 0..crate::tela::win::take_dev_presses().min(4) {
            v.dev.pedir(Pedido::Noclip(None));
        }
        v.dev.tick(&mut Real { base }, agora);
        if v.dev.log.len() > 256 {
            v.dev.log.drain(..128);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabela_no_codigo_e_hashes_unicos() {
        for n in TODAS.iter() {
            assert!(n.rva >= crate::game::BUILD.text_rva.0 && n.rva < crate::game::BUILD.text_rva.1, "{}", n.nome);
            assert!(TODAS.iter().filter(|m| m.hash == n.hash && m.rva != n.rva).count() == 0, "{}", n.nome);
        }
        assert_eq!(SET_COORDS_DEFERRED.rva, crate::game::native::SET_ENTITY_COORDS_NO_OFFSET_DEFERRED);
        assert_eq!(SET_COORDS_HEADING_DEFERRED.rva, crate::game::native::SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED);
        assert_eq!(GET_ENTITY_COORDS.rva, crate::game::native::GET_ENTITY_COORDS);
        assert_eq!(PLAYER_PED_ID.rva, crate::game::native::PLAYER_PED_ID);
    }

    #[test]
    fn ini_e_tecla() {
        let mut c = Config::default();
        assert_eq!(c.tecla, 0x72, "F3");
        assert!(c.set("dev", "1") && c.ligado);
        assert!(c.set("dev_tecla", "F4") && c.tecla == 0x73);
        assert!(!c.set("dev_tecla", "F6"), "F6 e do VODKA (cursor)");
        assert!(!c.set("dev_tecla", "F10"), "F10 e do VODKA");
        assert!(!c.set("dev_tecla", "54"), "T e do chat");
        assert!(c.set("dev_tecla", "0x24") && c.tecla == 0x24);
        assert!(c.set("noclip_vel", "20") && c.vel == 20.0);
        assert!(!c.set("noclip_vel", "500"));
        assert!(c.set("noclip_giro", "180") && c.giro == 180.0);
        assert!(!c.set("outra", "1"));
    }

    #[test]
    fn comandos() {
        assert_eq!(parse_cmd("noclip", &[]), Some(Pedido::Noclip(None)));
        assert_eq!(parse_cmd("god", &["on"]), Some(Pedido::God(Some(true))));
        assert_eq!(parse_cmd("invis", &["0"]), Some(Pedido::Invisivel(Some(false))));
        assert_eq!(parse_cmd("freeze", &[]), Some(Pedido::Congelar(None)));
        assert_eq!(parse_cmd("heal", &[]), Some(Pedido::Curar));
        assert_eq!(parse_cmd("tpm", &[]), Some(Pedido::Tpm));
        assert_eq!(parse_cmd("tpm", &["x"]), None);
        assert_eq!(parse_cmd("god", &["talvez"]), None);
        assert_eq!(parse_cmd("voar", &[]), None);
    }

    #[test]
    fn passo_segue_a_camera() {
        let c = Config::default();
        let w = Teclas { w: true, ..Default::default() };
        // yaw 0: frente = +y
        let p = passo([0.0; 3], 0.0, w, 0.1, &c);
        assert!((p[1] - 1.0).abs() < 1e-5 && p[0].abs() < 1e-5);
        // yaw 90 graus (esquerda): frente = -x
        let p = passo([0.0; 3], std::f32::consts::FRAC_PI_2, w, 0.1, &c);
        assert!((p[0] + 1.0).abs() < 1e-5 && p[1].abs() < 1e-5);
        // D = direita = +x com yaw 0; diagonal não passa da velocidade
        let p = passo([0.0; 3], 0.0, Teclas { d: true, w: true, ..Default::default() }, 0.1, &c);
        assert!(((p[0] * p[0] + p[1] * p[1]).sqrt() - 1.0).abs() < 1e-4 && p[0] > 0.0);
        // E sobe, shift x5, dt limitado a 0.1
        let p = passo([0.0; 3], 0.0, Teclas { e: true, shift: true, ..Default::default() }, 1.0, &c);
        assert!((p[2] - 5.0).abs() < 1e-4);
        assert_eq!(passo([1.0, 2.0, 3.0], 0.3, Teclas::default(), 0.1, &c), [1.0, 2.0, 3.0]);
    }

    struct Falso {
        chamadas: Vec<(&'static str, Vec<u64>)>,
        teclas: Teclas,
        chao: Option<f32>,
        waypoint: Option<[f32; 3]>,
        vida: i32,
    }

    impl Falso {
        fn novo() -> Falso {
            Falso { chamadas: vec![], teclas: Teclas::default(), chao: None, waypoint: None, vida: 200 }
        }
        fn nomes(&self) -> Vec<&'static str> {
            self.chamadas.iter().map(|c| c.0).collect()
        }
    }

    impl Jogo for Falso {
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            self.chamadas.push((n.nome, c.to_vec()));
            let r = |p: [f32; 3]| {
                let v = v3(p);
                [v[0], v[1], 0, 0]
            };
            match n.nome {
                "PLAYER_PED_ID" => [0x11, 0x22, 0, 0],
                "GET_ENTITY_COORDS" => r([10.0, 20.0, 30.0]),
                "GET_GAMEPLAY_CAM_ROT" => r([0.0, 0.0, 0.0]),
                "GET_ENTITY_MAX_HEALTH" => [300, 0, 0, 0],
                "GET_ENTITY_HEALTH" => [self.vida as u32 as u64, 0, 0, 0],
                "IS_WAYPOINT_ACTIVE" => [self.waypoint.is_some() as u64, 0, 0, 0],
                "_GET_WAYPOINT_COORDS" => r(self.waypoint.unwrap_or_default()),
                "GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD" => match self.chao {
                    Some(z) => {
                        // SAFETY: o executor passa o endereço de um f32 dele
                        unsafe { *(c[2] as *mut f32) = z };
                        [1, 0, 0, 0]
                    }
                    None => [0; 4],
                },
                _ => [0; 4],
            }
        }
        fn teclas(&mut self) -> Teclas {
            self.teclas
        }
    }

    #[test]
    fn desligado_nao_chama_nada() {
        let mut d = Dev::novo(Config { ligado: true, ..Default::default() });
        let mut j = Falso::novo();
        for t in 0..10 {
            d.tick(&mut j, t * 20);
        }
        assert!(j.chamadas.is_empty());
    }

    #[test]
    fn noclip_congela_tira_colisao_anda_e_solta() {
        let mut d = Dev::novo(Config { ligado: true, ..Default::default() });
        let mut j = Falso::novo();
        d.pedir(Pedido::Noclip(None));
        j.teclas.w = true;
        d.tick(&mut j, 0);
        d.tick(&mut j, 100);
        let n = j.nomes();
        assert!(n.contains(&"FREEZE_ENTITY_POSITION") && n.contains(&"SET_ENTITY_COLLISION"));
        let ultimo = j.chamadas.iter().rev().find(|c| c.0 == "_SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED").unwrap();
        let y = f32::from_bits((ultimo.1[2] >> 32) as u32);
        assert!((y - 21.0).abs() < 1e-3, "andou 1 m para +y: {y}");
        assert_eq!(j.chamadas.iter().find(|c| c.0 == "SET_ENTITY_COLLISION").unwrap().1, vec![0x11, 0x22, 0, 0, 0]);

        d.pedir(Pedido::Noclip(Some(false)));
        j.chamadas.clear();
        d.tick(&mut j, 200);
        assert!(j.chamadas.iter().any(|c| c.0 == "FREEZE_ENTITY_POSITION" && c.1[2] == 0));
        assert!(j.chamadas.iter().any(|c| c.0 == "SET_ENTITY_COLLISION" && c.1[2] == 1));
        assert!(!j.nomes().contains(&"_SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED"));
        // soltar dura SOLTAR_MS e depois para
        j.chamadas.clear();
        d.tick(&mut j, 200 + SOLTAR_MS + 1);
        assert!(j.chamadas.is_empty());
    }

    #[test]
    fn god_cura_e_solta() {
        let mut d = Dev::novo(Config::default());
        let mut j = Falso::novo();
        d.pedir(Pedido::God(Some(true)));
        d.tick(&mut j, 0);
        assert!(j.chamadas.iter().any(|c| c.0 == "SET_ENTITY_INVINCIBLE" && c.1[2] == 1));
        assert!(j.chamadas.iter().any(|c| c.0 == "SET_ENTITY_CAN_BE_DAMAGED" && c.1[2] == 0));
        assert!(j.chamadas.iter().any(|c| c.0 == "SET_ENTITY_HEALTH" && c.1 == vec![0x11, 0x22, 300, 0, 0, 0, 0]));
        d.pedir(Pedido::God(Some(false)));
        j.chamadas.clear();
        d.tick(&mut j, 50);
        assert!(j.chamadas.iter().any(|c| c.0 == "SET_ENTITY_INVINCIBLE" && c.1[2] == 0));
        assert!(j.chamadas.iter().any(|c| c.0 == "SET_ENTITY_CAN_BE_DAMAGED" && c.1[2] == 1));
    }

    #[test]
    fn invisivel_e_curar() {
        let mut d = Dev::novo(Config::default());
        let mut j = Falso::novo();
        d.pedir(Pedido::Invisivel(None));
        d.pedir(Pedido::Curar);
        d.tick(&mut j, 0);
        assert!(j.chamadas.iter().any(|c| c.0 == "SET_ENTITY_ALPHA" && c.1 == vec![0x11, 0x22, 0, 0]));
        assert!(j.nomes().contains(&"SET_ENTITY_HEALTH"));
        d.pedir(Pedido::Invisivel(None));
        j.chamadas.clear();
        for t in 1..20 {
            d.tick(&mut j, 500 + t * 100);
        }
        assert_eq!(j.nomes().iter().filter(|n| **n == "RESET_ENTITY_ALPHA").count(), 3);
    }

    #[test]
    fn tpm_sobe_espera_o_chao_e_desce() {
        let mut d = Dev::novo(Config::default());
        let mut j = Falso::novo();
        d.pedir(Pedido::Tpm);
        d.tick(&mut j, 0);
        assert!(d.log.iter().any(|l| l.contains("nenhum marcador")));
        j.waypoint = Some([100.0, 200.0, 0.0]);
        d.pedir(Pedido::Tpm);
        d.tick(&mut j, 10);
        let alto = j.chamadas.iter().find(|c| c.0 == "_SET_ENTITY_COORDS_NO_OFFSET_DEFERRED").unwrap();
        assert_eq!(f32::from_bits(alto.1[3] as u32), TPM_ALTO);
        d.tick(&mut j, 400);
        assert!(d.estado().contains("procurando"));
        j.chao = Some(12.5);
        j.chamadas.clear();
        d.tick(&mut j, 600);
        let baixo = j.chamadas.iter().find(|c| c.0 == "_SET_ENTITY_COORDS_NO_OFFSET_DEFERRED").unwrap();
        assert_eq!(f32::from_bits(baixo.1[3] as u32), 13.5);
        assert!(!d.estado().contains("procurando"));
        // depois solta o congelamento
        j.chamadas.clear();
        d.tick(&mut j, 700);
        assert!(j.chamadas.iter().any(|c| c.0 == "FREEZE_ENTITY_POSITION" && c.1[2] == 0));
    }

    #[test]
    fn tpm_sem_chao_fica_congelado() {
        let mut d = Dev::novo(Config::default());
        let mut j = Falso::novo();
        j.waypoint = Some([100.0, 200.0, 0.0]);
        d.pedir(Pedido::Tpm);
        let mut t = 0;
        while t < TPM_PRAZO_MS + 500 {
            d.tick(&mut j, t);
            t += 50;
        }
        assert!(d.estado().contains("congelar=1"));
        assert!(d.log.iter().any(|l| l.contains("CONGELADO")));
    }
}
