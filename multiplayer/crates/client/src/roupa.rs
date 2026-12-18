//! v140: roupa por HASH DE ITEM (o GTA VI não tem drawable/texture). NADA disto rodou no jogo ainda.
//!
//! Lua: `SixmWearItem(hash)`, `SixmRemoveItem(hash)`, `SixmGetWornItems()` (scripts.rs).
//!
//! Nativas (hash e RVA do VISE `profiles/natives.1.0.2.1.json` e do NativeDB do ViceHook
//! `tools/data/vicehook-nativedb-1794606036.json`; conferidas NO ARQUIVO (capstone, exe e95020b2...8993): cada
//! handler grava o próprio hash no caminho de contagem negativa e a árvore de 4 níveis não chega em 0x00A54D90 /
//! 0x04F61E80 / 0x04F61F00; e conferidas de novo na imagem viva por `iniciar` antes de qualquer chamada):
//! - `_0x33E80177B03DA5B6` (INVENTORY::_APPLY_INVENTORY_ITEM_TO_PED), RVA 0x03E82A30: células 0..1 = Ped (16 bytes),
//!   2 = bytes 0..7 da chave (u64 em +0x10), 3 = bytes 8..11 (u32 em +0x18), 4 = BOOL (+0x20 != 0) -> BOOL (u8).
//!   Kerosene `research/wardrobe/NOTES.md` (MIT): impl 0x03EB8F90 acha o ped, confere a chave (0x00369730) e põe a
//!   peça já CARREGADA (0x019E4E60, modo 2 - flag); TRUE = modo 1, como o próprio jogo.
//! - `_0xD91AA37E72B91618` (PED::_REMOVE_OUTFIT_KIT_FROM_PED), RVA 0x03E8F1D0: células 0..1 = Ped, 2 = u32 item.
//!   Kerosene NOTES: tira o item (0x019E50C0) se ele está no banco de itens do tipo do ped.
//! - `_0xAFA09F8BEEEE7FB7` (MISC::_GET_APPEARANCE_OF_OUTFIT_COLLECTION), RVA 0x03E84BB0: célula 0 = u32 coleção ->
//!   12 bytes (resultado célula 0 = bytes 0..7, célula 1 = bytes 8..11).
//! - `_0xFCB8DFE9665755DB` (MISC::_HAS_OUTFIT_REQUEST_LOADED), RVA 0x03E89020: células 0..1 = os 12 bytes -> BOOL.
//!   Estas duas + vestir com BOOL falso = receita do VI:MP `client/outfitsync.h:73-84` (portada do ReVIved; GPL, só o
//!   fato): criar -> encher -> pedir -> esperar até 10 s -> aplicar -> manter 8 s -> soltar (`client/outfit.h:310-311`).
//!
//! Chave de UMA peça (Kerosene `src/metaped.cpp:29-31,49` e NOTES "0x01A67930 BuildItemKey", MIT): bytes 0..3 item,
//! 4..7 pacote (0 = padrão 0x44E21C90), byte 8 = (sexo << 4) | 1, byte 9 = 0, byte 10 = 0x0F (todos os LOD), byte 11 =
//! 0xFF. Sexo do corpo: 0 = feminino (Lucia), 1 = masculino (Jason) ("Body 0 = female in game", NOTES). Os itens que
//! o jogo põe numa coleção já vêm como `item | pacote << 32` (look.rs: 0x44E21C90_xxxxxxxx), então os 8 primeiros
//! bytes da chave = o item como o multiSIX já guarda.
//!
//! Vestir (um pedido por vez, no tick de script de verdade, porque a busca precisa do token do programa):
//! 1. sabendo o sexo (Jason/Lucia por `_GET_PLAYER_CHARACTER_HASH`), tenta pôr direto (peça já carregada);
//! 2. senão: coleção com o item -> `_FETCH_OUTFIT_COLLECTION_KITS_ASYNC` (carrega; usa 1 dos 96 seguradores de tarefa
//!    da sessão, spawn.rs) -> tenta pôr direto de novo -> senão o pedido da coleção (AFA0) até carregar (FCB8) e
//!    aplica com BOOL falso (receita do VI:MP) -> segura 8 s -> solta a coleção.
//! Tirar: a nativa direto. NÃO MEDIDO: se a peça nova tira a antiga do mesmo lugar (Kerosene diz que não: o
//! rp-roupas tira a antiga antes de pôr a nova) e se a chave montada por nós passa na conferência do jogo.

