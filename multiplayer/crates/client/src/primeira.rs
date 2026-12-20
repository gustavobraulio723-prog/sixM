//! `primeira_vez_auto` (LIGADO por padrão): na primeira entrada o jogador ficava parado sem controle.
//!
//! [file] Medido no exe (SHA-256 e95020b2...8993, capstone, 2026-12-16): cada handler abaixo tem o hash da
//! nativa dentro (`movabs rcx, hash`, conferido também ao vivo por `cru::conferir_hash`) e as células lidas:
//! - `PLAYER_ID` 0x022D3120: sem célula, resultado em result[0].
//! - `IS_PLAYER_CONTROL_ON` 0x04503000: 1 célula (`mov ecx,[args]`), BOOL em result[0].
//! - `SET_PLAYER_CONTROL` 0x04507D60: 3 células (`ecx=[args]`, `edx=[args+8]`, `r8d=[args+0x10]`) -> 0x04510D70.
//! - `IS_SCREEN_FADED_OUT` 0x03CD4910, `GET_IS_LOADING_SCREEN_ACTIVE` 0x03CCE040: sem célula, BOOL.
//! - `SHUTDOWN_LOADING_SCREEN` 0x04462B40, `BUSYSPINNER_OFF` 0x044BCCC0: sem célula.
//! - `_REVOKE_SCREEN_FADE_OUT` 0x03CD6350 -> 0x03CDEE60: célula 0 vai para 0x01DC5300(gerenciador, tipo 3, célula0)
//!   junto com o id do thread QUE CHAMA (0x01DC5342 -> 0x04F61E80); células 1 e 2 vão dentro do callback
//!   (+0x18 e +0x30, 0x03CDEF71/0x03CDEF99). Ou seja: desfaz o escurecimento pedido com a chave `célula0` pelo
//!   PRÓPRIO thread. O escuro preso é do story000, com chave dele: chamar daqui não desfaz. NÃO é chamado;
//!   só registramos a tela preta no log (o congelamento do story000 + controle devolvido é o caminho).
//!
//! Regra: depois que o jogador existe, a cada 500 ms lemos controle/tela preta/tela de carregamento. Só agimos
//! quando a MESMA trava dura `PRESO_MS` seguidos (uma transição normal do jogo não é atropelada). Para sozinho
//! quando tudo fica livre por `LIVRE_MS`, ou depois de `MAX_MS`. NUNCA mexe na tela de brilho/calibração: ela vem antes
//! de existir jogador, e só começamos a olhar depois que o ped do jogador existe (o jogador já confirmou).
//! NÃO VERIFICADO NO JOGO.

use crate::hud::Nat;

pub const PLAYER_ID: Nat = Nat { nome: "PLAYER_ID", hash: 0xBE0F_39BF_DF49_C015, rva: 0x022D_3120 };
pub const PED_ID: Nat = Nat { nome: "PLAYER_PED_ID", hash: 0x6471_F11F_F69D_8A77, rva: 0x0450_4480 };
pub const CONTROLE_ON: Nat = Nat { nome: "IS_PLAYER_CONTROL_ON", hash: 0xBF30_72E0_CFFA_E89E, rva: 0x0450_3000 };
pub const SET_CONTROLE: Nat = Nat { nome: "SET_PLAYER_CONTROL", hash: 0xD9EE_36D7_A7D5_5161, rva: 0x0450_7D60 };
pub const TELA_PRETA: Nat = Nat { nome: "IS_SCREEN_FADED_OUT", hash: 0x20D0_07B8_0AB8_D37F, rva: 0x03CD_4910 };
pub const CARREGANDO: Nat = Nat { nome: "GET_IS_LOADING_SCREEN_ACTIVE", hash: 0x6F9A_64F3_8E2B_40A7, rva: 0x03CC_E040 };
pub const FECHAR_CARREGANDO: Nat = Nat { nome: "SHUTDOWN_LOADING_SCREEN", hash: 0x7779_2520_03E8_6281, rva: 0x0446_2B40 };
pub const SPINNER_OFF: Nat = Nat { nome: "BUSYSPINNER_OFF", hash: 0xF157_B2F9_A70B_BE46, rva: 0x044B_CCC0 };
#[allow(dead_code)]
pub const DESFAZER_PRETO: Nat = Nat { nome: "_REVOKE_SCREEN_FADE_OUT", hash: 0x4CEE_DCC2_4AA1_0604, rva: 0x03CD_6350 };
pub const TODAS: [Nat; 4] = [TELA_PRETA, CARREGANDO, FECHAR_CARREGANDO, SPINNER_OFF];

