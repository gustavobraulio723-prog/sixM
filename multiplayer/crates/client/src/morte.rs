//! `morte_instantanea = 1` (chave do dono do servidor, `servidor_cfg::CHAVES`): mata-mata "morri, revivi".
//! Sem tela de morte, sem "wasted", sem tela preta, sem câmera lenta: o jogador fica de pé na hora.
//! Desligado por padrão (as outras bases continuam com a morte do jogo + respawn do servidor de antes).
//!
//! Como funciona ("morte falsa" primeiro, "reviver" só se o jogo matar de verdade):
//! 1. Morte decidida pelo SERVIDOR (`__lv:death` da vítima = nós): o personagem NUNCA morre no jogo. `win.rs` não
//!    entrega essa morte (nem o dano que zera a vida) ao `pvp.rs`, e o `pvp.rs` limita o dano que sobra a deixar
//!    pelo menos 1 de vida (`limitar_dano`). Aqui: vida cheia (SET_ENTITY_HEALTH), efeitos de tela desligados,
//!    evento `sixm:morreu` aos scripts, e espera o ponto de nascer do servidor (`__lv:respawn`) por `morte_espera_ms`.
//!    Chegou o ponto: leva o personagem para lá (_SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED) e manda
//!    `sixm:renasceu`. Não chegou: renasce onde está.
//! 2. Morte que o JOGO faz sozinho (queda, carro, explosão, afogar, `SixmDamage`/`SetEntityHealth(0)` de script):
//!    no mesmo tick em que IS_ENTITY_DEAD vira 1, NETWORK_RESURRECT_LOCAL_PLAYER (o respawn do próprio jogo para o
//!    jogador local, sem tela) no lugar onde morreu (ou no ponto pendente), vida cheia, SET_TIME_SCALE(1.0),
//!    ANIMPOSTFX_STOP_ALL. Se o jogo ainda mostra morto depois de 2 tentativas, tenta RESURRECT_PED. O servidor é
//!    avisado (Loadout com vida 0, `vivo::tirar_aviso`), mata do lado dele e manda o ponto de nascer como em 1.
//! 3. Scripts: `SixmRespawn(x, y, z, heading)` / `NetworkResurrectLocalPlayer(x, y, z, heading)` (FiveM) levam o
//!    jogador (vivo ou morto) ao ponto com vida cheia; sem x,y,z = vida cheia onde está. Funciona mesmo com a
//!    morte instantânea desligada (antes era só um aviso). `SixmSetInstantDeath(true)` liga pelo script.
//!
//! Nativas (RVA e hash do catálogo VISE / NativeDB do ViceHook: dados CC BY 4.0, tools/data/LICENSE-vicehook-nativedb; o hash de cada uma é conferido na imagem
//! viva antes de ligar, `blip::conferir`). [file] = lido no exe e95020b2...8993 com capstone em 20/12/2026; busca de
//! chamadas diretas de 4 níveis a partir de cada handler: nenhuma chega em 0x00A54D90 (crash) nem 0x04F61E80/0x04F61F00.
//! - PLAYER_PED_ID, IS_ENTITY_DEAD, GET_ENTITY_COORDS: chamadas no jogo desde v30 (game.rs).
//! - GET_ENTITY_MAX_HEALTH (Entity, 0), SET_ENTITY_HEALTH (Entity, int, 0,0,0,0,0): no jogo (zerado/vida.rs).
//! - _SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED 0x03CD7190 (Entity, Vector3, f32 rumo RADIANOS, 1, 1, -1.0):
//!   move os bonecos no jogo desde v14 (puppet.rs); mesmas células do palco.rs.
//! - GET_ENTITY_HEADING 0x03C09ED0 (Entity) -> f32. Unidade NÃO medida; tratamos como graus (como o GTA V).
//! - NETWORK_RESURRECT_LOCAL_PLAYER 0x04C15360 [file]: células (Vector3 c0 c1, f32 rumo c2, int c3, c4 NÃO lida,
//!   Entity c5 c6, BOOL c7). O rumo é normalizado para -pi..pi (constantes 0x06159BE0 = -pi, 0x05FC6F84 = 2pi):
//!   RADIANOS. Núcleo 0x02940880 = respawn do jogador local (usa o ponteiro 0x0AB56E38 = `game::LOCAL_PLAYER`):
//!   acha chão seguro perto do ponto, chama o mesmo revive do RESURRECT_PED (0x02963850) e põe a posição.
//!   [jogo-3º] FasterMP chama assim no jogo: (pos, rumo rad, 0, 0, 0 0, false) — fato, nenhum código copiado.
//! - RESURRECT_PED 0x04BD5550 [file]: (Entity c0 c1); só age se o "estado de vida" do ped é 5/6 (morto/morrendo,
//!   0x04E23920), depois 0x02963850 com o rumo/posição atuais. Reserva, se o de cima não levantar o ped.
//! - SET_TIME_SCALE 0x03E91720 [file]: (f32 c0) -> 0x03E957B0. Só depois de uma morte de verdade (câmera lenta).
//! - ANIMPOSTFX_STOP_ALL 0x03C17330 [file, zerado.rs]: sem células.
//!
//! NÃO VERIFICADO NO JOGO (nada deste arquivo rodou no jogo ainda):
//! - se o "wasted"/câmera de morte do GTA VI começa no mesmo quadro da morte (antes do nosso revive) — por isso o
//!   caminho 1 (morte falsa) é o principal;
//! - NETWORK_RESURRECT_LOCAL_PLAYER / RESURRECT_PED nunca chamados por nós (só FasterMP, fato); se tiram a arma da mão;
//! - que a morte falsa mantém a arma na mão (nenhuma nativa dela mexe no inventário: esperado, não visto);
//! - unidade do GET_ENTITY_HEADING (graus assumido) e se o rumo do ponto bate com o do servidor;
//! - teleporte sem esperar a colisão carregar (arena pequena; receita do Kerosene em /home/claude/pesquisa/modos-combate.md §7).

use crate::blip::Nat;

