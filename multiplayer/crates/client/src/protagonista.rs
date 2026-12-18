//! v137: protagonista pelo sexo do personagem do servidor (masculino = Jason, feminino = Lucia). NUNCA rodou no jogo.
//!
//! Fonte (MIT): VISE `docs/re-deep/player-swap-and-mods-1.0.2.1.md` §1 e `scripts/examples/protagonist_switcher.luau`
//! (conferido no arquivo pelo VISE; não diz que foi visto em jogo):
//! - `PLAYER::_GET_PLAYER_CHARACTER_HASH` 0x6BB683FC651CCE47, RVA 0x04500A90: célula 0 = jogador 0 -> u32 persChar.
//! - `PLAYER::_CHANGE_PLAYER_PERSCHAR_ASYNC` 0xA0A1CFBB9A79C349, RVA 0x044FCE20: (persChar, 0, 0, 0, cb 0, scriptResId 0).
//!   scriptResId NUNCA -1 (lê fora da tabela e crasha). Tem que rodar num thread de script de verdade (TLS válido):
//!   por isso só chamamos com `handler_atual() != 0`, igual a câmera. Funciona com o outro protagonista fora do mundo
//!   (o jogo põe na fila e cria o ped antes de trocar).
//! - `g_bPlayerSwitchInProgress` byte em RVA 0x0A9515A0: só pedimos com ele em 0.
//! - persChar: player_jason = 0x072B3FF4, player_lucia = 0xD058819F.
//! A troca leva o jogador para onde o outro protagonista está: guardamos a posição antes e devolvemos depois
//! (SET_ENTITY_COORDS_NO_OFFSET_DEFERRED, já visto funcionando no jogo, ver game.rs).

use crate::hud::Nat;

pub const JASON: u32 = 0x072B_3FF4;
pub const LUCIA: u32 = 0xD058_819F;
pub const TROCA_EM_ANDAMENTO: u32 = 0x0A95_15A0;

pub const GET_PLAYER_CHARACTER_HASH: Nat = Nat { nome: "_GET_PLAYER_CHARACTER_HASH", hash: 0x6BB6_83FC_651C_CE47, rva: 0x0450_0A90 };
pub const CHANGE_PLAYER_PERSCHAR_ASYNC: Nat = Nat { nome: "_CHANGE_PLAYER_PERSCHAR_ASYNC", hash: 0xA0A1_CFBB_9A79_C349, rva: 0x044F_CE20 };
pub const PLAYER_PED_ID: Nat = Nat { nome: "PLAYER_PED_ID", hash: 0x6471_F11F_F69D_8A77, rva: 0x0450_4480 };
pub const GET_ENTITY_COORDS: Nat = Nat { nome: "GET_ENTITY_COORDS", hash: 0x6C66_0BB2_5792_A0F9, rva: 0x03C0_9D00 };
pub const SET_COORDS: u32 = crate::game::native::SET_ENTITY_COORDS_NO_OFFSET_DEFERRED;
pub const TODAS: [Nat; 4] = [GET_PLAYER_CHARACTER_HASH, CHANGE_PLAYER_PERSCHAR_ASYNC, PLAYER_PED_ID, GET_ENTITY_COORDS];

/// "M"/"masculino"/"jason" -> Jason; "F"/"feminino"/"lucia" -> Lucia.
pub fn alvo_de(v: &str) -> Option<u32> {
    match v.trim().to_ascii_lowercase().as_str() {
        "m" | "masculino" | "homem" | "male" | "jason" => Some(JASON),
        "f" | "feminino" | "mulher" | "female" | "lucia" => Some(LUCIA),
        _ => None,
    }
}

pub fn nome(h: u32) -> String {
    match h {
        JASON => "Jason".into(),
        LUCIA => "Lucia".into(),
        0 => "nenhum".into(),
        x => format!("{x:#010x}"),
    }
}

pub trait Jogo {
    fn handler_atual(&mut self) -> u64;
    fn trocando(&mut self) -> bool;
    fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4];
    fn mover(&mut self, ped: [u64; 2], p: [f32; 3]);
}

/// Tempo para a troca acontecer depois do pedido, e quantas vezes pedir.
pub const ESPERA_MS: u64 = 12_000;
pub const PEDIDOS_MAX: u8 = 2;
pub const CONFERE_MS: u64 = 400;

#[derive(Default)]
pub struct Plano {
    alvo: Option<u32>,
    pedidos: u8,
    pedido_em: u64,
    ultimo: u64,
    onde: Option<[f32; 3]>,
    pub log: Vec<String>,
}

impl Plano {
    pub fn pedir(&mut self, alvo: u32) {
        self.alvo = Some(alvo);
        self.pedidos = 0;
        self.onde = None;
    }

