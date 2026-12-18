//! Hora e clima do servidor (como no FiveM: todo mundo vê a mesma hora e o mesmo tempo).
//! DESLIGADO por padrão (`clima = 0`). Estado 2026-12-15: medido NO ARQUIVO, NADA rodou no jogo.
//!
//! O que chega (eventos de servidor, JSON):
//! - `__lv:clock`   `[hora, minuto, segundo, ms_por_minuto]` — 0 em ms_por_minuto = hora parada.
//!                  Sem o 4º valor = 5000 (a velocidade normal do jogo, medida abaixo).
//! - `__lv:weather` `["NOME" | hash, segundos_de_transicao]` — `["off"]` / `[]` devolve o clima ao jogo.
//! Prioridade: `hora_fixa` / `clima_fixo` do sixm.ini > último pedido (servidor ou console `N hora` / `N clima`).
//!
//! [file] Medido no exe (SHA-256 e95020b2...8993, capstone, 15/12). Para TODAS as nativas abaixo a busca de
//! chamadas diretas de 4 níveis NÃO chega em 0x00A54D90 / 0x04F61E80 / 0x04F61F00 (o caminho do crash do
//! SET_ENTITY_AS_MISSION_ENTITY). PAUSE_CLOCK chega (0x03CD53C0 -> 0x03CE0480 -> 0x00A54D90): NÃO é usada;
//! hora parada = o cliente repõe a hora quando o relógio do jogo anda.
//! - SET_CLOCK_TIME 0x03CD69A0: células (h @0, m @8, s @16, BOOL @24) -> 0x03CDE5E0(h, m, s, b). Com b != 0
//!   chama antes 0x0263A630 (evento de "pular tempo"); mandamos 0.
//! - GET_CLOCK_HOURS 0x03CD0E10 / GET_CLOCK_MINUTES 0x03CD0E60: sem célula, int na célula de resultado 0 (cdqe).
//! - SET_WEATHER_TYPE 0x03E920D0: (Hash @0, b1 @8, b2 @16, b3 @24, f32 @32, b5 @40, b6 @48) -> 0x03E950F0.
//!   Lá: índice = 0x01CD5210(hash) (tabela de apelidos e depois tabela de climas); índice >= contagem = nada.
//!   Se b3 e tempo != 0: 0x02370EB0(índice, tempo*1000, 1) (transição). Senão: b1&&b2 -> 0x02371E60 (grava o
//!   índice em anterior/próximo/persistente: troca NA HORA e fica); b1 só -> 0x02370C10; b2 só -> 0x02371FA0;
//!   nenhum -> nada. b6 zera dois globais. Usamos (hash,1,1,0,0,0,0) = na hora e fica; com transição
//!   (hash,0,0,1,seg,0,0).
//! - GET_PREV_WEATHER_TYPE_HASH_NAME 0x03E86EC0 -> 0x03EB0580: `tabela[[0x0AB46190]].hash` na célula 0.
//!   GET_NEXT_WEATHER_TYPE_HASH_NAME 0x03E86810 (mesma forma, índice próximo).
//! - CLEAR_WEATHER_TYPE_PERSIST 0x03E83470 e CLEAR_OVERRIDE_WEATHER 0x03E830B0: sem células.
//! - Tabela de climas (lida em 0x01CD5210): contagem u32 em RVA 0x0AB45E80, ponteiro u64 em 0x0AB45EB8,
//!   entradas de 0x38 bytes com o hash (joaat) em +0. Apelidos: contagem u32 em 0x0AB45ED4, ponteiro em
//!   0x0AB45ED8, pares {de u32, para u32}.
//! DESCONHECIDO: os NOMES dos climas deste jogo (estão nos dados, não no exe). O exe só compara com
//! THUNDER 0xB677829F e HAIL 0x75A9E268 (VISE `weather-time-water`). Por isso o cliente loga a tabela viva
//! (hashes, com o nome quando bate com um nome conhecido de outros jogos da Rockstar) e aceita `0xHASH`.