pub const PLAYER_PED_ID: Nat = Nat { nome: "PLAYER_PED_ID", hash: 0x6471_F11F_F69D_8A77, rva: 0x0450_4480 };
pub const IS_ENTITY_DEAD: Nat = Nat { nome: "IS_ENTITY_DEAD", hash: 0x18AF_B445_82A4_E077, rva: 0x03C0_DDB0 };
pub const GET_ENTITY_HEALTH: Nat = Nat { nome: "GET_ENTITY_HEALTH", hash: 0x158C_3F08_7DC9_7878, rva: 0x03C0_9F50 };
pub const GET_ENTITY_MAX_HEALTH: Nat = Nat { nome: "GET_ENTITY_MAX_HEALTH", hash: 0x92E8_F3C3_EA28_A89F, rva: 0x03C0_A3E0 };
pub const SET_ENTITY_HEALTH: Nat = Nat { nome: "SET_ENTITY_HEALTH", hash: 0x7420_54EA_53D8_9812, rva: 0x03C1_3BE0 };
pub const GET_ENTITY_COORDS: Nat = Nat { nome: "GET_ENTITY_COORDS", hash: 0x6C66_0BB2_5792_A0F9, rva: 0x03C0_9D00 };
pub const GET_ENTITY_HEADING: Nat = Nat { nome: "GET_ENTITY_HEADING", hash: 0x91D0_AAF8_3DCF_226A, rva: 0x03C0_9ED0 };
pub const SET_COORDS_HEADING_DEFERRED: Nat =
    Nat { nome: "_SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED", hash: 0x15BC_F836_1608_42C5, rva: 0x03CD_7190 };
pub const NETWORK_RESURRECT_LOCAL_PLAYER: Nat =
    Nat { nome: "NETWORK_RESURRECT_LOCAL_PLAYER", hash: 0x557C_5304_15DC_3B61, rva: 0x04C1_5360 };
pub const RESURRECT_PED: Nat = Nat { nome: "RESURRECT_PED", hash: 0x7463_9FCA_8E43_717C, rva: 0x04BD_5550 };
pub const SET_TIME_SCALE: Nat = Nat { nome: "SET_TIME_SCALE", hash: 0xAF7A_B7A9_697D_509F, rva: 0x03E9_1720 };
pub const ANIMPOSTFX_STOP_ALL: Nat = Nat { nome: "ANIMPOSTFX_STOP_ALL", hash: 0xB39B_02DE_99A9_F5F2, rva: 0x03C1_7330 };

pub const TODAS: [Nat; 12] = [
    PLAYER_PED_ID,
    IS_ENTITY_DEAD,
    GET_ENTITY_HEALTH,
    GET_ENTITY_MAX_HEALTH,
    SET_ENTITY_HEALTH,
    GET_ENTITY_COORDS,
    GET_ENTITY_HEADING,
    SET_COORDS_HEADING_DEFERRED,
    NETWORK_RESURRECT_LOCAL_PLAYER,
    RESURRECT_PED,
    SET_TIME_SCALE,
    ANIMPOSTFX_STOP_ALL,
];

/// Intervalo entre tentativas de reviver um ped que o jogo matou.
pub const REVIVER_CADA_MS: u64 = 150;
/// Tentativas com NETWORK_RESURRECT_LOCAL_PLAYER antes de tentar RESURRECT_PED (modo `rede`).
pub const TENTATIVAS_REDE: u8 = 2;
/// Depois disso deixamos o jogo cuidar (log); voltamos quando o ped estiver vivo.
pub const TENTATIVAS_MAX: u8 = 12;

/// Como levantar um ped que o jogo matou de verdade (`morte_reviver`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reviver {
    /// NETWORK_RESURRECT_LOCAL_PLAYER (respawn do jogador local do jogo), RESURRECT_PED de reserva.
    Rede,
    /// Só RESURRECT_PED.
    Ped,
    /// Nada: espera o jogo levantar (comportamento antigo), depois vida cheia e ponto.
    Nenhum,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// `morte_instantanea = 0|1`.
    pub ligado: bool,
    /// `morte_reviver = rede|ped|0`.
    pub reviver: Reviver,
    /// `morte_espera_ms`: quanto esperar o ponto de nascer do servidor antes de renascer onde está (0..10000).
    pub espera_ms: u64,
    /// `morte_evento_spawn = 0|1`: também dispara o `playerSpawned` do FiveM a cada renascer (algumas bases
    /// recarregam o personagem nele, por isso é desligado por padrão).
    pub evento_spawn: bool,
    /// `morte_reviver_script = 0|1`: `SixmRespawn`/`NetworkResurrectLocalPlayer` dos scripts valendo mesmo com a morte
    /// instantânea desligada. Desligado (padrão) e morte instantânea desligada = como antes (só aviso no log).
    pub reviver_script: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { ligado: false, reviver: Reviver::Rede, espera_ms: 1500, evento_spawn: false, reviver_script: false }
    }
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        let v = v.trim();
        match k {
            "morte_instantanea" => match v {
                "0" => self.ligado = false,
                "1" => self.ligado = true,
                _ => return false,
            },
            "morte_reviver" => match v.to_ascii_lowercase().as_str() {
                "rede" | "1" => self.reviver = Reviver::Rede,
                "ped" | "2" => self.reviver = Reviver::Ped,
                "0" | "nada" => self.reviver = Reviver::Nenhum,
                _ => return false,
            },
            "morte_espera_ms" => match v.parse::<u64>().ok().filter(|n| *n <= 10_000) {
                Some(n) => self.espera_ms = n,
                None => return false,
            },
            "morte_evento_spawn" => match v {
                "0" => self.evento_spawn = false,
                "1" => self.evento_spawn = true,
                _ => return false,
            },
            "morte_reviver_script" => match v {
                "0" => self.reviver_script = false,
                "1" => self.reviver_script = true,
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    pub fn descrever(&self) -> String {
        format!(
            "morte: instantanea {} reviver {:?} espera {} ms evento_spawn {} reviver_script {}",
            self.ligado as u8, self.reviver, self.espera_ms, self.evento_spawn as u8, self.reviver_script as u8
        )
    }
}

/// De onde veio a morte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motivo {
    /// `__lv:death` do servidor (o servidor já sabe).
    Servidor,
    /// O jogo matou o personagem (IS_ENTITY_DEAD).
    Jogo,
    /// Um script pediu dano mortal (`SixmDamage`/`SetEntityHealth`); o personagem não chegou a morrer.
    Script,
}

