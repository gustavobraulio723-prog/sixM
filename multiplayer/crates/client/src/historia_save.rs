//! v140 `historia_save = 0|1|2` (padrão 1 = só log): o SEGUNDO script da história, 0x02FF4AE9.
//!
//! Fonte (fatos, não código): VI:MP (GPL-3.0-or-later) `client/freeroam.h:79-82`: "Always ended: F024C932, the prologue
//! [...] and 02FF4AE9, the story's script of a game past the prologue (a save, VI:MP's base save)". Lá os dois são
//! encerrados (TERMINATE_THREAD) em TODO quadro, só 3 s depois do mundo pronto (`freeroam.h:362-370`), e depois do 1º
//! encerramento: `RENDER_SCRIPT_CAMS(FALSE,FALSE,0,TRUE,FALSE,0)`, `CLEAR_PED_TASKS_IMMEDIATELY(me,FALSE,FALSE)`
//! (`freeroam.h:340-353`). O VI:MP marca esta parte "Not tried in a game yet" (`docs/releases/v0.3.1-beta.6.md:42-46`).
//!
//! AQUI SÓ o 0x02FF4AE9. O 0xF024C932 (abertura) NUNCA é tocado por este módulo: bloqueado aqui dá tela preta
//! (`cru::SEMPRE_PERMITIDOS`, v89c..v91c). story000 (0x5B5EEFFE) também nunca.
//!
//! Por que o padrão é só log: 0x02FF4AE9 NÃO aparece em nenhum log nosso (grep em dados-v97c..v127, dados-entrada
//! v126..v134 e o log v137c: nem `cru: largada` nem `cru: threads do jogo`). No v134-run1 (sessão em que a câmera de
//! estacionamento foi medida, camera.rs CUTUCAR) os threads eram só story000, regions, 0xf024c932 e o nosso 0xd65ed092.
//! Logo ele NÃO é o dono da câmera de estacionamento no nosso caminho (`sem_save = 1`). Com um save de verdade pode ser.
//!
//! Nativas (catálogo VISE `profiles/natives.1.0.2.1.json` + NativeDB do ViceHook `tools/data/vicehook-nativedb-1794606036.json`):
//! - TERMINATE_THREAD 0xBF15E5AD7812AD51 -> 0x04468B10, 1 célula (int id) (já em `cru::TABELA`).
//! - RENDER_SCRIPT_CAMS 0x1B6BD1B0CCD7EE98 -> 0x03CD5EE0, 6 células (`camera::RENDER_SCRIPT_CAMS`).
//! - CLEAR_PED_TASKS_IMMEDIATELY 0x834CDF67555CB075 -> 0x044BD5C0, NativeDB: 4 células (entity = 2, bool, bool).
//!   [file, exe e95020b2...8993] o handler lê 16 bytes da célula 0 (entidade) e compara as células 2 e 3 com 0, chama
//!   0x01C97670; busca de 5 níveis não chega em 0x00A54D90/0x04F61E80 (sem handler de script, como o CLEAR_PED_TASKS do cena.rs).
//! FREEZE_ENTITY_POSITION do VI:MP NÃO é chamada (não medida aqui; camera.rs já diz que não mexemos em freeze).

use crate::camera::{Jogo, Nat};
use crate::cru::Thread;

pub const SCRIPT_SAVE: u32 = 0x02FF_4AE9;
/// Nunca tocados por este módulo (testado).
pub const NUNCA: [u32; 2] = [0x5B5E_EFFE /* story000 */, 0xF024_C932 /* abertura */];

pub const TERMINATE_THREAD: Nat = Nat { nome: "TERMINATE_THREAD", hash: 0xBF15_E5AD_7812_AD51, rva: 0x0446_8B10 };
pub const RENDER_SCRIPT_CAMS: Nat = crate::camera::RENDER_SCRIPT_CAMS;
pub const CLEAR_PED_TASKS_IMMEDIATELY: Nat = Nat { nome: "CLEAR_PED_TASKS_IMMEDIATELY", hash: 0x834C_DF67_555C_B075, rva: 0x044B_D5C0 };
pub const PLAYER_PED_ID: Nat = crate::camera::PLAYER_PED_ID;
pub const TODAS: [Nat; 4] = [TERMINATE_THREAD, RENDER_SCRIPT_CAMS, CLEAR_PED_TASKS_IMMEDIATELY, PLAYER_PED_ID];

/// VI:MP: espera 3 s de mundo pronto antes de encerrar.
pub const PRONTO_MS: u64 = 3000;
/// Só log: a lista de threads é lida a cada isto (encerrar: todo tick, como o VI:MP).
pub const LOG_CADA_MS: u64 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// 0 = desligado, 1 = só log quando 0x02FF4AE9 roda (padrão), 2 = encerrar + soltar câmera/tarefas (VI:MP).
    pub modo: u8,
}