/// Uma nativa (nome, hash do catálogo VISE 1.0.2.1, rva do handler).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nat {
    pub nome: &'static str,
    pub hash: u64,
    pub rva: u32,
}

pub const SET_CLOCK_TIME: Nat = Nat { nome: "SET_CLOCK_TIME", hash: 0x04D2_1127_C5AD_3A60, rva: 0x03CD_69A0 };
pub const GET_CLOCK_HOURS: Nat = Nat { nome: "GET_CLOCK_HOURS", hash: 0x3D4E_6E66_37D3_0DF7, rva: 0x03CD_0E10 };
pub const GET_CLOCK_MINUTES: Nat = Nat { nome: "GET_CLOCK_MINUTES", hash: 0x47DC_2440_B1E9_DDCE, rva: 0x03CD_0E60 };
pub const SET_WEATHER_TYPE: Nat = Nat { nome: "SET_WEATHER_TYPE", hash: 0x01F6_A4A5_A6E8_B0E5, rva: 0x03E9_20D0 };
pub const GET_PREV_WEATHER: Nat = Nat { nome: "GET_PREV_WEATHER_TYPE_HASH_NAME", hash: 0x4358_CD16_B414_BD51, rva: 0x03E8_6EC0 };
pub const GET_NEXT_WEATHER: Nat = Nat { nome: "GET_NEXT_WEATHER_TYPE_HASH_NAME", hash: 0x09D5_557C_AEFD_E2C9, rva: 0x03E8_6810 };
pub const CLEAR_WEATHER_TYPE_PERSIST: Nat = Nat { nome: "CLEAR_WEATHER_TYPE_PERSIST", hash: 0xECE1_B516_27A2_01A3, rva: 0x03E8_3470 };
pub const CLEAR_OVERRIDE_WEATHER: Nat = Nat { nome: "CLEAR_OVERRIDE_WEATHER", hash: 0x9001_C33C_7F5C_670E, rva: 0x03E8_30B0 };

pub const TODAS: [Nat; 8] =
    [SET_CLOCK_TIME, GET_CLOCK_HOURS, GET_CLOCK_MINUTES, SET_WEATHER_TYPE, GET_PREV_WEATHER, GET_NEXT_WEATHER, CLEAR_WEATHER_TYPE_PERSIST, CLEAR_OVERRIDE_WEATHER];

/// [file] Tabela de climas e de apelidos (ver o topo).
pub const TAB_CONTAGEM: u32 = 0x0AB4_5E80;
pub const TAB_PONTEIRO: u32 = 0x0AB4_5EB8;
pub const TAB_PASSO: u64 = 0x38;
pub const APELIDO_CONTAGEM: u32 = 0x0AB4_5ED4;
pub const APELIDO_PONTEIRO: u32 = 0x0AB4_5ED8;

/// Velocidade normal do relógio (VISE: `g_msPerGameMinute` = 5000 no CClock::Init). Só usada como padrão do evento.
pub const MS_POR_MINUTO_PADRAO: u32 = 5000;

/// Nomes de clima de outros jogos da Rockstar, só para ROTULAR hashes no log. Não garante que existam aqui.
pub const NOMES_CONHECIDOS: [&str; 30] = [
    "EXTRASUNNY", "CLEAR", "CLOUDS", "SMOG", "FOGGY", "FOG", "OVERCAST", "RAIN", "THUNDER", "THUNDERSTORM", "CLEARING", "NEUTRAL",
    "SNOW", "BLIZZARD", "SNOWLIGHT", "XMAS", "HALLOWEEN", "HAIL", "SUNNY", "DRIZZLE", "SHOWER", "HURRICANE", "SANDSTORM", "MISTY",
    "HIGHPRESSURE", "LOWPRESSURE", "WHITEOUT", "GROUNDBLIZZARD", "SLEET", "OVERCASTDARK",
];

pub fn nome_de(hash: u32) -> Option<&'static str> {
    NOMES_CONHECIDOS.iter().copied().find(|n| crate::cru::joaat(n) == hash)
}