impl Motivo {
    pub fn nome(self) -> &'static str {
        match self {
            Motivo::Servidor => "servidor",
            Motivo::Jogo => "jogo",
            Motivo::Script => "script",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Causa {
    /// Id do jogador que matou (`None` = o mundo).
    pub killer: Option<u16>,
    pub arma: u32,
    pub motivo: Motivo,
}

/// Ponto de nascer: posição (None = onde está) e rumo em graus (None = o atual).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ponto {
    pub pos: Option<[f32; 3]>,
    pub rumo: Option<f32>,
}

/// O que sai do tick para o resto do cliente (`win.rs`).
#[derive(Clone, Debug, PartialEq)]
pub enum Saida {
    /// Evento para os scripts: morremos.
    Morreu { causa: Causa, pos: Option<[f32; 3]> },
    /// Evento para os scripts: estamos de pé de novo, com vida cheia.
    Renasceu { pos: Option<[f32; 3]>, rumo: Option<f32> },
    /// O servidor ainda não sabe desta morte: mandar Loadout com vida 0.
    AvisarServidor,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fase {
    Vivo,
    /// O jogo mostra o ped morto e estamos levantando ele.
    Revivendo { tentativas: u8, prox: u64 },
    /// De pé (vida cheia), esperando o ponto de nascer do servidor até `ate`.
    Esperando { ate: u64 },
}

pub trait Jogo {
    fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4];
}

fn f(v: f32) -> u64 {
    v.to_bits() as u64
}

fn cel(v: i32) -> u64 {
    v as u32 as u64
}

/// Dano bruto que pode ir para o jogo sem matar: deixa pelo menos 1 de vida (a morte é do servidor).
pub fn dano_sem_matar(bruto: i32, vida: i32) -> i32 {
    bruto.min(vida - 1).max(0)
}

/// Rumo em graus (FiveM/servidor) -> radianos para as nativas de pôr o personagem.
pub fn rumo_rad(graus: f32) -> f32 {
    if graus.is_finite() {
        graus.rem_euclid(360.0).to_radians()
    } else {
        0.0
    }
}

fn vetor(r: [u64; 4]) -> Option<[f32; 3]> {
    let v = [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)];
    v.iter().all(|x| x.is_finite() && x.abs() < 100_000.0).then_some(v)
}

fn celulas(v: [f32; 3]) -> [u64; 2] {
    [v[0].to_bits() as u64 | ((v[1].to_bits() as u64) << 32), v[2].to_bits() as u64]
}

/// Ponto aceito: finito, dentro de 100 km, fora da origem do mapa (`combat::posicao_de_verdade`).
pub fn ponto_valido(p: [f32; 3]) -> bool {
    crate::combat::posicao_de_verdade(p) && p.iter().all(|v| v.abs() < 100_000.0)
}

pub struct Morte {
    pub cfg: Config,
    pub fase: Fase,
    morte_pendente: Option<Causa>,
    ponto_pendente: Option<Ponto>,
    pub mortes: u32,
    pub saida: Vec<Saida>,
    pub log: Vec<String>,
}

impl Morte {
    pub fn novo(cfg: Config) -> Morte {
        Morte { cfg, fase: Fase::Vivo, morte_pendente: None, ponto_pendente: None, mortes: 0, saida: Vec::new(), log: Vec::new() }
    }

    /// `__lv:death` com a vítima = nós.
    pub fn morte_do_servidor(&mut self, killer: Option<u16>, arma: u32) {
        self.morte_pendente = Some(Causa { killer, arma, motivo: Motivo::Servidor });
    }

    /// Dano mortal pedido por script (vida.rs): não aplicado; vira morte falsa.
    pub fn morte_de_script(&mut self) {
        if self.morte_pendente.is_none() {
            self.morte_pendente = Some(Causa { killer: None, arma: crate::combat::WEAPON_UNKNOWN, motivo: Motivo::Script });
        }
    }

    /// `__lv:respawn` ou `SixmRespawn`. Pontos inválidos viram "onde está".
    pub fn ponto(&mut self, pos: Option<[f32; 3]>, rumo: Option<f32>) {
        let pos = pos.filter(|p| ponto_valido(*p));
        let rumo = rumo.filter(|r| r.is_finite());
        self.ponto_pendente = Some(Ponto { pos, rumo });
    }

    pub fn ponto_pendente(&self) -> bool {
        self.ponto_pendente.is_some()
    }

    fn curar(&mut self, j: &mut dyn Jogo, p: [u64; 2]) -> i32 {
        let max = j.chamar(GET_ENTITY_MAX_HEALTH, &[p[0], p[1], 0])[0] as u32 as i32;
        if (1..100_000).contains(&max) {
            j.chamar(SET_ENTITY_HEALTH, &[p[0], p[1], cel(max), 0, 0, 0, 0]);
        }
        j.chamar(ANIMPOSTFX_STOP_ALL, &[]);
        max
    }

    fn onde(&mut self, j: &mut dyn Jogo, p: [u64; 2]) -> Option<[f32; 3]> {
        vetor(j.chamar(GET_ENTITY_COORDS, &[p[0], p[1], 1]))
    }

    fn rumo_atual(&mut self, j: &mut dyn Jogo, p: [u64; 2]) -> Option<f32> {
        let r = f32::from_bits(j.chamar(GET_ENTITY_HEADING, &p)[0] as u32);
        r.is_finite().then_some(r)
    }

    fn morreu(&mut self, causa: Causa, pos: Option<[f32; 3]>) {
        self.mortes += 1;
        if causa.motivo != Motivo::Servidor {
            self.saida.push(Saida::AvisarServidor);
        }
        self.saida.push(Saida::Morreu { causa, pos });
    }