    pub fn ocupado(&self) -> bool {
        self.alvo.is_some()
    }

    pub fn tick(&mut self, agora: u64, j: &mut dyn Jogo) {
        let Some(alvo) = self.alvo else { return };
        if agora < self.ultimo + CONFERE_MS {
            return;
        }
        self.ultimo = agora;
        if j.handler_atual() == 0 || j.trocando() {
            return;
        }
        let atual = j.chamar(GET_PLAYER_CHARACTER_HASH, &[0])[0] as u32;
        if atual == alvo {
            if self.pedidos == 0 {
                self.log.push(format!("protagonista: ja e {} (nada a trocar)", nome(alvo)));
            } else {
                let ped = j.chamar(PLAYER_PED_ID, &[]);
                if let (Some(p), true) = (self.onde, ped[0] != 0 || ped[1] != 0) {
                    j.mover([ped[0], ped[1]], p);
                    self.log.push(format!("protagonista: agora e {}; devolvido para ({:.1}, {:.1}, {:.1})", nome(alvo), p[0], p[1], p[2]));
                } else {
                    self.log.push(format!("protagonista: agora e {}", nome(alvo)));
                }
            }
            self.alvo = None;
            return;
        }
        if self.pedidos > 0 && agora < self.pedido_em + ESPERA_MS {
            return; // esperando o jogo trocar
        }
        if self.pedidos >= PEDIDOS_MAX {
            self.log.push(format!("protagonista: o jogo nao trocou para {} depois de {PEDIDOS_MAX} pedidos (segue {})", nome(alvo), nome(atual)));
            self.alvo = None;
            return;
        }
        if self.onde.is_none() {
            let ped = j.chamar(PLAYER_PED_ID, &[]);
            if ped[0] != 0 || ped[1] != 0 {
                let r = j.chamar(GET_ENTITY_COORDS, &[ped[0], ped[1], 1]);
                let p = [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)];
                if p.iter().all(|c| c.is_finite()) && (p[0].abs() > 2.0 || p[1].abs() > 2.0) {
                    self.onde = Some(p);
                }
            }
        }
        let r = j.chamar(CHANGE_PLAYER_PERSCHAR_ASYNC, &[alvo as u64, 0, 0, 0, 0, 0]);
        self.pedidos += 1;
        self.pedido_em = agora;
        self.log.push(format!("protagonista: pedido {} -> {} ({}/{PEDIDOS_MAX}, resposta {:#x})", nome(atual), nome(alvo), self.pedidos, r[0]));
    }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    const LIGAR: bool = false;
    static PRONTO: AtomicBool = AtomicBool::new(false);
    static OCUPADO: AtomicBool = AtomicBool::new(false);
    static ESTADO: Mutex<Option<(Plano, Instant)>> = Mutex::new(None);

    struct Real {
        base: u64,
    }
    impl Jogo for Real {
        fn handler_atual(&mut self) -> u64 {
            // SAFETY: mesmo handler que a câmera usa (bytes de 0x00A54D90 conferidos pelo blip.rs/camera.rs).
            let f: unsafe extern "system" fn() -> u64 = unsafe { std::mem::transmute((self.base + crate::blip::HANDLER_ATUAL as u64) as usize) };
            unsafe { f() }
        }
        fn trocando(&mut self) -> bool {
            // SAFETY: byte global do executável conferido (RVA dentro da imagem).
            unsafe { std::ptr::read_volatile((self.base + TROCA_EM_ANDAMENTO as u64) as *const u8) != 0 }
        }
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            // SAFETY: hashes conferidos por `iniciar`; células como o VISE dá; thread de script de verdade.
            unsafe { hook::call_native(self.base, n.rva, c) }
        }
        fn mover(&mut self, ped: [u64; 2], p: [f32; 3]) {
            let c0 = p[0].to_bits() as u64 | (p[1].to_bits() as u64) << 32;
            let args = [ped[0], ped[1], c0, p[2].to_bits() as u64, 0, 1, 1, (-1.0f32).to_bits() as u64];
            unsafe { hook::call_native(self.base, SET_COORDS, &args) };
        }
    }

    pub fn iniciar(mem: &dyn crate::mem::Mem, base: u64) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        // v138: DESLIGADO. MEDIDO no v137c: o jogo caiu (0xC0000005) logo depois de _CHANGE_PLAYER_PERSCHAR_ASYNC
        // (Lucia -> Jason) chamado do tick do script. Só volta com outro caminho medido.
        if !LIGAR {
            return vec!["protagonista: desligado (o v137c caiu na troca Lucia -> Jason pelo caminho assincrono)".into()];
        }
        if let Some(n) = TODAS.iter().find(|n| !crate::cru::conferir_hash(mem, base, n.rva, n.hash)) {
            return vec![format!("protagonista: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome)];
        }
        if !crate::blip::conferir_handler_atual(mem, base) {
            return vec!["protagonista: PARADO: a funcao do handler do script nao bate".into()];
        }
        if let Ok(mut e) = ESTADO.lock() {
            *e = Some((Plano::default(), Instant::now()));
        }
        PRONTO.store(true, Ordering::Release);
        vec!["protagonista: nativas conferidas; SixmSetProtagonist ligado (masculino = Jason, feminino = Lucia)".into()]
    }

    pub fn pedir(alvo: u32) -> bool {
        if !PRONTO.load(Ordering::Acquire) {
            return false;
        }
        if let Ok(mut e) = ESTADO.lock() {
            if let Some((p, _)) = e.as_mut() {
                p.pedir(alvo);
                OCUPADO.store(true, Ordering::Release);
                return true;
            }
        }
        false
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|(p, _)| std::mem::take(&mut p.log))).unwrap_or_default()
    }

    pub fn script_tick(base: u64) {
        if !OCUPADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some((p, inicio)) = g.as_mut() else { return };
        let agora = inicio.elapsed().as_millis() as u64 + CONFERE_MS;
        p.tick(agora, &mut Real { base });
        OCUPADO.store(p.ocupado(), Ordering::Release);
    }
}