/// Sinal para o freemode/spawn (wt-freemode, v84f): o jogador existe, tem controle e a tela está livre há
/// `LIVRE_MS`. Daí em diante o modelo freemode e o ponto de nascer da base assumem.
pub static JOGADOR_PRONTO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// v90c plano B: tela preta desde o nascer por `PLANO_B_MS` sem nunca ficar livre -> win.rs grava
/// `PLANO_B_ARQUIVO` e avisa no chat; na próxima abertura: sem patch sem_save (jogo novo com prólogo),
/// lista branca recusa desde o início, servidor teleporta.
pub static PLANO_B: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static JA_LIVRE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub const PLANO_B_MS: u64 = 45_000;
pub const PLANO_B_ARQUIVO: &str = "sixm-planob.flag";

pub fn jogador_pronto() -> bool {
    JOGADOR_PRONTO.load(std::sync::atomic::Ordering::Acquire)
}

pub const PRESO_MS: u64 = 8_000;
pub const LIVRE_MS: u64 = 20_000;
pub const MAX_MS: u64 = 300_000;
pub const INTERVALO_MS: u64 = 500;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub ligado: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { ligado: true }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Leitura {
    pub controle: bool,
    pub preto: bool,
    pub carregando: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Acao {
    DarControle,
    FecharCarregando,
    DesfazerPreto,
    EncerrarAbertura,
}

#[derive(Default)]
pub struct Plano {
    pub ligado: bool,
    sem_controle_desde: Option<u64>,
    preto_desde: Option<u64>,
    carregando_desde: Option<u64>,
    livre_desde: Option<u64>,
    pub acabou: Option<&'static str>,
    pub acoes: u32,
    visivel_sem_controle: u32,
    visivel_desde: Option<u64>,
    /// v189c: false = o controle NÃO é lido nesta build (PLAYER_ID 0x022D3120 derruba o jogo, v99c), então
    /// `Leitura::controle` é sempre falso. Sem isto o plano via "preso sem controle" a cada `PRESO_MS` durante
    /// 300 s mesmo com o jogador andando (log v187c: `preso (controle 0 preto 0 carregando 0) -> [DarControle]`
    /// de 8 em 8 s) e a ação não fazia nada. Com false: sem DarControle; tela preta/carregando/abertura seguem.
    pub controle_lido: bool,
}

/// v93c: mundo visível por este tempo (sem controle) -> encerrar a abertura 0xf024c932.
pub const VISIVEL_MS: u64 = 300;

fn preso(desde: &mut Option<u64>, agora: u64, cond: bool) -> bool {
    if !cond {
        *desde = None;
        return false;
    }
    let d = *desde.get_or_insert(agora);
    if agora.saturating_sub(d) >= PRESO_MS {
        *desde = Some(agora); // espera de novo antes de repetir
        return true;
    }
    false
}

impl Plano {
    pub fn new(ligado: bool) -> Plano {
        Plano { ligado, controle_lido: true, ..Default::default() }
    }

    /// v189c: plano para quando o controle não pode ser lido (ver `controle_lido`).
    pub fn sem_leitura_de_controle(ligado: bool) -> Plano {
        Plano { ligado, controle_lido: false, ..Default::default() }
    }

    /// `agora` = ms desde que o jogador apareceu.
    pub fn passo(&mut self, agora: u64, l: Leitura, log: &mut Vec<String>) -> Vec<Acao> {
        let mut a = Vec::new();
        if !self.ligado || self.acabou.is_some() {
            return a;
        }
        if agora > MAX_MS {
            self.acabou = Some("limite de tempo");
            log.push(format!("primeira_vez: parou (limite de tempo), {} acoes", self.acoes));
            return a;
        }
        let livre = l.controle && !l.preto && !l.carregando;
        if livre {
            let d = *self.livre_desde.get_or_insert(agora);
            if agora - d >= LIVRE_MS {
                self.acabou = Some("jogador livre");
                JOGADOR_PRONTO.store(true, std::sync::atomic::Ordering::Release);
                log.push(format!("primeira_vez: jogador livre ha {} s; parou ({} acoes)", LIVRE_MS / 1000, self.acoes));
            }
        } else {
            self.livre_desde = None;
        }
        if preso(&mut self.carregando_desde, agora, l.carregando) {
            a.push(Acao::FecharCarregando);
        }
        if preso(&mut self.preto_desde, agora, l.preto) {
            a.push(Acao::DesfazerPreto);
        }
        // v93c: a abertura sai assim que o mundo fica visível (2 s sem preto/carregando, ainda sem controle),
        // não depois de 2 x PRESO_MS. Antes de o mundo aparecer ela é necessária (v91c: sem ela, preto).
        if !l.preto && !l.carregando && !l.controle {
            let d = *self.visivel_desde.get_or_insert(agora);
            if agora.saturating_sub(d) >= VISIVEL_MS && self.visivel_sem_controle < 2 {
                self.visivel_sem_controle = 2;
                a.push(Acao::EncerrarAbertura);
            }
        } else {
            self.visivel_desde = None;
        }
        if self.controle_lido && preso(&mut self.sem_controle_desde, agora, !l.controle) {
            a.push(Acao::DarControle);
            // v92c: mundo visível (sem preto, sem carregando) e mesmo assim sem controle 2 vezes seguidas:
            // é a abertura 0xf024c932 segurando o jogador -> encerrar e recusar (cru::ABERTURA_ENCERRAR).

        }
        if !a.is_empty() {
            self.acoes += a.len() as u32;
            log.push(format!(
                "primeira_vez: preso (controle {} preto {} carregando {}) -> {:?}",
                l.controle as u8, l.preto as u8, l.carregando as u8, a
            ));
        }
        a
    }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use crate::mem::Mem;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    struct Vivo {
        plano: Plano,
        base: u64,
        inicio: Option<Instant>,
        proximo_ms: u64,
        log: Vec<String>,
    }
    static LIGADO: AtomicBool = AtomicBool::new(false);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);

    pub fn iniciar(cfg: &Config, mem: &dyn Mem, base: u64) -> (bool, Vec<String>) {
        let mut linhas = vec![format!("primeira_vez: primeira_vez_auto {}", cfg.ligado as u8)];
        if !cfg.ligado {
            return (false, linhas);
        }
        if let Some(n) = TODAS.iter().find(|n| !crate::cru::conferir_hash(mem, base, n.rva, n.hash)) {
            linhas.push(format!("primeira_vez: PARADO (nativa {} em {:#010x} nao bate)", n.nome, n.rva));
            return (false, linhas);
        }
        if let Ok(mut e) = ESTADO.lock() {
            // v189c: PLAYER_ID não é chamado (v99c), o controle nunca é lido: sem o falso "preso" de 8 em 8 s.
            *e = Some(Vivo { plano: Plano::sem_leitura_de_controle(true), base, inicio: None, proximo_ms: 0, log: Vec::new() });
        }
        linhas.push("primeira_vez: controle do jogador nao e lido nesta build (sem PLAYER_ID); vigio so tela preta, tela de carregamento e a abertura".into());
        (true, linhas)
    }

    pub fn ligar(sim: bool) {
        LIGADO.store(sim, Ordering::Release);
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|v| std::mem::take(&mut v.log))).unwrap_or_default()
    }

    unsafe fn n(base: u64, x: Nat, args: &[u64]) -> u64 {
        unsafe { hook::call_native(base, x.rva, args)[0] }
    }

    pub fn script_tick(base: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(v) = g.as_mut() else { return };
        if v.base != base || v.plano.acabou.is_some() {
            return;
        }
        let agora = v.inicio.get_or_insert_with(Instant::now).elapsed().as_millis() as u64;
        if agora < v.proximo_ms {
            return;
        }
        v.proximo_ms = agora + INTERVALO_MS;
        // SAFETY: handlers conferidos (hash) em `iniciar`; thread de script; células como medido no cabeçalho.
        unsafe {
            // v99c: PLAYER_ID (0x022D3120) le null+0x80 nesta build mesmo com ped local (crash larp+0x22D3143
            // em v97c e v98c). Nao e mais chamado: controle conta como 'nao' e DarControle so registra.
            let l = Leitura {
                controle: false,
                preto: n(base, TELA_PRETA, &[]) & 0xFF != 0,
                carregando: n(base, CARREGANDO, &[]) & 0xFF != 0,
            };
            let mut linhas = Vec::new();
            if l.controle && !l.preto {
                JA_LIVRE.store(true, Ordering::Release);
            }
            if !JA_LIVRE.load(Ordering::Acquire) && l.preto && agora >= PLANO_B_MS && !PLANO_B.swap(true, Ordering::AcqRel) {
                linhas.push(format!("primeira_vez: tela preta ha {} s sem nunca ficar livre -> PLANO B na proxima abertura", agora / 1000));
            }
            for a in v.plano.passo(agora, l, &mut linhas) {
                match a {
                    Acao::FecharCarregando => {
                        n(base, FECHAR_CARREGANDO, &[]);
                        n(base, SPINNER_OFF, &[]);
                    }
                    Acao::DesfazerPreto => {
                        n(base, FECHAR_CARREGANDO, &[]);
                        n(base, SPINNER_OFF, &[]);
                        linhas.push("primeira_vez: SHUTDOWN_LOADING_SCREEN + BUSYSPINNER_OFF".into());
                        // v88c: revoga cada escurecimento como o thread que pediu (proprio::vivo::revogar_escuros).
                        linhas.extend(crate::proprio::vivo::revogar_escuros(base, 500));
                    }
                    Acao::DarControle => {
                        linhas.push("primeira_vez: DarControle pulado (PLAYER_ID derruba o jogo nesta build)".into());
                    }
                    Acao::EncerrarAbertura => {
                        crate::cru::ABERTURA_ENCERRAR.store(true, Ordering::Release);
                        linhas.push("primeira_vez: mundo visivel sem controle -> encerrando e recusando a abertura 0xf024c932 (v92c)".into());
                    }
                }
            }
            if v.log.len() < 256 {
                v.log.extend(linhas);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_age_depois_de_preso() {
        let mut p = Plano::new(true);
        let mut log = vec![];
        let travado = Leitura { controle: false, preto: true, carregando: false };
        assert!(p.passo(0, travado, &mut log).is_empty());
        assert!(p.passo(PRESO_MS - 1, travado, &mut log).is_empty());
        let a = p.passo(PRESO_MS, travado, &mut log);
        assert_eq!(a, vec![Acao::DesfazerPreto, Acao::DarControle]);
        // v92c: visível sem controle duas vezes -> encerrar a abertura
        let mut q = Plano::new(true);
        let vis = Leitura { controle: false, preto: false, carregando: false };
        let mut t = 0;
        let mut todas = vec![];
        for _ in 0..3 {
            t += PRESO_MS;
            q.passo(t - PRESO_MS, vis, &mut log);
            todas.extend(q.passo(t, vis, &mut log));
        }
        assert_eq!(todas.iter().filter(|x| **x == Acao::EncerrarAbertura).count(), 1);
        assert!(p.passo(PRESO_MS + 500, travado, &mut log).is_empty(), "espera de novo");
    }

    #[test]
    fn transicao_curta_nao_age_e_para_quando_livre() {
        let mut p = Plano::new(true);
        let mut log = vec![];
        let livre = Leitura { controle: true, ..Default::default() };
        assert!(p.passo(0, Leitura::default(), &mut log).is_empty());
        assert!(p.passo(3000, livre, &mut log).is_empty());
        assert!(p.passo(PRESO_MS + 1000, livre, &mut log).is_empty());
        p.passo(3000 + LIVRE_MS, livre, &mut log);
        assert_eq!(p.acabou, Some("jogador livre"));
    }

    #[test]
    fn sem_leitura_de_controle_nao_acusa_preso() {
        // v189c (log v187c): jogador andando, controle não lido -> nada de DarControle de 8 em 8 s.
        let mut p = Plano::sem_leitura_de_controle(true);
        let mut log = vec![];
        let vis = Leitura { controle: false, preto: false, carregando: false };
        let mut todas = vec![];
        let mut t = 0;
        while t <= 60_000 {
            todas.extend(p.passo(t, vis, &mut log));
            t += INTERVALO_MS;
        }
        assert_eq!(todas, vec![Acao::EncerrarAbertura], "so a abertura, uma vez");
        assert!(!log.iter().any(|l| l.contains("DarControle")), "{log:?}");
        assert!(p.acabou.is_none(), "sem controle lido o plano nao acaba por \"jogador livre\"");
        // tela preta presa continua sendo tratada
        let preto = Leitura { controle: false, preto: true, carregando: false };
        assert!(p.passo(t, preto, &mut log).is_empty());
        assert_eq!(p.passo(t + PRESO_MS, preto, &mut log), vec![Acao::DesfazerPreto]);
        assert!(Plano::new(true).controle_lido);
    }

    #[test]
    fn desligado_e_padrao_ligado() {
        assert!(Config::default().ligado);
        let mut p = Plano::new(false);
        assert!(p.passo(PRESO_MS * 3, Leitura::default(), &mut vec![]).is_empty());
    }
}
