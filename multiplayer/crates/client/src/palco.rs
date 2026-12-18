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

/// Longe do palco mais que isto (m): leva de volta (a troca Jason/Lucia pode pôr o corpo novo em outro lugar).
pub const LONGE_M: f32 = 0.75;
/// Confere a distância a cada tanto.
pub const CONFERE_MS: u64 = 400;
/// Depois de soltar, manda o "solto" por tanto tempo (vários scripts).
pub const SOLTA_MS: u64 = 3_000;

/// Um lugar com direção (graus, como o config).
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

/// O que o tick faz agora.
#[derive(Clone, Debug, PartialEq)]
pub enum Passo {
    Nada,
    /// congela (e leva ao ponto se `levar`)
    Segura { levar: Option<Ponto> },
    /// manda o "solto" (e leva ao ponto, uma vez)
    Solta { levar: Option<Ponto> },
}

/// A máquina do palco, sem o jogo (testável).
#[derive(Debug, Default)]
pub struct Palco {
    alvo: Option<Ponto>,
    conferido: u64,
    levado: bool,
    soltando: Option<(u64, Option<Ponto>, u8)>,
}

impl Palco {
    pub fn por(&mut self, p: Ponto) {
        if self.alvo != Some(p) {
            self.levado = false;
        }
        self.alvo = Some(p);
        self.soltando = None;
    }

    pub fn soltar(&mut self, destino: Option<Ponto>, agora: u64) {
        if self.alvo.take().is_some() || destino.is_some() {
            self.soltando = Some((agora, destino, 0));
        }
    }

    pub fn ativo(&self) -> bool {
        self.alvo.is_some()
    }

    /// `pos`: onde o personagem está (None = não lido). Devolve o que mandar ao jogo.
    pub fn passo(&mut self, agora: u64, pos: Option<[f32; 3]>) -> Passo {
        if let Some(a) = self.alvo {
            let mut levar = None;
            if !self.levado {
                levar = Some(a);
                self.levado = true;
                self.conferido = agora;
            } else if agora >= self.conferido + CONFERE_MS {
                self.conferido = agora;
                if let Some(p) = pos {
                    let d = ((p[0] - a.pos[0]).powi(2) + (p[1] - a.pos[1]).powi(2) + (p[2] - a.pos[2]).powi(2)).sqrt();
                    if d > LONGE_M {
                        levar = Some(a);
                    }
                }
            }
            return Passo::Segura { levar };
        }
        if let Some((desde, destino, n)) = self.soltando {
            if agora >= desde + SOLTA_MS {
                self.soltando = None;
                return Passo::Nada;
            }
            // 1º tick: só solta; 2º: leva ao destino (uma vez)
            let levar = if n == 1 { destino } else { None };
            self.soltando = Some((desde, destino, n.saturating_add(1)));
            return Passo::Solta { levar };
        }
        Passo::Nada
    }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    static PRONTO: AtomicBool = AtomicBool::new(false);
    static ESTADO: Mutex<Option<(Palco, Instant)>> = Mutex::new(None);
    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