use std::collections::VecDeque;
use std::sync::Mutex;

pub const PACOTE_PADRAO: u32 = 0x44E2_1C90;
pub const JASON: u32 = 0x072B_3FF4;
pub const LUCIA: u32 = 0xD058_819F;

/// (nome, hash, RVA)
pub type Nat = crate::hud::Nat;
pub const VESTIR: Nat = Nat { nome: "_APPLY_INVENTORY_ITEM_TO_PED", hash: 0x33E8_0177_B03D_A5B6, rva: 0x03E8_2A30 };
pub const TIRAR: Nat = Nat { nome: "_REMOVE_OUTFIT_KIT_FROM_PED", hash: 0xD91A_A37E_72B9_1618, rva: 0x03E8_F1D0 };
pub const PEDIDO_DA_COLECAO: Nat = Nat { nome: "_GET_APPEARANCE_OF_OUTFIT_COLLECTION", hash: 0xAFA0_9F8B_EEEE_7FB7, rva: 0x03E8_4BB0 };
pub const PEDIDO_CARREGADO: Nat = Nat { nome: "_HAS_OUTFIT_REQUEST_LOADED", hash: 0xFCB8_DFE9_6657_55DB, rva: 0x03E8_9020 };
pub const NOVA_COLECAO: Nat = Nat { nome: "_REQUEST_OUTFIT_COLLECTION", hash: 0xF3C8_7E2F_9F2F_F6B1, rva: 0x03E8_F4A0 };
pub const POR_NA_COLECAO: Nat = Nat { nome: "_INSERT_OUTFIT_COLLECTION_ITEM", hash: 0x7022_29C7_0178_11F7, rva: 0x03E8_2810 };
pub const SOLTAR_COLECAO: Nat = Nat { nome: "_RELEASE_OUTFIT_COLLECTION", hash: 0x8D7F_C247_5110_7432, rva: 0x03E8_EE50 };
pub const BUSCAR_COLECAO: Nat = Nat { nome: "_FETCH_OUTFIT_COLLECTION_KITS_ASYNC", hash: 0x7CB2_C442_17AD_78A0, rva: 0x03E8_40E0 };
pub const TODAS: [Nat; 10] = [
    VESTIR,
    TIRAR,
    PEDIDO_DA_COLECAO,
    PEDIDO_CARREGADO,
    NOVA_COLECAO,
    POR_NA_COLECAO,
    SOLTAR_COLECAO,
    BUSCAR_COLECAO,
    crate::protagonista::GET_PLAYER_CHARACTER_HASH,
    crate::protagonista::PLAYER_PED_ID,
];

pub const CARREGAR_MS: u64 = 10_000;
pub const SEGURAR_MS: u64 = 8_000;
pub const FILA_MAX: usize = 32;

/// Item: `0x1234ABCD`, `1234abcd`, `0x44E21C90_1234ABCD` ou número. 0 não vale.
pub fn item_de_texto(s: &str) -> Option<u64> {
    let t = s.trim().replace('_', "");
    let v = match t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        Some(h) => u64::from_str_radix(h, 16).ok()?,
        None if t.chars().all(|c| c.is_ascii_digit()) => t.parse().ok()?,
        None => u64::from_str_radix(&t, 16).ok()?,
    };
    (v as u32 != 0).then_some(v)
}

/// Item com pacote: sem pacote nos 32 bits de cima, o padrão (0x44E21C90).
pub fn com_pacote(item: u64) -> u64 {
    if item >> 32 == 0 {
        item | (PACOTE_PADRAO as u64) << 32
    } else {
        item
    }
}

/// Sexo do corpo pelo protagonista: Jason 1, Lucia 0.
pub fn sexo_de(personagem: u32) -> Option<u8> {
    match personagem {
        JASON => Some(1),
        LUCIA => Some(0),
        _ => None,
    }
}