    /// Um tick do gancho de scripts. `agora` em ms. Sem `cfg.ligado` só atende `ponto` (SixmRespawn).
    pub fn tick(&mut self, j: &mut dyn Jogo, agora: u64) {
        if !self.cfg.ligado && self.ponto_pendente.is_none() {
            return;
        }
        let r = j.chamar(PLAYER_PED_ID, &[]);
        let p = [r[0], r[1]];
        if p == [0, 0] {
            return;
        }
        let morto = j.chamar(IS_ENTITY_DEAD, &p)[0] & 1 != 0;

        // 2. o jogo matou de verdade
        if morto && self.cfg.ligado && !matches!(self.fase, Fase::Revivendo { .. }) {
            let causa = self.morte_pendente.take().unwrap_or(Causa { killer: None, arma: crate::combat::WEAPON_UNKNOWN, motivo: Motivo::Jogo });
            let pos = self.onde(j, p);
            if self.fase == Fase::Vivo {
                self.morreu(causa, pos);
            }
            self.log.push(format!("morte: o jogo matou o personagem ({}); levantando na hora", causa.motivo.nome()));
            self.fase = Fase::Revivendo { tentativas: 0, prox: agora };
        }
        if let Fase::Revivendo { tentativas, prox } = self.fase {
            if !morto {
                self.curar(j, p);
                j.chamar(SET_TIME_SCALE, &[f(1.0)]);
                self.log.push(format!("morte: de pe de novo depois de {tentativas} tentativa(s)"));
                self.fase = Fase::Esperando { ate: agora + self.cfg.espera_ms };
            } else if agora >= prox && tentativas < TENTATIVAS_MAX {
                self.levantar(j, p, tentativas);
                self.fase = Fase::Revivendo { tentativas: tentativas + 1, prox: agora + REVIVER_CADA_MS };
                if tentativas + 1 == TENTATIVAS_MAX {
                    self.log.push("morte: o jogo nao levantou o personagem; esperando o jogo (ver morte_reviver)".into());
                }
                return;
            } else {
                return;
            }
        }

        // 1. morte falsa (o servidor decidiu, ou script pediu dano mortal): o personagem não morre no jogo
        if let Some(causa) = self.morte_pendente.take() {
            if !self.cfg.ligado {
                // desligado: a morte segue pelo caminho antigo (pvp.rs/jogo)
            } else if self.fase == Fase::Vivo {
                self.curar(j, p);
                let pos = self.onde(j, p);
                self.morreu(causa, pos);
                self.log.push(format!("morte: {} (morte falsa: vida cheia, sem tela); esperando o ponto de nascer", causa.motivo.nome()));
                self.fase = Fase::Esperando { ate: agora + self.cfg.espera_ms };
            } else if causa.motivo == Motivo::Servidor {
                // o servidor confirmou a morte que já tratamos: espera o ponto dele a partir de agora
                self.fase = Fase::Esperando { ate: agora + self.cfg.espera_ms };
            }
        }

        // 3. ponto de nascer (servidor ou script)
        if let Some(pt) = self.ponto_pendente.take() {
            self.curar(j, p);
            if let Some(pos) = pt.pos {
                let rumo = pt.rumo.or_else(|| self.rumo_atual(j, p)).unwrap_or(0.0);
                let c = celulas(pos);
                j.chamar(SET_COORDS_HEADING_DEFERRED, &[p[0], p[1], c[0], c[1], f(rumo_rad(rumo)), 1, 1, f(-1.0)]);
                self.log.push(format!("morte: renasceu em {:.1} {:.1} {:.1} rumo {rumo:.0}", pos[0], pos[1], pos[2]));
                self.saida.push(Saida::Renasceu { pos: Some(pos), rumo: Some(rumo) });
            } else {
                let pos = self.onde(j, p);
                self.log.push("morte: renasceu onde estava (vida cheia)".into());
                self.saida.push(Saida::Renasceu { pos, rumo: None });
            }
            self.fase = Fase::Vivo;
            return;
        }

        if let Fase::Esperando { ate } = self.fase {
            if agora >= ate {
                let pos = self.onde(j, p);
                self.log.push("morte: sem ponto do servidor; renasceu onde estava".into());
                self.saida.push(Saida::Renasceu { pos, rumo: None });
                self.fase = Fase::Vivo;
            }
        }
    }

    /// Uma tentativa de levantar o ped morto, no ponto pendente (se houver) ou onde morreu.
    fn levantar(&mut self, j: &mut dyn Jogo, p: [u64; 2], tentativa: u8) {
        let usar_rede = match self.cfg.reviver {
            Reviver::Rede => tentativa < TENTATIVAS_REDE,
            Reviver::Ped => false,
            Reviver::Nenhum => return,
        };
        if usar_rede {
            let alvo = self.ponto_pendente.and_then(|pt| pt.pos).or_else(|| self.onde(j, p));
            let Some(pos) = alvo else {
                j.chamar(RESURRECT_PED, &p);
                return;
            };
            let rumo = self.ponto_pendente.and_then(|pt| pt.rumo).or_else(|| self.rumo_atual(j, p)).unwrap_or(0.0);
            let c = celulas(pos);
            // [file] (Vector3 c0 c1, f32 rumo rad c2, int c3, c4 não lida, Entity c5 c6, BOOL c7)
            j.chamar(NETWORK_RESURRECT_LOCAL_PLAYER, &[c[0], c[1], f(rumo_rad(rumo)), 0, 0, 0, 0, 0]);
            self.log.push(format!("morte: NETWORK_RESURRECT_LOCAL_PLAYER em {:.1} {:.1} {:.1} (tentativa {})", pos[0], pos[1], pos[2], tentativa + 1));
        } else {
            j.chamar(RESURRECT_PED, &p);
            self.log.push(format!("morte: RESURRECT_PED (tentativa {})", tentativa + 1));
        }
        let max = j.chamar(GET_ENTITY_MAX_HEALTH, &[p[0], p[1], 0])[0] as u32 as i32;
        if (1..100_000).contains(&max) {
            j.chamar(SET_ENTITY_HEALTH, &[p[0], p[1], cel(max), 0, 0, 0, 0]);
        }
        j.chamar(SET_TIME_SCALE, &[f(1.0)]);
        j.chamar(ANIMPOSTFX_STOP_ALL, &[]);
    }
}

/// Eventos locais para os scripts (nome, args JSON) de uma saída. `None` para `AvisarServidor`.
pub fn eventos_lua(s: &Saida, evento_spawn: bool) -> Vec<(String, String)> {
    let xyz = |p: Option<[f32; 3]>| match p {
        Some(p) => serde_json::json!({"x": p[0], "y": p[1], "z": p[2]}),
        None => serde_json::json!({}),
    };
    match s {
        Saida::AvisarServidor => Vec::new(),
        Saida::Morreu { causa, pos } => {
            let mut d = xyz(*pos);
            d["killer"] = causa.killer.map_or(serde_json::json!(-1), |k| serde_json::json!(k));
            d["weapon"] = serde_json::json!(causa.arma);
            d["motivo"] = serde_json::json!(causa.motivo.nome());
            let mut v = vec![("sixm:morreu".to_string(), serde_json::json!([d]).to_string())];
            // como o baseevents do FiveM (deathevents.lua), só local
            let coords = match pos {
                Some(p) => serde_json::json!([p[0], p[1], p[2]]),
                None => serde_json::json!([0.0, 0.0, 0.0]),
            };
            match causa.killer {
                Some(k) => v.push(("baseevents:onPlayerKilled".into(), serde_json::json!([k, {"weaponhash": causa.arma, "killerpos": coords}]).to_string())),
                None => v.push(("baseevents:onPlayerDied".into(), serde_json::json!([-1, coords]).to_string())),
            }
            v
        }
        Saida::Renasceu { pos, rumo } => {
            let mut d = xyz(*pos);
            if let Some(r) = rumo {
                d["heading"] = serde_json::json!(r);
            }
            let mut v = vec![("sixm:renasceu".to_string(), serde_json::json!([d.clone()]).to_string())];
            if evento_spawn {
                v.push(("playerSpawned".into(), serde_json::json!([d]).to_string()));
            }
            v
        }
    }
}