#[cfg(windows)]
pub fn pedir(alvo: u32) -> bool {
    vivo::pedir(alvo)
}
#[cfg(not(windows))]
pub fn pedir(_: u32) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Falso {
        handler: u64,
        atual: u32,
        troca_vira: Option<u32>,
        chamadas: Vec<&'static str>,
        movido: Option<[f32; 3]>,
    }
    impl Jogo for Falso {
        fn handler_atual(&mut self) -> u64 {
            self.handler
        }
        fn trocando(&mut self) -> bool {
            false
        }
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            self.chamadas.push(n.nome);
            match n.nome {
                "_GET_PLAYER_CHARACTER_HASH" => [self.atual as u64, 0, 0, 0],
                "PLAYER_PED_ID" => [7, 8, 0, 0],
                "GET_ENTITY_COORDS" => [(10.0f32.to_bits() as u64) | (20.0f32.to_bits() as u64) << 32, 5.0f32.to_bits() as u64, 0, 0],
                "_CHANGE_PLAYER_PERSCHAR_ASYNC" => {
                    assert_eq!(c, &[JASON as u64, 0, 0, 0, 0, 0], "scriptResId 0, nunca -1");
                    if let Some(v) = self.troca_vira {
                        self.atual = v;
                    }
                    [1, 0, 0, 0]
                }
                _ => [0; 4],
            }
        }
        fn mover(&mut self, _: [u64; 2], p: [f32; 3]) {
            self.movido = Some(p);
        }
    }

    #[test]
    fn troca_para_jason_e_devolve_a_posicao() {
        let mut p = Plano::default();
        let mut j = Falso { handler: 0, atual: LUCIA, troca_vira: Some(JASON), ..Default::default() };
        p.pedir(alvo_de("M").unwrap());
        p.tick(1000, &mut j);
        assert!(j.chamadas.is_empty(), "sem script de verdade nao chama nada");
        j.handler = 5;
        p.tick(2000, &mut j);
        assert!(j.chamadas.contains(&"_CHANGE_PLAYER_PERSCHAR_ASYNC"));
        p.tick(3000, &mut j);
        assert_eq!(j.movido, Some([10.0, 20.0, 5.0]));
        assert!(!p.ocupado());
    }

    #[test]
    fn desiste_depois_de_dois_pedidos_e_nao_troca_se_ja_e() {
        let mut p = Plano::default();
        let mut j = Falso { handler: 5, atual: LUCIA, ..Default::default() };
        p.pedir(JASON);
        for t in (0..40_000).step_by(500) {
            p.tick(t, &mut j);
        }
        assert_eq!(j.chamadas.iter().filter(|n| **n == "_CHANGE_PLAYER_PERSCHAR_ASYNC").count(), PEDIDOS_MAX as usize);
        assert!(!p.ocupado() && p.log.iter().any(|l| l.contains("nao trocou")));
        let mut j = Falso { handler: 5, atual: LUCIA, ..Default::default() };
        p.pedir(LUCIA);
        p.tick(50_000, &mut j);
        assert!(!j.chamadas.contains(&"_CHANGE_PLAYER_PERSCHAR_ASYNC") && !p.ocupado());
        assert_eq!(alvo_de("feminino"), Some(LUCIA));
        assert_eq!(alvo_de("x"), None);
    }
}
