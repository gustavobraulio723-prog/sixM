//! v156: "palco" das telas de personagem: o próprio personagem do jogador fica parado num lugar escolhido pelo dono do
//! servidor (rp-base/config.lua `Config.palco`) e a câmera de script (camera.rs, órbita parada) olha para ele. Para os scripts:
//! `SixmStage(x, y, z, heading)` põe e segura o personagem lá (congelado); `SixmStageRelease(x, y, z, heading)` solta (e,
//! com posição, leva para ela: o ponto de nascer). Sem `Config.palco` com coordenadas, nada disto é chamado.
//!
//! Nativas (as do dev.rs, catálogo VISE, hash conferido na imagem viva em `iniciar`; células medidas no arquivo, dev.rs):
//! - PLAYER_PED_ID 0x04504480, GET_ENTITY_COORDS 0x03C09D00 (entity, BOOL 1) -> Vector3.
//! - _SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED 0x03CD7190 (entity, Vector3, f32 heading em RADIANOS, 1, 1, -1.0):
//!   mesma chamada do carro.rs (game.rs: "heading in radians").
//! - FREEZE_ENTITY_POSITION 0x03C08A00 (entity, BOOL). dev.rs: o pedido fica por script; por isso repetimos a cada tick
//!   enquanto ligado e mandamos o "solto" por SOLTA_MS em todos os ticks.
//! NÃO medido no jogo: se o deferred move o ped congelado (por isso: solta, espera 1 tick, e só então leva ao ponto de nascer).

use crate::blip::Nat;
use crate::dev::{FREEZE_ENTITY_POSITION, GET_ENTITY_COORDS, PLAYER_PED_ID, SET_COORDS_HEADING_DEFERRED};

pub const TODAS: [Nat; 4] = [PLAYER_PED_ID, GET_ENTITY_COORDS, SET_COORDS_HEADING_DEFERRED, FREEZE_ENTITY_POSITION];

/// v157b: o cliente só acerta o lugar/rumo com o personagem a até tanto do palco (m). Mais longe, quem leva é o SERVIDOR
/// (`rp:palco:pedir` -> SetEntityCoords, teleporte autorizado): um pulo grande feito só pelo cliente é recusado pelo sync
/// autoritativo do servidor, que acaba mandando o jogador de volta ("preso nas correcoes") -- a briga do v157c.
pub const PERTO_M: f32 = 2.0;
/// Confere a distância a cada tanto.
pub const CONFERE_MS: u64 = 400;
/// Depois de soltar, manda o "solto" por tanto tempo (vários scripts).
pub const SOLTA_MS: u64 = 3_000;

/// Um lugar com direção (graus, como o config e o `/coords`: anti-horário a partir do +x do mapa, o mesmo da memória do
/// personagem, `game::read_heading_deg`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ponto {
    pub pos: [f32; 3],
    pub heading: f32,
}

/// Confere o que veio do Lua: números finitos, longe da origem do mapa (posição que ninguém escolheu).
pub fn ponto(x: f64, y: f64, z: f64, h: f64) -> Option<Ponto> {
    let p = [x as f32, y as f32, z as f32];
    let ok = p.iter().all(|v| v.is_finite() && v.abs() < 100_000.0) && (p[0].abs() > 1.0 || p[1].abs() > 1.0) && h.is_finite();
    ok.then(|| Ponto { pos: p, heading: (h as f32).rem_euclid(360.0) })
}

/// v156b: a nativa de pôr o personagem recebe o rumo no jeito do jogo (radianos; game.rs: 0 = +y, como no GTA V), e o
/// `/coords` dá o da memória (0 = +x). NÃO medido qual diferença é a certa: tenta nesta ordem e confere lendo a memória
/// depois de pôr (fica a primeira que bate a menos de HEADING_TOL graus).
pub const OFFSETS: [f32; 4] = [-90.0, 90.0, 0.0, 180.0];
pub const HEADING_TOL: f32 = 20.0;
/// Depois de pôr, espera tanto antes de conferir o rumo na memória.
pub const CONFERE_HEADING_MS: u64 = 700;

/// Diferença entre dois rumos em graus (-180..180).
pub fn dif_angulo(a: f32, b: f32) -> f32 {
    (a - b + 180.0).rem_euclid(360.0) - 180.0
}

