//! v147 `mapa_inteiro = 0|1` (padrão 1): tira a névoa (a parte cinza, "não descoberta") do mapa do ESC no mapa todo,
//! para todo jogador. `mapa_inteiro_hide_fow = 0|1` (padrão 1): também SET_MINIMAP_HIDE_FOW(1) a cada rodada.
//! NADA disto rodou no NOSSO jogo ainda.
//!
//! Fonte do método (fatos, não código): VI:MP (GPL-3.0) `client/mapreveal.h:18-22` e `docs/ENGINE-ADDRESSES.md:177-193`
//! ("método compartilhado na comunidade, 2026-12-15; não visto em jogo por eles"): o jogo descobre o mapa área por área;
//! toda área carregada fica numa tabela (capacidade em +0x0AB5D228, potência de 2; entradas de 16 bytes em +0x0AB5D230,
//! id da área em +0, 0 = vazio). Depois de `_SET_MINIMAP_FOW_SHOULD_UPDATE(1, mapa)` cada id vai para
//! `_SET_MINIMAP_FOW_REVEAL_SCRIPT_AREA(id, mapa)`, mapa = 0x36548962; 512 por quadro; de novo de tempos em tempos.
//! Hashes/RVAs: catálogo VISE `profiles/natives.1.0.2.1.json` (MAP::_SET_MINIMAP_FOW_SHOULD_UPDATE, ..._REVEAL_SCRIPT_AREA,
//! SET_MINIMAP_HIDE_FOW) e `docs/re-shards/hud-ui-camera-1.0.2.1.md:567-576`.
//!
//! MEDIDO NO ARQUIVO (exe e95020b2...8993, capstone, 2026-12-18):
//! - 0x044C2720 (handler 0xD914996C71387FF6): célula 0 = id (dword), célula 1 = hash (`mov ecx,[rax]; mov edx,[rax+8]`)
//!   -> 0x044EF3C0: `0x04F1F810(id)` acha a área; nula = nada; senão `0x02A76C50(gerente 0x017133C0, hash, [área+0x10])`.
//! - 0x04F1F810 = a busca na tabela: `mov r8d,[rip+..]` em 0x04F1F818 lê 0x0AB5D228 (capacidade, `dec` = máscara) e
//!   `mov rdx,[rip+..]` em 0x04F1F84C lê 0x0AB5D230 (entradas `shl 4` = 16 bytes; chave dword em +0, 0 = vazio; valor em
//!   +8). Os 67 primeiros bytes (com os dois deslocamentos) são conferidos ao vivo: se batem, os 2 endereços são esses.
//! - 0x02A76C50 procura o hash na tabela de camadas do gerente (+0x120/+0x128); hash desconhecido = nada. O PRÓPRIO jogo
//!   usa 0x36548962 fixo nessa tabela (`mov eax,0x36548962` em 0x02A60362 e 0x02A769FA): é a camada principal.
//! - 0x044C36E0 (0x0815AC2C9CD55EF4): células (bool, hash) -> 0x044EDEB0 -> 0x01B152C0: grava `[camada+0xD8] = bool`.
//! - 0x044C2820 (0x1B95E258670B3C14): célula 0 BOOL -> 0x044EF310 grava `[g_minimapa + 0x460]` (já em hud.rs:45);
//!   leitor achado: 0x022CD59B (com o byte ligado pula a conta de distância); efeito no mapa NÃO medido.
//! - Nenhum dos 3 handlers chama o handler do script atual (0x00A54D90) nem 0x04F61E80; todos pegam a trava do HUD
//!   (0x00004B40 / 0x04D9DAB0) como os scripts do jogo. Mesmo assim só chamamos no tick do story000 (thread de script real).
//!
//! Quando: o jogador existe (win.rs) e a tela não está preta nem carregando há 2 s -> rodada (512 áreas por tick).
//! Rodadas: 2 s depois de entrar, de novo 30 s depois (áreas que carregaram ao nascer) e depois a cada 2 min; toda vez
//! que o jogador some/tela preta e volta (morte, teleporte, carregamento) começa outra 2 s depois. É o "reaplicar se o
//! jogo cobrir de novo" (não há leitura de "está coberto" que valha para o mapa todo).
//! NÃO medido: se a tabela tem o mapa inteiro ou só o que está carregado perto (VI:MP repete por isso); efeito visível.

