//! Personagem próprio: trocar o jogador local por um ped de outro modelo (em vez do protagonista)
//! e vestir itens de roupa nele. TUDO desligado por padrão (`modelo = 0`); NADA disto rodou no jogo.
//!
//! Caminho (medido NO ARQUIVO, exe SHA-256 e95020b2...8993, ver `game::modelo`):
//! IS_MODEL_VALID + IS_MODEL_A_PED -> REQUEST_MODEL -> HAS_MODEL_LOADED -> criar o ped com o mesmo
//! caminho dos bonecos (`spawn::create`, já visto funcionando) -> achar o ped (GET_CLOSEST_PED, duas
//! vezes seguidas) -> `_CHANGE_PLAYER_TO_PED(0, ped, 0, 0, 0)`.
//! `SET_PLAYER_MODEL` NÃO é usado: o handler (0x0451BDA0) só põe o pedido numa fila que nada lê
//! (VISE; não refeito por nós). `CHANGE_PLAYER_PED` só manda um evento de script (VISE).
//!
//! Comandos de console: `N modelo <nome|0xhash>`, `N modelo volta` (protagonista guardado),
//! `N modelos` (lista os modelos dos peds por perto), `N vestir 0xITEM [0xITEM ...]`.

use std::fmt::Write as _;

/// Hash de modelo do jogo: MurmurHash3 x64 128, metade baixa, semente 0, nome em minúsculas.
/// [file] 0x04F66DE0 tem as constantes 0x87C37B91114253D5 / 0x4CF5AD432745937F do MurmurHash3 x64.
/// Semente 0 + minúsculas: VISE (wardrobe-ped-models), que dá `Prop_Am_CS_Construction_Lift_01a_Anim`
/// = 0x2C99CD370F6D3C78 — o teste abaixo bate com isso. Por garantia o console aceita `0xhash`.
pub fn model_hash(name: &str) -> u64 {
    let data = name.trim().to_ascii_lowercase().into_bytes();
    const C1: u64 = 0x87c3_7b91_1142_53d5;
    const C2: u64 = 0x4cf5_ad43_2745_937f;
    let fmix = |mut k: u64| {
        k ^= k >> 33;
        k = k.wrapping_mul(0xff51_afd7_ed55_8ccd);
        k ^= k >> 33;
        k = k.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        k ^ (k >> 33)
    };
    let (mut h1, mut h2) = (0u64, 0u64);
    let blocks = data.len() / 16;
    for i in 0..blocks {
        let k1 = u64::from_le_bytes(data[i * 16..i * 16 + 8].try_into().unwrap());
        let k2 = u64::from_le_bytes(data[i * 16 + 8..i * 16 + 16].try_into().unwrap());
        h1 ^= k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
        h1 = h1.rotate_left(27).wrapping_add(h2).wrapping_mul(5).wrapping_add(0x52dc_e729);
        h2 ^= k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
        h2 = h2.rotate_left(31).wrapping_add(h1).wrapping_mul(5).wrapping_add(0x3849_5ab5);
    }
    let tail = &data[blocks * 16..];
    let (mut k1, mut k2) = (0u64, 0u64);
    for (i, b) in tail.iter().enumerate() {
        if i < 8 {
            k1 |= (*b as u64) << (i * 8);
        } else {
            k2 |= (*b as u64) << ((i - 8) * 8);
        }
    }
    if tail.len() > 8 {
        h2 ^= k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
    }
    if !tail.is_empty() {
        h1 ^= k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
    }
    let len = data.len() as u64;
    h1 ^= len;
    h2 ^= len;
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    h1 = fmix(h1);
    h2 = fmix(h2);
    h1.wrapping_add(h2)
}

/// Modelos com valor conhecido. Os nomes de peds NÃO estão no exe (só nos arquivos de dados do jogo,
/// que não temos): só estes dois hashes aparecem fixos no código (27 e 20 vezes no arquivo) e o
/// 0xFBF1... foi lido no jogo (GET_ENTITY_MODEL do jogador). Para achar modelos genéricos de
/// homem/mulher: `N modelos` perto de gente na rua e escolher pelo log.
pub const CONHECIDOS: [(&str, u64); 2] = [("protagonista_a (visto no jogo)", 0xFBF1_DAE4_1545_B75D), ("protagonista_b", 0x6B13_B6B4_3F95_9856)];

/// `<nome>` ou `0xhash` (hex com 0x). Vazio / hash 0 = nada.
pub fn parse_modelo(arg: &str) -> Option<u64> {
    let a = arg.trim();
    if a.is_empty() || a.len() > 64 {
        return None;
    }
    let h = match a.strip_prefix("0x").or_else(|| a.strip_prefix("0X")) {
        Some(hex) => u64::from_str_radix(hex, 16).ok()?,
        None => {
            if !a.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return None;
            }
            model_hash(a)
        }
    };
    (h != 0).then_some(h)
}

/// Item de roupa: `0xITEM` (u64: hash do item/kit nos 32 bits baixos, variante nos altos — o mesmo
/// formato que `look.rs` lê do jogo).
pub fn parse_itens(args: &[&str]) -> Option<Vec<u64>> {
    if args.is_empty() || args.len() > 32 {
        return None;
    }
    args.iter()
        .map(|a| {
            let h = a.trim_start_matches("0x").trim_start_matches("0X");
            u64::from_str_radix(h, 16).ok().filter(|v| *v as u32 != 0)
        })
        .collect()
}