    pub fn iniciar(mem: &dyn crate::mem::Mem, base: u64) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        if let Some(n) = TODAS.iter().find(|n| !crate::cru::conferir_hash(mem, base, n.rva, n.hash)) {
            return vec![format!("palco: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome)];
        }
        PRONTO.store(true, Ordering::Release);
        vec!["palco: nativas conferidas; SixmStage/SixmStageRelease ligados".into()]
    }

    fn com<R>(f: impl FnOnce(&mut Palco, u64) -> R) -> Option<R> {
        let mut g = ESTADO.lock().ok()?;
        let (p, t0) = g.get_or_insert_with(|| (Palco::default(), Instant::now()));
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
        log(format!("palco: personagem no palco ({:.2}, {:.2}, {:.2}) heading {:.0}", p.pos[0], p.pos[1], p.pos[2], p.heading));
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
        ESTADO.try_lock().ok().and_then(|g| g.as_ref().map(|(p, _)| p.ativo())).unwrap_or(false)
    }

    pub fn drenar() -> Vec<String> {
        LOG.try_lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default()
    }

    pub fn script_tick(base: u64) {
        if !PRONTO.load(Ordering::Acquire) {
            return;
        }
        // SAFETY (todas): hashes conferidos em `iniciar`; células do dev.rs (medidas no arquivo); tick de script.
        let c = |n: Nat, cel: &[u64]| unsafe { hook::call_native(base, n.rva, cel) };
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some((palco, t0)) = g.as_mut() else { return };
        if !palco.ativo() && palco.passo(t0.elapsed().as_millis() as u64, None) == Passo::Nada {
            return;
        }
        let me = c(PLAYER_PED_ID, &[]);
        if me[0] == 0 && me[1] == 0 {
            return;
        }
        let pos = {
            let r = c(GET_ENTITY_COORDS, &[me[0], me[1], 1]);
            let v = crate::camera::vetor(r[0], r[1]);
            v.iter().all(|x| x.is_finite()).then_some(v)
        };
        let levar = |p: Ponto| {
            let v = crate::camera::celulas(p.pos);
            c(SET_COORDS_HEADING_DEFERRED, &[me[0], me[1], v[0], v[1], p.heading.to_radians().to_bits() as u64, 1, 1, (-1.0f32).to_bits() as u64]);
        };
        match palco.passo(t0.elapsed().as_millis() as u64, pos) {
            Passo::Nada => {}
            Passo::Segura { levar: l } => {
                if let Some(p) = l {
                    // solto um instante para o deferred mover (NÃO medido se move congelado)
                    c(FREEZE_ENTITY_POSITION, &[me[0], me[1], 0]);
                    levar(p);
                    if let Some(v) = pos {
                        log(format!("palco: levado ao palco (estava em {:.1}, {:.1}, {:.1})", v[0], v[1], v[2]));
                    }
                }
                c(FREEZE_ENTITY_POSITION, &[me[0], me[1], 1]);
            }
            Passo::Solta { levar: l } => {
                c(FREEZE_ENTITY_POSITION, &[me[0], me[1], 0]);
                if let Some(p) = l {
                    levar(p);
                }
            }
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
    fn segura_leva_de_volta_e_solta() {
        let a = ponto(100.0, 200.0, 30.0, 45.0).unwrap();
        let mut p = Palco::default();
        assert_eq!(p.passo(0, None), Passo::Nada);
        p.por(a);
        assert_eq!(p.passo(10, Some([0.0; 3])), Passo::Segura { levar: Some(a) }, "primeiro tick leva");
        assert_eq!(p.passo(20, Some([0.0; 3])), Passo::Segura { levar: None }, "só congela até a próxima conferência");
        assert_eq!(p.passo(10 + CONFERE_MS, Some([100.2, 200.0, 30.0])), Passo::Segura { levar: None }, "perto: fica");
        assert_eq!(p.passo(10 + 2 * CONFERE_MS, Some([150.0, 200.0, 30.0])), Passo::Segura { levar: Some(a) }, "a troca de corpo tirou do lugar");
        let nascer = ponto(-59.35, -1873.96, 5.0, 0.0).unwrap();
        p.soltar(Some(nascer), 5000);
        assert!(!p.ativo());
        assert_eq!(p.passo(5001, None), Passo::Solta { levar: None }, "primeiro só solta");
        assert_eq!(p.passo(5002, None), Passo::Solta { levar: Some(nascer) }, "depois leva ao ponto de nascer");
        assert_eq!(p.passo(5003, None), Passo::Solta { levar: None });
        assert_eq!(p.passo(5000 + SOLTA_MS, None), Passo::Nada);
        // soltar sem palco nem destino: nada
        let mut q = Palco::default();
        q.soltar(None, 0);
        assert_eq!(q.passo(1, None), Passo::Nada);
    }

    #[test]
    fn natives_do_dev() {
        assert_eq!(SET_COORDS_HEADING_DEFERRED.rva, crate::game::native::SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED);
        assert!(TODAS.iter().all(|n| n.rva != 0x022D_3120), "nunca PLAYER_ID");
    }
}
