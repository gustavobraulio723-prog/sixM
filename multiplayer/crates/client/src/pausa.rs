//! `menu_sem_pausa`: o menu de pausa (ESC/mapa) sem parar o mundo, como no GTA Online. Desligado por padrão.
//!
//! Medido NO ARQUIVO (objdump/capstone, exe SHA-256 e95020b2...8993), não visto no jogo:
//! - Atualização dos relógios por quadro: função 0x022264D0 (chamada de 0x008126C6, 0x021B7982, 0x021B7A02,
//!   0x0224694A, 0x02257815). Ela conta os "pausadores" registrados (pool em 0x074462A0, registro 0x022269B0
//!   com cl = classe 1|2) em u32 0x074462F0 (classe 1) e 0x074462F4 (classe 2). Só na TRANSIÇÃO de contagem
//!   (0 -> >0 ou >0 -> 0) ela liga/desliga o bit 1/2 do byte 0x07446278 (0x02226990 `or`, 0x022269A0 `and not`).
//! - "Jogo pausado?" 0x04F7B6A0 = `cmp byte [0x07446278], 0; setne al` (chamada em ~450 lugares).
//! - 0x022265C3: byte 0x0ABBE2E1 = byte 0x07446279 todo quadro. 0x07446279 = 1 em 0x02226A70 e 0 em 0x02226A80,
//!   os dois chamados só de 0x00878890 (parece perda de foco da janela / app suspenso, não o menu).
//! - 0x022265D7..0x022265FF: byte 0x0ABBE2E0 = pedido de SET_GAME_PAUSED (0x03E906E0 -> 0x03E96360 -> 0x02226A50
//!   pausa / 0x02226A60 volta; pedidos nos bytes 0x0744627A / 0x0744627B). Só muda quando chega um pedido.
//!   0x02361970 também pede pausa (jmp 0x02226A50) e registra um pausador classe 1.
//! - 0x02226710: os relógios do jogo andam se `(0x0ABBE2E0 == 0 && 0x07446278 == 0 && 0x0ABBE2E1 == 0) || bl`,
//!   com bl = (1.0 > vaga 1 do tempo 0x06DD88F4) && trava 0x098F8278 (0x02226615..0x02226631; com bl a vaga 1
//!   volta a 1.0 no mesmo quadro). O código de 0x028BB4A0 usa esse caminho (trava = 1 + pausador classe 1).
//! - VISE (world-time-density, visto no jogo deles): no menu do ESC o GET_FRAME_COUNT para e as nativas de script
//!   continuam chegando. NÃO medido por nós: se o nosso gancho de scripts roda com o menu aberto (o log diz).
//!
//! Níveis (`menu_sem_pausa = 0..3`, relido no `N reload`):
//! 1 = só log: os bytes acima, contagens, relógio do jogo (u32 0x0ABBEF40) e quantos ticks do nosso gancho
//!     rodaram durante a pausa.
//! 2 = também zera 0x07446278 e 0x0ABBE2E0 enquanto estiverem ligados (os dois só mudam de novo na próxima
//!     transição/pedido, então zerar uma vez segura).
//! 3 = também o caminho da trava: enquanto houver pausador, trava 0x098F8278 = 1 e vaga 1 = 0.5 (o jogo devolve
//!     1.0 no mesmo quadro); ao fechar devolve a trava ao valor achado. Escrito também a cada tick do gancho.
//! `menu_sem_pausa_foco = 1`: zera 0x07446279 (o jogo não para quando a janela perde o foco).

use crate::mem::Mem;

pub const PEDIDO: u32 = 0x0744_6278;
pub const FOCO: u32 = 0x0744_6279;
pub const SCRIPT_PAUSA: u32 = 0x0ABB_E2E0;
pub const FOCO_EFETIVO: u32 = 0x0ABB_E2E1;
pub const CONT1: u32 = 0x0744_62F0;
pub const CONT2: u32 = 0x0744_62F4;
pub const RELOGIO: u32 = 0x0ABB_EF40;
pub const TRAVA: u32 = 0x098F_8278;
pub const VAGA1: u32 = 0x06DD_88F4;

/// Bytes do arquivo conferidos na imagem viva antes de qualquer escrita (rva, bytes).
pub const CODIGO: [(u32, &str); 6] = [
    (0x04F7_B6A0, "803dd1ab4c02000f95c0c3"),
    (0x0222_65C3, "8a05b0fc21053805127d9908740688050a7d9908"),
    (0x0222_6571, "833d78fd210500"),
    (0x0222_6592, "833d5bfd210500"),
    (0x0222_6615, "8b0595129508c5f82ef00f97c3221d501c6d0780fb01"),
    (0x0222_6710, "408a3dc97b99084084ff7509e87f4fd50284c0740431c0eb088a05b27b9908340108d83c010f85950000"),
];

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