/// `0xHASH` ou um nome (vira joaat, sem diferença de maiúscula).
pub fn hash_de(v: &str) -> Option<u32> {
    let v = v.trim().trim_matches('"');
    if let Some(h) = v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
        return u32::from_str_radix(h, 16).ok().filter(|h| *h != 0);
    }
    (!v.is_empty() && v.len() <= 64 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then(|| crate::cru::joaat(v))
}

pub fn descrever_hash(h: u32) -> String {
    match nome_de(h) {
        Some(n) => format!("{h:#010x} ({n})"),
        None => format!("{h:#010x}"),
    }
}

/// Hora pedida: minutos do dia no momento `recebido_ms`, andando `ms_por_min` (0 = parada).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hora {
    pub minutos: f64,
    pub ms_por_min: u32,
}

impl Hora {
    pub fn nova(h: u32, m: u32, s: u32, ms_por_min: u32) -> Option<Hora> {
        (h < 24 && m < 60 && s < 60).then(|| Hora { minutos: (h * 60 + m) as f64 + s as f64 / 60.0, ms_por_min })
    }
    /// Minutos do dia (0..1440) depois de `passou_ms`.
    pub fn em(&self, passou_ms: u64) -> f64 {
        let anda = if self.ms_por_min == 0 { 0.0 } else { passou_ms as f64 / self.ms_por_min as f64 };
        (self.minutos + anda).rem_euclid(1440.0)
    }
}

/// Pedido de clima: Some(hash, transição em segundos) ou None = devolver ao jogo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clima {
    pub hash: u32,
    pub transicao: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Hora(Option<Hora>),
    Clima(Option<Clima>),
}

/// `hora_fixa = 12` / `12:30` / `12 30`.
pub fn parse_hora_fixa(v: &str) -> Option<Hora> {
    let p: Vec<&str> = v.split(|c: char| c == ':' || c.is_whitespace()).filter(|s| !s.is_empty()).collect();
    let n = |i: usize| p.get(i).map_or(Some(0), |s| s.parse::<u32>().ok());
    if p.is_empty() || p.len() > 3 {
        return None;
    }
    Hora::nova(n(0)?, n(1)?, n(2)?, 0)
}

/// Lê `__lv:clock` e `__lv:weather`. Qualquer coisa estranha = None.
pub fn parse_evento(nome: &str, args: &str) -> Option<Pedido> {
    let inner = args.trim().strip_prefix('[')?.strip_suffix(']')?.trim();
    let partes: Vec<&str> = if inner.is_empty() { Vec::new() } else { inner.split(',').map(str::trim).collect() };
    match nome {
        "__lv:clock" => {
            let a = crate::combat::parse_numbers(args)?;
            let i = |v: f64| (v >= 0.0 && v.fract() == 0.0 && v < 1e9).then_some(v as u32);
            if a.len() < 2 || a.len() > 4 {
                return None;
            }
            let s = a.get(2).map_or(Some(0), |v| i(*v))?;
            let ms = a.get(3).map_or(Some(MS_POR_MINUTO_PADRAO), |v| i(*v))?;
            Some(Pedido::Hora(Some(Hora::nova(i(a[0])?, i(a[1])?, s, ms)?)))
        }
        "__lv:weather" => {
            let Some(primeiro) = partes.first() else { return Some(Pedido::Clima(None)) };
            if partes.len() > 2 {
                return None;
            }
            let txt = primeiro.trim_matches('"');
            if txt.eq_ignore_ascii_case("off") || txt.is_empty() {
                return Some(Pedido::Clima(None));
            }
            let hash = if primeiro.starts_with('"') {
                hash_de(txt)?
            } else {
                let v: f64 = txt.parse().ok()?;
                (v > 0.0 && v <= u32::MAX as f64 && v.fract() == 0.0).then_some(v as u32)?
            };
            let transicao = match partes.get(1) {
                Some(t) => t.parse::<f32>().ok().filter(|t| (0.0..=600.0).contains(t))?,
                None => 0.0,
            };
            Some(Pedido::Clima(Some(Clima { hash, transicao })))
        }
        _ => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    /// `clima = 0|1`. Com 0 nada é chamado (nem leitura).
    pub ligado: bool,
    /// `hora_fixa = HH[:MM[:SS]]`: hora parada, ganha do servidor.
    pub hora_fixa: Option<Hora>,
    /// `clima_fixo = NOME | 0xHASH`: ganha do servidor.
    pub clima_fixo: Option<u32>,
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        match k {
            "clima" => self.ligado = v.trim() == "1",
            "hora_fixa" => self.hora_fixa = parse_hora_fixa(v),
            "clima_fixo" => self.clima_fixo = hash_de(v),
            _ => return false,
        }
        true
    }
    pub fn descrever(&self) -> String {
        format!(
            "clima={} hora_fixa={} clima_fixo={}",
            self.ligado as u8,
            self.hora_fixa.map_or("-".into(), |h| format!("{:02}:{:02}", (h.minutos / 60.0) as u32, (h.minutos as u32) % 60)),
            self.clima_fixo.map_or("-".into(), descrever_hash)
        )
    }
}