use crate::camera::Nat;

pub const ATUALIZAR: Nat = Nat { nome: "_SET_MINIMAP_FOW_SHOULD_UPDATE", hash: 0x0815_AC2C_9CD5_5EF4, rva: 0x044C_36E0 };
pub const REVELAR_AREA: Nat = Nat { nome: "_SET_MINIMAP_FOW_REVEAL_SCRIPT_AREA", hash: 0xD914_996C_7138_7FF6, rva: 0x044C_2720 };
pub const ESCONDER_FOW: Nat = Nat { nome: "SET_MINIMAP_HIDE_FOW", hash: 0x1B95_E258_670B_3C14, rva: 0x044C_2820 };
pub const TELA_PRETA: Nat = Nat { nome: "IS_SCREEN_FADED_OUT", hash: 0x20D0_07B8_0AB8_D37F, rva: 0x03CD_4910 };
pub const CARREGANDO: Nat = Nat { nome: "GET_IS_LOADING_SCREEN_ACTIVE", hash: 0x6F9A_64F3_8E2B_40A7, rva: 0x03CC_E040 };
pub const TODAS: [Nat; 5] = [ATUALIZAR, REVELAR_AREA, ESCONDER_FOW, TELA_PRETA, CARREGANDO];

/// A camada da névoa do mapa (VI:MP; o jogo usa o mesmo valor fixo em 0x02A60362/0x02A769FA).
pub const MAPA: u64 = 0x3654_8962;
pub const CAP_RVA: u32 = 0x0AB5_D228;
pub const TABELA_RVA: u32 = 0x0AB5_D230;
pub const ENTRADA: u64 = 16;
/// A busca do jogo nessa tabela; os bytes abaixo trazem os deslocamentos para CAP_RVA e TABELA_RVA.
pub const ACHAR_AREA: u32 = 0x04F1_F810;
pub const ACHAR_AREA_BYTES: [u8; 67] = [
    0x85, 0xC9, 0x0F, 0x84, 0xA5, 0x00, 0x00, 0x00, 0x44, 0x8B, 0x05, 0x09, 0xDA, 0xC3, 0x05, 0x45, 0x85, 0xC0, 0x0F, 0x84, 0x95,
    0x00, 0x00, 0x00, 0x89, 0xC8, 0x41, 0xFF, 0xC8, 0xC1, 0xE8, 0x10, 0x31, 0xC8, 0x69, 0xC0, 0x6B, 0xCA, 0xEB, 0x85, 0x89, 0xC2,
    0xC1, 0xEA, 0x0D, 0x31, 0xC2, 0x69, 0xD2, 0x35, 0xAE, 0xB2, 0xC2, 0x89, 0xD0, 0xC1, 0xE8, 0x10, 0x31, 0xD0, 0x48, 0x8B, 0x15,
    0xDD, 0xD9, 0xC3, 0x05,
];
/// Maior capacidade aceita (VI:MP usa o mesmo limite).
pub const CAP_MAX: u32 = 1 << 22;

pub const POR_TICK: u32 = 512;
/// v189 (desempenho): no máximo isto de `_SET_MINIMAP_FOW_REVEAL_SCRIPT_AREA` por tick do story000. MEDIDO no log de
/// 20/12 (sixm-client.log): rodada de 9164 áreas em 32 ticks = ~280 ms no quadro, pior tick 19,3 ms (~22-66 us por
/// chamada) = travada visível a cada rodada (2 s depois de entrar, 30 s depois e depois de cada tela preta/morte).
/// Com 32 por tick o pior tick fica em ~1-2 ms e a rodada leva ~290 ticks (~5 s a 60 quadros); o resultado é o mesmo.
pub const REVELAR_POR_TICK: u32 = 32;
pub const ESPERA_MS: u64 = 2_000;
pub const SEGUNDA_MS: u64 = 30_000;
pub const DE_NOVO_MS: u64 = 120_000;
/// Tabela ilegível: tenta de novo depois disso; depois de FALHAS_MAX seguidas, para na sessão.
pub const FALHA_MS: u64 = 10_000;
pub const FALHAS_MAX: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub ligado: bool,
    pub hide_fow: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { ligado: true, hide_fow: true }
    }
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        let b = match v.trim() {
            "0" => false,
            "1" => true,
            _ => return false,
        };
        match k.trim() {
            "mapa_inteiro" => self.ligado = b,
            "mapa_inteiro_hide_fow" => self.hide_fow = b,
            _ => return false,
        }
        true
    }
}