/// Confere o código do jogo. `Err` diz o primeiro trecho diferente.
pub fn conferir(mem: &dyn Mem, base: u64) -> Result<(), String> {
    for (rva, h) in CODIGO {
        let want = hex(h);
        match mem.bytes(base + rva as u64, want.len()) {
            Some(got) if got == want => {}
            _ => return Err(format!("codigo em {rva:#010x} nao bate")),
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Config {
    pub nivel: u8,
    pub foco: bool,
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) {
        match k {
            "menu_sem_pausa" => {
                if let Ok(n) = v.parse::<u8>() {
                    self.nivel = n.min(3);
                }
            }
            "menu_sem_pausa_foco" => self.foco = v == "1",
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Leitura {
    pub pedido: u8,
    pub foco: u8,
    pub script: u8,
    pub foco_efetivo: u8,
    pub cont1: u32,
    pub cont2: u32,
    pub relogio: u32,
    pub trava: u8,
}

pub fn ler(mem: &dyn Mem, base: u64) -> Option<Leitura> {
    let b = |r: u32| mem.u8(base + r as u64);
    let d = |r: u32| mem.u32(base + r as u64);
    Some(Leitura {
        pedido: b(PEDIDO)?,
        foco: b(FOCO)?,
        script: b(SCRIPT_PAUSA)?,
        foco_efetivo: b(FOCO_EFETIVO)?,
        cont1: d(CONT1)?,
        cont2: d(CONT2)?,
        relogio: d(RELOGIO)?,
        trava: b(TRAVA)?,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Acao {
    Byte(u32, u8),
    F32(u32, f32),
}

#[derive(Default)]
pub struct Plano {
    pub cfg: Config,
    ultimo: Option<(u8, u8, u8, u8, bool, bool)>,
    /// Episódio de pausa: (início ms, relógio do jogo, ticks do gancho, zerou?).
    episodio: Option<(u64, u32, u64, bool)>,
    trava_achada: Option<u8>,
}

impl Plano {
    pub fn new(cfg: Config) -> Plano {
        Plano { cfg, ..Default::default() }
    }

    /// Há pausador (menu) agora? Usado pelo gancho no nível 3.
    pub fn travando(&self) -> bool {
        self.trava_achada.is_some()
    }

    pub fn passo(&mut self, l: &Leitura, ticks: u64, agora_ms: u64, log: &mut Vec<String>) -> Vec<Acao> {
        let mut acoes = Vec::new();
        if self.cfg.nivel == 0 && !self.cfg.foco {
            return acoes;
        }
        let pausadores = l.cont1 > 0 || l.cont2 > 0;
        let chave = (l.pedido, l.foco, l.script, l.foco_efetivo, l.cont1 > 0, l.cont2 > 0);
        if self.ultimo != Some(chave) {
            log.push(format!(
                "pausa: bits {:#04x} foco {} SET_GAME_PAUSED {} foco_efetivo {} pausadores {}/{} relogio {}",
                l.pedido, l.foco, l.script, l.foco_efetivo, l.cont1, l.cont2, l.relogio
            ));
            self.ultimo = Some(chave);
        }
        let pausado = pausadores || l.pedido != 0 || l.script != 0 || l.foco_efetivo != 0;
        match (&mut self.episodio, pausado) {
            (None, true) => self.episodio = Some((agora_ms, l.relogio, ticks, false)),
            (Some((ini, rel, tk, zerou)), false) => {
                log.push(format!(
                    "pausa: fim ({} ms reais; relogio do jogo andou {} ms; nosso gancho rodou {} ticks; {})",
                    agora_ms.saturating_sub(*ini),
                    l.relogio.wrapping_sub(*rel),
                    ticks.saturating_sub(*tk),
                    if *zerou { "6M mexeu" } else { "6M nao mexeu" }
                ));
                self.episodio = None;
            }
            _ => {}
        }
        let mut mexeu = Vec::new();
        if self.cfg.nivel >= 2 {
            if l.pedido != 0 {
                acoes.push(Acao::Byte(PEDIDO, 0));
                mexeu.push("bits");
            }
            if l.script != 0 {
                acoes.push(Acao::Byte(SCRIPT_PAUSA, 0));
                mexeu.push("SET_GAME_PAUSED");
            }
        }
        if self.cfg.foco && l.foco != 0 {
            acoes.push(Acao::Byte(FOCO, 0));
            mexeu.push("foco");
        }
        if self.cfg.nivel >= 3 {
            if pausadores {
                if self.trava_achada.is_none() {
                    self.trava_achada = Some(l.trava);
                    mexeu.push("trava");
                }
                acoes.push(Acao::Byte(TRAVA, 1));
                acoes.push(Acao::F32(VAGA1, 0.5));
            } else if let Some(t) = self.trava_achada.take() {
                acoes.push(Acao::Byte(TRAVA, t));
                acoes.push(Acao::F32(VAGA1, 1.0));
                log.push(format!("pausa: trava devolvida ({t})"));
            }
        }
        if !mexeu.is_empty() {
            if let Some(e) = self.episodio.as_mut() {
                if !e.3 {
                    log.push(format!("pausa: 6M zerou {} (menu_sem_pausa {})", mexeu.join(" + "), self.cfg.nivel));
                }
                e.3 = true;
            }
        }
        acoes
    }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    static TRAVAR: AtomicBool = AtomicBool::new(false);
    static BASE: AtomicU64 = AtomicU64::new(0);

    pub fn aplicar(base: u64, acoes: &[Acao], travar: bool) {
        BASE.store(base, Ordering::Relaxed);
        TRAVAR.store(travar, Ordering::Release);
        for a in acoes {
            // SAFETY: endereços .data do jogo medidos no arquivo; o código que os usa foi conferido (`conferir`).
            unsafe {
                match *a {
                    Acao::Byte(r, v) => std::ptr::write_volatile((base + r as u64) as *mut u8, v),
                    Acao::F32(r, v) => std::ptr::write_volatile((base + r as u64) as *mut f32, v),
                }
            }
        }
    }

    pub fn desligar() {
        TRAVAR.store(false, Ordering::Release);
    }

    /// Nível 3: a vaga 1 volta a 1.0 todo quadro; o gancho repõe 0.5 enquanto houver pausador.
    pub fn script_tick(base: u64) {
        if TRAVAR.load(Ordering::Acquire) && base != 0 && base == BASE.load(Ordering::Relaxed) {
            // SAFETY: como em `aplicar`.
            unsafe {
                std::ptr::write_volatile((base + TRAVA as u64) as *mut u8, 1);
                std::ptr::write_volatile((base + VAGA1 as u64) as *mut f32, 0.5);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    fn cfg(n: u8) -> Config {
        Config { nivel: n, foco: false }
    }

    #[test]
    fn confere_codigo() {
        let mut m = FakeMem::default();
        for (r, h) in CODIGO {
            m.put(0x1000 + r as u64, hex(h));
        }
        assert!(conferir(&m, 0x1000).is_ok());
        let mut m2 = FakeMem::default();
        m2.put(0x1000 + CODIGO[0].0 as u64, vec![0; 11]);
        assert!(conferir(&m2, 0x1000).is_err());
    }

    #[test]
    fn nivel1_so_loga_e_mede() {
        let mut p = Plano::new(cfg(1));
        let mut log = vec![];
        let jogo = Leitura { relogio: 100, ..Default::default() };
        assert!(p.passo(&jogo, 0, 0, &mut log).is_empty());
        let menu = Leitura { pedido: 1, cont1: 1, relogio: 200, ..Default::default() };
        assert!(p.passo(&menu, 10, 1000, &mut log).is_empty());
        let fim = Leitura { relogio: 200, ..Default::default() };
        p.passo(&fim, 70, 4000, &mut log);
        assert!(log.last().unwrap().contains("3000 ms reais; relogio do jogo andou 0 ms; nosso gancho rodou 60 ticks; 6M nao mexeu"));
    }

    #[test]
    fn nivel2_zera_bits() {
        let mut p = Plano::new(cfg(2));
        let mut log = vec![];
        let menu = Leitura { pedido: 1, script: 1, cont1: 1, ..Default::default() };
        let a = p.passo(&menu, 0, 0, &mut log);
        assert_eq!(a, vec![Acao::Byte(PEDIDO, 0), Acao::Byte(SCRIPT_PAUSA, 0)]);
        assert!(log.iter().any(|l| l.contains("6M zerou bits + SET_GAME_PAUSED")));
    }

    #[test]
    fn nivel3_trava_e_devolve() {
        let mut p = Plano::new(Config { nivel: 3, foco: true });
        let mut log = vec![];
        let menu = Leitura { cont2: 1, trava: 0, foco: 1, ..Default::default() };
        let a = p.passo(&menu, 0, 0, &mut log);
        assert!(a.contains(&Acao::Byte(TRAVA, 1)) && a.contains(&Acao::F32(VAGA1, 0.5)) && a.contains(&Acao::Byte(FOCO, 0)));
        assert!(p.travando());
        let a = p.passo(&Leitura::default(), 0, 10, &mut log);
        assert_eq!(a, vec![Acao::Byte(TRAVA, 0), Acao::F32(VAGA1, 1.0)]);
        assert!(!p.travando());
    }

    #[test]
    fn config() {
        let mut c = Config::default();
        c.set("menu_sem_pausa", "9");
        c.set("menu_sem_pausa_foco", "1");
        assert_eq!(c, Config { nivel: 3, foco: true });
    }
}
