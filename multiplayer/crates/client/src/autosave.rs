//! `sem_autosave`: tentar desligar o salvamento automático do jogo. DESLIGADO por padrão (`sem_autosave = 0`).
//! Estado 2026-12-16: medido NO ARQUIVO (exe SHA-256 e95020b2...8993, capstone), NADA rodou no jogo.
//!
//! [file] O que foi medido:
//! - Não existe nativa que LIGUE/DESLIGUE autosave. Existem só as de leitura/pedido (catálogo VISE 1.0.2.1):
//!   `_SAVEGAME_IS_AUTOSAVE_ENABLED` 0x04461D20, `_IS_AUTOSAVE_QUEUED` 0x0445F7F0, `_IS_AUTO_SAVE_PENDING` 0x0445F840,
//!   `_IS_SAVE_IN_PROGRESS` 0x044600C0 (todas: sem célula de entrada, resultado BOOL em result[0]; o hash da nativa
//!   está dentro do handler, como em `cru::conferir_hash`).
//! - `_SAVEGAME_IS_AUTOSAVE_ENABLED` chama 0x0447F5E0, que faz:
//!   `rax = [RVA 0x0AAD3CE0]; rcx = [rax+8]; rax = [rcx]; call [rax+0x48]; al = [rax+0x410]`.
//!   Ou seja: "autosave ligado" é o BYTE em `objeto + 0x410`, e o objeto vem de um método virtual (slot +0x48) do
//!   objeto `[[global]+8]`. O objeto só existe em tempo de execução; o endereço dele NÃO é conhecido no arquivo.
//! - 0x044817F0 (chamada só por `_REQUEST_SCRIPT_SAVE`) exige esse mesmo byte == 1 e o byte "carregamento pendente"
//!   (RVA 0x09DF77C0) == 0 antes de seguir para 0x028BB500. Isso é indício forte (não prova) de que o byte +0x410
//!   participa da decisão de salvar. O byte 0x09DF77C0 NÃO é "desligar": é "carga pendente", não mexemos nele.
//! - `_REQUEST_AUTO_SAVE` (0x04460FB0 -> 0x04481C60) só olha 0x09DF77C0 e vai para 0x028BB740, que NÃO olha +0x410
//!   (olha um objeto em RVA 0x078B2688 via 0x05CD2650). Então um pedido explícito de script pode passar por cima.
//! - Existe um segundo bloqueio de salvamento por script: byte RVA 0x078B2778 (lido em 0x028BB4E0, gate do
//!   0x028BB500). Quem escreve: 0x0289B475 e 0x02876FEE põem 1, 0x01E3D93B põe 0. NÃO usado aqui (bloqueia o salvamento
//!   por script, não o autosave do motor; semântica não medida).
//!
//! [NÃO MEDIDO] Quem dispara o autosave do próprio motor (o timer) e se ele consulta +0x410. Por isso:
//! Níveis (`sem_autosave = 0..2`, relido no `N reload`):
//! 1 = só log: a cada mudança, `habilitado / enfileirado / pendente / salvando` (as 4 nativas acima).
//! 2 = também localiza o objeto (chamando o MESMO método virtual que o jogo chama, só depois de conferir que o alvo está
//!     dentro de .text), registra o byte +0x410 e escreve 0 nele quando estiver 1. Devolve o valor original no
//!     `N reload`. SE O MOTOR RESPEITA ESSE BYTE: NÃO VERIFICADO — o log mostra se o byte volta a 1 (o jogo religou) e
//!     se `salvando`/`enfileirado` aparecem mesmo assim.

use crate::hud::Nat;
use crate::mem::Mem;

pub const OBJ_GLOBAL: u32 = 0x0AAD_3CE0;
pub const SLOT_GETTER: u64 = 0x48;
pub const BYTE_OFF: u64 = 0x410;

pub const HABILITADO: Nat = Nat { nome: "_SAVEGAME_IS_AUTOSAVE_ENABLED", hash: 0x3CFB_9100_DA26_9303, rva: 0x0446_1D20 };
pub const ENFILEIRADO: Nat = Nat { nome: "_IS_AUTOSAVE_QUEUED", hash: 0x0F62_045B_14D3_B3B1, rva: 0x0445_F7F0 };
pub const PENDENTE: Nat = Nat { nome: "_IS_AUTO_SAVE_PENDING", hash: 0xCAF5_A18E_7A23_4107, rva: 0x0445_F840 };
pub const SALVANDO: Nat = Nat { nome: "_IS_SAVE_IN_PROGRESS", hash: 0xF5B0_5E48_C919_637E, rva: 0x0446_00C0 };
pub const TODAS: [Nat; 4] = [HABILITADO, ENFILEIRADO, PENDENTE, SALVANDO];

