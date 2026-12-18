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
//! v150d: o "segura 8 s" não trava mais a fila (lista `segurando`; a mais velha solta 1 s depois de uma roupa mais
//! nova aplicada); pedidos juntos viram um lote com o estado final de cada peça; com poucos seguradores de tarefa
//! (`RESERVA_TAREFAS`) aplica sem a busca (receita do VI:MP pura, NÃO MEDIDA em jogo).
//! v147 (v146c em jogo: "some o personagem todo e mostra so a peca"): o passo 2 aplicava uma coleção de 1 item, e o
//! pedido da coleção é a APARÊNCIA INTEIRA (a leitura seguinte: 1 item contra 37). Agora a coleção é a roupa atual
//! (`_COPY_PED_OUTFIT_TO_COLLECTION`) - as tiradas + as novas, um lote por fila; sem conseguir ler a roupa, NÃO veste.
//! Por que a chave direta falha (lido no exe): a impl 0x03EB8F90 chama 0x00369730, que procura a chave no mapa de
//! peças da MetaPed (0x00B47170 -> tabela); a busca da coleção carrega a aparência da coleção, não a chave da peça
//! (o Kerosene carrega a peça antes com 0x007A0E80, função interna sem nativa). NÃO MEDIDO em jogo.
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
/// Hash/RVA de `game.rs` `look::COPY_PED_OUTFIT_TO_COLLECTION` (a leitura que o `read_local_look` já usa: 37 itens no v146c).
pub const COPIAR_ROUPA: Nat = Nat { nome: "_COPY_PED_OUTFIT_TO_COLLECTION", hash: 0xB50C_7619_AE6B_8700, rva: crate::game::look::COPY_PED_OUTFIT_TO_COLLECTION };
pub const TODAS: [Nat; 11] = [
    VESTIR,
    COPIAR_ROUPA,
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
    /// A roupa que o personagem veste AGORA (`_COPY_PED_OUTFIT_TO_COLLECTION` numa coleção nossa, lida e solta).
    fn roupa_atual(&mut self, ped: [u64; 2]) -> Option<Vec<u64>>;
    /// A última roupa lida pelo win.rs (reserva quando a leitura de agora falha).
    fn roupa_lida(&mut self) -> Option<Vec<u64>>;
    /// Seguradores de tarefa livres na sessão (spawn.rs: 96, nunca voltam; pessoas e carros usam os mesmos).
    fn tarefas_livres(&mut self) -> usize;
    /// A roupa que acabou de ser aplicada (SixmGetWornItems fica certo antes da releitura do win.rs, 1,5 s depois).
    fn anotar_usando(&mut self, itens: &[u64]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Passo {
    Parado,
    /// Montar a coleção da roupa inteira (o script deste tick não tinha o token da busca: tenta de novo).
    Montar,
    Buscando { coll: u32, task: u64, ate: u64 },
    Esperando { coll: u32, pedido: (u64, u64), ate: u64 },
    /// v150d: sem busca (receita do VI:MP: pedir -> esperar carregar), só quando os seguradores de tarefa estão no fim.
    SemBusca { coll: u32, pedido: (u64, u64), ate: u64 },
    /// Tirou peça(s) sem vestir nada: confere depois de `ate` se saiu mesmo (senão monta a roupa sem ela).
    Conferindo { ate: u64 },
}

pub const CONFERIR_MS: u64 = 1_500;
pub const FORA_MAX: usize = 64;
/// v150d: coleções seguradas ao mesmo tempo (cada uma segura 8 s DEPOIS de aplicar, sem travar o próximo pedido).
pub const SEGURADAS_MAX: usize = 4;
/// v150d: uma coleção mais velha, já trocada por uma roupa mais nova aplicada, solta este tempo depois da nova.
pub const SOLTAR_ANTIGA_MS: u64 = 1_000;
/// v150d: seguradores de tarefa que a roupa deixa para pessoas e carros (abaixo disto: sem busca).
pub const RESERVA_TAREFAS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Segura {
    coll: u32,
    ate: u64,
}

/// Fila e passos. `mudou` = vestiu/tirou algo (win.rs lê a roupa de novo e manda aos outros).
///
/// v147: vestir NUNCA aplica uma coleção só com a peça nova. No v146c (log `v146-run.log` 668-718 s) a chave
/// direta nunca pegou e o pedido de uma coleção de 1 item trocou a roupa INTEIRA (a leitura seguinte deu
/// "1 item(s)" contra 37 antes): o pedido da coleção é a aparência toda. Agora a coleção é a roupa atual
/// (`_COPY_PED_OUTFIT_TO_COLLECTION`, a mesma leitura do `read_local_look`) - as tiradas + as novas.
///
/// v150d (v150c em jogo: "demora muito pra entrar no personagem"; log `v150-run.log` 180.87/189.07/197.26/205.49 s):
/// cada aplicação levava 0,2 s, mas o passo "segura 8 s" travava a fila, então cada clique esperava o anterior
/// soltar (8,2 s entre um e outro). Agora a coleção aplicada vai para `segurando` (solta sozinha em 8 s, ou 1 s
/// depois de uma roupa mais nova aplicada) e o próximo lote começa no tick seguinte. Os pedidos que chegam juntos
/// viram UM lote com o estado final de cada peça (o último pedido ganha; sem repetir a mesma peça).
#[derive(Debug)]
pub struct Plano {
    fila: VecDeque<Pedido>,
    passo: Passo,
    pub log: Vec<String>,
    pub mudou: bool,
    /// itens (32 bits) tirados nesta sessão: nunca voltam numa roupa montada (até serem vestidos de novo)
    fora: Vec<u32>,
    /// peças novas do lote atual (com pacote)
    lote: Vec<u64>,
    /// coleções já aplicadas, seguradas até `ate` (não travam a fila)
    segurando: Vec<Segura>,
    /// a roupa montada na coleção em curso
    em_curso: Vec<u64>,
    /// a última roupa aplicada e quando (base do próximo lote enquanto a releitura do jogo pode estar velha)
    ultima: Option<(Vec<u64>, u64)>,
    /// quando chegou o primeiro pedido ainda na fila (ms do relógio do módulo)
    pub chegou: Option<u64>,
    avisou_cheio: bool,
}

impl Default for Plano {
    fn default() -> Self {
        Plano {
            fila: VecDeque::new(),
            passo: Passo::Parado,
            log: Vec::new(),
            mudou: false,
            fora: Vec::new(),
            lote: Vec::new(),
            segurando: Vec::new(),
            em_curso: Vec::new(),
            ultima: None,
            chegou: None,
            avisou_cheio: false,
        }
    }
}

/// A roupa a montar: a atual sem as tiradas e sem repetir as novas, depois as novas.
pub fn montar_roupa(atual: &[u64], fora: &[u32], novas: &[u64]) -> Vec<u64> {
    let mut r: Vec<u64> = Vec::new();
    for &i in atual {
        let k = i as u32;
        if k == 0 || fora.contains(&k) || novas.iter().any(|n| *n as u32 == k) || r.iter().any(|x| *x as u32 == k) {
            continue;
        }
        r.push(i);
    }
    for n in novas {
        if !r.iter().any(|x| *x as u32 == *n as u32) {
            r.push(com_pacote(*n));
        }
    }
    r
}

/// O estado final de cada peça de uma fila (o último pedido de cada peça ganha), na ordem da primeira vez.
pub fn resumir(fila: impl IntoIterator<Item = Pedido>) -> Vec<Pedido> {
    let mut fim: Vec<Pedido> = Vec::new();
    for p in fila {
        let k = match p {
            Pedido::Vestir(i) | Pedido::Tirar(i) => i as u32,
        };
        match fim.iter_mut().find(|e| matches!(**e, Pedido::Vestir(i) | Pedido::Tirar(i) if i as u32 == k)) {
            Some(e) => *e = p,
            None => fim.push(p),
        }
    }
    fim
}

fn lista_hex(v: &[u64]) -> String {
    v.iter().map(|i| format!("{:08X}", *i as u32)).collect::<Vec<_>>().join(" ")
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
        !self.fila.is_empty() || self.passo != Passo::Parado || !self.segurando.is_empty()
    }

    fn direto_com(j: &mut dyn Jogo, ped: [u64; 2], item: u64) -> Option<bool> {
        let sexo = sexo_de(j.personagem())?;
        let (lo, hi) = chave(item, sexo);
        Some(j.vestir(ped, lo, hi, true))
    }

    fn por_fora(&mut self, item: u32) {
        if !self.fora.contains(&item) {
            if self.fora.len() >= FORA_MAX {
                self.fora.remove(0);
            }
            self.fora.push(item);
        }
    }

    /// Tira a fila inteira de uma vez (um lote, já resumido): tirar = a nativa direto (uma vez por peça);
    /// vestir = vai para o lote.
    fn lote_da_fila(&mut self, j: &mut dyn Jogo, ped: [u64; 2]) -> usize {
        let mut tiradas = 0;
        for p in resumir(self.fila.drain(..)) {
            match p {
                Pedido::Tirar(item) => {
                    let k = item as u32;
                    j.tirar(ped, k);
                    self.por_fora(k);
                    self.lote.retain(|n| *n as u32 != k);
                    self.mudou = true;
                    tiradas += 1;
                    self.log.push(format!("roupa: tirar {k:08X} pedido ao jogo (so essa peca)"));
                }
                Pedido::Vestir(item) => {
                    let k = item as u32;
                    self.fora.retain(|f| *f != k);
                    if !self.lote.iter().any(|n| *n as u32 == k) {
                        self.lote.push(com_pacote(item));
                    }
                }
            }
        }
        tiradas
    }

    /// Solta as coleções seguradas que venceram.
    fn soltar_vencidas(&mut self, agora: u64, j: &mut dyn Jogo) {
        let mut i = 0;
        while i < self.segurando.len() {
            if agora >= self.segurando[i].ate {
                let s = self.segurando.remove(i);
                j.soltar(s.coll);
            } else {
                i += 1;
            }
        }
    }

    /// Lê a roupa atual (ou a última aplicada / a última lida) e começa a coleção da roupa inteira.
    fn montar(&mut self, agora: u64, j: &mut dyn Jogo, ped: [u64; 2]) -> Passo {
        // logo depois de aplicar, a leitura do jogo pode ainda não ter a peça nova: a base é a roupa que montamos
        let recente = self.ultima.as_ref().filter(|(r, t)| !r.is_empty() && agora < t + SEGURAR_MS).map(|(r, _)| r.clone());
        let (atual, de_onde) = match recente {
            Some(v) => (v, "ultima aplicada"),
            None => match j.roupa_atual(ped) {
                Some(v) if !v.is_empty() => (v, "lida agora"),
                _ => match j.roupa_lida() {
                    Some(v) if !v.is_empty() => (v, "ultima leitura"),
                    _ => {
                        self.log.push(format!(
                            "roupa: NAO vesti {}: nao consegui ler a roupa atual (vestir so a peca tiraria o resto)",
                            lista_hex(&self.lote)
                        ));
                        self.lote.clear();
                        return Passo::Parado;
                    }
                },
            },
        };
        let roupa = montar_roupa(&atual, &self.fora, &self.lote);
        let Some(coll) = j.nova_colecao() else {
            self.log.push(format!("roupa: {} sem colecao livre", lista_hex(&self.lote)));
            self.lote.clear();
            return Passo::Parado;
        };
        let aceitos = roupa.iter().filter(|i| j.por_na_colecao(coll, **i)).count();
        let livres = j.tarefas_livres();
        let cabeca = format!(
            "roupa: montando a roupa inteira ({de_onde}): {} pecas = {} atuais - tiradas + novas [{}]; colecao {coll:#x} aceitou {aceitos}",
            roupa.len(),
            atual.len(),
            lista_hex(&self.lote)
        );
        self.em_curso = roupa;
        if livres <= RESERVA_TAREFAS {
            // sem busca (receita do VI:MP): não gasta segurador; os que sobram ficam para pessoas e carros
            let pedido = j.pedido_da_colecao(coll);
            self.log.push(format!(
                "{cabeca}; SEM busca ({livres} seguradores de tarefa livres, {RESERVA_TAREFAS} guardados): pedido {:016X}:{:08X}",
                pedido.0, pedido.1 as u32
            ));
            return Passo::SemBusca { coll, pedido, ate: agora + CARREGAR_MS };
        }
        match j.buscar(coll) {
            Ok(Some(task)) => {
                self.log.push(format!("{cabeca}, tarefa {task:#x} ({} seguradores livres)", livres - 1));
                Passo::Buscando { coll, task, ate: agora + CARREGAR_MS }
            }
            Ok(None) => {
                j.soltar(coll);
                Passo::Montar
            }
            Err(why) => {
                j.soltar(coll);
                self.log.push(format!("roupa: {} recusado na busca: {why}", lista_hex(&self.lote)));
                self.lote.clear();
                Passo::Parado
            }
        }
    }

    /// Aplica o pedido carregado; a coleção fica segurada 8 s sem travar a fila.
    fn aplicar(&mut self, agora: u64, j: &mut dyn Jogo, coll: u32, pedido: (u64, u64), jeito: &str) -> Passo {
        let ok = j.ped().is_some_and(|ped| j.vestir(ped, pedido.0, pedido.1, false));
        self.mudou |= ok;
        let demora = self.chegou.take().map(|c| format!(" ({} ms desde o pedido)", agora.saturating_sub(c))).unwrap_or_default();
        self.log.push(format!(
            "roupa: roupa inteira aplicada{jeito} com [{}]: {}{demora}",
            lista_hex(&self.lote),
            if ok { "ok" } else { "o jogo recusou" }
        ));
        if ok {
            // a roupa mais nova manda: as coleções antigas soltam logo depois
            for s in &mut self.segurando {
                s.ate = s.ate.min(agora + SOLTAR_ANTIGA_MS);
            }
            let roupa = std::mem::take(&mut self.em_curso);
            j.anotar_usando(&roupa);
            self.ultima = Some((roupa, agora));
        }
        self.lote.clear();
        self.segurando.push(Segura { coll, ate: agora + SEGURAR_MS });
        Passo::Parado
    }

    pub fn tick(&mut self, agora: u64, j: &mut dyn Jogo) {
        self.soltar_vencidas(agora, j);
        self.passo = match self.passo {
            Passo::Parado | Passo::Conferindo { .. } if !self.fila.is_empty() => {
                if self.segurando.len() >= SEGURADAS_MAX {
                    // as mais velhas soltam em no máximo 1 s depois da última aplicada; os pedidos se juntam enquanto isso
                    if !self.avisou_cheio {
                        self.avisou_cheio = true;
                        self.log.push(format!("roupa: {SEGURADAS_MAX} colecoes seguradas; o proximo lote espera uma soltar"));
                    }
                    return;
                }
                self.avisou_cheio = false;
                let Some(ped) = j.ped() else {
                    self.log.push(format!("roupa: {} pedido(s) sem personagem; descartados", self.fila.len()));
                    self.fila.clear();
                    self.lote.clear();
                    self.chegou = None;
                    self.passo = Passo::Parado;
                    return;
                };
                let tiradas = self.lote_da_fila(j, ped);
                // a chave direta só PÕE a peça (não troca a roupa); se pegar, não precisa de coleção
                let mut faltam = Vec::new();
                for item in std::mem::take(&mut self.lote) {
                    if Self::direto_com(j, ped, item) == Some(true) {
                        self.mudou = true;
                        self.log.push(format!("roupa: {} vestido direto (ja estava carregado)", hex(item)));
                    } else {
                        faltam.push(item);
                    }
                }
                self.lote = faltam;
                if !self.lote.is_empty() {
                    self.montar(agora, j, ped)
                } else if tiradas > 0 {
                    self.chegou = None;
                    Passo::Conferindo { ate: agora + CONFERIR_MS }
                } else {
                    self.chegou = None;
                    Passo::Parado
                }
            }
            Passo::Parado => return,
            Passo::Montar => match j.ped() {
                Some(ped) => self.montar(agora, j, ped),
                None => {
                    self.log.push(format!("roupa: {} sem personagem; descartado", lista_hex(&self.lote)));
                    self.lote.clear();
                    Passo::Parado
                }
            },
            Passo::Conferindo { ate } => {
                if agora < ate {
                    return;
                }
                let Some(ped) = j.ped() else {
                    self.passo = Passo::Parado;
                    return;
                };
                match j.roupa_atual(ped) {
                    Some(v) if v.iter().any(|i| self.fora.contains(&(*i as u32))) => {
                        let ficou: Vec<u64> = v.iter().copied().filter(|i| self.fora.contains(&(*i as u32))).collect();
                        self.log.push(format!("roupa: tirar: {} continua no corpo; montando a roupa sem ela", lista_hex(&ficou)));
                        // a base é o que o jogo diz agora (não a última montada)
                        self.ultima = None;
                        self.montar(agora, j, ped)
                    }
                    Some(v) => {
                        self.log.push(format!("roupa: tirar conferido: saiu ({} pecas no corpo)", v.len()));
                        Passo::Parado
                    }
                    None => {
                        self.log.push("roupa: tirar: nao consegui ler a roupa para conferir".into());
                        Passo::Parado
                    }
                }
            }
            Passo::Buscando { coll, task, ate } => {
                if agora > ate {
                    j.soltar(coll);
                    self.log.push(format!("roupa: {} FALHOU: a busca passou de {} s (nada mudou)", lista_hex(&self.lote), CARREGAR_MS / 1000));
                    self.lote.clear();
                    Passo::Parado
                } else if j.tarefa_pronta(task) != Some(true) {
                    Passo::Buscando { coll, task, ate }
                } else {
                    let pedido = j.pedido_da_colecao(coll);
                    self.log.push(format!("roupa: roupa inteira carregada; pedido da colecao {:016X}:{:08X}", pedido.0, pedido.1 as u32));
                    // costuma já estar carregado (v150c: carregada e aplicada no mesmo tick): aplica sem esperar outro tick
                    if j.carregado(pedido) {
                        self.aplicar(agora, j, coll, pedido, "")
                    } else {
                        Passo::Esperando { coll, pedido, ate: agora + CARREGAR_MS }
                    }
                }
            }
            Passo::Esperando { coll, pedido, ate } | Passo::SemBusca { coll, pedido, ate } => {
                let sem = matches!(self.passo, Passo::SemBusca { .. });
                if agora > ate {
                    j.soltar(coll);
                    self.log.push(format!(
                        "roupa: {} FALHOU: o pedido da colecao nao carregou em {} s{} (nada mudou)",
                        lista_hex(&self.lote),
                        CARREGAR_MS / 1000,
                        if sem { " sem busca" } else { "" }
                    ));
                    self.lote.clear();
                    self.chegou = None;
                    Passo::Parado
                } else if !j.carregado(pedido) {
                    self.passo
                } else {
                    self.aplicar(agora, j, coll, pedido, if sem { " sem busca" } else { "" })
                }
            }
        };
    }
}

/// Relógio do módulo (ms desde o primeiro uso): pedidos (Lua) e ticks usam o mesmo.
static INICIO: Mutex<Option<std::time::Instant>> = Mutex::new(None);

pub fn agora_ms() -> u64 {
    INICIO.lock().map(|mut i| i.get_or_insert_with(std::time::Instant::now).elapsed().as_millis() as u64).unwrap_or(0)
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
    let agora = agora_ms();
    PLANO
        .lock()
        .map(|mut g| {
            let plano = g.get_or_insert_with(Plano::default);
            let ok = plano.pedir(p);
            if ok {
                plano.chegou.get_or_insert(agora);
            }
            ok
        })
        .unwrap_or(false)
}

/// v155: confere o sexo do catálogo da peça (1 Jason, 2 Lucia, 0/None os dois) com o corpo de verdade
/// (`_GET_PLAYER_CHARACTER_HASH`, protagonista.rs). MEDIDO no v154c: peças do Jason com a chave do corpo da Lucia
/// (o personagem masculino nasceu Lucia) = malha quebrada, buracos no tronco. Err = recusada (linha de log).
pub fn confere_corpo(item: u64, sexo_catalogo: Option<i64>, corpo: u32) -> Result<(), String> {
    let quer = match sexo_catalogo {
        None | Some(0) => return Ok(()),
        Some(1) => JASON,
        Some(2) => LUCIA,
        Some(x) => return Err(format!("roupa: RECUSADO vestir {:08X}: sexo do catalogo {x} desconhecido", item as u32)),
    };
    if corpo == quer {
        return Ok(());
    }
    let nome = crate::protagonista::nome;
    let corpo = if corpo == 0 { "ainda nao lido".to_string() } else { nome(corpo) };
    Err(format!("roupa: RECUSADO vestir {:08X}: a peca e do {} e o corpo e {corpo} (nao mistura corpo e roupa)", item as u32, nome(quer)))
}

/// v157: linha de recusa com o corpo OTHER (um ped comum, npc.rs).
pub fn confere_npc(item: u64, modelo: u64) -> String {
    format!("roupa: RECUSADO vestir {:08X}: o corpo e o ped {} (corpo OTHER), e o catalogo so tem pecas do Jason/Lucia", item as u32, crate::npc::nome(modelo))
}

/// Lua `SixmWearItem(h, sexo)`: confere o corpo (se o sexo do catálogo veio) e põe na fila.
pub fn vestir_conferido(item: u64, sexo_catalogo: Option<i64>) -> bool {
    // v157: corpo OTHER (npc.rs): as peças do catálogo são do Jason/Lucia; nenhuma vai num ped comum
    let r = match crate::npc::ativo() {
        Some(m) => Err(confere_npc(item, m)),
        None => confere_corpo(item, sexo_catalogo, crate::protagonista::real_hash()),
    };
    if let Err(l) = r {
        if let Ok(mut g) = PLANO.lock() {
            g.get_or_insert_with(Plano::default).log.push(l);
        }
        return false;
    }
    pedir(Pedido::Vestir(item))
}

/// Testes: o que está na fila.
#[cfg(test)]
pub fn fila_para_teste() -> Vec<Pedido> {
    PLANO.lock().map(|mut g| g.take().map(|p| p.fila.into_iter().collect()).unwrap_or_default()).unwrap_or_default()
}

#[cfg(test)]
pub fn limpar_usando_para_teste() {
    if let Ok(mut g) = USANDO.lock() {
        *g = None;
    }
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

    pub fn iniciar(mem: &dyn crate::mem::Mem, base: u64) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        if let Some(n) = TODAS.iter().find(|n| !crate::cru::conferir_hash(mem, base, n.rva, n.hash)) {
            return vec![format!("roupa: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome)];
        }
        PRONTO.store(true, Ordering::Release);
        vec!["roupa: 11 nativas conferidas; SixmWearItem/SixmRemoveItem ligados (v150d: monta a roupa inteira; segura sem travar a fila)".into()]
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
        fn roupa_atual(&mut self, ped: [u64; 2]) -> Option<Vec<u64>> {
            let coll = self.nova_colecao()?;
            let copiou = self.c(COPIAR_ROUPA.rva, &[ped[0], ped[1], coll as u64])[0] & 1 != 0;
            let itens = if copiou { crate::look::read_collection(&crate::win::SelfMem, self.base, coll) } else { None };
            self.soltar(coll);
            itens
        }
        fn roupa_lida(&mut self) -> Option<Vec<u64>> {
            super::usando()
        }
        fn tarefas_livres(&mut self) -> usize {
            crate::spawn::holders_left()
        }
        fn anotar_usando(&mut self, itens: &[u64]) {
            super::guardar_usando(itens);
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
        let agora = super::agora_ms();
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
    fn roupa_de_um_corpo_nao_vai_no_outro() {
        assert!(confere_corpo(0x5A25_A67E, None, LUCIA).is_ok(), "sem sexo: como antes");
        assert!(confere_corpo(0x5A25_A67E, Some(0), LUCIA).is_ok(), "peca dos dois");
        assert!(confere_corpo(0x5A25_A67E, Some(1), JASON).is_ok());
        assert!(confere_corpo(0x5A25_A67E, Some(2), LUCIA).is_ok());
        let e = confere_corpo(0x5A25_A67E, Some(1), LUCIA).unwrap_err();
        assert!(e.contains("RECUSADO") && e.contains("Jason") && e.contains("Lucia"), "{e}");
        assert!(confere_corpo(0x5A25_A67E, Some(2), JASON).is_err());
        assert!(confere_corpo(0x5A25_A67E, Some(1), 0).unwrap_err().contains("ainda nao lido"));
        assert!(confere_corpo(0x5A25_A67E, Some(7), JASON).is_err());
        assert!(confere_npc(0x5A25_A67E, crate::npc_catalogo::MODELOS[0].1).contains("corpo OTHER"));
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
        atual: Option<Vec<u64>>,
        lida: Option<Vec<u64>>,
        chamadas: Vec<String>,
        na_colecao: Vec<u64>,
        soltas: Vec<u32>,
        /// None = 96 (o começo da sessão)
        livres: Option<usize>,
        buscas: usize,
        proxima: u32,
        anotada: Option<Vec<u64>>,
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
            // a primeira é 0x10003 (os testes antigos contam com ela); depois uma nova a cada pedido
            let c = 0x10003 + self.proxima;
            self.proxima += 1;
            Some(c)
        }
        fn por_na_colecao(&mut self, _: u32, item: u64) -> bool {
            self.na_colecao.push(item);
            true
        }
        fn soltar(&mut self, coll: u32) {
            self.soltas.push(coll);
        }
        fn buscar(&mut self, _: u32) -> Result<Option<u64>, &'static str> {
            if self.token {
                self.buscas += 1;
            }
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
        fn roupa_atual(&mut self, _: [u64; 2]) -> Option<Vec<u64>> {
            self.atual.clone()
        }
        fn roupa_lida(&mut self) -> Option<Vec<u64>> {
            self.lida.clone()
        }
        fn tarefas_livres(&mut self) -> usize {
            self.livres.unwrap_or(96)
        }
        fn anotar_usando(&mut self, itens: &[u64]) {
            self.anotada = Some(itens.to_vec());
        }
    }

    const CORPO: u64 = 0x44E2_1C90_F318_83A7;
    const CAMISA_VELHA: u64 = 0x44E2_1C90_1111_1111;
    const CALCA: u64 = 0x44E2_1C90_2222_2222;

    #[test]
    fn montar_roupa_tira_as_tiradas_e_nao_repete() {
        let r = montar_roupa(&[CORPO, CAMISA_VELHA, CALCA, CALCA], &[0x1111_1111], &[0x3333_3333]);
        assert_eq!(r, [CORPO, CALCA, 0x44E2_1C90_3333_3333]);
        // a peça nova que já estava no corpo não entra duas vezes
        assert_eq!(montar_roupa(&[CORPO, CALCA], &[], &[CALCA]), [CORPO, CALCA]);
    }

    #[test]
    fn tirar_e_vestir_direto() {
        let mut p = Plano::default();
        let mut j = Falso { personagem: JASON, carregado_direto: true, ..Default::default() };
        assert!(p.pedir(Pedido::Tirar(0x44E2_1C90_1234_5678)));
        assert!(p.pedir(Pedido::Vestir(0x5A25_A67E)));
        p.tick(0, &mut j);
        assert_eq!(j.chamadas, ["tirar 12345678", "vestir 44e21c905a25a67e ff0f0011 true"]);
        assert!(j.na_colecao.is_empty(), "a chave direta pegou: sem colecao");
        assert!(p.mudou);
    }

    #[test]
    fn vestir_monta_a_roupa_inteira_nunca_so_a_peca() {
        let mut p = Plano::default();
        // Lucia, peça não carregada; a roupa atual tem corpo, camisa velha e calça
        let mut j = Falso { personagem: LUCIA, atual: Some(vec![CORPO, CAMISA_VELHA, CALCA]), ..Default::default() };
        p.pedir(Pedido::Tirar(CAMISA_VELHA));
        p.pedir(Pedido::Vestir(0x5A25_A67E));
        p.tick(0, &mut j);
        assert_eq!(j.soltas, [0x10003], "sem token: solta e tenta de novo");
        assert!(p.ocupado());
        j.token = true;
        j.proxima = 0;
        j.na_colecao.clear();
        p.tick(10, &mut j);
        assert!(matches!(p.passo, Passo::Buscando { .. }));
        assert_eq!(j.na_colecao, [CORPO, CALCA, 0x44E2_1C90_5A25_A67E], "roupa atual - camisa velha + nova");
        p.tick(20, &mut j);
        assert!(matches!(p.passo, Passo::Buscando { .. }), "busca andando");
        j.busca_pronta = true;
        p.tick(30, &mut j);
        assert!(matches!(p.passo, Passo::Esperando { .. }));
        p.tick(40, &mut j);
        assert!(matches!(p.passo, Passo::Esperando { .. }), "ainda nao carregou");
        j.pedido_carregado = true;
        p.tick(50, &mut j);
        assert_eq!(j.chamadas.last().unwrap(), "vestir aaaa ff070404 false");
        assert!(p.passo == Passo::Parado && p.mudou, "v150d: a fila nao espera os 8 s");
        assert_eq!(j.anotada.as_deref(), Some(&[CORPO, CALCA, 0x44E2_1C90_5A25_A67E][..]), "SixmGetWornItems ja ve a peca");
        p.tick(50 + SEGURAR_MS - 1, &mut j);
        assert_eq!(j.soltas.len(), 1, "segura 8 s");
        assert!(p.ocupado());
        p.tick(50 + SEGURAR_MS, &mut j);
        assert_eq!(j.soltas, [0x10003, 0x10003]);
        assert!(!p.ocupado());
        assert!(p.log.iter().any(|l| l.contains("roupa inteira aplicada")), "{:?}", p.log);
    }

    #[test]
    fn sem_ler_a_roupa_nao_veste() {
        let mut p = Plano::default();
        let mut j = Falso { personagem: JASON, token: true, ..Default::default() };
        p.pedir(Pedido::Vestir(0x5A25_A67E));
        p.tick(0, &mut j);
        assert!(j.na_colecao.is_empty() && !p.ocupado());
        assert!(p.log.iter().any(|l| l.contains("NAO vesti")), "{:?}", p.log);
        // com a última leitura do win.rs, monta com ela
        j.lida = Some(vec![CORPO, CALCA]);
        p.pedir(Pedido::Vestir(0x5A25_A67E));
        p.tick(1, &mut j);
        assert_eq!(j.na_colecao, [CORPO, CALCA, 0x44E2_1C90_5A25_A67E]);
    }

    #[test]
    fn tirar_sozinho_confere_e_remonta_se_ficou() {
        let mut p = Plano::default();
        let mut j = Falso { token: true, atual: Some(vec![CORPO, CAMISA_VELHA, CALCA]), ..Default::default() };
        p.pedir(Pedido::Tirar(CAMISA_VELHA));
        p.tick(0, &mut j);
        assert_eq!(j.chamadas, ["tirar 11111111"]);
        assert!(j.na_colecao.is_empty(), "so tira essa peca");
        p.tick(CONFERIR_MS - 1, &mut j);
        assert!(j.na_colecao.is_empty());
        p.tick(CONFERIR_MS, &mut j);
        assert_eq!(j.na_colecao, [CORPO, CALCA], "ficou no corpo: roupa sem ela, o resto fica");
        // saiu de verdade: só confere
        let mut p = Plano::default();
        let mut j = Falso { token: true, atual: Some(vec![CORPO, CALCA]), ..Default::default() };
        p.pedir(Pedido::Tirar(CAMISA_VELHA));
        p.tick(0, &mut j);
        p.tick(CONFERIR_MS, &mut j);
        assert!(j.na_colecao.is_empty() && !p.ocupado());
        assert!(p.log.iter().any(|l| l.contains("tirar conferido")), "{:?}", p.log);
    }

    #[test]
    fn desiste_em_10_s_e_fila_tem_limite() {
        let mut p = Plano::default();
        let mut j = Falso { token: true, atual: Some(vec![CORPO]), ..Default::default() };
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

    /// v150c: cada clique esperava o anterior segurar 8 s (log 180.87 -> 189.07 -> 197.26 s). Agora o segundo
    /// clique começa no tick seguinte, com a roupa recém aplicada como base, e a coleção velha solta 1 s depois.
    #[test]
    fn cliques_seguidos_nao_esperam_os_8_s() {
        let mut p = Plano::default();
        let mut j = Falso { token: true, busca_pronta: true, pedido_carregado: true, atual: Some(vec![CORPO, CAMISA_VELHA, CALCA]), ..Default::default() };
        p.pedir(Pedido::Tirar(CAMISA_VELHA));
        p.pedir(Pedido::Vestir(0x3333_3333));
        p.tick(0, &mut j);
        assert!(matches!(p.passo, Passo::Buscando { .. }));
        p.tick(16, &mut j);
        assert_eq!(p.passo, Passo::Parado, "carregada e aplicada no mesmo tick");
        assert!(p.log.iter().any(|l| l.contains("roupa inteira aplicada com [33333333]: ok")), "{:?}", p.log);
        // o jogo ainda devolve a roupa velha (a releitura atrasa): a base tem que ser a que montamos
        j.atual = Some(vec![CORPO, CAMISA_VELHA, CALCA]);
        j.na_colecao.clear();
        p.pedir(Pedido::Tirar(0x3333_3333));
        p.pedir(Pedido::Vestir(0x4444_4444));
        p.tick(100, &mut j);
        assert_eq!(j.na_colecao, [CORPO, CALCA, 0x44E2_1C90_4444_4444]);
        assert!(p.log.iter().any(|l| l.contains("(ultima aplicada)")), "{:?}", p.log);
        p.tick(116, &mut j);
        assert_eq!(p.passo, Passo::Parado);
        assert!(j.soltas.is_empty(), "nada solto ainda");
        p.tick(116 + SOLTAR_ANTIGA_MS, &mut j);
        assert_eq!(j.soltas, [0x10003], "a antiga solta 1 s depois da nova");
        p.tick(116 + SEGURAR_MS, &mut j);
        assert_eq!(j.soltas, [0x10003, 0x10004]);
        assert!(!p.ocupado());
        assert_eq!(j.buscas, 2);
    }

    /// v150c 205.49 s: "tirar CC330494" 5 vezes no mesmo lote.
    #[test]
    fn lote_resumido_ultimo_pedido_ganha() {
        assert_eq!(
            resumir([Pedido::Tirar(0xCC33_0494), Pedido::Tirar(0xCC33_0494), Pedido::Vestir(0x1), Pedido::Tirar(0x44E2_1C90_CC33_0494), Pedido::Tirar(0x1)]),
            [Pedido::Tirar(0x44E2_1C90_CC33_0494), Pedido::Tirar(0x1)]
        );
        assert_eq!(resumir([Pedido::Tirar(0x2), Pedido::Vestir(0x2)]), [Pedido::Vestir(0x2)]);
        let mut p = Plano::default();
        let mut j = Falso { token: true, atual: Some(vec![CORPO, CALCA]), ..Default::default() };
        for _ in 0..5 {
            p.pedir(Pedido::Tirar(0xCC33_0494));
        }
        p.pedir(Pedido::Tirar(0x5555_5555));
        p.pedir(Pedido::Vestir(0x5555_5555));
        p.tick(0, &mut j);
        assert_eq!(j.chamadas.iter().filter(|c| c.starts_with("tirar")).collect::<Vec<_>>(), ["tirar cc330494"]);
        assert_eq!(j.na_colecao, [CORPO, CALCA, 0x44E2_1C90_5555_5555], "tirou e vestiu de novo: fica vestida");
    }

    #[test]
    fn sem_seguradores_sobrando_aplica_sem_busca() {
        let mut p = Plano::default();
        let mut j = Falso { token: true, livres: Some(RESERVA_TAREFAS), atual: Some(vec![CORPO]), ..Default::default() };
        p.pedir(Pedido::Vestir(0x77));
        p.tick(0, &mut j);
        assert!(matches!(p.passo, Passo::SemBusca { .. }));
        assert_eq!(j.buscas, 0, "nao gasta segurador");
        p.tick(10, &mut j);
        assert!(matches!(p.passo, Passo::SemBusca { .. }), "esperando carregar");
        j.pedido_carregado = true;
        p.tick(20, &mut j);
        assert_eq!(p.passo, Passo::Parado);
        assert!(p.log.iter().any(|l| l.contains("aplicada sem busca")), "{:?}", p.log);
        // não carregou em 10 s: desiste e solta
        let mut p = Plano::default();
        let mut j = Falso { token: true, livres: Some(0), atual: Some(vec![CORPO]), ..Default::default() };
        p.pedir(Pedido::Vestir(0x77));
        p.tick(0, &mut j);
        p.tick(CARREGAR_MS + 1, &mut j);
        assert_eq!(j.soltas, [0x10003]);
        assert!(!p.ocupado());
    }

    #[test]
    fn colecoes_seguradas_tem_limite() {
        let mut p = Plano::default();
        let mut j = Falso { token: true, busca_pronta: true, pedido_carregado: true, atual: Some(vec![CORPO]), ..Default::default() };
        // falha ao aplicar: as antigas não são trocadas por uma nova, cada uma segura os 8 s inteiros
        j.pedido_carregado = false;
        for n in 0..SEGURADAS_MAX as u64 {
            p.segurando.push(Segura { coll: 0x500 + n as u32, ate: 1_000 + n });
        }
        p.pedir(Pedido::Vestir(0x77));
        p.tick(0, &mut j);
        assert!(j.na_colecao.is_empty() && p.ocupado(), "espera uma soltar");
        assert!(p.log.iter().any(|l| l.contains("colecoes seguradas")));
        p.tick(1_000, &mut j);
        assert_eq!(j.soltas, [0x500]);
        assert_eq!(j.na_colecao, [CORPO, 0x44E2_1C90_0000_0077], "com uma livre, monta");
    }
}