/// O que o tick faz agora.
#[derive(Clone, Debug, PartialEq)]
pub enum Passo {
    Nada,
    /// congela (e leva ao ponto se `levar`, com o rumo da NATIVA em graus)
    Segura { levar: Option<(Ponto, f32)> },
    /// manda o "solto" (e leva ao ponto, uma vez)
    Solta { levar: Option<(Ponto, f32)> },
}

/// A máquina do palco, sem o jogo (testável).
#[derive(Debug, Default)]
pub struct Palco {
    alvo: Option<Ponto>,
    conferido: u64,
    levado: bool,
    soltando: Option<(u64, Option<Ponto>, u8)>,
    /// índice em OFFSETS em uso; `calibrado` = conferido na memória
    tentativa: usize,
    calibrado: bool,
    conferir_rumo: Option<u64>,
    /// linhas para o log
    pub notas: Vec<String>,
}

impl Palco {
    pub fn por(&mut self, p: Ponto) {
        if self.alvo != Some(p) {
            self.levado = false;
        }
        if let Ok(mut a) = ALVO.lock() {
            *a = Some(p.pos);
        }
        self.alvo = Some(p);
        self.soltando = None;
    }

    pub fn soltar(&mut self, destino: Option<Ponto>, agora: u64) {
        if let Ok(mut a) = ALVO.lock() {
            *a = None;
        }
        if self.alvo.take().is_some() || destino.is_some() {
            self.soltando = Some((agora, destino, 0));
        }
    }

    pub fn ativo(&self) -> bool {
        self.alvo.is_some()
    }

    /// Rumo da nativa (graus) para o rumo do config/memória `h`.
    pub fn rumo_nativa(&self, h: f32) -> f32 {
        (h + OFFSETS[self.tentativa.min(OFFSETS.len() - 1)]).rem_euclid(360.0)
    }

    /// `pos`: onde o personagem está; `rumo`: o rumo lido na memória (None = não lido). Devolve o que mandar ao jogo.
    pub fn passo(&mut self, agora: u64, pos: Option<[f32; 3]>, rumo: Option<f32>) -> Passo {
        if let Some(a) = self.alvo {
            let mut levar = None;
            let perto = pos.is_some_and(|p| ((p[0] - a.pos[0]).powi(2) + (p[1] - a.pos[1]).powi(2) + (p[2] - a.pos[2]).powi(2)).sqrt() <= PERTO_M);
            if !self.levado && perto && agora >= self.conferido {
                // já está no palco (o servidor levou): acerta o rumo, uma vez (e de novo só para conferir a conversão)
                levar = Some(a);
                self.levado = true;
                self.conferido = agora + CONFERE_MS;
                if !self.calibrado {
                    self.conferir_rumo = Some(agora + CONFERE_HEADING_MS);
                }
            }
            if let (Some(t), Some(r)) = (self.conferir_rumo, rumo) {
                if agora >= t {
                    self.conferir_rumo = None;
                    let d = dif_angulo(r, a.heading);
                    if d.abs() <= HEADING_TOL {
                        self.calibrado = true;
                        self.notas.push(format!("palco: rumo conferido na memoria: {r:.1} (pedido {:.1}); nativa = config {:+.0} graus", a.heading, OFFSETS[self.tentativa]));
                    } else if self.tentativa + 1 < OFFSETS.len() {
                        self.notas.push(format!("palco: rumo na memoria {r:.1}, pedido {:.1} (diferenca {d:.0}); tentando config {:+.0} graus", a.heading, OFFSETS[self.tentativa + 1]));
                        self.tentativa += 1;
                        self.levado = false;
                    } else {
                        self.notas.push(format!("palco: rumo nao bateu com nenhuma conversao (memoria {r:.1}, pedido {:.1}); fica a ultima", a.heading));
                        self.calibrado = true;
                    }
                }
            }
            return Passo::Segura { levar: levar.map(|p| (p, self.rumo_nativa(p.heading))) };
        }
        if let Some((desde, destino, n)) = self.soltando {
            if agora >= desde + SOLTA_MS {
                self.soltando = None;
                return Passo::Nada;
            }
            // 1º tick: só solta; 2º: leva ao destino (uma vez)
            let levar = if n == 1 { destino.map(|p| (p, self.rumo_nativa(p.heading))) } else { None };
            self.soltando = Some((desde, destino, n.saturating_add(1)));
            return Passo::Solta { levar };
        }
        Passo::Nada
    }
}