/// O jogo visto pelo plano (falso nos testes).
pub trait Jogo {
    fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4];
}

/// Diferença circular em minutos (-720..720) de `b` para `a`.
pub fn diferenca(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(1440.0);
    if d > 720.0 { d - 1440.0 } else { d }
}

/// Decide quando chamar o quê. Rodado 1 vez por segundo do gancho.
#[derive(Debug, Default)]
pub struct Plano {
    cfg: Config,
    hora: Option<(Hora, u64)>,
    clima: Option<Clima>,
    /// Clima que já mandamos (hash) e quando; None = nada mandado.
    clima_feito: Option<(u32, u64)>,
    /// Precisa limpar o clima (pedido "off" depois de ter mandado algo).
    limpar: bool,
    /// Tabela viva de climas + apelidos (vazia = ainda não lida: não confere).
    tabela: Vec<u32>,
    pub correcoes: u64,
}

/// Depois de mandar um clima, só confere de novo depois disto (deixa a transição acontecer).
pub const RECONFERIR_CLIMA_MS: u64 = 30_000;

impl Plano {
    pub fn novo(cfg: Config) -> Plano {
        Plano { cfg, ..Default::default() }
    }

    pub fn set_tabela(&mut self, t: Vec<u32>) {
        self.tabela = t;
    }

    pub fn pedir(&mut self, p: Pedido, agora_ms: u64) -> String {
        match p {
            Pedido::Hora(h) => {
                self.hora = h.map(|h| (h, agora_ms));
                let fixa = if self.cfg.hora_fixa.is_some() { " (hora_fixa do ini ganha)" } else { "" };
                match h {
                    Some(h) => format!(
                        "clima: hora pedida {:02}:{:02} {}{fixa}",
                        (h.minutos / 60.0) as u32,
                        (h.minutos as u32) % 60,
                        if h.ms_por_min == 0 { "parada".to_string() } else { format!("andando {} ms/min", h.ms_por_min) }
                    ),
                    None => format!("clima: hora devolvida ao jogo{fixa}"),
                }
            }
            Pedido::Clima(c) => {
                if c.is_none() && self.clima_feito.is_some() {
                    self.limpar = true;
                }
                self.clima = c;
                self.clima_feito = None;
                let fixo = if self.cfg.clima_fixo.is_some() { " (clima_fixo do ini ganha)" } else { "" };
                match c {
                    Some(c) => format!("clima: clima pedido {} transicao {} s{fixo}", descrever_hash(c.hash), c.transicao),
                    None => format!("clima: clima devolvido ao jogo{fixo}"),
                }
            }
        }
    }