/// Bytes do arquivo conferidos na imagem viva antes de qualquer coisa (rva, bytes).
pub const CODIGO: [(u32, &str); 1] =
    [(0x0447_F5E0, "4883ec28488b05f5466506488b4808488b01ff50488a80100400004883c428c3")];

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

/// Confere o código e as nativas na imagem viva. `Err` diz o primeiro trecho que não bate.
pub fn conferir(mem: &dyn Mem, base: u64) -> Result<(), String> {
    for (rva, h) in CODIGO {
        let want = hex(h);
        match mem.bytes(base + rva as u64, want.len()) {
            Some(got) if got == want => {}
            _ => return Err(format!("codigo em {rva:#010x} nao bate")),
        }
    }
    if let Some(n) = TODAS.iter().find(|n| !crate::cru::conferir_hash(mem, base, n.rva, n.hash)) {
        return Err(format!("nativa {} em {:#010x} nao tem o hash esperado", n.nome, n.rva));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Config {
    pub nivel: u8,
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) {
        if k == "sem_autosave" {
            if let Ok(n) = v.parse::<u8>() {
                self.nivel = n.min(2);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Leitura {
    pub habilitado: bool,
    pub enfileirado: bool,
    pub pendente: bool,
    pub salvando: bool,
    /// Byte `objeto + 0x410`; só lido no nível 2 (`None` = objeto não achado).
    pub byte: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Acao {
    /// Escrever este valor em `objeto + 0x410`.
    EscreverByte(u8),
}

#[derive(Default)]
pub struct Plano {
    pub cfg: Config,
    ultimo: Option<Leitura>,
    original: Option<u8>,
    zeradas: u32,
    religadas: u32,
}

impl Plano {
    pub fn new(cfg: Config) -> Plano {
        Plano { cfg, ..Default::default() }
    }

    pub fn passo(&mut self, l: &Leitura, log: &mut Vec<String>) -> Vec<Acao> {
        let mut acoes = Vec::new();
        if self.cfg.nivel == 0 {
            return acoes;
        }
        if self.ultimo != Some(*l) {
            log.push(format!(
                "autosave: habilitado {} enfileirado {} pendente {} salvando {} byte+0x410 {}",
                l.habilitado as u8,
                l.enfileirado as u8,
                l.pendente as u8,
                l.salvando as u8,
                l.byte.map_or("?".to_string(), |b| b.to_string())
            ));
            self.ultimo = Some(*l);
        }
        if self.cfg.nivel >= 2 && l.byte == Some(1) {
            if self.original.is_none() {
                self.original = Some(1);
                log.push("autosave: byte +0x410 estava 1; 6M escreve 0 (o motor respeitar isso: NAO VERIFICADO)".into());
            } else {
                self.religadas += 1;
                if self.religadas <= 3 || self.religadas.is_power_of_two() {
                    log.push(format!("autosave: o jogo religou o byte +0x410 ({} vezes); 6M zera de novo", self.religadas));
                }
            }
            self.zeradas += 1;
            acoes.push(Acao::EscreverByte(0));
        }
        acoes
    }

    /// Valor a devolver ao byte quando o 6M para (reload), se foi o 6M que zerou.
    pub fn devolver(&mut self) -> Option<Acao> {
        if self.zeradas > 0 {
            self.original.take().map(Acao::EscreverByte)
        } else {
            None
        }
    }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    const INTERVALO_MS: u64 = 250;

    struct Vivo {
        plano: Plano,
        base: u64,
        inicio: Instant,
        proximo_ms: u64,
        ultimo_obj: Option<u64>,
        getter_logado: bool,
        log: Vec<String>,
    }

    static LIGADO: AtomicBool = AtomicBool::new(false);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);

    pub fn iniciar(cfg: &Config, mem: &dyn Mem, base: u64) -> (bool, Vec<String>) {
        LIGADO.store(false, Ordering::Release);
        let mut linhas = vec![format!("autosave: sem_autosave {} (experimental, nunca rodou no jogo)", cfg.nivel)];
        if let Err(e) = conferir(mem, base) {
            linhas.push(format!("autosave: PARADO ({e}); nada sera chamado nem escrito"));
            return (false, linhas);
        }
        match ESTADO.lock() {
            Ok(mut e) => {
                *e = Some(Vivo {
                    plano: Plano::new(*cfg),
                    base,
                    inicio: Instant::now(),
                    proximo_ms: 0,
                    ultimo_obj: None,
                    getter_logado: false,
                    log: Vec::new(),
                })
            }
            Err(_) => return (false, linhas),
        }
        (true, linhas)
    }

    pub fn ligar(sim: bool) {
        LIGADO.store(sim, Ordering::Release);
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|v| std::mem::take(&mut v.log))).unwrap_or_default()
    }

    /// Devolve o byte +0x410 ao valor que o jogo tinha, se o 6M o zerou. Chamado no reload (qualquer thread: só um byte).
    pub fn restaurar() -> Option<String> {
        LIGADO.store(false, Ordering::Release);
        let mut g = ESTADO.lock().ok()?;
        let v = g.as_mut()?;
        let Acao::EscreverByte(valor) = v.plano.devolver()?;
        let obj = v.ultimo_obj?;
        let mem = crate::win::SelfMem;
        if mem.u8(obj + BYTE_OFF)? != 0 {
            return None;
        }
        // SAFETY: `obj` foi devolvido pelo método virtual do jogo e o byte acabou de ser lido com sucesso.
        unsafe { std::ptr::write_volatile((obj + BYTE_OFF) as *mut u8, valor) };
        Some(format!("autosave: byte +0x410 devolvido a {valor}"))
    }

    fn nativa(base: u64, n: Nat) -> bool {
        // SAFETY: handler conferido em `iniciar` (hash dentro do handler); thread de script; sem célula de entrada.
        let r = unsafe { hook::call_native(base, n.rva, &[]) };
        r[0] & 0xFF != 0
    }

    /// Chama o MESMO método virtual que 0x0447F5E0 chama (slot +0x48 de `[[global]+8]`), depois de conferir que o
    /// alvo está dentro de .text. `None` se qualquer passo falhar.
    fn achar_objeto(base: u64, v: &mut Vivo) -> Option<u64> {
        let mem = crate::win::SelfMem;
        let plausivel = |p: u64| p >= 0x1_0000 && p < 0x7FFF_FFFF_0000;
        let g = mem.u64(base + OBJ_GLOBAL as u64).filter(|p| plausivel(*p))?;
        let q = mem.u64(g + 8).filter(|p| plausivel(*p))?;
        let vt = mem.u64(q).filter(|p| plausivel(*p))?;
        let alvo = mem.u64(vt + SLOT_GETTER).filter(|p| plausivel(*p))?;
        let rva = alvo.checked_sub(base)?;
        let (ini, fim) = crate::game::BUILD.text_rva;
        if rva < ini as u64 || rva >= fim as u64 {
            return None;
        }
        if !v.getter_logado {
            v.getter_logado = true;
            let bytes = mem.bytes(alvo, 24).map(|b| b.iter().map(|x| format!("{x:02x}")).collect::<String>());
            v.log.push(format!("autosave: metodo virtual +0x48 em RVA {rva:#010x} bytes {}", bytes.unwrap_or_default()));
        }
        // SAFETY: mesmo alvo e mesmo argumento (`this` = [[global]+8]) que o jogo usa em 0x0447F5E0; alvo dentro de .text.
        let f: unsafe extern "system" fn(u64) -> u64 = unsafe { std::mem::transmute(alvo as usize) };
        let obj = unsafe { f(q) };
        plausivel(obj).then_some(obj)
    }

    pub fn script_tick(base: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(v) = g.as_mut() else { return };
        if v.base != base {
            return;
        }
        let agora = v.inicio.elapsed().as_millis() as u64;
        if agora < v.proximo_ms {
            return;
        }
        v.proximo_ms = agora + INTERVALO_MS;
        let mut l = Leitura {
            habilitado: nativa(base, HABILITADO),
            enfileirado: nativa(base, ENFILEIRADO),
            pendente: nativa(base, PENDENTE),
            salvando: nativa(base, SALVANDO),
            byte: None,
        };
        let mut obj = None;
        if v.plano.cfg.nivel >= 2 {
            obj = achar_objeto(base, v);
            v.ultimo_obj = obj.or(v.ultimo_obj);
            l.byte = obj.and_then(|o| crate::win::SelfMem.u8(o + BYTE_OFF));
        }
        let mut linhas = Vec::new();
        let acoes = v.plano.passo(&l, &mut linhas);
        if v.log.len() < 256 {
            v.log.extend(linhas);
        }
        if let Some(o) = obj {
            for a in acoes {
                let Acao::EscreverByte(b) = a;
                // SAFETY: `o` acabou de ser devolvido pelo método virtual do jogo e `o + 0x410` foi lido (byte).
                unsafe { std::ptr::write_volatile((o + BYTE_OFF) as *mut u8, b) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    fn cfg(n: u8) -> Config {
        Config { nivel: n }
    }

    fn leit(byte: Option<u8>) -> Leitura {
        Leitura { habilitado: byte == Some(1), byte, ..Default::default() }
    }

    #[test]
    fn rva_salvando_bate_com_o_catalogo() {
        assert_eq!(SALVANDO.rva, 0x0446_00C0);
    }

    #[test]
    fn config_limita_a_2() {
        let mut c = Config::default();
        c.set("sem_autosave", "9");
        assert_eq!(c, cfg(2));
        c.set("sem_autosave", "x");
        assert_eq!(c, cfg(2));
        c.set("outra_coisa", "0");
        assert_eq!(c, cfg(2));
    }

    #[test]
    fn nivel0_nao_faz_nada() {
        let mut p = Plano::new(cfg(0));
        let mut log = vec![];
        assert!(p.passo(&leit(Some(1)), &mut log).is_empty());
        assert!(log.is_empty());
    }

    #[test]
    fn nivel1_so_loga_mudancas() {
        let mut p = Plano::new(cfg(1));
        let mut log = vec![];
        assert!(p.passo(&leit(None), &mut log).is_empty());
        assert!(p.passo(&leit(None), &mut log).is_empty());
        assert_eq!(log.len(), 1);
        let salvando = Leitura { salvando: true, ..leit(None) };
        assert!(p.passo(&salvando, &mut log).is_empty());
        assert_eq!(log.len(), 2);
        assert!(log[1].contains("salvando 1"));
    }

    #[test]
    fn nivel2_zera_so_quando_for_1_e_conta_religadas() {
        let mut p = Plano::new(cfg(2));
        let mut log = vec![];
        assert!(p.passo(&leit(Some(0)), &mut log).is_empty());
        assert_eq!(p.passo(&leit(Some(1)), &mut log), vec![Acao::EscreverByte(0)]);
        assert!(log.iter().any(|l| l.contains("NAO VERIFICADO")));
        assert_eq!(p.passo(&leit(Some(1)), &mut log), vec![Acao::EscreverByte(0)]);
        assert!(log.iter().any(|l| l.contains("religou o byte +0x410 (1 vezes)")));
    }

    #[test]
    fn devolve_so_se_o_6m_zerou() {
        let mut p = Plano::new(cfg(2));
        let mut log = vec![];
        assert_eq!(p.devolver(), None);
        p.passo(&leit(Some(0)), &mut log);
        assert_eq!(p.devolver(), None);
        p.passo(&leit(Some(1)), &mut log);
        assert_eq!(p.devolver(), Some(Acao::EscreverByte(1)));
        assert_eq!(p.devolver(), None);
    }

    #[test]
    fn confere_codigo_e_hashes() {
        let mut m = FakeMem::default();
        for (r, h) in CODIGO {
            m.put(0x1000 + r as u64, hex(h));
        }
        for n in TODAS {
            let mut code = vec![0u8; 0x100];
            code[0x20] = 0x48;
            code[0x21] = 0xB9;
            code[0x22..0x2A].copy_from_slice(&n.hash.to_le_bytes());
            m.put(0x1000 + n.rva as u64, code);
        }
        assert!(conferir(&m, 0x1000).is_ok());
        let mut m2 = FakeMem::default();
        m2.put(0x1000 + CODIGO[0].0 as u64, vec![0; 32]);
        assert!(conferir(&m2, 0x1000).unwrap_err().contains("0x0447f5e0"));
    }
}