/// `sexo` do evento `base6m:identidade` (JSON do personagem): 'M' ou 'F'.
pub fn sexo_de_identidade(args: &str) -> Option<char> {
    let i = args.find("\"sexo\"")?;
    let rest = args[i + 6..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    match rest.chars().next()? {
        'M' | 'm' => Some('M'),
        'F' | 'f' => Some('F'),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Config {
    /// `modelo = 1` libera os comandos e o `modelo_por_sexo`. Padrão 0.
    pub ligado: bool,
    /// `modelo_por_sexo = 1`: ao receber `base6m:identidade` troca para `modelo_m` / `modelo_f`.
    pub por_sexo: bool,
    pub m: Option<u64>,
    pub f: Option<u64>,
    /// `modelo_esconder = 1` (padrão): o protagonista antigo fica com alpha 0 depois da troca.
    pub manter_antigo: bool,
    /// `modelo_roupa_m` / `modelo_roupa_f`: itens vestidos depois da troca por sexo.
    pub roupa_m: Vec<u64>,
    pub roupa_f: Vec<u64>,
    /// `modelo_jogador` (chave do DONO DO SERVIDOR): personagem com que o jogador nasce. Ver [`Jogador`].
    pub jogador: Jogador,
}

/// Personagem padrão do jogador (freemode). GTA VI 1.0.2.1 NÃO tem ped "mp_m_freemode": os nomes de ped não
/// estão no exe nem nos RPF que temos (common.rpf/script.rpf: só veículos/props; VISE confirma zero nomes de ped
/// no exe). Então o "freemode" é um ped humano GENÉRICO escolhido no jogo, na lista de modelos registrados
/// (`game::modelinfo`), sem os dois protagonistas, testado um por um até um servir.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Jogador {
    /// Nada escrito: vira `Auto` quando há servidor (`server = ...`), senão `Historia` (ver `resolver`).
    #[default]
    Padrao,
    /// `historia` / `0`: fica Jason/Lucia.
    Historia,
    /// `auto` / `freemode` / `1`: ped humano genérico (freemode).
    Auto,
    /// `<nome>` / `0xhash`: modelo fixo do dono.
    Fixo(u64),
}

impl Jogador {
    pub fn parse(v: &str) -> Option<Jogador> {
        match v.trim().to_ascii_lowercase().as_str() {
            "" => None,
            "0" | "historia" | "story" | "off" => Some(Jogador::Historia),
            "1" | "auto" | "freemode" => Some(Jogador::Auto),
            _ => parse_modelo(v).map(Jogador::Fixo),
        }
    }
    /// v93c: `Padrao` (nada escrito) vira `Historia` sempre (decisão do dono do projeto: personagem da
    /// história por padrão); freemode/modelo só se o DONO DO SERVIDOR escrever `modelo_jogador`.
    pub fn resolver(self, _tem_servidor: bool) -> Jogador {
        match self {
            Jogador::Padrao => Jogador::Historia,
            j => j,
        }
    }
}

/// Hashes que nunca servem de freemode: os 2 protagonistas ([file] 0x00051B90) e 2 bichos que a VISE achou
/// como padrão PSO no exe (`a_c_alligator_01`, `a_c_sharktiger`; não medido por nós, só exclusão).
pub const NAO_FREEMODE: [u64; 4] = [0xFBF1_DAE4_1545_B75D, 0x6B13_B6B4_3F95_9856, 0xE164_99EB_1B7A_6734, 0xD5F0_871D_3934_37EF];

/// Candidatos do `Auto`: sem repetição, sem os de [`NAO_FREEMODE`], embaralhados pela semente (cada jogador
/// pega um diferente), no máximo `max`. Os que já se viu como humanos na rua (`vistos`) vão primeiro.
pub fn candidatos_auto(registrados: &[u64], vistos: &[u64], semente: u64, max: usize) -> Vec<u64> {
    let ok = |h: &u64| *h != 0 && !NAO_FREEMODE.contains(h);
    let mut out: Vec<u64> = Vec::new();
    for h in vistos.iter().filter(|h| ok(h)) {
        if !out.contains(h) {
            out.push(*h);
        }
    }
    let mut resto: Vec<u64> = registrados.iter().copied().filter(|h| ok(h) && !out.contains(h)).collect();
    resto.sort_unstable();
    resto.dedup();
    let mut x = semente | 1;
    for i in (1..resto.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        resto.swap(i, (x % (i as u64 + 1)) as usize);
    }
    out.extend(resto);
    out.truncate(max);
    out
}

/// Todos os modelos de PED registrados no jogo (`game::modelinfo`, medido no exe). Lê pela `Mem` (leitura
/// ruim = falha, não crash). Para em 0x3FFFFF slots (máscara do GetByIndex).
pub fn modelos_ped(mem: &dyn crate::mem::Mem, base: u64) -> Vec<u64> {
    use crate::game::modelinfo as mi;
    let (Some(slots), Some(passo), Some(max), Some(bitmap)) =
        (mem.u64(base + mi::SLOT_BASE as u64), mem.u32(base + mi::SLOT_PASSO as u64), mem.u32(base + mi::SLOT_MAX as u64), mem.u64(base + mi::SLOT_BITMAP as u64))
    else {
        return Vec::new();
    };
    if slots == 0 || bitmap == 0 || passo == 0 || max == 0 || max > 0x3F_FFFF {
        return Vec::new();
    }
    let Some(bits) = mem.bytes(bitmap, max.div_ceil(8) as usize) else { return Vec::new() };
    let mut out = Vec::new();
    for i in 0..max as u64 {
        if (bits[(i >> 3) as usize] >> (i & 7)) & 1 == 0 {
            continue;
        }
        let Some(info) = mem.u64(slots + i * passo as u64).filter(|p| *p != 0) else { continue };
        if mem.u8(info + mi::INFO_TIPO).map(|t| t & 7) != Some(mi::TIPO_PED) {
            continue;
        }
        if let Some(h) = mem.u64(info + mi::INFO_HASH).filter(|h| *h != 0) {
            out.push(h);
        }
    }
    out
}

/// `__lv:modelo` ["auto" | "historia" | "<nome>" | "0xhash"]: o servidor troca o personagem na hora.
pub fn parse_evento(nome: &str, args: &str) -> Option<Jogador> {
    if nome != "__lv:modelo" {
        return None;
    }
    let a = args.trim().strip_prefix('[')?.strip_suffix(']')?.trim().trim_matches('"');
    Jogador::parse(a)
}

impl Config {
    /// Uma chave do sixm.ini; false = não é desta parte.
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        match k {
            "modelo" => self.ligado = v == "1",
            "modelo_por_sexo" => self.por_sexo = v == "1",
            "modelo_m" => self.m = parse_modelo(v),
            "modelo_f" => self.f = parse_modelo(v),
            "modelo_esconder" => self.manter_antigo = v == "0",
            "modelo_jogador" => {
                if let Some(j) = Jogador::parse(v) {
                    self.jogador = j;
                }
            }
            "modelo_roupa_m" | "modelo_roupa_f" => {
                let parts: Vec<&str> = v.split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty()).collect();
                let itens = if parts.is_empty() { Vec::new() } else { parse_itens(&parts).unwrap_or_default() };
                if k.ends_with('m') {
                    self.roupa_m = itens;
                } else {
                    self.roupa_f = itens;
                }
            }
            _ => return false,
        }
        true
    }

    /// Modelo e roupa para o sexo do personagem (só com `modelo = 1` e `modelo_por_sexo = 1`).
    pub fn para_sexo(&self, sexo: char) -> Option<(u64, Vec<u64>)> {
        if !self.ligado || !self.por_sexo {
            return None;
        }
        match sexo {
            'M' => self.m.map(|m| (m, self.roupa_m.clone())),
            'F' => self.f.map(|f| (f, self.roupa_f.clone())),
            _ => None,
        }
    }
}