impl Default for Config {
    fn default() -> Self {
        Config { modo: 1 }
    }
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        match (k, v.trim().parse::<u8>()) {
            ("historia_save", Ok(n)) if n <= 2 => {
                self.modo = n;
                true
            }
            _ => false,
        }
    }
}

/// Threads do 0x02FF4AE9 que podem ser encerrados: id != 0, estado vivo (não 4..=7, como `cru::decidir_matar_ptr`),
/// nunca o thread do nosso tick (`atual`).
pub fn alvos(ts: &[Thread], atual: [u64; 2]) -> Vec<(u32, u8)> {
    ts.iter()
        .filter(|t| t.nome == SCRIPT_SAVE && !NUNCA.contains(&t.nome) && t.id != 0 && !(4..=7).contains(&t.estado) && !atual.contains(&t.ptr))
        .map(|t| (t.id, t.estado))
        .take(8)
        .collect()
}

#[derive(Default)]
pub struct Plano {
    pub cfg: Config,
    vistos: Vec<u32>,
    pronto_desde: Option<u64>,
    prox_log: u64,
    pub encerrados: u32,
    soltou: bool,
    avisou_espera: bool,
}

fn ped(j: &mut dyn Jogo) -> Option<(u64, u64)> {
    let r = j.chamar(PLAYER_PED_ID, &[]);
    ((r[0], r[1]) != (0, 0)).then_some((r[0], r[1]))
}

impl Plano {
    pub fn novo(cfg: Config) -> Plano {
        Plano { cfg, ..Default::default() }
    }