/// v156b: hora do dia no palco (a tela de personagem tem que estar clara mesmo de noite): segura entre 12h e 14h, e ao
/// soltar devolve a hora de antes. Com o `clima` ligado, ele não corrige a hora enquanto o palco está ativo (`ATIVO`).
pub const HORA_PALCO: (u64, u64) = (13, 0);
pub const CONFERE_HORA_MS: u64 = 1000;
pub static ATIVO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// v157b: o ponto do palco enquanto ele está ativo (win.rs: teleporte do servidor para longe dele espera o palco soltar;
/// o nascer padrão e a segurada do chão não agem).
pub static ALVO: std::sync::Mutex<Option<[f32; 3]>> = std::sync::Mutex::new(None);

/// v157b: um teleporte do servidor para `to` pode ser feito agora? Com o palco ativo, só se for para o próprio palco (perto).
pub fn teleporte_liberado(to: [f32; 3]) -> bool {
    match ALVO.lock().ok().and_then(|a| *a) {
        Some(a) => ((to[0] - a[0]).powi(2) + (to[1] - a[1]).powi(2) + (to[2] - a[2]).powi(2)).sqrt() <= 10.0,
        None => true,
    }
}

/// v157b: palco ativo (o mesmo que `ALVO` com ponto).
pub fn ativo_agora() -> bool {
    ALVO.lock().ok().is_some_and(|a| a.is_some())
}