/// Chave de 12 bytes de uma peça em 2 células (bytes 0..7, bytes 8..11).
pub fn chave(item: u64, sexo: u8) -> (u64, u64) {
    let b8 = ((sexo as u64 & 1) << 4) | 1;
    (com_pacote(item), 0xFF0F_0000 | b8)
}

/// Células de `_0x33E80177B03DA5B6`.
pub fn celulas_vestir(ped: [u64; 2], lo: u64, hi: u64, flag: bool) -> [u64; 5] {
    [ped[0], ped[1], lo, hi & 0xFFFF_FFFF, flag as u64]
}

/// Itens como o Lua recebe: "0x44E21C90ABCD1234".
pub fn hex(item: u64) -> String {
    format!("0x{item:016X}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pedido {
    Vestir(u64),
    Tirar(u64),
}

/// O que o jogo responde (trait para testar sem jogo).
pub trait Jogo {
    fn ped(&mut self) -> Option<[u64; 2]>;
    fn personagem(&mut self) -> u32;
    fn vestir(&mut self, ped: [u64; 2], lo: u64, hi: u64, flag: bool) -> bool;
    fn tirar(&mut self, ped: [u64; 2], item: u32);
    /// u32 da coleção (None: nenhuma livre).
    fn nova_colecao(&mut self) -> Option<u32>;
    fn por_na_colecao(&mut self, coll: u32, item: u64) -> bool;
    fn soltar(&mut self, coll: u32);
    /// Tarefa de busca (Err: motivo; Ok(None): este script não tem o token, tenta no próximo tick).
    fn buscar(&mut self, coll: u32) -> Result<Option<u64>, &'static str>;
    /// Some(true) pronta, Some(false) andando, None ilegível.
    fn tarefa_pronta(&mut self, task: u64) -> Option<bool>;
    fn pedido_da_colecao(&mut self, coll: u32) -> (u64, u64);
    fn carregado(&mut self, pedido: (u64, u64)) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Passo {
    Parado,
    Buscando { item: u64, coll: u32, task: u64, ate: u64 },
    Esperando { item: u64, coll: u32, pedido: (u64, u64), ate: u64 },
    Segurando { coll: u32, ate: u64 },
}

/// Fila e passos. `mudou` = vestiu/tirou algo (win.rs lê a roupa de novo e manda aos outros).
#[derive(Debug)]
pub struct Plano {
    fila: VecDeque<Pedido>,
    passo: Passo,
    pub log: Vec<String>,
    pub mudou: bool,
}

impl Default for Plano {
    fn default() -> Self {
        Plano { fila: VecDeque::new(), passo: Passo::Parado, log: Vec::new(), mudou: false }
    }
}

impl Plano {
    pub fn pedir(&mut self, p: Pedido) -> bool {
        if self.fila.len() >= FILA_MAX {
            return false;
        }
        self.fila.push_back(p);
        true
    }

    pub fn ocupado(&self) -> bool {
        !self.fila.is_empty() || self.passo != Passo::Parado
    }

    fn direto(&mut self, j: &mut dyn Jogo, ped: [u64; 2], item: u64) -> Option<bool> {
        Self::direto_com(j, ped, item)
    }

    fn direto_com(j: &mut dyn Jogo, ped: [u64; 2], item: u64) -> Option<bool> {
        let sexo = sexo_de(j.personagem())?;
        let (lo, hi) = chave(item, sexo);
        Some(j.vestir(ped, lo, hi, true))
    }

    pub fn tick(&mut self, agora: u64, j: &mut dyn Jogo) {
        self.passo = match self.passo {
            Passo::Parado => {
                let Some(p) = self.fila.pop_front() else { return };
                let Some(ped) = j.ped() else {
                    self.log.push(format!("roupa: {p:?} sem personagem; descartado"));
                    return;
                };
                match p {
                    Pedido::Tirar(item) => {
                        j.tirar(ped, item as u32);
                        self.mudou = true;
                        self.log.push(format!("roupa: tirar {:08X} pedido ao jogo", item as u32));
                        Passo::Parado
                    }
                    Pedido::Vestir(item) => {
                        if self.direto(j, ped, item) == Some(true) {
                            self.mudou = true;
                            self.log.push(format!("roupa: {} vestido direto (ja estava carregado)", hex(com_pacote(item))));
                            return;
                        }
                        let Some(coll) = j.nova_colecao() else {
                            self.log.push(format!("roupa: {} sem colecao livre", hex(item)));
                            return;
                        };
                        let dentro = j.por_na_colecao(coll, com_pacote(item));
                        match j.buscar(coll) {
                            Ok(Some(task)) => {
                                self.log.push(format!("roupa: {} carregando (colecao {coll:#x}, item aceito {}, tarefa {task:#x})", hex(com_pacote(item)), dentro as u8));
                                Passo::Buscando { item, coll, task, ate: agora + CARREGAR_MS }
                            }
                            Ok(None) => {
                                j.soltar(coll);
                                self.fila.push_front(p);
                                Passo::Parado
                            }
                            Err(why) => {
                                j.soltar(coll);
                                self.log.push(format!("roupa: {} recusado na busca: {why}", hex(item)));
                                Passo::Parado
                            }
                        }
                    }
                }
            }
            Passo::Buscando { item, coll, task, ate } => {
                if agora > ate {
                    j.soltar(coll);
                    self.log.push(format!("roupa: {} FALHOU: a busca passou de {} s", hex(item), CARREGAR_MS / 1000));
                    Passo::Parado
                } else if j.tarefa_pronta(task) != Some(true) {
                    Passo::Buscando { item, coll, task, ate }
                } else if j.ped().is_some_and(|ped| Self::direto_com(j, ped, item) == Some(true)) {
                    j.soltar(coll);
                    self.mudou = true;
                    self.log.push(format!("roupa: {} vestido (chave da peca, depois de carregar)", hex(com_pacote(item))));
                    Passo::Parado
                } else {
                    let pedido = j.pedido_da_colecao(coll);
                    self.log.push(format!("roupa: {} chave direta nao pegou; pedido da colecao {:016X}:{:08X}", hex(item), pedido.0, pedido.1 as u32));
                    Passo::Esperando { item, coll, pedido, ate: agora + CARREGAR_MS }
                }
            }
            Passo::Esperando { item, coll, pedido, ate } => {
                if agora > ate {
                    j.soltar(coll);
                    self.log.push(format!("roupa: {} FALHOU: o pedido da colecao nao carregou em {} s", hex(item), CARREGAR_MS / 1000));
                    Passo::Parado
                } else if !j.carregado(pedido) {
                    Passo::Esperando { item, coll, pedido, ate }
                } else {
                    let ok = j.ped().is_some_and(|ped| j.vestir(ped, pedido.0, pedido.1, false));
                    self.mudou |= ok;
                    self.log.push(format!("roupa: {} pedido da colecao aplicado: {}", hex(item), if ok { "ok" } else { "o jogo recusou" }));
                    Passo::Segurando { coll, ate: agora + SEGURAR_MS }
                }
            }
            Passo::Segurando { coll, ate } => {
                if agora < ate {
                    Passo::Segurando { coll, ate }
                } else {
                    j.soltar(coll);
                    Passo::Parado
                }
            }
        };
    }
}

/// Plano global + a última roupa lida do nosso personagem (win.rs `read_local_look`).
static PLANO: Mutex<Option<Plano>> = Mutex::new(None);
static USANDO: Mutex<Option<Vec<u64>>> = Mutex::new(None);
static PRONTO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Nativas conferidas na imagem (puppet.rs usa o mesmo para aplicar a roupa dos outros).
pub fn pronto() -> bool {
    PRONTO.load(std::sync::atomic::Ordering::Acquire)
}

/// Lua: pedido na fila. false se o cliente não está pronto ou a fila encheu.
pub fn pedir(p: Pedido) -> bool {
    if !pronto() && !cfg!(test) {
        return false;
    }
    PLANO.lock().map(|mut g| g.get_or_insert_with(Plano::default).pedir(p)).unwrap_or(false)
}

/// Testes: o que está na fila.
#[cfg(test)]
pub fn fila_para_teste() -> Vec<Pedido> {
    PLANO.lock().map(|mut g| g.take().map(|p| p.fila.into_iter().collect()).unwrap_or_default()).unwrap_or_default()
}

pub fn guardar_usando(itens: &[u64]) {
    if let Ok(mut g) = USANDO.lock() {
        *g = Some(itens.to_vec());
    }
}

/// Lua: a roupa lida por último (None antes da primeira leitura).
pub fn usando() -> Option<Vec<u64>> {
    USANDO.lock().ok().and_then(|g| g.clone())
}

/// win.rs: vestiu/tirou algo desde a última pergunta (lê a roupa de novo e manda aos outros).
pub fn tirar_mudou() -> bool {
    PLANO.try_lock().map(|mut g| g.as_mut().map(|p| std::mem::take(&mut p.mudou)).unwrap_or(false)).unwrap_or(false)
}

pub fn drenar() -> Vec<String> {
    PLANO.try_lock().map(|mut g| g.as_mut().map(|p| std::mem::take(&mut p.log)).unwrap_or_default()).unwrap_or_default()
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    static INICIO: Mutex<Option<Instant>> = Mutex::new(None);

    pub fn iniciar(mem: &dyn crate::mem::Mem, base: u64) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        if let Some(n) = TODAS.iter().find(|n| !crate::cru::conferir_hash(mem, base, n.rva, n.hash)) {
            return vec![format!("roupa: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome)];
        }
        PRONTO.store(true, Ordering::Release);
        vec!["roupa: 10 nativas conferidas; SixmWearItem/SixmRemoveItem ligados (nunca rodou no jogo)".into()]
    }

    struct Real {
        base: u64,
        thread: u64,
    }

    impl Real {
        fn c(&self, rva: u32, cel: &[u64]) -> [u64; 4] {
            // SAFETY: hashes conferidos em `iniciar`; células medidas no arquivo (topo do módulo); tick de script.
            unsafe { hook::call_native(self.base, rva, cel) }
        }
    }

    impl Jogo for Real {
        fn ped(&mut self) -> Option<[u64; 2]> {
            let p = self.c(crate::protagonista::PLAYER_PED_ID.rva, &[]);
            (p[0] != 0 || p[1] != 0).then_some([p[0], p[1]])
        }
        fn personagem(&mut self) -> u32 {
            self.c(crate::protagonista::GET_PLAYER_CHARACTER_HASH.rva, &[0])[0] as u32
        }
        fn vestir(&mut self, ped: [u64; 2], lo: u64, hi: u64, flag: bool) -> bool {
            self.c(VESTIR.rva, &celulas_vestir(ped, lo, hi, flag))[0] as u8 != 0
        }
        fn tirar(&mut self, ped: [u64; 2], item: u32) {
            self.c(TIRAR.rva, &[ped[0], ped[1], item as u64]);
        }
        fn nova_colecao(&mut self) -> Option<u32> {
            let c = self.c(NOVA_COLECAO.rva, &[])[0] as u32;
            (c != 0 && c & 0xFFFF != 0xFFFF).then_some(c)
        }
        fn por_na_colecao(&mut self, coll: u32, item: u64) -> bool {
            self.c(POR_NA_COLECAO.rva, &[coll as u64, item])[0] & 1 != 0
        }
        fn soltar(&mut self, coll: u32) {
            self.c(SOLTAR_COLECAO.rva, &[coll as u64]);
        }
        fn buscar(&mut self, coll: u32) -> Result<Option<u64>, &'static str> {
            match unsafe { crate::spawn::outfit_task(self.base, self.thread, coll, None) } {
                crate::spawn::Outcome::Queued { task, .. } => Ok(Some(task)),
                crate::spawn::Outcome::NoToken => Ok(None),
                crate::spawn::Outcome::Refused(w) => Err(w),
            }
        }
        fn tarefa_pronta(&mut self, task: u64) -> Option<bool> {
            crate::spawn::task_status(task).map(|s| s == crate::game::look::TASK_DONE)
        }
        fn pedido_da_colecao(&mut self, coll: u32) -> (u64, u64) {
            let r = self.c(PEDIDO_DA_COLECAO.rva, &[coll as u64]);
            (r[0], r[1] & 0xFFFF_FFFF)
        }
        fn carregado(&mut self, pedido: (u64, u64)) -> bool {
            self.c(PEDIDO_CARREGADO.rva, &[pedido.0, pedido.1])[0] as u8 != 0
        }
    }

    /// Tick de script de verdade (a busca precisa do token do programa deste script).
    pub fn script_tick(base: u64, thread: u64) {
        if !PRONTO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = PLANO.try_lock() else { return };
        let Some(p) = g.as_mut() else { return };
        if !p.ocupado() {
            return;
        }
        let agora = INICIO.try_lock().map(|mut i| i.get_or_insert_with(Instant::now).elapsed().as_millis() as u64).unwrap_or(0);
        p.tick(agora, &mut Real { base, thread });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texto_e_chave() {
        assert_eq!(item_de_texto("0x5A25A67E"), Some(0x5A25_A67E));
        assert_eq!(item_de_texto("5a25a67e"), Some(0x5A25_A67E));
        assert_eq!(item_de_texto("0x44E21C90_5A25A67E"), Some(0x44E2_1C90_5A25_A67E));
        assert_eq!(item_de_texto("123"), Some(123));
        assert_eq!(item_de_texto("0x0"), None);
        assert_eq!(item_de_texto("0x44E21C9000000000"), None, "item 0 com pacote");
        assert_eq!(item_de_texto("xyz"), None);
        assert_eq!(com_pacote(0x5A25_A67E), 0x44E2_1C90_5A25_A67E);
        assert_eq!(com_pacote(0x1111_2222_5A25_A67E), 0x1111_2222_5A25_A67E);
        // Kerosene: byte 8 = (sexo << 4) | 1, byte 9 = 0, byte 10 = 0x0F, byte 11 = 0xFF
        assert_eq!(chave(0x5A25_A67E, 1), (0x44E2_1C90_5A25_A67E, 0xFF0F_0011));
        assert_eq!(chave(0x5A25_A67E, 0), (0x44E2_1C90_5A25_A67E, 0xFF0F_0001));
        assert_eq!(sexo_de(JASON), Some(1));
        assert_eq!(sexo_de(LUCIA), Some(0));
        assert_eq!(sexo_de(0), None);
        assert_eq!(celulas_vestir([7, 8], 1, 0x1_FF0F_0011, true), [7, 8, 1, 0xFF0F_0011, 1]);
        assert_eq!(hex(0x44E2_1C90_5A25_A67E), "0x44E21C905A25A67E");
    }

    #[test]
    fn hashes_batem_com_o_catalogo() {
        // os mesmos do VISE / NativeDB (conferidos no arquivo; ver topo)
        for (n, h, r) in [(VESTIR, 0x33E8_0177_B03D_A5B6u64, 0x03E8_2A30u32), (TIRAR, 0xD91A_A37E_72B9_1618, 0x03E8_F1D0)] {
            assert_eq!((n.hash, n.rva), (h, r));
        }
        assert_eq!(NOVA_COLECAO.rva, crate::game::look::REQUEST_OUTFIT_COLLECTION);
        assert_eq!(POR_NA_COLECAO.rva, crate::game::look::INSERT_OUTFIT_COLLECTION_ITEM);
        assert_eq!(SOLTAR_COLECAO.rva, crate::game::look::RELEASE_OUTFIT_COLLECTION);
        assert_eq!(BUSCAR_COLECAO.rva, crate::game::look::FETCH_OUTFIT_COLLECTION_KITS_ASYNC);
        for n in TODAS {
            assert_ne!(n.rva, 0x022D_3120, "PLAYER_ID nunca");
        }
    }

    #[derive(Default)]
    struct Falso {
        personagem: u32,
        carregado_direto: bool,
        token: bool,
        busca_pronta: bool,
        pedido_carregado: bool,
        chamadas: Vec<String>,
        soltas: Vec<u32>,
    }
    impl Jogo for Falso {
        fn ped(&mut self) -> Option<[u64; 2]> {
            Some([1, 2])
        }
        fn personagem(&mut self) -> u32 {
            self.personagem
        }
        fn vestir(&mut self, _: [u64; 2], lo: u64, hi: u64, flag: bool) -> bool {
            self.chamadas.push(format!("vestir {lo:x} {hi:x} {flag}"));
            if flag { self.carregado_direto } else { self.pedido_carregado }
        }
        fn tirar(&mut self, _: [u64; 2], item: u32) {
            self.chamadas.push(format!("tirar {item:x}"));
        }
        fn nova_colecao(&mut self) -> Option<u32> {
            Some(0x10003)
        }
        fn por_na_colecao(&mut self, _: u32, item: u64) -> bool {
            self.chamadas.push(format!("por {item:x}"));
            true
        }
        fn soltar(&mut self, coll: u32) {
            self.soltas.push(coll);
        }
        fn buscar(&mut self, _: u32) -> Result<Option<u64>, &'static str> {
            Ok(self.token.then_some(0x9000_0000))
        }
        fn tarefa_pronta(&mut self, _: u64) -> Option<bool> {
            Some(self.busca_pronta)
        }
        fn pedido_da_colecao(&mut self, _: u32) -> (u64, u64) {
            (0xAAAA, 0xFF07_0404)
        }
        fn carregado(&mut self, _: (u64, u64)) -> bool {
            self.pedido_carregado
        }
    }

    #[test]
    fn tirar_e_vestir_direto() {
        let mut p = Plano::default();
        let mut j = Falso { personagem: JASON, carregado_direto: true, ..Default::default() };
        assert!(p.pedir(Pedido::Tirar(0x44E2_1C90_1234_5678)));
        assert!(p.pedir(Pedido::Vestir(0x5A25_A67E)));
        p.tick(0, &mut j);
        p.tick(1, &mut j);
        assert_eq!(j.chamadas, ["tirar 12345678", "vestir 44e21c905a25a67e ff0f0011 true"]);
        assert!(p.mudou && !p.ocupado());
    }

    #[test]
    fn carrega_e_cai_no_pedido_da_colecao() {
        let mut p = Plano::default();
        // Lucia, peça não carregada: busca; sem token no primeiro script, volta para a fila
        let mut j = Falso { personagem: LUCIA, ..Default::default() };
        p.pedir(Pedido::Vestir(0x5A25_A67E));
        p.tick(0, &mut j);
        assert_eq!(j.soltas, [0x10003], "sem token: solta e tenta de novo");
        assert!(p.ocupado());
        j.token = true;
        p.tick(10, &mut j);
        assert!(matches!(p.passo, Passo::Buscando { .. }));
        p.tick(20, &mut j);
        assert!(matches!(p.passo, Passo::Buscando { .. }), "busca andando");
        j.busca_pronta = true;
        p.tick(30, &mut j);
        // chave direta (sexo 0) recusada -> pedido da coleção
        assert!(j.chamadas.iter().any(|c| c == "vestir 44e21c905a25a67e ff0f0001 true"), "{:?}", j.chamadas);
        assert!(matches!(p.passo, Passo::Esperando { .. }));
        p.tick(40, &mut j);
        assert!(matches!(p.passo, Passo::Esperando { .. }), "ainda nao carregou");
        j.pedido_carregado = true;
        p.tick(50, &mut j);
        assert_eq!(j.chamadas.last().unwrap(), "vestir aaaa ff070404 false");
        assert!(matches!(p.passo, Passo::Segurando { .. }) && p.mudou);
        p.tick(50 + SEGURAR_MS - 1, &mut j);
        assert_eq!(j.soltas.len(), 1, "segura 8 s");
        p.tick(50 + SEGURAR_MS, &mut j);
        assert_eq!(j.soltas.len(), 2);
        assert!(!p.ocupado());
    }

    #[test]
    fn desiste_em_10_s_e_fila_tem_limite() {
        let mut p = Plano::default();
        let mut j = Falso { token: true, ..Default::default() };
        p.pedir(Pedido::Vestir(0x77));
        p.tick(0, &mut j);
        p.tick(CARREGAR_MS + 1, &mut j);
        assert!(!p.ocupado());
        assert_eq!(j.soltas, [0x10003]);
        assert!(p.log.iter().any(|l| l.contains("FALHOU")), "{:?}", p.log);
        for _ in 0..FILA_MAX {
            assert!(p.pedir(Pedido::Tirar(1)));
        }
        assert!(!p.pedir(Pedido::Tirar(1)));
    }
}