    fn alvo_hora(&self, agora_ms: u64) -> Option<(f64, bool)> {
        if let Some(h) = self.cfg.hora_fixa {
            return Some((h.minutos, true));
        }
        self.hora.map(|(h, t)| (h.em(agora_ms.saturating_sub(t)), h.ms_por_min == 0))
    }

    fn alvo_clima(&self) -> Option<Clima> {
        self.cfg.clima_fixo.map(|hash| Clima { hash, transicao: 0.0 }).or(self.clima)
    }

    pub fn tick(&mut self, agora_ms: u64, j: &mut dyn Jogo) -> Vec<String> {
        let mut log = Vec::new();
        // v156b: tela de personagem com palco: o palco segura a hora clara; aqui não corrige até ele soltar
        let palco = crate::palco::ATIVO.load(std::sync::atomic::Ordering::Acquire);
        if let (Some((alvo, parada)), false) = (self.alvo_hora(agora_ms), palco) {
            let h = j.chamar(GET_CLOCK_HOURS, &[])[0] as u32 as i32;
            let m = j.chamar(GET_CLOCK_MINUTES, &[])[0] as u32 as i32;
            let jogo = (h * 60 + m) as f64;
            let d = diferenca(alvo, jogo);
            // Parada: qualquer minuto de diferença. Andando: 2+ minutos (o jogo e o servidor andam juntos).
            let limite = if parada { 1.0 } else { 2.0 };
            if (0..24).contains(&h) && (0..60).contains(&m) && d.abs() >= limite {
                let total_s = (alvo * 60.0).round() as u64 % 86_400;
                let (hh, mm, ss) = (total_s / 3600, total_s / 60 % 60, total_s % 60);
                j.chamar(SET_CLOCK_TIME, &[hh, mm, ss, 0]);
                self.correcoes += 1;
                if self.correcoes <= 3 || self.correcoes % 100 == 0 {
                    log.push(format!("clima: hora do jogo {h:02}:{m:02} -> {hh:02}:{mm:02}:{ss:02} (correcao {})", self.correcoes));
                }
            }
        }
        if self.limpar {
            self.limpar = false;
            j.chamar(CLEAR_WEATHER_TYPE_PERSIST, &[]);
            j.chamar(CLEAR_OVERRIDE_WEATHER, &[]);
            log.push("clima: CLEAR_WEATHER_TYPE_PERSIST + CLEAR_OVERRIDE_WEATHER".into());
        }
        if let Some(c) = self.alvo_clima() {
            if !self.tabela.is_empty() && !self.tabela.contains(&c.hash) {
                if self.clima_feito.map(|f| f.0) != Some(c.hash) {
                    log.push(format!("clima: {} NAO existe na tabela do jogo; nada feito (ver a linha 'tabela de climas')", descrever_hash(c.hash)));
                    self.clima_feito = Some((c.hash, agora_ms));
                }
                return log;
            }
            let precisa = match self.clima_feito {
                None => true,
                Some((h, _)) if h != c.hash => true,
                Some((_, t)) if agora_ms.saturating_sub(t) >= RECONFERIR_CLIMA_MS => {
                    let prev = j.chamar(GET_PREV_WEATHER, &[])[0] as u32;
                    let next = j.chamar(GET_NEXT_WEATHER, &[])[0] as u32;
                    if prev == c.hash && next == c.hash {
                        self.clima_feito = Some((c.hash, agora_ms));
                        false
                    } else {
                        log.push(format!("clima: o jogo mudou o clima ({} -> {}); repondo", descrever_hash(prev), descrever_hash(next)));
                        true
                    }
                }
                _ => false,
            };
            if precisa {
                let primeira = self.clima_feito.map(|f| f.0) != Some(c.hash);
                if primeira && c.transicao > 0.0 {
                    j.chamar(SET_WEATHER_TYPE, &[c.hash as u64, 0, 0, 1, c.transicao.to_bits() as u64, 0, 0]);
                } else {
                    j.chamar(SET_WEATHER_TYPE, &[c.hash as u64, 1, 1, 0, 0, 0, 0]);
                }
                log.push(format!("clima: SET_WEATHER_TYPE {} {}", descrever_hash(c.hash), if primeira && c.transicao > 0.0 { "com transicao" } else { "na hora" }));
                self.clima_feito = Some((c.hash, agora_ms));
            }
        }
        log
    }
}

