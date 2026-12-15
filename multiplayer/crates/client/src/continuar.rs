//! `auto_continuar`: aperta sozinho o "aperte SHIFT para continuar" que o jogo mostra logo depois de abrir.
//!
//! O que é medido (no `vodka.exe` e no `bindings.ini` do VODKA, não no jogo):
//! - a tela pede o botão A do controle; o VODKA liga A a `Shift, Enter` (`bindings.ini`);
//! - o VODKA lê o teclado com `GetAsyncKeyState` e entrada crua (`RegisterRawInputDevices`/`GetRawInputData`
//!   nos imports do `vodka.exe`). `SendInput` do Windows passa pelas duas, igual a uma tecla de verdade.
//!
//! NÃO medido: se o jogo aceita a tecla mandada assim (nunca rodou). Por isso fica desligado por padrão.
//! Sem nenhum endereço do jogo: só aperta SHIFT (tecla de correr, inofensiva no mapa), só com a janela do
//! jogo na frente, e para quando o jogador aparece no mundo, depois de `MAX_TOQUES` ou de `MAX_TEMPO`.

use std::time::{Duration, Instant};

pub const INTERVALO: Duration = Duration::from_millis(1500);
pub const MAX_TOQUES: u32 = 40;
pub const MAX_TEMPO: Duration = Duration::from_secs(150);
/// Espera depois que o cliente começa (a janela e a tela do jogo ainda estão subindo).
pub const ESPERA: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub struct Plano {
    pub ligado: bool,
    inicio: Instant,
    proximo: Instant,
    pub toques: u32,
    pub acabou: Option<&'static str>,
}

impl Plano {
    pub fn new(ligado: bool, agora: Instant) -> Plano {
        Plano { ligado, inicio: agora, proximo: agora + ESPERA, toques: 0, acabou: None }
    }

    /// Deve apertar SHIFT agora? `jogador` = o ped local já existe; `frente` = a janela do jogo está na frente.
    pub fn passo(&mut self, agora: Instant, jogador: bool, frente: bool) -> bool {
        if !self.ligado || self.acabou.is_some() {
            return false;
        }
        if jogador {
            self.acabou = Some("jogador no mundo");
        } else if self.toques >= MAX_TOQUES {
            self.acabou = Some("limite de toques");
        } else if agora.duration_since(self.inicio) > MAX_TEMPO {
            self.acabou = Some("limite de tempo");
        }
        if self.acabou.is_some() || agora < self.proximo || !frente {
            return false;
        }
        self.proximo = agora + INTERVALO;
        self.toques += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desligado_nunca_aperta() {
        let t = Instant::now();
        let mut p = Plano::new(false, t);
        assert!(!p.passo(t + Duration::from_secs(10), false, true));
    }

    #[test]
    fn espera_frente_intervalo_e_para_com_jogador() {
        let t = Instant::now();
        let mut p = Plano::new(true, t);
        assert!(!p.passo(t + Duration::from_secs(1), false, true), "espera inicial");
        assert!(!p.passo(t + Duration::from_secs(6), false, false), "janela atrás: não aperta");
        assert!(p.passo(t + Duration::from_secs(6), false, true));
        assert!(!p.passo(t + Duration::from_millis(6500), false, true), "intervalo");
        assert!(p.passo(t + Duration::from_millis(7600), false, true));
        assert!(!p.passo(t + Duration::from_secs(20), true, true));
        assert_eq!(p.acabou, Some("jogador no mundo"));
        assert!(!p.passo(t + Duration::from_secs(30), false, true), "não volta depois de acabar");
    }

    #[test]
    fn limites() {
        let t = Instant::now();
        let mut p = Plano::new(true, t);
        let mut n = 0;
        for i in 0..200u64 {
            if p.passo(t + ESPERA + Duration::from_millis(i * 1600), false, true) {
                n += 1;
            }
        }
        assert_eq!(n, MAX_TOQUES);
        let mut q = Plano::new(true, t);
        assert!(!q.passo(t + MAX_TEMPO + Duration::from_secs(1), false, true));
        assert_eq!(q.acabou, Some("limite de tempo"));
    }
}