/// Pedido para o gancho.
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Trocar { modelo: u64, roupa: Vec<u64> },
    /// Volta para o ped do protagonista guardado na primeira troca.
    Voltar,
    Vestir(Vec<u64>),
    Listar,
    /// Freemode: tenta cada modelo da lista (ped humano que aceite virar jogador) até um servir.
    Auto(Vec<u64>),
}

/// Linha de log com a lista de modelos vistos (`N modelos`), em ordem de quantidade.
pub fn resumo_modelos(vistos: &[(u64, bool, u32)]) -> String {
    let mut v = vistos.to_vec();
    v.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
    let mut s = format!("modelo: {} modelo(s) por perto:", v.len());
    for (m, humano, n) in v {
        let _ = write!(s, " {m:#018x}{} x{n};", if humano { "" } else { " (nao humano)" });
    }
    s
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::game::{modelo as g, native};
    use crate::hook;
    use crate::spawn;
    use crate::mem::Mem as _;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    type Ent = (u64, u64);

    enum Passo {
        Parado,
        Carregando { modelo: u64, roupa: Vec<u64>, ate: Instant },
        Criando { modelo: u64, roupa: Vec<u64>, pos: [f32; 3], ignorar: Option<Ent>, ate: Instant },
        Procurando { modelo: u64, roupa: Vec<u64>, pos: [f32; 3], ignorar: Option<Ent>, visto: Option<Ent>, prox: Instant, ate: Instant },
        Vestindo { ped: Ent, coll: u32, task: u64, somando: bool, ate: Instant },
    }

    struct Vivo {
        passo: Passo,
        fila: Vec<Pedido>,
        log: Vec<String>,
        /// O ped do protagonista antes da primeira troca (para `modelo volta`).
        original: Option<Ent>,
        roupa_depois: Option<Vec<u64>>,
        manter_antigo: bool,
        conferido: Option<bool>,
        /// Freemode (`Pedido::Auto`): candidatos ainda não tentados.
        resto: Vec<u64>,
        auto: bool,
    }

    static LIGADO: AtomicBool = AtomicBool::new(false);
    static ULTIMO_MS: AtomicU64 = AtomicU64::new(0);
    static INICIO: Mutex<Option<Instant>> = Mutex::new(None);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);

    pub fn configurar(cfg: &Config) {
        LIGADO.store(cfg.ligado, Ordering::Release);
        if let Ok(mut g) = ESTADO.lock() {
            let v = g.get_or_insert_with(|| Vivo { passo: Passo::Parado, fila: Vec::new(), log: Vec::new(), original: None, roupa_depois: None, manter_antigo: false, conferido: None, resto: Vec::new(), auto: false });
            v.manter_antigo = cfg.manter_antigo;
        }
    }

    /// Liga a troca de modelo mesmo com `modelo = 0` (o dono do servidor pediu personagem freemode/fixo).
    pub fn ligar() {
        LIGADO.store(true, Ordering::Release);
    }

    /// Próximo candidato do freemode (ou desiste e fica o protagonista).
    fn seguir(v: &mut Vivo) {
        if !v.auto {
            return;
        }
        if v.resto.is_empty() {
            v.auto = false;
            v.log.push("modelo: freemode: nenhum candidato serviu; fica o personagem da historia".into());
        } else {
            let m = v.resto.remove(0);
            v.log.push(format!("modelo: freemode: tentando {m:#018x} ({} na fila)", v.resto.len()));
            v.fila.insert(0, Pedido::Trocar { modelo: m, roupa: Vec::new() });
        }
    }

    unsafe fn esconder(base: u64, e: Ent) {
        unsafe {
            hook::call_native(base, native::SET_ENTITY_VISIBLE, &[e.0, e.1, 0]);
            hook::call_native(base, native::SET_ENTITY_ALPHA, &[e.0, e.1, 0, 0]);
        }
    }

    /// Thread do console / laço: entra na fila. Recusa com `modelo = 0`.
    pub fn pedir(p: Pedido) -> String {
        if !LIGADO.load(Ordering::Acquire) {
            return "modelo = 0 no sixm.ini (desligado)".into();
        }
        let Ok(mut g) = ESTADO.lock() else { return "trava".into() };
        let Some(v) = g.as_mut() else { return "nao configurado".into() };
        if v.fila.len() >= 8 {
            return "fila cheia".into();
        }
        let txt = format!("na fila: {p:?}; resultado no log (linhas 'modelo:')");
        v.fila.push(p);
        txt
    }

    pub fn drenar_log() -> Vec<String> {
        ESTADO.lock().ok().and_then(|mut g| g.as_mut().map(|v| std::mem::take(&mut v.log))).unwrap_or_default()
    }

    fn f32b(v: f32) -> u64 {
        v.to_bits() as u64
    }
    fn pack(v: [f32; 3]) -> (u64, u64) {
        (f32b(v[0]) | (f32b(v[1]) << 32), f32b(v[2]))
    }

    /// GET_CLOSEST_PED num raio, mesma chamada de `puppet.rs`.
    unsafe fn mais_perto(base: u64, pos: [f32; 3], raio: f32) -> Option<Ent> {
        let mut out = [0u64; 4];
        let (c0, c1) = pack(pos);
        let ok = unsafe { hook::call_native(base, native::GET_CLOSEST_PED, &[c0, c1, f32b(raio), 1, 1, out.as_mut_ptr() as u64, 0, 0, 0, 0]) }[0] & 1 != 0;
        (ok && (out[0], out[1]) != (0, 0)).then_some((out[0], out[1]))
    }

    unsafe fn modelo_de(base: u64, e: Ent) -> u64 {
        let r = unsafe { hook::call_native(base, native::GET_ENTITY_MODEL, &[e.0, e.1]) };
        r[0]
    }

    /// Hashes dos handlers conferidos na imagem viva (uma vez).
    fn conferir(base: u64) -> bool {
        let mem = crate::win::SelfMem;
        [
            (g::CHANGE_PLAYER_TO_PED, g::H_CHANGE_PLAYER_TO_PED),
            (g::HAS_MODEL_LOADED, g::H_HAS_MODEL_LOADED),
            (g::IS_MODEL_A_PED, g::H_IS_MODEL_A_PED),
            (g::IS_MODEL_VALID, g::H_IS_MODEL_VALID),
        ]
        .iter()
        .all(|(rva, h)| crate::cru::conferir_hash(&mem, base, *rva, *h))
    }

    fn troca_em_andamento(base: u64) -> bool {
        // SAFETY: byte global do jogo (RVA medida), só leitura.
        crate::win::SelfMem.u8(base + g::SWITCH_IN_PROGRESS as u64).unwrap_or(1) != 0
    }

    /// Gancho do interpretador, qualquer script.
    pub fn script_tick(base: u64, thread: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        let now = Instant::now();
        let inicio = {
            let Ok(mut s) = INICIO.try_lock() else { return };
            *s.get_or_insert(now)
        };
        let ms = now.duration_since(inicio).as_millis() as u64;
        let ult = ULTIMO_MS.load(Ordering::Relaxed);
        if ms < ult + 100 || ULTIMO_MS.compare_exchange(ult, ms, Ordering::AcqRel, Ordering::Relaxed).is_err() {
            return;
        }
        let Ok(mut guard) = ESTADO.try_lock() else { return };
        let Some(v) = guard.as_mut() else { return };
        if matches!(v.passo, Passo::Parado) && v.fila.is_empty() {
            return;
        }
        if v.conferido.is_none() {
            let ok = conferir(base);
            v.conferido = Some(ok);
            v.log.push(format!("modelo: hashes dos handlers {}", if ok { "conferidos" } else { "NAO batem; modelo desligado" }));
        }
        if v.conferido != Some(true) {
            v.fila.clear();
            return;
        }
        // SAFETY (todas as chamadas abaixo): RVAs e células medidas no exe (game::modelo / native),
        // numa thread de script do jogo dentro do gancho.
        let me = unsafe { hook::call_native(base, native::PLAYER_PED_ID, &[]) };
        let me: Ent = (me[0], me[1]);
        if me == (0, 0) {
            return;
        }
        let passo = std::mem::replace(&mut v.passo, Passo::Parado);
        v.passo = match passo {
            Passo::Parado => {
                let p = v.fila.remove(0);
                match p {
                    Pedido::Listar => {
                        let pos = unsafe { hook::call_native(base, native::GET_ENTITY_COORDS, &[me.0, me.1, 1]) };
                        let pos = [f32::from_bits(pos[0] as u32), f32::from_bits((pos[0] >> 32) as u32), f32::from_bits(pos[1] as u32)];
                        let mut vistos: Vec<(u64, bool, u32)> = Vec::new();
                        let mut ents: Vec<Ent> = Vec::new();
                        for i in 0..17 {
                            if let Some(e) = unsafe { mais_perto(base, crate::puppet::probe_point(pos, i), 30.0) } {
                                if ents.contains(&e) {
                                    continue;
                                }
                                ents.push(e);
                                let m = unsafe { modelo_de(base, e) };
                                let humano = unsafe { hook::call_native(base, native::IS_PED_HUMAN, &[e.0, e.1]) }[0] & 1 != 0;
                                match vistos.iter_mut().find(|x| x.0 == m) {
                                    Some(x) => x.2 += 1,
                                    None => vistos.push((m, humano, 1)),
                                }
                            }
                        }
                        let eu = unsafe { modelo_de(base, me) };
                        v.log.push(format!("modelo: o seu = {eu:#018x}"));
                        v.log.push(resumo_modelos(&vistos));
                        Passo::Parado
                    }
                    Pedido::Vestir(itens) => {
                        v.roupa_depois = Some(itens);
                        Passo::Parado
                    }
                    Pedido::Auto(lista) => {
                        v.log.push(format!("modelo: freemode: {} candidato(s)", lista.len()));
                        v.auto = true;
                        v.resto = lista;
                        seguir(v);
                        Passo::Parado
                    }
                    Pedido::Voltar => match v.original {
                        Some(o) if o != me => {
                            trocar(base, v, me, o);
                            Passo::Parado
                        }
                        _ => {
                            v.log.push("modelo: nada para voltar (nenhuma troca feita nesta carga)".into());
                            Passo::Parado
                        }
                    },
                    Pedido::Trocar { modelo, roupa } => {
                        let valido = unsafe { hook::call_native(base, g::IS_MODEL_VALID, &[modelo]) }[0] & 1 != 0;
                        let ped = unsafe { hook::call_native(base, g::IS_MODEL_A_PED, &[modelo]) }[0] & 1 != 0;
                        if !valido || !ped {
                            v.log.push(format!("modelo: {modelo:#x} recusado (IS_MODEL_VALID {valido}, IS_MODEL_A_PED {ped})"));
                            seguir(v);
                            Passo::Parado
                        } else {
                            unsafe { hook::call_native(base, native::REQUEST_MODEL, &[modelo]) };
                            v.log.push(format!("modelo: {modelo:#x} valido e ped; carregando"));
                            Passo::Carregando { modelo, roupa, ate: now + Duration::from_secs(20) }
                        }
                    }
                }
            }
            Passo::Carregando { modelo, roupa, ate } => {
                if unsafe { hook::call_native(base, g::HAS_MODEL_LOADED, &[modelo]) }[0] & 1 != 0 {
                    let c = unsafe { hook::call_native(base, native::GET_ENTITY_COORDS, &[me.0, me.1, 1]) };
                    let p = [f32::from_bits(c[0] as u32), f32::from_bits((c[0] >> 32) as u32), f32::from_bits(c[1] as u32)];
                    let pos = [p[0] + 1.5, p[1], p[2]];
                    let ignorar = unsafe { mais_perto(base, pos, 5.0) }.filter(|e| *e != me && unsafe { modelo_de(base, *e) } == modelo);
                    v.log.push("modelo: carregado; pedindo o ped".into());
                    Passo::Criando { modelo, roupa, pos, ignorar, ate: now + Duration::from_secs(15) }
                } else if now > ate {
                    v.log.push(format!("modelo: {modelo:#x} nao carregou em 20 s"));
                    seguir(v);
                    Passo::Parado
                } else {
                    unsafe { hook::call_native(base, native::REQUEST_MODEL, &[modelo]) };
                    Passo::Carregando { modelo, roupa, ate }
                }
            }
            Passo::Criando { modelo, roupa, pos, ignorar, ate } => {
                if now > ate {
                    v.log.push(format!("modelo: nenhum script criou o ped em 15 s ({})", spawn::survey()));
                    seguir(v);
                    Passo::Parado
                } else {
                    match unsafe { spawn::create(base, thread, modelo, pos, 0.0) } {
                        spawn::Outcome::NoToken => Passo::Criando { modelo, roupa, pos, ignorar, ate },
                        spawn::Outcome::Refused(why) => {
                            v.log.push(format!("modelo: criar recusado: {why}"));
                            seguir(v);
                            Passo::Parado
                        }
                        spawn::Outcome::Queued { token, task, .. } => {
                            v.log.push(format!("modelo: jogo aceitou criar (token {token}, task {task:#x})"));
                            Passo::Procurando { modelo, roupa, pos, ignorar, visto: None, prox: now + Duration::from_millis(500), ate: now + Duration::from_secs(10) }
                        }
                    }
                }
            }
            Passo::Procurando { modelo, roupa, pos, ignorar, visto, prox, ate } => {
                if now > ate {
                    v.log.push("modelo: o ped novo nao apareceu em 10 s".into());
                    seguir(v);
                    Passo::Parado
                } else if now < prox {
                    Passo::Procurando { modelo, roupa, pos, ignorar, visto, prox, ate }
                } else {
                    let achado = unsafe { mais_perto(base, pos, 5.0) }.filter(|e| *e != me && Some(*e) != ignorar && unsafe { modelo_de(base, *e) } == modelo);
                    match achado.filter(|a| visto == Some(*a)) {
                        Some(novo) if v.auto && unsafe { hook::call_native(base, native::IS_PED_HUMAN, &[novo.0, novo.1]) }[0] & 1 == 0 => {
                            unsafe { esconder(base, novo) };
                            v.log.push(format!("modelo: freemode: {modelo:#x} nao e humano; escondido"));
                            seguir(v);
                            Passo::Parado
                        }
                        Some(novo) => {
                            unsafe {
                                hook::call_native(base, native::SET_ENTITY_VISIBLE, &[novo.0, novo.1, 1]);
                                hook::call_native(base, native::SET_ENTITY_ALPHA, &[novo.0, novo.1, 255, 0]);
                            }
                            if trocar(base, v, me, novo) {
                                if v.auto {
                                    v.log.push(format!("modelo: freemode: jogador agora e {modelo:#018x}"));
                                }
                                v.auto = false;
                                v.resto.clear();
                                if !roupa.is_empty() {
                                    v.roupa_depois = Some(roupa);
                                }
                            } else if v.auto {
                                unsafe { esconder(base, novo) };
                                seguir(v);
                            }
                            Passo::Parado
                        }
                        None => Passo::Procurando { modelo, roupa, pos, ignorar, visto: achado, prox: now + Duration::from_millis(500), ate },
                    }
                }
            }
            Passo::Vestindo { ped, coll, task, somando, ate } => {
                let release = || unsafe {
                    hook::call_native(base, crate::game::look::RELEASE_OUTFIT_COLLECTION, &[coll as u64]);
                };
                if now > ate {
                    release();
                    v.log.push(format!("modelo: vestir passou do tempo no passo {} (status {:?})", if somando { "add" } else { "fetch" }, spawn::task_status(task)));
                    Passo::Parado
                } else if spawn::task_status(task) != Some(crate::game::look::TASK_DONE) {
                    Passo::Vestindo { ped, coll, task, somando, ate }
                } else if somando {
                    release();
                    v.log.push("modelo: vestido".into());
                    Passo::Parado
                } else {
                    match unsafe { spawn::outfit_task(base, thread, coll, Some(ped)) } {
                        spawn::Outcome::Queued { task, .. } => Passo::Vestindo { ped, coll, task, somando: true, ate: now + Duration::from_secs(10) },
                        spawn::Outcome::NoToken => Passo::Vestindo { ped, coll, task, somando, ate },
                        spawn::Outcome::Refused(why) => {
                            release();
                            v.log.push(format!("modelo: vestir recusado no add: {why}"));
                            Passo::Parado
                        }
                    }
                }
            }
        };
        // Roupa pendente, só com nada em andamento: começa no ped atual do jogador.
        if matches!(v.passo, Passo::Parado) {
            if let Some(itens) = v.roupa_depois.take() {
                v.passo = comecar_vestir(base, thread, v, me, itens, now);
            }
        }
    }

    fn trocar(base: u64, v: &mut Vivo, antigo: Ent, novo: Ent) -> bool {
        if troca_em_andamento(base) {
            v.log.push("modelo: o jogo ja esta trocando de personagem; tente de novo".into());
            return false;
        }
        // Células [file] 0x044FCEA0: 0 = u8 jogador (0), 1..2 = Ped, 3/4/5 = BOOL (manter tarefas, p3, p4).
        let r = unsafe { hook::call_native(base, g::CHANGE_PLAYER_TO_PED, &[0, novo.0, novo.1, 0, 0, 0]) }[0] & 1 != 0;
        let agora = unsafe { hook::call_native(base, native::PLAYER_PED_ID, &[]) };
        let agora: Ent = (agora[0], agora[1]);
        v.log.push(format!(
            "modelo: _CHANGE_PLAYER_TO_PED devolveu {r}; PLAYER_PED_ID antes {:#x}:{:#x}, depois {:#x}:{:#x} ({})",
            antigo.0,
            antigo.1,
            agora.0,
            agora.1,
            if agora == novo { "e o ped novo" } else { "NAO e o ped novo" }
        ));
        if r {
            v.original.get_or_insert(antigo);
            if !v.manter_antigo && Some(antigo) == v.original && antigo != novo {
                unsafe { hook::call_native(base, native::SET_ENTITY_ALPHA, &[antigo.0, antigo.1, 0, 0]) };
            }
            if Some(novo) == v.original {
                unsafe { hook::call_native(base, native::SET_ENTITY_ALPHA, &[novo.0, novo.1, 255, 0]) };
            }
        }
        r
    }

    fn comecar_vestir(base: u64, thread: u64, v: &mut Vivo, ped: Ent, itens: Vec<u64>, now: Instant) -> Passo {
        use crate::game::look as l;
        let coll = unsafe { hook::call_native(base, l::REQUEST_OUTFIT_COLLECTION, &[]) }[0] as u32;
        if coll == 0 || coll & 0xFFFF == 0xFFFF {
            v.log.push(format!("modelo: sem colecao de roupa livre ({coll:#x})"));
            return Passo::Parado;
        }
        let n = itens.iter().filter(|it| unsafe { hook::call_native(base, l::INSERT_OUTFIT_COLLECTION_ITEM, &[coll as u64, **it]) }[0] & 1 != 0).count();
        match unsafe { spawn::outfit_task(base, thread, coll, None) } {
            spawn::Outcome::Queued { task, .. } => {
                v.log.push(format!("modelo: vestindo {n}/{} itens (colecao {coll:#x}, fetch {task:#x})", itens.len()));
                Passo::Vestindo { ped, coll, task, somando: false, ate: now + Duration::from_secs(10) }
            }
            other => {
                unsafe { hook::call_native(base, l::RELEASE_OUTFIT_COLLECTION, &[coll as u64]) };
                match other {
                    // Este script não tem o token; tenta no próximo tick (de outro script).
                    spawn::Outcome::NoToken => v.roupa_depois = Some(itens),
                    spawn::Outcome::Refused(why) => v.log.push(format!("modelo: vestir recusado: {why}")),
                    _ => {}
                }
                Passo::Parado
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_bate_com_os_valores_conhecidos() {
        // VISE wardrobe-ped-models: nomes de .rdata com o hash calculado por eles.
        assert_eq!(model_hash("Prop_Am_CS_Construction_Lift_01a_Anim"), 0x2C99_CD37_0F6D_3C78);
        assert_eq!(model_hash("digger_batchlod"), 0x0F82_8B7E_B52D_3D7F);
        assert_eq!(model_hash("DIGGER_batchlod"), model_hash("digger_batchlod"));
    }

    #[test]
    fn parse() {
        assert_eq!(parse_modelo("0xFBF1DAE41545B75D"), Some(0xFBF1_DAE4_1545_B75D));
        assert_eq!(parse_modelo("digger_batchlod"), Some(0x0F82_8B7E_B52D_3D7F));
        assert_eq!(parse_modelo("0x0"), None);
        assert_eq!(parse_modelo("a b"), None);
        assert_eq!(parse_modelo(""), None);
        assert_eq!(parse_itens(&["0x12345678", "abcdef0012345678"]), Some(vec![0x1234_5678, 0xabcd_ef00_1234_5678]));
        assert_eq!(parse_itens(&["0x100000000"]), None); // item de 32 bits baixos = 0
        assert_eq!(parse_itens(&[]), None);
    }

    #[test]
    fn sexo() {
        assert_eq!(sexo_de_identidade(r#"[{"id":1,"nome":"Ian","sexo":"F","idade":20}]"#), Some('F'));
        assert_eq!(sexo_de_identidade(r#"{"sexo" : "M"}"#), Some('M'));
        assert_eq!(sexo_de_identidade(r#"{"nome":"x"}"#), None);
    }

    #[test]
    fn config_por_sexo() {
        let mut c = Config::default();
        for (k, v) in [("modelo_por_sexo", "1"), ("modelo_m", "0x11"), ("modelo_f", "0x22"), ("modelo_roupa_f", "0xaa, 0xbb")] {
            assert!(c.set(k, v));
        }
        assert_eq!(c.para_sexo('F'), None, "modelo = 0 desliga tudo");
        c.set("modelo", "1");
        assert_eq!(c.para_sexo('F'), Some((0x22, vec![0xaa, 0xbb])));
        assert_eq!(c.para_sexo('M'), Some((0x11, vec![])));
        assert!(!c.set("outra", "1"));
        assert!(!c.manter_antigo);
        c.set("modelo_esconder", "0");
        assert!(c.manter_antigo);
    }

    #[test]
    fn jogador() {
        assert_eq!(Jogador::parse("auto"), Some(Jogador::Auto));
        assert_eq!(Jogador::parse("Freemode"), Some(Jogador::Auto));
        assert_eq!(Jogador::parse("historia"), Some(Jogador::Historia));
        assert_eq!(Jogador::parse("0x11"), Some(Jogador::Fixo(0x11)));
        assert_eq!(Jogador::parse(""), None);
        assert_eq!(Jogador::Padrao.resolver(true), Jogador::Historia);
        assert_eq!(Jogador::Padrao.resolver(false), Jogador::Historia);
        assert_eq!(Jogador::Historia.resolver(true), Jogador::Historia);
        let mut c = Config::default();
        assert!(c.set("modelo_jogador", "0x22"));
        assert_eq!(c.jogador, Jogador::Fixo(0x22));
        assert_eq!(parse_evento("__lv:modelo", r#"["auto"]"#), Some(Jogador::Auto));
        assert_eq!(parse_evento("__lv:modelo", r#"["historia"]"#), Some(Jogador::Historia));
        assert_eq!(parse_evento("__lv:outro", r#"["auto"]"#), None);
    }

    #[test]
    fn padrao_com_servidor_e_freemode() {
        let c = crate::net::parse_ini("server = 127.0.0.1:30120\n");
        assert_eq!(c.modelo.jogador.resolver(c.server.is_some()), Jogador::Historia);
        let c = crate::net::parse_ini("");
        assert_eq!(c.modelo.jogador.resolver(c.server.is_some()), Jogador::Historia);
        let c = crate::net::parse_ini("server = 127.0.0.1:30120\nmodelo_jogador = historia\n");
        assert_eq!(c.modelo.jogador, Jogador::Historia);
        // dono do servidor manda pelo __lv:config
        let l = crate::servidor_cfg::parse_evento("__lv:config", r#"["modelo_jogador=0x33", "spawn_pontos=1,2,3; 4,5,6,90", "spawn_espera=5"]"#).unwrap();
        assert_eq!(l.len(), 3);
        let t = crate::servidor_cfg::juntar("server = 127.0.0.1:30120\n", Some(&crate::servidor_cfg::arquivo(&l)));
        let c = crate::net::parse_ini(&t);
        assert_eq!(c.modelo.jogador, Jogador::Fixo(0x33));
        assert_eq!(c.nascer.lista().len(), 2);
        assert_eq!(c.nascer.espera_s, 5);
    }

    #[test]
    fn candidatos() {
        let regs = [0xFBF1_DAE4_1545_B75D, 5, 6, 7, 6, 0, 8, 9, 10];
        let c = candidatos_auto(&regs, &[9, 0x6B13_B6B4_3F95_9856], 42, 16);
        assert_eq!(c[0], 9, "visto na rua vem primeiro");
        assert_eq!(c.len(), 6);
        assert!(!c.contains(&0xFBF1_DAE4_1545_B75D) && !c.contains(&0));
        let mut o = c.clone();
        o.sort();
        assert_eq!(o, vec![5, 6, 7, 8, 9, 10]);
        let muitos: Vec<u64> = (100..200).collect();
        assert_ne!(candidatos_auto(&muitos, &[], 1, 16), candidatos_auto(&muitos, &[], 2, 16), "cada semente embaralha diferente");
        assert_eq!(candidatos_auto(&regs, &[], 1, 2).len(), 2);
    }

    #[test]
    fn lista_de_peds_da_memoria() {
        use crate::game::modelinfo as mi;
        let base = 0x1_4000_0000u64;
        let mut m = crate::mem::FakeMem::default();
        let slots = 0x2000_0000u64;
        let bitmap = 0x2100_0000u64;
        m.put_u64(base + mi::SLOT_BASE as u64, slots);
        m.put(base + mi::SLOT_PASSO as u64, 8u32.to_le_bytes().to_vec());
        m.put(base + mi::SLOT_MAX as u64, 4u32.to_le_bytes().to_vec());
        m.put_u64(base + mi::SLOT_BITMAP as u64, bitmap);
        m.put(bitmap, vec![0b1011]);
        // slot 0: ped, slot 1: veículo, slot 2: livre (bit 0), slot 3: ped
        let infos = [0x3000_0000u64, 0x3000_1000, 0x3000_2000, 0x3000_3000];
        let mut tab = Vec::new();
        for i in infos {
            tab.extend_from_slice(&i.to_le_bytes());
        }
        m.put(slots, tab);
        for (i, (tipo, h)) in [(6u8, 0xAAu64), (5, 0xBB), (6, 0xCC), (0x0E, 0xDD)].iter().enumerate() {
            let mut info = vec![0u8; 0xA0];
            info[0x60..0x68].copy_from_slice(&h.to_le_bytes());
            info[0x99] = *tipo;
            m.put(infos[i], info);
        }
        assert_eq!(modelos_ped(&m, base), vec![0xAA, 0xDD]);
        assert!(modelos_ped(&crate::mem::FakeMem::default(), base).is_empty());
    }

    #[test]
    fn resumo() {
        let s = resumo_modelos(&[(1, true, 1), (2, false, 3)]);
        assert!(s.starts_with("modelo: 2 modelo(s)"));
        assert!(s.find("0x0000000000000002").unwrap() < s.find("0x0000000000000001").unwrap());
    }
}