/// O que o plano precisa do jogo (testável sem o jogo).
pub trait Mundo {
    fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4];
    /// (capacidade, ponteiro das entradas) lidos agora; None = ilegível ou fora do esperado.
    fn tabela(&mut self) -> Option<(u32, u64)>;
    /// Os ids das entradas `de..de+n`.
    fn ids(&mut self, ptr: u64, de: u32, n: u32) -> Option<Vec<u32>>;
}

pub fn tabela_ok(cap: u32, ptr: u64) -> bool {
    cap != 0 && cap <= CAP_MAX && cap.is_power_of_two() && ptr >= 0x10000
}

#[derive(Clone, Debug, PartialEq)]
struct Rodada {
    cap: u32,
    ptr: u64,
    i: u32,
    ids: u32,
    recomecos: u32,
}

#[derive(Debug, Default)]
pub struct Plano {
    pub hide_fow: bool,
    desde: Option<u64>,
    prox: u64,
    rodada: Option<Rodada>,
    pub rodadas: u32,
    falhas: u32,
    pub parado: bool,
}

impl Plano {
    pub fn new(hide_fow: bool) -> Self {
        Plano { hide_fow, ..Default::default() }
    }

    fn fora(&mut self) {
        self.desde = None;
        self.rodada = None;
        if self.rodadas > 0 {
            // voltou ao mundo (morte, teleporte, carregamento): outra rodada 2 s depois
            self.prox = 0;
        }
    }

    /// `jogador`: o ped local existe (win.rs). Chamado no tick do story000.
    pub fn tick(&mut self, agora: u64, jogador: bool, m: &mut dyn Mundo) -> Vec<String> {
        let mut log = Vec::new();
        if self.parado {
            return log;
        }
        if !jogador {
            self.fora();
            return log;
        }
        let preto = m.chamar(TELA_PRETA, &[])[0] & 0xFF != 0;
        let carregando = m.chamar(CARREGANDO, &[])[0] & 0xFF != 0;
        if preto || carregando {
            self.fora();
            return log;
        }
        let desde = *self.desde.get_or_insert(agora);
        if agora.saturating_sub(desde) < ESPERA_MS {
            return log;
        }
        if self.rodada.is_none() {
            if agora < self.prox {
                return log;
            }
            let Some((cap, ptr)) = m.tabela() else {
                self.falhas += 1;
                if self.falhas >= FALHAS_MAX {
                    self.parado = true;
                    log.push(format!("mapa_inteiro: PARADO: tabela de areas ilegivel {} vezes seguidas; o mapa fica como o jogo deixar", self.falhas));
                } else {
                    self.prox = agora + FALHA_MS;
                    log.push(format!("mapa_inteiro: tabela de areas ilegivel (tentativa {}/{}); de novo em {} s", self.falhas, FALHAS_MAX, FALHA_MS / 1000));
                }
                return log;
            };
            self.falhas = 0;
            m.chamar(ATUALIZAR, &[1, MAPA]);
            if self.hide_fow {
                m.chamar(ESCONDER_FOW, &[1]);
            }
            self.rodada = Some(Rodada { cap, ptr, i: 0, ids: 0, recomecos: 0 });
        }
        let mut r = self.rodada.take().expect("rodada");
        // a tabela pode crescer/mudar de lugar entre ticks: confere toda vez
        match m.tabela() {
            Some((cap, ptr)) if (cap, ptr) == (r.cap, r.ptr) => {}
            Some((cap, ptr)) => {
                r = Rodada { cap, ptr, i: 0, ids: 0, recomecos: r.recomecos + 1 };
                if r.recomecos <= 3 {
                    log.push(format!("mapa_inteiro: a tabela mudou no meio da rodada (agora {cap} entradas); recomeca do zero"));
                }
            }
            None => {
                self.prox = agora + FALHA_MS;
                log.push("mapa_inteiro: tabela sumiu no meio da rodada; de novo em 10 s".into());
                return log;
            }
        }
        let n = POR_TICK.min(r.cap - r.i);
        let Some(ids) = m.ids(r.ptr, r.i, n) else {
            self.prox = agora + FALHA_MS;
            log.push(format!("mapa_inteiro: leitura das entradas {}..{} falhou; de novo em 10 s", r.i, r.i + n));
            return log;
        };
        // v189: no máximo REVELAR_POR_TICK chamadas; as entradas que sobraram ficam para o próximo tick
        let (mut usadas, mut feitas) = (0u32, 0u32);
        for id in ids {
            if feitas >= REVELAR_POR_TICK {
                break;
            }
            usadas += 1;
            if id != 0 {
                m.chamar(REVELAR_AREA, &[id as u64, MAPA]);
                r.ids += 1;
                feitas += 1;
            }
        }
        r.i += usadas;
        if r.i < r.cap {
            self.rodada = Some(r);
            return log;
        }
        self.rodadas += 1;
        let espera = if self.rodadas == 1 { SEGUNDA_MS } else { DE_NOVO_MS };
        self.prox = agora + espera;
        if self.rodadas <= 3 || self.rodadas % 10 == 0 {
            log.push(format!(
                "mapa_inteiro: rodada {}: nevoa tirada de {} areas (tabela de {}){}; de novo em {} s",
                self.rodadas,
                r.ids,
                r.cap,
                if self.hide_fow { " + SET_MINIMAP_HIDE_FOW(1)" } else { "" },
                espera / 1000
            ));
        }
        log
    }
}