/// Precisa mexer na hora? (hora, minuto do jogo) fora de 12:00..14:00.
pub fn hora_fora(h: i32, m: i32) -> bool {
    (0..24).contains(&h) && (0..60).contains(&m) && !(12..14).contains(&h)
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::clima::{GET_CLOCK_HOURS, GET_CLOCK_MINUTES, SET_CLOCK_TIME};
    use crate::hook;
    use crate::win::SelfMem;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    static PRONTO: AtomicBool = AtomicBool::new(false);
    static RELOGIO: AtomicBool = AtomicBool::new(false);
    /// (palco, começo, última conferência da hora, hora de antes (h, m))
    static ESTADO: Mutex<Option<(Palco, Instant, u64, Option<(u64, u64)>)>> = Mutex::new(None);
    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

    pub fn iniciar(mem: &dyn crate::mem::Mem, base: u64) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        if let Some(n) = TODAS.iter().find(|n| !crate::cru::conferir_hash(mem, base, n.rva, n.hash)) {
            return vec![format!("palco: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome)];
        }
        PRONTO.store(true, Ordering::Release);
        let relogio = [SET_CLOCK_TIME, GET_CLOCK_HOURS, GET_CLOCK_MINUTES].iter().all(|n| crate::cru::conferir_hash(mem, base, n.rva, n.hash));
        RELOGIO.store(relogio, Ordering::Release);
        vec![format!(
            "palco: nativas conferidas; SixmStage/SixmStageRelease ligados; hora clara no palco {}",
            if relogio { "LIGADA (SET_CLOCK_TIME, a mesma do clima.rs)" } else { "DESLIGADA (relogio nao conferido)" }
        )]
    }

    fn com<R>(f: impl FnOnce(&mut Palco, u64) -> R) -> Option<R> {
        let mut g = ESTADO.lock().ok()?;
        let (p, t0, _, _) = g.get_or_insert_with(|| (Palco::default(), Instant::now(), 0, None));
        let agora = t0.elapsed().as_millis() as u64;
        Some(f(p, agora))
    }

    fn log(s: String) {
        if let Ok(mut l) = LOG.try_lock() {
            if l.len() < 32 {
                l.push(s);
            }
        }
    }

    pub fn por(p: Ponto) -> bool {
        if !PRONTO.load(Ordering::Acquire) {
            return false;
        }
        log(format!("palco: personagem no palco ({:.2}, {:.2}, {:.2}) heading {:.1}", p.pos[0], p.pos[1], p.pos[2], p.heading));
        ATIVO.store(true, Ordering::Release);
        com(|s, _| s.por(p)).is_some()
    }

    pub fn soltar(destino: Option<Ponto>) -> bool {
        if !PRONTO.load(Ordering::Acquire) {
            return false;
        }
        log(format!("palco: solto{}", destino.map_or(String::new(), |d| format!("; levando para ({:.1}, {:.1}, {:.1})", d.pos[0], d.pos[1], d.pos[2]))));
        com(|s, a| s.soltar(destino, a)).is_some()
    }

    pub fn ativo() -> bool {
        ATIVO.load(Ordering::Acquire)
    }

    pub fn drenar() -> Vec<String> {
        LOG.try_lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default()
    }

    pub fn script_tick(base: u64) {
        if !PRONTO.load(Ordering::Acquire) {
            return;
        }
        // SAFETY (todas): hashes conferidos em `iniciar`; células do dev.rs/clima.rs (medidas no arquivo); tick de script.
        let c = |rva: u32, cel: &[u64]| unsafe { hook::call_native(base, rva, cel) };
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some((palco, t0, ultima_hora, antes)) = g.as_mut() else { return };
        let agora = t0.elapsed().as_millis() as u64;
        if !palco.ativo() && palco.passo(agora, None, None) == Passo::Nada {
            ATIVO.store(false, Ordering::Release);
            return;
        }
        let me = c(PLAYER_PED_ID.rva, &[]);
        if me[0] == 0 && me[1] == 0 {
            return;
        }
        let pos = {
            let r = c(GET_ENTITY_COORDS.rva, &[me[0], me[1], 1]);
            let v = crate::camera::vetor(r[0], r[1]);
            v.iter().all(|x| x.is_finite()).then_some(v)
        };
        let rumo = crate::game::local_ped(&SelfMem, base).and_then(|p| crate::game::read_heading_deg(&SelfMem, base, &p));
        let levar = |(p, rumo_nativa): (Ponto, f32)| {
            let v = crate::camera::celulas(p.pos);
            c(SET_COORDS_HEADING_DEFERRED.rva, &[me[0], me[1], v[0], v[1], rumo_nativa.to_radians().to_bits() as u64, 1, 1, (-1.0f32).to_bits() as u64]);
        };
        let ativo = palco.ativo();
        match palco.passo(agora, pos, rumo) {
            Passo::Nada => {}
            Passo::Segura { levar: l } => {
                if let Some(x) = l {
                    // solto um instante para o deferred mover (NÃO medido se move congelado)
                    c(FREEZE_ENTITY_POSITION.rva, &[me[0], me[1], 0]);
                    levar(x);
                    log(format!(
                        "palco: levado ao palco (rumo da nativa {:.1} graus; estava em {})",
                        x.1,
                        pos.map_or("?".into(), |v| format!("{:.1}, {:.1}, {:.1}", v[0], v[1], v[2]))
                    ));
                }
                c(FREEZE_ENTITY_POSITION.rva, &[me[0], me[1], 1]);
            }
            Passo::Solta { levar: l } => {
                c(FREEZE_ENTITY_POSITION.rva, &[me[0], me[1], 0]);
                if let Some(x) = l {
                    levar(x);
                }
            }
        }
        for n in palco.notas.drain(..) {
            log(n);
        }
        // hora clara no palco; ao soltar, a hora de antes volta (uma vez)
        if RELOGIO.load(Ordering::Acquire) {
            if ativo && agora >= *ultima_hora + CONFERE_HORA_MS {
                *ultima_hora = agora;
                let h = c(GET_CLOCK_HOURS.rva, &[])[0] as u32 as i32;
                let m = c(GET_CLOCK_MINUTES.rva, &[])[0] as u32 as i32;
                if hora_fora(h, m) {
                    if antes.is_none() {
                        *antes = Some((h as u64, m as u64));
                    }
                    c(SET_CLOCK_TIME.rva, &[HORA_PALCO.0, HORA_PALCO.1, 0, 0]);
                    log(format!("palco: hora do jogo {h:02}:{m:02} -> {:02}:{:02} (tela de personagem clara)", HORA_PALCO.0, HORA_PALCO.1));
                }
            } else if !ativo {
                if let Some((h, m)) = antes.take() {
                    c(SET_CLOCK_TIME.rva, &[h, m, 0, 0]);
                    log(format!("palco: hora devolvida {h:02}:{m:02}"));
                }
            }
        }
        if !palco.ativo() {
            ATIVO.store(false, Ordering::Release);
        }
    }
}

#[cfg(windows)]
pub fn por(p: Ponto) -> bool {
    vivo::por(p)
}
#[cfg(not(windows))]
pub fn por(_: Ponto) -> bool {
    false
}
#[cfg(windows)]
pub fn soltar(d: Option<Ponto>) -> bool {
    vivo::soltar(d)
}
#[cfg(not(windows))]
pub fn soltar(_: Option<Ponto>) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pontos_validos() {
        assert!(ponto(-59.3, -1873.9, 5.0, 90.0).is_some());
        assert_eq!(ponto(10.0, 10.0, 0.0, -90.0).unwrap().heading, 270.0);
        assert!(ponto(0.0, 0.0, 5.0, 0.0).is_none(), "origem do mapa = ninguém escolheu");
        assert!(ponto(f64::NAN, 1.0, 1.0, 0.0).is_none());
        assert!(ponto(1e9, 10.0, 1.0, 0.0).is_none());
    }

    #[test]
    fn segura_so_acerta_perto_e_solta() {
        // v157b: o cliente nunca puxa o personagem de longe (o servidor leva); perto do palco acerta o rumo uma vez
        let a = ponto(100.0, 200.0, 30.0, 45.0).unwrap();
        let mut p = Palco::default();
        assert_eq!(p.passo(0, None, None), Passo::Nada);
        p.por(a);
        assert!(!teleporte_liberado([-1038.3, -1370.8, 3.4]), "com palco: teleporte para longe espera");
        assert!(teleporte_liberado([100.5, 200.0, 30.0]), "para o palco: pode");
        assert_eq!(p.passo(10, Some([-1038.3, -1370.8, 3.4]), None), Passo::Segura { levar: None }, "longe: não puxa (o servidor leva)");
        assert_eq!(p.passo(20, None, None), Passo::Segura { levar: None }, "sem posição: não puxa");
        assert_eq!(p.passo(30, Some([100.4, 200.3, 30.0]), None), Passo::Segura { levar: Some((a, 315.0)) }, "perto: acerta o rumo (45 - 90)");
        assert_eq!(p.passo(40, Some([100.0, 200.0, 30.0]), None), Passo::Segura { levar: None }, "uma vez só");
        // rumo conferido na memória: bate -> calibrado
        p.passo(30 + CONFERE_HEADING_MS, Some([100.0, 200.0, 30.0]), Some(47.0));
        assert!(p.notas.iter().any(|n| n.contains("conferido")));
        for t in (1000..20_000).step_by(100) {
            assert_eq!(p.passo(t, Some([150.0, 200.0, 30.0]), None), Passo::Segura { levar: None }, "nunca re-teleporta a cada 0,4 s");
        }
        let nascer = ponto(-59.35, -1873.96, 5.0, 90.0).unwrap();
        p.soltar(Some(nascer), 50_000);
        assert!(!p.ativo() && teleporte_liberado([-1038.3, -1370.8, 3.4]), "solto: teleportes liberados");
        assert_eq!(p.passo(50_001, None, None), Passo::Solta { levar: None }, "primeiro só solta");
        assert_eq!(p.passo(50_002, None, None), Passo::Solta { levar: Some((nascer, 0.0)) }, "depois leva ao ponto de nascer");
        assert_eq!(p.passo(50_003, None, None), Passo::Solta { levar: None });
        assert_eq!(p.passo(50_000 + SOLTA_MS, None, None), Passo::Nada);
        // soltar sem palco nem destino: nada
        let mut q = Palco::default();
        q.soltar(None, 0);
        assert_eq!(q.passo(1, None, None), Passo::Nada);
        // rumo errado na memória: tenta a próxima conversão (+90) e acerta de novo (perto)
        let mut r = Palco::default();
        let b = ponto(-1160.30, -2002.82, 6.88, 45.0).unwrap();
        r.por(b);
        assert!(matches!(r.passo(0, Some(b.pos), None), Passo::Segura { levar: Some((_, h)) } if (h - 315.0).abs() < 0.01));
        r.passo(CONFERE_HEADING_MS, Some(b.pos), Some(225.0));
        assert!(matches!(r.passo(CONFERE_HEADING_MS + CONFERE_MS, Some(b.pos), None), Passo::Segura { levar: Some((_, h)) } if (h - 135.0).abs() < 0.01));
        r.soltar(None, 99_000);
        assert_eq!(dif_angulo(350.0, 10.0), -20.0);
        assert!(hora_fora(22, 0) && hora_fora(3, 30) && !hora_fora(12, 0) && !hora_fora(13, 59) && !hora_fora(99, 0));
    }

    #[test]
    fn natives_do_dev() {
        assert_eq!(SET_COORDS_HEADING_DEFERRED.rva, crate::game::native::SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED);
        assert!(TODAS.iter().all(|n| n.rva != 0x022D_3120), "nunca PLAYER_ID");
    }
}