/// Lê a tabela viva de climas (hashes) e os apelidos (`de`). None = ainda não carregada / leitura falhou.
pub fn ler_tabela(mem: &dyn crate::mem::Mem, base: u64) -> Option<(Vec<u32>, Vec<u32>)> {
    let n = mem.u32(base + TAB_CONTAGEM as u64)?;
    let p = mem.u64(base + TAB_PONTEIRO as u64)?;
    if n == 0 || n > 256 || p == 0 {
        return None;
    }
    let mut v = Vec::new();
    for i in 0..n as u64 {
        v.push(mem.u32(p + i * TAB_PASSO)?);
    }
    let mut ap = Vec::new();
    let na = mem.u32(base + APELIDO_CONTAGEM as u64).unwrap_or(0);
    let pa = mem.u64(base + APELIDO_PONTEIRO as u64).unwrap_or(0);
    if na <= 256 && pa != 0 {
        for i in 0..na as u64 {
            if let Some(h) = mem.u32(pa + i * 8) {
                ap.push(h);
            }
        }
    }
    Some((v, ap))
}

/// True quando o handler em `base + rva` tem `mov rcx, <hash>` (como todo handler do arquivo).
pub fn conferir(mem: &dyn crate::mem::Mem, base: u64, n: &Nat) -> bool {
    crate::cru::conferir_hash(mem, base, n.rva, n.hash)
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    const INTERVALO_MS: u64 = 1000;

    struct Vivo {
        plano: Plano,
        inicio: Instant,
        log: Vec<String>,
    }

    static LIGADO: AtomicBool = AtomicBool::new(false);
    static ULTIMO_MS: AtomicU64 = AtomicU64::new(0);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);

    struct Real {
        base: u64,
    }
    impl Jogo for Real {
        fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4] {
            // SAFETY: handler conferido por `iniciar`; células lidas do handler no arquivo; thread de script.
            unsafe { hook::call_native(self.base, n.rva, celulas) }
        }
    }

    pub fn iniciar(cfg: &Config, mem: &dyn crate::mem::Mem, base: u64) -> (bool, Vec<String>) {
        LIGADO.store(false, Ordering::Release);
        let mut linhas = vec![format!("clima: {} (experimental, nunca rodou no jogo)", cfg.descrever())];
        if let Some(n) = TODAS.iter().find(|n| !conferir(mem, base, n)) {
            linhas.push(format!("clima: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome));
            return (false, linhas);
        }
        match ESTADO.lock() {
            Ok(mut e) => *e = Some(Vivo { plano: Plano::novo(cfg.clone()), inicio: Instant::now(), log: Vec::new() }),
            Err(_) => return (false, linhas),
        }
        (true, linhas)
    }

    pub fn ligar(sim: bool) {
        LIGADO.store(sim, Ordering::Release);
    }

    pub fn pronto() -> bool {
        ESTADO.lock().map(|e| e.is_some()).unwrap_or(false)
    }

    pub fn pedir(p: Pedido) {
        if let Ok(mut e) = ESTADO.lock() {
            if let Some(v) = e.as_mut() {
                let agora = v.inicio.elapsed().as_millis() as u64;
                let l = v.plano.pedir(p, agora);
                v.log.push(l);
            }
        }
    }

    pub fn set_tabela(t: Vec<u32>) {
        if let Ok(mut e) = ESTADO.lock() {
            if let Some(v) = e.as_mut() {
                v.plano.set_tabela(t);
            }
        }
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|v| std::mem::take(&mut v.log))).unwrap_or_default()
    }

    pub fn script_tick(base: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(v) = g.as_mut() else { return };
        let agora = v.inicio.elapsed().as_millis() as u64 + INTERVALO_MS;
        if agora < ULTIMO_MS.load(Ordering::Relaxed) + INTERVALO_MS {
            return;
        }
        ULTIMO_MS.store(agora, Ordering::Relaxed);
        let linhas = v.plano.tick(agora, &mut Real { base });
        if v.log.len() < 256 {
            v.log.extend(linhas);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Falso {
        h: i32,
        m: i32,
        prev: u32,
        next: u32,
        feitas: Vec<(&'static str, Vec<u64>)>,
    }
    impl Jogo for Falso {
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            self.feitas.push((n.nome, c.to_vec()));
            let r = match n.nome {
                "GET_CLOCK_HOURS" => self.h as u32 as u64,
                "GET_CLOCK_MINUTES" => self.m as u32 as u64,
                "GET_PREV_WEATHER_TYPE_HASH_NAME" => self.prev as u64,
                "GET_NEXT_WEATHER_TYPE_HASH_NAME" => self.next as u64,
                "SET_CLOCK_TIME" => {
                    self.h = c[0] as i32;
                    self.m = c[1] as i32;
                    0
                }
                _ => 0,
            };
            [r, 0, 0, 0]
        }
    }

    fn nomes(f: &Falso) -> Vec<&'static str> {
        f.feitas.iter().map(|x| x.0).collect()
    }

    #[test]
    fn tabela_sem_repeticao_e_sem_pause_clock() {
        for n in TODAS {
            assert!(n.rva >= crate::game::BUILD.text_rva.0 && n.rva < crate::game::BUILD.text_rva.1, "{}", n.nome);
            assert_eq!(TODAS.iter().filter(|m| m.rva == n.rva || m.hash == n.hash).count(), 1);
            assert_ne!(n.rva, 0x03CD_53C0, "PAUSE_CLOCK chega no handler do script: proibida");
        }
    }

    #[test]
    fn eventos() {
        assert_eq!(parse_evento("__lv:clock", "[12,30]"), Some(Pedido::Hora(Hora::nova(12, 30, 0, 5000))));
        assert_eq!(parse_evento("__lv:clock", "[23,59,30,0]"), Some(Pedido::Hora(Hora::nova(23, 59, 30, 0))));
        assert_eq!(parse_evento("__lv:clock", "[24,0]"), None);
        assert_eq!(parse_evento("__lv:clock", "[1]"), None);
        let rain = crate::cru::joaat("RAIN");
        assert_eq!(parse_evento("__lv:weather", "[\"RAIN\"]"), Some(Pedido::Clima(Some(Clima { hash: rain, transicao: 0.0 }))));
        assert_eq!(parse_evento("__lv:weather", "[\"0x54A69840\", 15]"), Some(Pedido::Clima(Some(Clima { hash: 0x54A69840, transicao: 15.0 }))));
        assert_eq!(parse_evento("__lv:weather", "[1420204096]"), Some(Pedido::Clima(Some(Clima { hash: 1420204096, transicao: 0.0 }))));
        assert_eq!(parse_evento("__lv:weather", "[\"off\"]"), Some(Pedido::Clima(None)));
        assert_eq!(parse_evento("__lv:weather", "[]"), Some(Pedido::Clima(None)));
        assert_eq!(parse_evento("__lv:weather", "[\"a b\"]"), None);
        assert_eq!(parse_evento("__lv:teleport", "[1,2,3]"), None);
        assert_eq!(rain, 0x54A69840, "joaat bate com o hash RAIN medido pela VISE");
    }

    #[test]
    fn ini() {
        let mut c = Config::default();
        assert!(c.set("clima", "1") && c.ligado);
        assert!(c.set("hora_fixa", "12:30"));
        assert_eq!(c.hora_fixa, Hora::nova(12, 30, 0, 0));
        assert!(c.set("hora_fixa", "7"));
        assert_eq!(c.hora_fixa, Hora::nova(7, 0, 0, 0));
        assert!(c.set("clima_fixo", "thunder"));
        assert_eq!(c.clima_fixo, Some(0xB677829F));
        assert!(!c.set("outra", "1"));
    }

    #[test]
    fn hora_parada_repoe_e_andando_tolera() {
        let mut p = Plano::novo(Config::default());
        let mut j = Falso { h: 8, m: 0, ..Default::default() };
        p.pedir(Pedido::Hora(Hora::nova(12, 0, 0, 0)), 0);
        p.tick(1000, &mut j);
        assert_eq!((j.h, j.m), (12, 0));
        j.feitas.clear();
        p.tick(2000, &mut j);
        assert!(!nomes(&j).contains(&"SET_CLOCK_TIME"));
        j.m = 1; // o jogo andou um minuto: parada repõe
        p.tick(3000, &mut j);
        assert_eq!((j.h, j.m), (12, 0));
        // andando: 1 minuto de diferença é tolerado
        p.pedir(Pedido::Hora(Hora::nova(12, 0, 0, 5000)), 10_000);
        j.m = 2;
        j.feitas.clear();
        p.tick(15_000, &mut j); // alvo 12:01, jogo 12:02
        assert!(!nomes(&j).contains(&"SET_CLOCK_TIME"));
        // meia-noite: 23:59 vs 00:00 é 1 minuto, não 1439
        assert_eq!(diferenca(0.0, 1439.0), 1.0);
    }

    #[test]
    fn ini_ganha_do_servidor() {
        let mut c = Config::default();
        c.set("hora_fixa", "22");
        c.set("clima_fixo", "0x11111111");
        let mut p = Plano::novo(c);
        let mut j = Falso::default();
        p.pedir(Pedido::Hora(Hora::nova(6, 0, 0, 0)), 0);
        p.pedir(Pedido::Clima(Some(Clima { hash: 0x22222222, transicao: 0.0 })), 0);
        p.tick(1000, &mut j);
        assert_eq!(j.h, 22);
        let w = j.feitas.iter().find(|x| x.0 == "SET_WEATHER_TYPE").unwrap();
        assert_eq!(w.1, vec![0x11111111, 1, 1, 0, 0, 0, 0]);
    }

    #[test]
    fn clima_confere_tabela_transicao_e_repoe() {
        let mut p = Plano::novo(Config::default());
        let mut j = Falso::default();
        p.set_tabela(vec![0xAAAA, 0xBBBB]);
        p.pedir(Pedido::Clima(Some(Clima { hash: 0xCCCC, transicao: 0.0 })), 0);
        let l = p.tick(1000, &mut j);
        assert!(l[0].contains("NAO existe") && !nomes(&j).contains(&"SET_WEATHER_TYPE"));
        p.pedir(Pedido::Clima(Some(Clima { hash: 0xAAAA, transicao: 10.0 })), 2000);
        p.tick(3000, &mut j);
        let w = j.feitas.iter().rfind(|x| x.0 == "SET_WEATHER_TYPE").unwrap();
        assert_eq!(w.1, vec![0xAAAA, 0, 0, 1, 10f32.to_bits() as u64, 0, 0]);
        j.feitas.clear();
        p.tick(4000, &mut j);
        assert!(j.feitas.is_empty(), "nada até reconferir");
        j.prev = 0xBBBB;
        j.next = 0xBBBB;
        p.tick(3000 + RECONFERIR_CLIMA_MS, &mut j);
        let w = j.feitas.iter().rfind(|x| x.0 == "SET_WEATHER_TYPE").unwrap();
        assert_eq!(w.1, vec![0xAAAA, 1, 1, 0, 0, 0, 0]);
        // off limpa uma vez
        p.pedir(Pedido::Clima(None), 50_000);
        j.feitas.clear();
        p.tick(51_000, &mut j);
        assert_eq!(nomes(&j), vec!["CLEAR_WEATHER_TYPE_PERSIST", "CLEAR_OVERRIDE_WEATHER"]);
        j.feitas.clear();
        p.tick(52_000, &mut j);
        assert!(j.feitas.is_empty());
    }
}