/// v189 (desempenho): "este tick é do story000?" sem 2 leituras de memória (ReadProcessMemory) por módulo por tick.
/// MEDIDO no log de 20/12: o gancho do interpretador roda ~3500 vezes/s; mundo_vazio e mapa_inteiro liam cada um
/// `[arg+8]` e o nome em +0x2B8 em TODA chamada (4 chamadas ao sistema por tick, ~12-15 ms/s no slot "proprio").
/// Agora: 1 leitura (`[arg+8]`, o objeto do thread) e o nome só de objeto ainda não visto. Os objetos do pool ficam no
/// mesmo lugar; a resposta guardada é esquecida a cada `RENOVAR` consultas (~0,6 s) porque o slot pode ganhar outro script.
/// Um "sim" velho só chama os módulos, que conferem o nome de novo; um "não" velho atrasa no máximo ~0,6 s.
pub struct CacheStory {
    story: std::sync::atomic::AtomicU64,
    nao: [std::sync::atomic::AtomicU64; CACHE_NAO],
}

pub const STORY000: u32 = 0x5B5E_EFFE;
pub const CACHE_NAO: usize = 32;
pub const RENOVAR: u64 = 2048;

impl Default for CacheStory {
    fn default() -> Self {
        Self::new()
    }
}

impl CacheStory {
    pub const fn new() -> Self {
        CacheStory { story: std::sync::atomic::AtomicU64::new(0), nao: [const { std::sync::atomic::AtomicU64::new(0) }; CACHE_NAO] }
    }

    fn esquecer(&self) {
        use std::sync::atomic::Ordering::Relaxed;
        self.story.store(0, Relaxed);
        for n in &self.nao {
            n.store(0, Relaxed);
        }
    }

    /// `a` = argumento do interpretador; `tick` = um contador que anda (o do gancho).
    pub fn e_story(&self, m: &dyn crate::mem::Mem, a: u64, tick: u64) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        if a == 0 {
            return false;
        }
        if tick.is_multiple_of(RENOVAR) {
            self.esquecer();
        }
        let Some(p) = m.u64(a + crate::game::scripts::ARG_THREAD).filter(|p| *p > 0x10000 && *p % 8 == 0) else { return false };
        if p == self.story.load(Relaxed) {
            return true;
        }
        let i = (crate::proprio::fmix32((p >> 3) as u32) as usize) % CACHE_NAO;
        if self.nao[i].load(Relaxed) == p {
            return false;
        }
        let s = m.u32(p + crate::game::scripts::T_NAME) == Some(STORY000);
        if s {
            self.story.store(p, Relaxed);
        } else {
            self.nao[i].store(p, Relaxed);
        }
        s
    }
}