// ---------------------------------------------------------------- estado global (lido por pvp.rs, vida.rs, scripts.rs)
use std::sync::atomic::{AtomicBool, Ordering};

/// Morte instantânea valendo agora (config do servidor ou `SixmSetInstantDeath`) E módulo pronto.
static LIGADA: AtomicBool = AtomicBool::new(false);

/// `SixmRespawn`/`NetworkResurrectLocalPlayer` dos scripts valendo (morte instantânea ou `morte_reviver_script`).
static SCRIPT_OK: AtomicBool = AtomicBool::new(false);

pub fn reviver_script_ok() -> bool {
    SCRIPT_OK.load(Ordering::Acquire) || ligada()
}

/// true = o personagem não morre por dano do servidor/script: quem decide a morte é o servidor (morte falsa).
pub fn ligada() -> bool {
    LIGADA.load(Ordering::Acquire)
}

/// Dano bruto que o `pvp.rs` pode aplicar no jogador local (vida lida agora = `vida`). Sem a morte instantânea: igual.
pub fn limitar_dano(bruto: i32, vida: i32) -> i32 {
    limitar_dano_se(ligada(), bruto, vida)
}

pub fn limitar_dano_se(ligada: bool, bruto: i32, vida: i32) -> i32 {
    if ligada {
        dano_sem_matar(bruto, vida)
    } else {
        bruto
    }
}

/// `win.rs`: este evento de combate NÃO vai ao `pvp.rs` (a morte é falsa: o personagem não pode morrer no jogo).
/// A morte da vítima = nós e o dano que zera a nossa vida.
pub fn engolir(ev: &crate::combat::ServerEvent, me: u16) -> bool {
    engolir_se(ligada(), ev, me)
}