    /// `camera_nossa`: a câmera do 6M está pedida/na tela (camera.rs); aí não mandamos RENDER_SCRIPT_CAMS(0).
    pub fn tick(&mut self, agora: u64, ts: Option<&[Thread]>, atual: [u64; 2], camera_nossa: bool, j: &mut dyn Jogo) -> Vec<String> {
        let mut log = Vec::new();
        if self.cfg.modo == 0 {
            return log;
        }
        if self.cfg.modo == 1 && agora < self.prox_log {
            return log;
        }
        self.prox_log = agora + LOG_CADA_MS;
        let Some(ts) = ts else { return log };
        let a = alvos(ts, atual);
        for (id, estado) in &a {
            if !self.vistos.contains(id) && self.vistos.len() < 64 {
                self.vistos.push(*id);
                log.push(format!(
                    "historia_save: {SCRIPT_SAVE:#010x} (script da historia de um save pos-prologo) RODANDO: thread id {id} estado {estado} ({} vez(es)); {}",
                    self.vistos.len(),
                    if self.cfg.modo == 1 { "historia_save = 1: so log (historia_save = 2 encerra)" } else { "historia_save = 2: vai ser encerrado" }
                ));
            }
        }
        if self.cfg.modo < 2 {
            return log;
        }
        // Mundo pronto (VI:MP): jogador existe há PRONTO_MS.
        let jogador = ped(j);
        match (jogador, self.pronto_desde) {
            (None, _) => {
                self.pronto_desde = None;
                return log;
            }
            (Some(_), None) => self.pronto_desde = Some(agora),
            _ => {}
        }
        if agora < self.pronto_desde.unwrap_or(agora) + PRONTO_MS {
            if !a.is_empty() && !self.avisou_espera {
                self.avisou_espera = true;
                log.push(format!("historia_save: esperando {PRONTO_MS} ms de jogador pronto antes de encerrar {SCRIPT_SAVE:#010x}"));
            }
            return log;
        }
        if a.is_empty() {
            return log;
        }
        for (id, _) in &a {
            j.chamar(TERMINATE_THREAD, &[*id as u64]);
            self.encerrados += 1;
            if self.encerrados <= 3 || self.encerrados % 100 == 0 {
                log.push(format!("historia_save: TERMINATE_THREAD id {id} ({SCRIPT_SAVE:#010x}), {} vez(es)", self.encerrados));
            }
        }
        // VI:MP: câmeras de script desligadas a cada encerramento ("a save's script comes back with its opening shot").
        if !camera_nossa {
            j.chamar(RENDER_SCRIPT_CAMS, &[0, 0, 0, 1, 0, 0]);
        }
        if !self.soltou {
            self.soltou = true;
            if let Some(p) = jogador {
                j.chamar(CLEAR_PED_TASKS_IMMEDIATELY, &[p.0, p.1, 0, 0]);
            }
            log.push(format!(
                "historia_save: depois do 1o encerramento: {}CLEAR_PED_TASKS_IMMEDIATELY(jogador, 0, 0)",
                if camera_nossa { "RENDER_SCRIPT_CAMS pulado (camera do 6M na tela); " } else { "RENDER_SCRIPT_CAMS(0,0,0,1,0,0) + " }
            ));
        }
        log
    }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    struct Vivo {
        plano: Plano,
        inicio: Instant,
        log: Vec<String>,
    }
    static PRONTO: AtomicBool = AtomicBool::new(false);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);

    struct Real {
        base: u64,
    }
    impl Jogo for Real {
        fn handler_atual(&mut self) -> u64 {
            0
        }
        fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4] {
            // SAFETY: handlers conferidos por `iniciar` (hash na imagem viva); células como NativeDB/VISE e o handler leem;
            // nenhuma chega no handler de script; thread de script.
            unsafe { hook::call_native(self.base, n.rva, celulas) }
        }
    }

    pub fn iniciar(cfg: &Config, mem: &dyn crate::mem::Mem, base: u64) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        if cfg.modo == 0 {
            return vec!["historia_save: 0 (desligado)".into()];
        }
        let mut cfg = *cfg;
        let mut linhas = Vec::new();
        if cfg.modo == 2 {
            if let Some(n) = TODAS.iter().find(|n| !crate::cru::conferir_hash(mem, base, n.rva, n.hash)) {
                linhas.push(format!("historia_save: o codigo em {:#010x} nao tem o hash de {}; fica so log", n.rva, n.nome));
                cfg.modo = 1;
            }
        }
        linhas.push(format!(
            "historia_save: {} ({SCRIPT_SAVE:#010x}, script da historia de save pos-prologo; 0xf024c932 e story000 nunca sao tocados)",
            if cfg.modo == 1 { "1 = so log" } else { "2 = encerrar + RENDER_SCRIPT_CAMS(0) + CLEAR_PED_TASKS_IMMEDIATELY" }
        ));
        if let Ok(mut e) = ESTADO.lock() {
            *e = Some(Vivo { plano: Plano::novo(cfg), inicio: Instant::now(), log: Vec::new() });
        }
        PRONTO.store(true, Ordering::Release);
        linhas
    }

    pub fn parar() {
        PRONTO.store(false, Ordering::Release);
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|v| std::mem::take(&mut v.log))).unwrap_or_default()
    }

    pub fn script_tick(base: u64, thread: u64) {
        if !PRONTO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(v) = g.as_mut() else { return };
        let agora = v.inicio.elapsed().as_millis() as u64;
        if v.plano.cfg.modo == 1 && agora < v.plano.prox_log {
            return;
        }
        use crate::mem::Mem;
        let m = crate::win::SelfMem;
        let ts = crate::cru::ler_threads(&m, base);
        let atual = [thread, m.u64(thread + crate::game::scripts::ARG_THREAD).unwrap_or(0)];
        let cam = crate::camera::NA_TELA.load(Ordering::Acquire) || crate::camera::CINEMA_PEDIDA.load(Ordering::Acquire);
        let l = v.plano.tick(agora, ts.as_deref(), atual, cam, &mut Real { base });
        if v.log.len() < 256 {
            v.log.extend(l);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Falso {
        sem_jogador: bool,
        feitas: Vec<(&'static str, Vec<u64>)>,
    }
    impl Jogo for Falso {
        fn handler_atual(&mut self) -> u64 {
            0
        }
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            self.feitas.push((n.nome, c.to_vec()));
            match n.nome {
                "PLAYER_PED_ID" if !self.sem_jogador => [7, 0, 0, 0],
                _ => [0; 4],
            }
        }
    }

    fn t(ptr: u64, id: u32, estado: u8, nome: u32) -> Thread {
        Thread { ptr, id, estado, nome, guid: 0, saida: 0 }
    }

    fn lista() -> Vec<Thread> {
        vec![
            t(0x1000, 3, 0, 0xD65E_D092),
            t(0x2000, 8, 2, 0x5B5E_EFFE),
            t(0x3000, 26, 2, 0xF024_C932),
            t(0x4000, 31, 2, SCRIPT_SAVE),
            t(0x5000, 40, 7, SCRIPT_SAVE),
            t(0x6000, 0, 2, SCRIPT_SAVE),
        ]
    }

    #[test]
    fn chave() {
        let mut c = Config::default();
        assert_eq!(c.modo, 1, "padrao = so log");
        assert!(c.set("historia_save", "2") && c.modo == 2);
        assert!(!c.set("historia_save", "3") && c.modo == 2);
        assert!(c.set("historia_save", "0") && c.modo == 0);
        assert!(!c.set("outra", "1"));
    }

    #[test]
    fn alvo_so_o_script_do_save() {
        let ts = lista();
        assert_eq!(alvos(&ts, [0x1000, 0]), vec![(31, 2)]);
        // nunca o nosso thread, nem abertura/story000
        assert!(alvos(&ts, [0x4000, 0]).is_empty());
        assert!(!NUNCA.contains(&SCRIPT_SAVE));
        assert!(NUNCA.contains(&crate::cru::ABERTURA) && NUNCA.contains(&crate::cru::joaat("story000")));
    }

    #[test]
    fn modo_1_so_log_nada_chamado() {
        let mut p = Plano::novo(Config { modo: 1 });
        let mut j = Falso::default();
        let ts = lista();
        let l = p.tick(0, Some(&ts), [0x1000, 0], false, &mut j);
        assert!(l.iter().any(|x| x.contains("RODANDO: thread id 31") && x.contains("so log")), "{l:?}");
        assert!(j.feitas.is_empty(), "modo 1 nao chama nativa nenhuma");
        // mesmo id nao repete a linha
        assert!(p.tick(1000, Some(&ts), [0x1000, 0], false, &mut j).is_empty());
        // sem o script: nada
        let mut p = Plano::novo(Config { modo: 1 });
        assert!(p.tick(0, Some(&ts[..3]), [0x1000, 0], false, &mut j).is_empty());
    }

    #[test]
    fn modo_2_espera_encerra_e_solta() {
        let mut p = Plano::novo(Config { modo: 2 });
        let mut j = Falso::default();
        let ts = lista();
        p.tick(0, Some(&ts), [0x1000, 0], false, &mut j);
        p.tick(2999, Some(&ts), [0x1000, 0], false, &mut j);
        assert!(!j.feitas.iter().any(|f| f.0 == "TERMINATE_THREAD"), "antes de 3 s de jogador pronto");
        let l = p.tick(3000, Some(&ts), [0x1000, 0], false, &mut j);
        let nomes: Vec<&str> = j.feitas.iter().map(|f| f.0).filter(|n| *n != "PLAYER_PED_ID").collect();
        assert_eq!(nomes, vec!["TERMINATE_THREAD", "RENDER_SCRIPT_CAMS", "CLEAR_PED_TASKS_IMMEDIATELY"], "{l:?}");
        assert!(j.feitas.iter().any(|f| f.0 == "TERMINATE_THREAD" && f.1 == vec![31]));
        assert!(j.feitas.iter().any(|f| f.0 == "CLEAR_PED_TASKS_IMMEDIATELY" && f.1 == vec![7, 0, 0, 0]));
        assert!(j.feitas.iter().any(|f| f.0 == "RENDER_SCRIPT_CAMS" && f.1 == vec![0, 0, 0, 1, 0, 0]));
        // volta: encerra de novo, camera de novo, tarefas so uma vez
        j.feitas.clear();
        p.tick(3016, Some(&ts), [0x1000, 0], false, &mut j);
        let nomes: Vec<&str> = j.feitas.iter().map(|f| f.0).filter(|n| *n != "PLAYER_PED_ID").collect();
        assert_eq!(nomes, vec!["TERMINATE_THREAD", "RENDER_SCRIPT_CAMS"]);
        // nunca encerra abertura/story000
        assert!(!j.feitas.iter().any(|f| f.0 == "TERMINATE_THREAD" && (f.1 == vec![8] || f.1 == vec![26])));
    }

    #[test]
    fn modo_2_camera_nossa_e_sem_jogador() {
        let mut p = Plano::novo(Config { modo: 2 });
        let mut j = Falso::default();
        let ts = lista();
        p.tick(0, Some(&ts), [0x1000, 0], true, &mut j);
        p.tick(3000, Some(&ts), [0x1000, 0], true, &mut j);
        assert!(j.feitas.iter().any(|f| f.0 == "TERMINATE_THREAD"));
        assert!(!j.feitas.iter().any(|f| f.0 == "RENDER_SCRIPT_CAMS"), "camera do 6M na tela: nao desliga");
        let mut p = Plano::novo(Config { modo: 2 });
        let mut j = Falso { sem_jogador: true, ..Default::default() };
        p.tick(0, Some(&ts), [0x1000, 0], false, &mut j);
        p.tick(5000, Some(&ts), [0x1000, 0], false, &mut j);
        assert!(!j.feitas.iter().any(|f| f.0 != "PLAYER_PED_ID"), "sem jogador: nada");
    }

    #[test]
    fn nativas_batem_com_o_catalogo() {
        for n in TODAS {
            assert!(n.rva >= crate::game::BUILD.text_rva.0 && n.rva < crate::game::BUILD.text_rva.1, "{}", n.nome);
            assert_ne!(n.rva, 0x022D_3120, "PLAYER_ID derruba o jogo");
        }
        let cru = crate::cru::TABELA.iter().find(|n| n.nome == "SCRIPT::TERMINATE_THREAD").unwrap();
        assert_eq!((cru.hash, cru.rva), (TERMINATE_THREAD.hash, TERMINATE_THREAD.rva));
    }
}