/// Confere o código da busca da tabela (prova os 2 endereços) ao vivo.
pub fn conferir_tabela(mem: &dyn crate::mem::Mem, base: u64) -> bool {
    mem.bytes(base + ACHAR_AREA as u64, ACHAR_AREA_BYTES.len()).is_some_and(|b| b == ACHAR_AREA_BYTES)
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
        inicio: Instant,
        log: Vec<String>,
    }
    static PRONTO: AtomicBool = AtomicBool::new(false);
    static JOGADOR: AtomicBool = AtomicBool::new(false);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);

    struct Real {
        base: u64,
    }
    impl Mundo for Real {
        fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4] {
            // SAFETY: handlers conferidos (hash) em `iniciar`; células como medido no cabeçalho; tick do story000.
            unsafe { hook::call_native(self.base, n.rva, celulas) }
        }
        fn tabela(&mut self) -> Option<(u32, u64)> {
            let m = crate::win::SelfMem;
            let cap = m.u32(self.base + CAP_RVA as u64)?;
            let ptr = m.u64(self.base + TABELA_RVA as u64)?;
            tabela_ok(cap, ptr).then_some((cap, ptr))
        }
        fn ids(&mut self, ptr: u64, de: u32, n: u32) -> Option<Vec<u32>> {
            let b = crate::win::SelfMem.bytes(ptr + de as u64 * ENTRADA, (n as u64 * ENTRADA) as usize)?;
            Some(b.chunks_exact(ENTRADA as usize).map(|e| u32::from_le_bytes([e[0], e[1], e[2], e[3]])).collect())
        }
    }

    pub fn iniciar(cfg: &Config, mem: &dyn Mem, base: u64) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        if !cfg.ligado {
            return vec!["mapa_inteiro: desligado (mapa_inteiro=0)".into()];
        }
        if let Some(n) = TODAS.iter().find(|n| !crate::cru::conferir_hash(mem, base, n.rva, n.hash)) {
            return vec![format!("mapa_inteiro: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome)];
        }
        if !conferir_tabela(mem, base) {
            return vec![format!("mapa_inteiro: PARADO: a busca da tabela de areas ({:#010x}) nao bate com o arquivo", ACHAR_AREA)];
        }
        if let Ok(mut e) = ESTADO.lock() {
            *e = Some(Vivo { plano: Plano::new(cfg.hide_fow), inicio: Instant::now(), log: Vec::new() });
        }
        PRONTO.store(true, Ordering::Release);
        vec![format!(
            "mapa_inteiro: ligado (hide_fow {}); 2 s depois de entrar no mundo tira a nevoa de todas as areas (512 por tick no story000)",
            cfg.hide_fow as u8
        )]
    }

    pub fn parar() {
        PRONTO.store(false, Ordering::Release);
    }

    /// win.rs: o ped local existe (posição lida).
    pub fn jogador(sim: bool) {
        JOGADOR.store(sim, Ordering::Release);
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|v| std::mem::take(&mut v.log))).unwrap_or_default()
    }

    pub fn script_tick(base: u64, a: u64) {
        if !PRONTO.load(Ordering::Acquire) || a == 0 {
            return;
        }
        let m = crate::win::SelfMem;
        let story = m
            .u64(a + crate::game::scripts::ARG_THREAD)
            .filter(|p| *p > 0x10000 && *p % 8 == 0)
            .and_then(|p| m.u32(p + crate::game::scripts::T_NAME))
            == Some(0x5B5E_EFFE);
        if !story {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(v) = g.as_mut() else { return };
        let agora = v.inicio.elapsed().as_millis() as u64;
        let l = v.plano.tick(agora, JOGADOR.load(Ordering::Acquire), &mut Real { base });
        if v.log.len() < 64 {
            v.log.extend(l);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Falso {
        preto: bool,
        tabela: Option<(u32, u64)>,
        ids: Vec<u32>,
        feitas: Vec<(&'static str, Vec<u64>)>,
    }
    impl Falso {
        fn new(cap: u32) -> Self {
            let ids = (0..cap).map(|i| if i % 3 == 0 { 0 } else { 1000 + i }).collect();
            Falso { preto: false, tabela: Some((cap, 0x1_0000_0000)), ids, feitas: Vec::new() }
        }
        fn reveladas(&self) -> usize {
            self.feitas.iter().filter(|f| f.0 == REVELAR_AREA.nome).count()
        }
    }
    impl Mundo for Falso {
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            if n == TELA_PRETA {
                return [self.preto as u64, 0, 0, 0];
            }
            if n == CARREGANDO {
                return [0; 4];
            }
            self.feitas.push((n.nome, c.to_vec()));
            [0; 4]
        }
        fn tabela(&mut self) -> Option<(u32, u64)> {
            self.tabela
        }
        fn ids(&mut self, _p: u64, de: u32, n: u32) -> Option<Vec<u32>> {
            Some(self.ids[de as usize..(de + n) as usize].to_vec())
        }
    }

    fn esperados(cap: u32) -> usize {
        (0..cap).filter(|i| i % 3 != 0).count()
    }

    #[test]
    fn chaves() {
        let mut c = Config::default();
        assert!(c.ligado && c.hide_fow, "padrao ligado");
        assert!(c.set("mapa_inteiro", "0") && !c.ligado);
        assert!(c.set("mapa_inteiro_hide_fow", "0") && !c.hide_fow);
        assert!(!c.set("mapa_inteiro", "2"));
        assert!(!c.set("outra", "1"));
        assert!(crate::servidor_cfg::do_servidor("mapa_inteiro") && crate::servidor_cfg::do_servidor("mapa_inteiro_hide_fow"));
    }

    #[test]
    fn espera_jogador_e_2s_e_faz_tudo() {
        let mut p = Plano::new(true);
        let mut j = Falso::new(1300);
        assert!(p.tick(0, false, &mut j).is_empty() && j.feitas.is_empty(), "sem jogador nada");
        p.tick(100, true, &mut j);
        p.tick(100 + ESPERA_MS - 1, true, &mut j);
        assert!(j.feitas.is_empty(), "espera 2 s");
        p.tick(100 + ESPERA_MS, true, &mut j);
        assert_eq!(j.feitas[0], (ATUALIZAR.nome, vec![1, MAPA]));
        assert_eq!(j.feitas[1], (ESCONDER_FOW.nome, vec![1]));
        assert_eq!(j.feitas[2].0, REVELAR_AREA.nome);
        assert_eq!(j.feitas[2].1, vec![1001, MAPA]);
        let mut t = 100 + ESPERA_MS;
        let mut l = Vec::new();
        while p.rodadas == 0 {
            t += 16;
            l.extend(p.tick(t, true, &mut j));
        }
        assert_eq!(j.reveladas(), esperados(1300), "todas as areas nao vazias, nenhuma 0");
        assert!(j.feitas.iter().filter(|f| f.0 == REVELAR_AREA.nome).all(|f| f.1[0] != 0 && f.1[1] == MAPA));
        assert!(l.iter().any(|x| x.contains("rodada 1") && x.contains(&format!("{} areas", esperados(1300)))), "{l:?}");
    }

    #[test]
    fn por_tick_no_maximo_512() {
        let mut p = Plano::new(false);
        let mut j = Falso::new(4096);
        p.tick(0, true, &mut j);
        p.tick(ESPERA_MS, true, &mut j);
        assert!(j.reveladas() <= POR_TICK as usize);
        assert!(!j.feitas.iter().any(|f| f.0 == ESCONDER_FOW.nome), "hide_fow 0: nao chama");
    }

    #[test]
    fn por_tick_no_maximo_revelar_por_tick_e_nada_pulado() {
        // v189: o pior tick do log (19 ms) vinha de ~300 chamadas num tick só; agora no máximo REVELAR_POR_TICK
        let mut p = Plano::new(false);
        let mut j = Falso::new(16384);
        p.tick(0, true, &mut j);
        let mut t = ESPERA_MS;
        let mut ticks = 0;
        while p.rodadas == 0 {
            let antes = j.reveladas();
            p.tick(t, true, &mut j);
            assert!(j.reveladas() - antes <= REVELAR_POR_TICK as usize);
            t += 16;
            ticks += 1;
            assert!(ticks < 100_000);
        }
        assert_eq!(j.reveladas(), esperados(16384), "todas, nenhuma repetida");
        let mut ids: Vec<u64> = j.feitas.iter().filter(|f| f.0 == REVELAR_AREA.nome).map(|f| f.1[0]).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "nenhuma area duas vezes na mesma rodada");
    }

    /// Roda ticks de 16 ms a partir de `t` até a rodada `n` acabar; devolve o tempo do último tick.
    fn ate_rodada(p: &mut Plano, j: &mut Falso, mut t: u64, n: u32) -> u64 {
        while p.rodadas < n {
            p.tick(t, true, j);
            if p.rodadas >= n {
                break;
            }
            t += 16;
        }
        t
    }

    #[test]
    fn rodadas_de_novo_e_ao_voltar() {
        let mut p = Plano::new(true);
        let mut j = Falso::new(512);
        p.tick(0, true, &mut j);
        let fim1 = ate_rodada(&mut p, &mut j, ESPERA_MS, 1);
        assert_eq!(p.rodadas, 1);
        let n1 = j.feitas.len();
        p.tick(fim1 + SEGUNDA_MS - 1, true, &mut j);
        assert_eq!(j.feitas.len(), n1, "segunda so 30 s depois");
        let t = ate_rodada(&mut p, &mut j, fim1 + SEGUNDA_MS, 2);
        assert_eq!(p.rodadas, 2);
        p.tick(t + DE_NOVO_MS - 1, true, &mut j);
        assert_eq!(p.rodadas, 2);
        // tela preta (morte/teleporte): ao voltar, nova rodada 2 s depois, sem esperar os 2 min
        j.preto = true;
        p.tick(t + 1000, true, &mut j);
        j.preto = false;
        p.tick(t + 2000, true, &mut j);
        assert_eq!(p.rodadas, 2);
        ate_rodada(&mut p, &mut j, t + 2000 + ESPERA_MS, 3);
        assert_eq!(p.rodadas, 3);
    }

    #[test]
    fn cache_story_le_menos_e_acerta() {
        use std::cell::Cell;
        struct Contada {
            m: crate::mem::FakeMem,
            leituras: Cell<u32>,
        }
        impl crate::mem::Mem for Contada {
            fn read(&self, addr: u64, out: &mut [u8]) -> bool {
                self.leituras.set(self.leituras.get() + 1);
                self.m.read(addr, out)
            }
        }
        let (story_arg, outro_arg, story_obj, outro_obj) = (0x2_0000_0000u64, 0x2_0000_1000u64, 0x1_3013_6a10u64, 0x1_3013_6fa0u64);
        let mut m = crate::mem::FakeMem::default();
        m.put_u64(story_arg + crate::game::scripts::ARG_THREAD, story_obj);
        m.put_u64(outro_arg + crate::game::scripts::ARG_THREAD, outro_obj);
        m.put(story_obj + crate::game::scripts::T_NAME, STORY000.to_le_bytes().to_vec());
        m.put(outro_obj + crate::game::scripts::T_NAME, 0x1234_5678u32.to_le_bytes().to_vec());
        let m = Contada { m, leituras: Cell::new(0) };
        let c = CacheStory::new();
        assert!(!c.e_story(&m, 0, 1), "arg 0");
        assert!(c.e_story(&m, story_arg, 1) && !c.e_story(&m, outro_arg, 2));
        let antes = m.leituras.get();
        for t in 3..1000 {
            assert!(c.e_story(&m, story_arg, t));
            assert!(!c.e_story(&m, outro_arg, t));
        }
        assert_eq!(m.leituras.get() - antes, 2 * 997, "1 leitura por consulta (antes: 2 por modulo)");
        // o slot ganhou outro script: depois de RENOVAR consultas a resposta muda
        let mut m2 = crate::mem::FakeMem::default();
        m2.put_u64(story_arg + crate::game::scripts::ARG_THREAD, story_obj);
        m2.put(story_obj + crate::game::scripts::T_NAME, 0x9999u32.to_le_bytes().to_vec());
        assert!(c.e_story(&m2, story_arg, 1001), "sim velho (os modulos conferem o nome de novo)");
        assert!(!c.e_story(&m2, story_arg, RENOVAR * 3), "esquecido a cada RENOVAR");
        // ilegível = não
        assert!(!c.e_story(&crate::mem::FakeMem::default(), story_arg, 5));
    }

    #[test]
    fn tabela_ruim_para_depois_de_3() {
        let mut p = Plano::new(true);
        let mut j = Falso::new(512);
        j.tabela = None;
        let mut t = 0;
        p.tick(t, true, &mut j);
        let mut l = Vec::new();
        for _ in 0..10 {
            t += FALHA_MS + ESPERA_MS;
            l.extend(p.tick(t, true, &mut j));
        }
        assert!(p.parado && j.feitas.is_empty());
        assert!(l.last().unwrap().contains("PARADO"));
        assert!(!tabela_ok(0, 0x10000) && !tabela_ok(3, 0x10000) && !tabela_ok(CAP_MAX * 2, 0x10000) && !tabela_ok(8, 0x100));
        assert!(tabela_ok(8192, 0x1_0000_0000));
    }

    #[test]
    fn tabela_mudou_recomeca() {
        let mut p = Plano::new(true);
        let mut j = Falso::new(2048);
        p.tick(0, true, &mut j);
        p.tick(ESPERA_MS, true, &mut j);
        j.tabela = Some((2048, 0x2_0000_0000));
        let primeira = j.reveladas();
        assert_eq!(primeira, REVELAR_POR_TICK as usize);
        let l = p.tick(ESPERA_MS + 16, true, &mut j);
        assert!(l.iter().any(|x| x.contains("mudou")));
        let mut t = ESPERA_MS + 16;
        while p.rodadas == 0 {
            t += 16;
            p.tick(t, true, &mut j);
        }
        // a 1a fatia (antes da mudança) + a rodada inteira de novo
        assert_eq!(j.reveladas(), primeira + esperados(2048));
    }

    #[test]
    fn nativas_e_bytes() {
        for n in TODAS {
            assert!(n.rva >= crate::game::BUILD.text_rva.0 && n.rva < crate::game::BUILD.text_rva.1, "{}", n.nome);
            assert_ne!(n.rva, 0x022D_3120, "nunca PLAYER_ID");
        }
        assert_eq!((ESCONDER_FOW.hash, ESCONDER_FOW.rva), (crate::hud::ESCONDER_FOW.hash, crate::hud::ESCONDER_FOW.rva));
        assert_eq!((TELA_PRETA.hash, TELA_PRETA.rva), (crate::primeira::TELA_PRETA.hash, crate::primeira::TELA_PRETA.rva));
        assert_eq!((CARREGANDO.hash, CARREGANDO.rva), (crate::primeira::CARREGANDO.hash, crate::primeira::CARREGANDO.rva));
        // os deslocamentos rip-relativos nos bytes apontam para CAP_RVA e TABELA_RVA
        let d = |o: usize| i32::from_le_bytes(ACHAR_AREA_BYTES[o..o + 4].try_into().unwrap()) as i64;
        assert_eq!(ACHAR_AREA as i64 + 0x0F + d(0x0B), CAP_RVA as i64);
        assert_eq!(ACHAR_AREA as i64 + 0x43 + d(0x3F), TABELA_RVA as i64);
        let mut mem = crate::mem::FakeMem::default();
        mem.put(0x1_4000_0000 + ACHAR_AREA as u64, ACHAR_AREA_BYTES.to_vec());
        assert!(conferir_tabela(&mem, 0x1_4000_0000));
        let mut ruim = ACHAR_AREA_BYTES.to_vec();
        ruim[0x0B] ^= 1;
        let mut mem2 = crate::mem::FakeMem::default();
        mem2.put(0x1_4000_0000 + ACHAR_AREA as u64, ruim);
        assert!(!conferir_tabela(&mem2, 0x1_4000_0000));
    }
}