pub fn engolir_se(ligada: bool, ev: &crate::combat::ServerEvent, me: u16) -> bool {
    use crate::combat::ServerEvent as E;
    ligada
        && match *ev {
            E::Death { victim, .. } => victim == me,
            E::Damage { victim, health, .. } => victim == me && health <= 0,
            E::Respawn { .. } => false,
        }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::AtomicU64;
    use std::sync::Mutex;
    use std::time::Instant;

    struct Vivo {
        m: Morte,
        inicio: Instant,
    }

    static PRONTO: AtomicBool = AtomicBool::new(false);
    static RODAR: AtomicBool = AtomicBool::new(false);
    static AVISO: AtomicBool = AtomicBool::new(false);
    static ULTIMO_MS: AtomicU64 = AtomicU64::new(0);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);
    /// Pedidos do laço/scripts até o próximo tick (o tick usa try_lock no estado).
    static PEDIDOS: Mutex<Vec<Pedido>> = Mutex::new(Vec::new());
    static EVENTOS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
    const INTERVALO_MS: u64 = 0;

    enum Pedido {
        Morte(Option<u16>, u32),
        Script,
        Ponto(Option<[f32; 3]>, Option<f32>),
        Ligar(bool),
    }

    struct Real {
        base: u64,
    }

    impl Jogo for Real {
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            // SAFETY: handler conferido em `iniciar` (hash na imagem viva); células lidas no handler; tick de script.
            unsafe { hook::call_native(self.base, n.rva, c) }
        }
    }

    fn pedir(p: Pedido) -> bool {
        if !PRONTO.load(Ordering::Acquire) {
            return false;
        }
        PEDIDOS.lock().map(|mut v| v.push(p)).is_ok()
    }

    pub fn iniciar(cfg: &Config, mem: &dyn crate::mem::Mem, base: u64) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        LIGADA.store(false, Ordering::Release);
        SCRIPT_OK.store(false, Ordering::Release);
        if let Ok(mut e) = ESTADO.lock() {
            *e = None;
        }
        if let Some(n) = TODAS.iter().find(|n| !crate::blip::conferir(mem, base, n)) {
            return vec![format!("morte: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome)];
        }
        match ESTADO.lock() {
            Ok(mut e) => *e = Some(Vivo { m: Morte::novo(cfg.clone()), inicio: Instant::now() }),
            Err(_) => return vec!["morte: PARADO (trava)".into()],
        }
        PRONTO.store(true, Ordering::Release);
        LIGADA.store(cfg.ligado, Ordering::Release);
        SCRIPT_OK.store(cfg.reviver_script, Ordering::Release);
        let scripts = if cfg.ligado || cfg.reviver_script { "ligados" } else { "so aviso (morte_reviver_script = 0)" };
        vec![format!("{} (nativas conferidas; SixmRespawn/NetworkResurrectLocalPlayer {scripts}; nunca rodou no jogo)", cfg.descrever())]
    }

    /// Roda no gancho só com o jogador no mundo e o gancho instalado (como os outros módulos).
    pub fn ligar(sim: bool) {
        RODAR.store(sim && PRONTO.load(Ordering::Acquire), Ordering::Release);
    }

    pub fn pronto() -> bool {
        PRONTO.load(Ordering::Acquire)
    }

    pub fn morte_do_servidor(killer: Option<u16>, arma: u32) {
        pedir(Pedido::Morte(killer, arma));
    }
    pub fn ponto(pos: Option<[f32; 3]>, rumo: Option<f32>) -> bool {
        pedir(Pedido::Ponto(pos, rumo))
    }
    /// Pedido de um script (SixmRespawn): só com a morte instantânea ou `morte_reviver_script = 1`.
    pub fn ponto_do_script(pos: Option<[f32; 3]>, rumo: Option<f32>) -> bool {
        reviver_script_ok() && ponto(pos, rumo)
    }
    /// `SixmSetInstantDeath(on)`.
    pub fn ligar_morte(on: bool) -> bool {
        if !pedir(Pedido::Ligar(on)) {
            return false;
        }
        LIGADA.store(on, Ordering::Release);
        true
    }
    /// vida.rs: dano mortal de script com a morte instantânea ligada (não foi aplicado).
    pub fn morte_de_script() {
        pedir(Pedido::Script);
    }

    /// true uma vez por morte que o servidor ainda não sabe (mandar Loadout com vida 0).
    pub fn tirar_aviso() -> bool {
        AVISO.swap(false, Ordering::AcqRel)
    }
    pub fn eventos() -> Vec<(String, String)> {
        EVENTOS.try_lock().map(|mut e| std::mem::take(&mut *e)).unwrap_or_default()
    }
    pub fn drenar() -> Vec<String> {
        LOG.try_lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default()
    }

    pub fn script_tick(base: u64) {
        if !RODAR.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(v) = g.as_mut() else { return };
        let agora = v.inicio.elapsed().as_millis() as u64 + 1;
        if agora < ULTIMO_MS.load(Ordering::Relaxed) + INTERVALO_MS {
            return;
        }
        ULTIMO_MS.store(agora, Ordering::Relaxed);
        if let Ok(mut ps) = PEDIDOS.try_lock() {
            for p in ps.drain(..) {
                match p {
                    Pedido::Morte(k, a) => v.m.morte_do_servidor(k, a),
                    Pedido::Script => v.m.morte_de_script(),
                    Pedido::Ponto(pos, r) => v.m.ponto(pos, r),
                    Pedido::Ligar(on) => {
                        v.m.cfg.ligado = on;
                        v.m.log.push(format!("morte: morte instantanea {} pelo script", if on { "LIGADA" } else { "desligada" }));
                    }
                }
            }
        }
        v.m.tick(&mut Real { base }, agora);
        let evento_spawn = v.m.cfg.evento_spawn;
        for s in std::mem::take(&mut v.m.saida) {
            if s == Saida::AvisarServidor {
                AVISO.store(true, Ordering::Release);
            }
            if let Ok(mut e) = EVENTOS.lock() {
                e.extend(eventos_lua(&s, evento_spawn));
                if e.len() > 64 {
                    e.drain(..32);
                }
            }
        }
        if !v.m.log.is_empty() {
            if let Ok(mut l) = LOG.try_lock() {
                l.append(&mut v.m.log);
                if l.len() > 256 {
                    l.drain(..128);
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub mod vivo {
    //! Fora do Windows (testes): nada roda no jogo.
    pub fn pronto() -> bool {
        false
    }
    pub fn ponto_do_script(_: Option<[f32; 3]>, _: Option<f32>) -> bool {
        false
    }
    pub fn ligar_morte(_: bool) -> bool {
        false
    }
    pub fn morte_de_script() {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::ServerEvent;

    struct Falso {
        chamadas: Vec<(&'static str, Vec<u64>)>,
        ped: [u64; 2],
        morto: bool,
        /// quantas chamadas de reviver até o jogo levantar o ped (None = nunca)
        levanta_em: Option<usize>,
        revives: usize,
        pos: [f32; 3],
    }

    impl Jogo for Falso {
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            self.chamadas.push((n.nome, c.to_vec()));
            match n.nome {
                "PLAYER_PED_ID" => [self.ped[0], self.ped[1], 0, 0],
                "IS_ENTITY_DEAD" => [self.morto as u64, 0, 0, 0],
                "GET_ENTITY_MAX_HEALTH" => [130, 0, 0, 0],
                "GET_ENTITY_HEADING" => [90.0f32.to_bits() as u64, 0, 0, 0],
                "GET_ENTITY_COORDS" => {
                    let c = celulas(self.pos);
                    [c[0], c[1], 0, 0]
                }
                "NETWORK_RESURRECT_LOCAL_PLAYER" | "RESURRECT_PED" => {
                    self.revives += 1;
                    if self.levanta_em.is_some_and(|k| self.revives >= k) {
                        self.morto = false;
                    }
                    [0; 4]
                }
                _ => [0; 4],
            }
        }
    }

    fn falso() -> Falso {
        Falso { chamadas: vec![], ped: [7, 9], morto: false, levanta_em: Some(1), revives: 0, pos: [-54.6, -1821.8, 4.6] }
    }

    fn conta(j: &Falso, n: &str) -> usize {
        j.chamadas.iter().filter(|c| c.0 == n).count()
    }

    fn ligado() -> Config {
        Config { ligado: true, ..Config::default() }
    }

    #[test]
    fn tabela_unica_no_codigo_e_igual_as_outras() {
        for n in TODAS.iter() {
            assert!(n.rva >= crate::game::BUILD.text_rva.0 && n.rva < crate::game::BUILD.text_rva.1, "{}", n.nome);
            assert_eq!(TODAS.iter().filter(|m| m.hash == n.hash).count(), 1, "{}", n.nome);
        }
        // nunca PLAYER_ID (0x022D3120 derruba esta build)
        assert!(TODAS.iter().all(|n| n.rva != 0x022D_3120));
        assert_eq!(IS_ENTITY_DEAD.rva, crate::game::native::IS_ENTITY_DEAD);
        assert_eq!(SET_COORDS_HEADING_DEFERRED.rva, crate::game::native::SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED);
        assert_eq!(GET_ENTITY_COORDS.rva, crate::game::native::GET_ENTITY_COORDS);
        let cat = crate::game::combat::catalogue::NETWORK_RESURRECT_LOCAL_PLAYER;
        assert_eq!((NETWORK_RESURRECT_LOCAL_PLAYER.rva, NETWORK_RESURRECT_LOCAL_PLAYER.hash), cat);
        assert_eq!((RESURRECT_PED.rva, RESURRECT_PED.hash), crate::game::combat::catalogue::RESURRECT_PED);
        assert_eq!((SET_ENTITY_HEALTH.rva, SET_ENTITY_HEALTH.hash), crate::game::combat::catalogue::SET_ENTITY_HEALTH);
        assert_eq!(ANIMPOSTFX_STOP_ALL.hash, crate::zerado::ANIMPOSTFX_STOP_ALL.hash);
    }

    #[test]
    fn ini() {
        let mut c = Config::default();
        assert!(!c.ligado && c.reviver == Reviver::Rede && c.espera_ms == 1500 && !c.evento_spawn);
        assert!(c.set("morte_instantanea", "1") && c.ligado);
        assert!(!c.set("morte_instantanea", "sim"));
        assert!(c.set("morte_reviver", "ped") && c.reviver == Reviver::Ped);
        assert!(c.set("morte_reviver", "0") && c.reviver == Reviver::Nenhum);
        assert!(!c.set("morte_reviver", "talvez"));
        assert!(c.set("morte_espera_ms", "0") && c.espera_ms == 0);
        assert!(!c.set("morte_espera_ms", "99999"));
        assert!(c.set("morte_evento_spawn", "1") && c.evento_spawn);
        assert!(!c.reviver_script && c.set("morte_reviver_script", "1") && c.reviver_script);
        assert!(!c.set("morte_outra", "1"));
        assert!(crate::servidor_cfg::do_servidor("morte_instantanea") && crate::servidor_cfg::do_servidor("morte_espera_ms"));
    }

    #[test]
    fn contas_puras() {
        assert_eq!(dano_sem_matar(50, 130), 50);
        assert_eq!(dano_sem_matar(500, 130), 129, "deixa 1 de vida");
        assert_eq!(dano_sem_matar(10, 1), 0);
        assert_eq!(dano_sem_matar(10, 0), 0);
        assert!((rumo_rad(180.0) - std::f32::consts::PI).abs() < 1e-5);
        assert!((rumo_rad(-90.0) - 270f32.to_radians()).abs() < 1e-5);
        assert_eq!(rumo_rad(f32::NAN), 0.0);
        assert!(!ponto_valido([0.0, 0.0, 0.0]) && !ponto_valido([1e6, 5.0, 0.0]) && ponto_valido([10.0, 20.0, 5.0]));
    }

    #[test]
    fn desligado_nao_chama_nada_e_morte_do_servidor_e_ignorada() {
        let mut m = Morte::novo(Config::default());
        let mut j = falso();
        m.morte_do_servidor(Some(3), 7);
        m.tick(&mut j, 0);
        assert!(j.chamadas.is_empty());
        assert!(m.saida.is_empty());
    }

    #[test]
    fn respawn_do_script_funciona_mesmo_desligado() {
        let mut m = Morte::novo(Config::default());
        let mut j = falso();
        m.ponto(Some([100.0, 200.0, 30.0]), Some(90.0));
        m.tick(&mut j, 0);
        assert_eq!(conta(&j, "SET_ENTITY_HEALTH"), 1);
        let mv: Vec<_> = j.chamadas.iter().filter(|c| c.0 == SET_COORDS_HEADING_DEFERRED.nome).collect();
        assert_eq!(mv.len(), 1);
        assert_eq!(mv[0].1[..2], [7, 9]);
        assert_eq!(f32::from_bits(mv[0].1[4] as u32), 90f32.to_radians());
        assert_eq!(m.saida, vec![Saida::Renasceu { pos: Some([100.0, 200.0, 30.0]), rumo: Some(90.0) }]);
        assert_eq!(conta(&j, "NETWORK_RESURRECT_LOCAL_PLAYER"), 0, "vivo: nada de reviver");
    }

    #[test]
    fn morte_do_servidor_e_falsa_e_renasce_no_ponto() {
        let mut m = Morte::novo(ligado());
        let mut j = falso();
        m.tick(&mut j, 0);
        assert!(m.saida.is_empty());
        // __lv:death e __lv:respawn chegam no mesmo lote
        m.morte_do_servidor(Some(3), 0xAB);
        m.ponto(Some([10.0, 20.0, 3.0]), Some(0.0));
        m.tick(&mut j, 10);
        assert_eq!(conta(&j, "NETWORK_RESURRECT_LOCAL_PLAYER") + conta(&j, "RESURRECT_PED"), 0, "nunca morreu no jogo");
        assert_eq!(conta(&j, "SET_TIME_SCALE"), 0);
        assert!(conta(&j, "SET_ENTITY_HEALTH") >= 1);
        assert!(conta(&j, "ANIMPOSTFX_STOP_ALL") >= 1);
        assert_eq!(m.saida.len(), 2, "{:?}", m.saida);
        assert!(matches!(m.saida[0], Saida::Morreu { causa: Causa { killer: Some(3), arma: 0xAB, motivo: Motivo::Servidor }, .. }));
        assert_eq!(m.saida[1], Saida::Renasceu { pos: Some([10.0, 20.0, 3.0]), rumo: Some(0.0) });
        assert!(!m.saida.contains(&Saida::AvisarServidor), "o servidor já sabe");
        assert_eq!(m.fase, Fase::Vivo);
        assert_eq!(m.mortes, 1);
    }

    #[test]
    fn sem_ponto_do_servidor_renasce_onde_esta_depois_da_espera() {
        let mut m = Morte::novo(ligado());
        let mut j = falso();
        m.morte_do_servidor(None, 0);
        m.tick(&mut j, 100);
        assert_eq!(m.fase, Fase::Esperando { ate: 1600 });
        m.saida.clear();
        m.tick(&mut j, 1599);
        assert!(m.saida.is_empty());
        m.tick(&mut j, 1600);
        assert_eq!(m.saida, vec![Saida::Renasceu { pos: Some(j.pos), rumo: None }]);
        assert_eq!(m.fase, Fase::Vivo);
    }

    #[test]
    fn morte_do_jogo_revive_na_hora_avisa_o_servidor_e_nao_repete() {
        let mut m = Morte::novo(ligado());
        let mut j = falso();
        m.tick(&mut j, 0);
        j.morto = true; // queda
        m.tick(&mut j, 15);
        assert_eq!(conta(&j, "NETWORK_RESURRECT_LOCAL_PLAYER"), 1, "no mesmo tick da morte");
        let r = j.chamadas.iter().find(|c| c.0 == "NETWORK_RESURRECT_LOCAL_PLAYER").unwrap();
        assert_eq!(r.1.len(), 8);
        assert_eq!(&r.1[..2], &celulas(j.pos), "onde morreu");
        assert_eq!(f32::from_bits(r.1[2] as u32), 90f32.to_radians());
        assert_eq!(&r.1[3..], &[0, 0, 0, 0, 0]);
        assert!(m.saida.contains(&Saida::AvisarServidor));
        assert!(matches!(m.saida.iter().find(|s| matches!(s, Saida::Morreu { .. })), Some(Saida::Morreu { causa: Causa { motivo: Motivo::Jogo, .. }, .. })));
        m.saida.clear();
        // próximo tick: vivo -> vida cheia, câmera normal, espera o servidor
        m.tick(&mut j, 30);
        assert!(conta(&j, "SET_TIME_SCALE") >= 1);
        assert!(matches!(m.fase, Fase::Esperando { .. }));
        // o servidor confirma a morte (Loadout vida 0) e manda o ponto: sem segundo "morreu"
        m.morte_do_servidor(None, 0);
        m.tick(&mut j, 40);
        assert!(m.saida.is_empty(), "{:?}", m.saida);
        m.ponto(Some([5.0, 6.0, 7.0]), None);
        m.tick(&mut j, 50);
        assert_eq!(m.saida, vec![Saida::Renasceu { pos: Some([5.0, 6.0, 7.0]), rumo: Some(90.0) }]);
        assert_eq!(m.mortes, 1);
    }

    #[test]
    fn morto_com_ponto_pendente_revive_direto_no_ponto() {
        let mut m = Morte::novo(ligado());
        let mut j = falso();
        j.morto = true;
        m.ponto(Some([10.0, 20.0, 5.0]), Some(180.0));
        m.tick(&mut j, 0);
        let r = j.chamadas.iter().find(|c| c.0 == "NETWORK_RESURRECT_LOCAL_PLAYER").unwrap();
        assert_eq!(&r.1[..2], &celulas([10.0, 20.0, 5.0]));
        m.tick(&mut j, 20);
        assert!(m.saida.contains(&Saida::Renasceu { pos: Some([10.0, 20.0, 5.0]), rumo: Some(180.0) }));
        assert_eq!(m.fase, Fase::Vivo);
    }

    #[test]
    fn se_a_rede_nao_levanta_tenta_resurrect_ped_e_depois_desiste() {
        let mut m = Morte::novo(ligado());
        let mut j = falso();
        j.levanta_em = None;
        j.morto = true;
        let mut t = 0;
        while t < 5000 {
            m.tick(&mut j, t);
            t += 15;
        }
        assert_eq!(conta(&j, "NETWORK_RESURRECT_LOCAL_PLAYER"), TENTATIVAS_REDE as usize);
        assert_eq!(conta(&j, "RESURRECT_PED"), (TENTATIVAS_MAX - TENTATIVAS_REDE) as usize);
        assert_eq!(m.saida.iter().filter(|s| matches!(s, Saida::Morreu { .. })).count(), 1);
        // o jogo levanta sozinho depois: vida cheia e segue
        j.morto = false;
        m.tick(&mut j, t);
        assert!(matches!(m.fase, Fase::Esperando { .. }));
    }

    #[test]
    fn reviver_ped_e_nenhum() {
        let mut m = Morte::novo(Config { reviver: Reviver::Ped, ..ligado() });
        let mut j = falso();
        j.morto = true;
        m.tick(&mut j, 0);
        assert_eq!((conta(&j, "RESURRECT_PED"), conta(&j, "NETWORK_RESURRECT_LOCAL_PLAYER")), (1, 0));
        let mut m = Morte::novo(Config { reviver: Reviver::Nenhum, ..ligado() });
        let mut j = falso();
        j.morto = true;
        m.tick(&mut j, 0);
        m.tick(&mut j, 500);
        assert_eq!(conta(&j, "RESURRECT_PED") + conta(&j, "NETWORK_RESURRECT_LOCAL_PLAYER"), 0);
        assert_eq!(m.saida.iter().filter(|s| matches!(s, Saida::Morreu { .. })).count(), 1);
    }

    #[test]
    fn dano_mortal_de_script_vira_morte_falsa_e_avisa() {
        let mut m = Morte::novo(ligado());
        let mut j = falso();
        m.morte_de_script();
        m.tick(&mut j, 0);
        assert!(m.saida.contains(&Saida::AvisarServidor));
        assert!(matches!(m.saida.iter().find(|s| matches!(s, Saida::Morreu { .. })), Some(Saida::Morreu { causa: Causa { motivo: Motivo::Script, .. }, .. })));
        assert_eq!(conta(&j, "NETWORK_RESURRECT_LOCAL_PLAYER"), 0);
    }

    #[test]
    fn sem_jogador_nada_acontece_e_pedido_fica() {
        let mut m = Morte::novo(ligado());
        let mut j = falso();
        j.ped = [0, 0];
        m.morte_do_servidor(None, 0);
        m.tick(&mut j, 0);
        assert!(m.saida.is_empty());
        j.ped = [7, 9];
        m.tick(&mut j, 10);
        assert_eq!(m.saida.iter().filter(|s| matches!(s, Saida::Morreu { .. })).count(), 1);
    }

    #[test]
    fn eventos_para_os_scripts() {
        let morreu = Saida::Morreu { causa: Causa { killer: Some(4), arma: 9, motivo: Motivo::Servidor }, pos: Some([1.0, 2.0, 3.0]) };
        let ev = eventos_lua(&morreu, false);
        assert_eq!(ev[0].0, "sixm:morreu");
        let v: serde_json::Value = serde_json::from_str(&ev[0].1).unwrap();
        assert_eq!(v[0]["killer"], 4);
        assert_eq!(v[0]["motivo"], "servidor");
        assert_eq!(ev[1].0, "baseevents:onPlayerKilled");
        let mundo = Saida::Morreu { causa: Causa { killer: None, arma: 0, motivo: Motivo::Jogo }, pos: None };
        assert_eq!(eventos_lua(&mundo, false)[1].0, "baseevents:onPlayerDied");
        let nasceu = Saida::Renasceu { pos: Some([1.0, 2.0, 3.0]), rumo: Some(45.0) };
        assert_eq!(eventos_lua(&nasceu, false).len(), 1);
        let ev = eventos_lua(&nasceu, true);
        assert_eq!(ev[1].0, "playerSpawned");
        let v: serde_json::Value = serde_json::from_str(&ev[0].1).unwrap();
        assert_eq!(v[0]["heading"], 45.0);
        assert!(eventos_lua(&Saida::AvisarServidor, true).is_empty());
    }

    #[test]
    fn engolir_so_com_a_morte_ligada() {
        // versões puras: o LIGADA global é lido por zerado/pvp em testes paralelos, nenhum teste mexe nele
        let morte = ServerEvent::Death { victim: 4, killer: 9, weapon: 0, respawn_ms: 0 };
        let dano_final = ServerEvent::Damage { victim: 4, attacker: 9, weapon: 0, damage: 30, health: 0, armor: 0, zone: 0 };
        let dano = ServerEvent::Damage { victim: 4, attacker: 9, weapon: 0, damage: 30, health: 70, armor: 0, zone: 0 };
        assert!(!engolir_se(false, &morte, 4) && !engolir_se(false, &dano_final, 4));
        assert_eq!(limitar_dano_se(false, 500, 100), 500);
        assert!(engolir_se(true, &morte, 4) && engolir_se(true, &dano_final, 4));
        assert!(!engolir_se(true, &dano, 4), "dano comum segue para o pvp.rs");
        assert!(!engolir_se(true, &morte, 5), "morte de outro jogador segue");
        assert_eq!(limitar_dano_se(true, 500, 100), 99);
        assert!(!ligada() && !reviver_script_ok(), "desligada por padrão");
    }
}
