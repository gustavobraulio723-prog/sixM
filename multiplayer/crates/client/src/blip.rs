//! Blips (ícones no mapa/minimapa) e GPS pedidos pelo servidor. DESLIGADO por padrão (`blips = 0`).
//!
//! Estado 2026-12-15: NADA disto rodou no jogo. Tudo abaixo foi medido no arquivo
//! `game_scarlett_master.exe` (SHA-256 e95020b2...8993) com capstone; nada foi visto no jogo.
//!
//! O que o servidor manda (eventos de servidor para um jogador, como `__lv:teleport`):
//! - `__lv:blip`        `[id, x, y, z, sprite, cor, escala, estilo]` (do 5º em diante opcionais; 0 / -1 = não mexe)
//! - `__lv:blip_remove` `[id]`
//! - `__lv:waypoint`    `[x, y, z]` marca o GPS; `[]` desliga
//!
//! [file] O que foi medido (handler -> células lidas; "cel" = 8 bytes; Vector3 = 2 células: x | y<<32, z):
//! - BLIP_ADD_FOR_COORDS 0x044BBFE0 (Hash dword @0, Vector3 @8 lido como 16 bytes) -> int (cdqe) no resultado.
//!   Caminho: 0x044F8F20 monta o pedido (0x029E9930), pega o HANDLER DO SCRIPT ATUAL (0x00A54D90) e chama
//!   0x00D3B910(handler, pedido), que faz `mov rax,[rcx]` SEM testar nulo. Com handler nulo = crash
//!   (o mesmo crash do SET_ENTITY_AS_MISSION_ENTITY). Por isso cada chamada destas passa pela trava
//!   `handler_atual() != 0` no mesmo tick (ver `executar`).
//!   O Hash vai para 0x00C1C150 -> 0x02A57580 (inicia o blip com esse hash); se falhar o handle fica 0.
//!   Os valores válidos desse Hash vêm dos dados do jogo (`fwuiAreaBlipStyle`), que NÃO estão aqui:
//!   DESCONHECIDOS. Por isso `blip_estilo` não tem valor padrão e sem ele nada é criado.
//! - SET_BLIP_SPRITE 0x044C29C0 (int @0, Hash dword @8, BOOL @16 `cmp !=0`): sem caminho para o handler (3 níveis).
//!   Significado do BOOL: DESCONHECIDO; mandamos 0.
//! - SET_BLIP_SCALE 0x044BCE30 (int @0, f32 @8) -> BOOL. Sem caminho para o handler.
//! - _BLIP_OVERRIDE_COLOUR 0x044BC410 (int @0, BOOL @8, int @16) -> BOOL. Nome de baixa confiança
//!   (rage.tools "LOW"). Chega no handler (0x044F8A8E) -> mesma trava.
//! - REMOVE_BLIP 0x044C2080: célula 0 é um PONTEIRO para a variável do blip (`mov rcx,[rax]`, chama
//!   0x05E53300). Chega no handler e no id do script atual -> mesma trava.
//! - _SET_NEW_WAYPOINT_AT_COORD 0x044C3730 (f32 @0, f32 @8, f32 @16, int @0x18): 3 células separadas, não
//!   Vector3. O int (p3) tem significado DESCONHECIDO; mandamos 0. Sem caminho para o handler.
//! - SET_WAYPOINT_OFF 0x044C4050 (): sem argumentos, sem caminho para o handler.
//! - _SET_BLIP_TYPE_ENABLED 0x044C2B70 (Hash dword @0, BOOL @8): tira um TIPO de ícone do mapa (nome
//!   segundo rage.tools). Os hashes dos tipos são montados em tempo de execução: DESCONHECIDOS.
//! - _SET_SHOW_MINIMAP_OVERRIDE 0x044C3CF0 (BOOL @0): não se sabe se 1 mostra ou esconde.
//!
//! O que NÃO existe aqui: nome do blip (_BLIP_SET_TEXT pede um objeto de texto do script, formato não medido).
//! O blip fica preso ao script do jogo em cujo tick foi criado (o handler é dele): se esse script acabar
//! (ou for encerrado pelo `cru_matar`), o jogo provavelmente apaga o blip. Não medido.

use std::collections::BTreeMap;

/// Um handler de nativa do catálogo VISE (build 1.0.2.1): (nome, hash, rva).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nat {
    pub nome: &'static str,
    pub hash: u64,
    pub rva: u32,
}

pub const BLIP_ADD_FOR_COORDS: Nat = Nat { nome: "BLIP_ADD_FOR_COORDS", hash: 0x0969_2FFD_AAB2_62AC, rva: 0x044B_BFE0 };
pub const SET_BLIP_SPRITE: Nat = Nat { nome: "SET_BLIP_SPRITE", hash: 0xF812_ADA3_8B08_B2CD, rva: 0x044C_29C0 };
/// [file] _BLIP_SET_TEXT_BY_HASH 0x044BC690 (int @0, Hash @8) -> 0x020F47F0: acha o blip pelo pool (0x015446D0,
/// sem handler) e monta o objeto de texto (vtable 0x063162D0) que fica em blip+0x130. Os blips do jogo que
/// têm nome/legenda têm esse objeto (hash do texto em obj+0x18); os nossos não tinham.
pub const BLIP_SET_TEXT_BY_HASH: Nat = Nat { nome: "_BLIP_SET_TEXT_BY_HASH", hash: 0xDDBB_343E_2839_E45E, rva: 0x044B_C690 };
pub const SET_BLIP_SCALE: Nat = Nat { nome: "SET_BLIP_SCALE", hash: 0x84D0_5DA8_2C78_BBE9, rva: 0x044B_CE30 };
pub const BLIP_OVERRIDE_COLOUR: Nat = Nat { nome: "_BLIP_OVERRIDE_COLOUR", hash: 0xB812_2E32_2D15_FD34, rva: 0x044B_C410 };
pub const REMOVE_BLIP: Nat = Nat { nome: "REMOVE_BLIP", hash: 0xB855_5AB5_0D3C_3625, rva: 0x044C_2080 };
pub const SET_NEW_WAYPOINT_AT_COORD: Nat = Nat { nome: "_SET_NEW_WAYPOINT_AT_COORD", hash: 0x43D5_F41A_ED04_7FF0, rva: 0x044C_3730 };
pub const SET_WAYPOINT_OFF: Nat = Nat { nome: "SET_WAYPOINT_OFF", hash: 0xFDF2_CBC6_0573_BE17, rva: 0x044C_4050 };
pub const SET_BLIP_TYPE_ENABLED: Nat = Nat { nome: "_SET_BLIP_TYPE_ENABLED", hash: 0xF2E4_64A4_CC62_3307, rva: 0x044C_2B70 };
pub const SET_SHOW_MINIMAP_OVERRIDE: Nat = Nat { nome: "_SET_SHOW_MINIMAP_OVERRIDE", hash: 0xA1EA_197B_4968_2366, rva: 0x044C_3CF0 };

pub const TODAS: [Nat; 10] = [
    BLIP_SET_TEXT_BY_HASH,
    BLIP_ADD_FOR_COORDS,
    SET_BLIP_SPRITE,
    SET_BLIP_SCALE,
    BLIP_OVERRIDE_COLOUR,
    REMOVE_BLIP,
    SET_NEW_WAYPOINT_AT_COORD,
    SET_WAYPOINT_OFF,
    SET_BLIP_TYPE_ENABLED,
    SET_SHOW_MINIMAP_OVERRIDE,
];

/// [file] 0x00A54D90: id do script atual (0x04F61E80) -> thread (0x04F61F30) -> `[thread + 0x378]`, ou 0.
/// `void -> u64`, sem argumentos. Os 0x2F bytes abaixo são os do arquivo (só chamadas relativas): o
/// cliente confere na imagem viva antes de chamar.
pub const HANDLER_ATUAL: u32 = 0x00A5_4D90;
pub const HANDLER_ATUAL_BYTES: [u8; 0x2F] = [
    0x56, 0x48, 0x83, 0xec, 0x30, 0x48, 0x8d, 0x74, 0x24, 0x2c, 0x48, 0x89, 0xf1, 0xe8, 0xde, 0xd0, 0x50, 0x04, 0x8b, 0x0e, 0xe8, 0x87,
    0xd1, 0x50, 0x04, 0x48, 0x85, 0xc0, 0x74, 0x0d, 0x48, 0x8b, 0x80, 0x78, 0x03, 0x00, 0x00, 0x48, 0x83, 0xc4, 0x30, 0x5e, 0xc3, 0x31,
    0xc0, 0xeb, 0xf6,
];

/// Mais que isso por jogador não faz sentido e protege o pool de blips do jogo.
pub const MAX_BLIPS: usize = 64;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    /// `blips = 0|1`. Desligado por padrão: com 0 nada é chamado.
    pub ligado: bool,
    /// `blip_estilo = 0xHASH | nome` (nome vira joaat). Primeiro argumento de BLIP_ADD_FOR_COORDS.
    /// DESCONHECIDO: sem valor padrão; sem ele (e sem `estilo` no evento) nenhum blip é criado.
    pub estilo: Option<u32>,
    /// `blip_gps = 0|1`: obedecer `__lv:waypoint`.
    pub gps: bool,
    /// `blip_esconder = 0xHASH, nome, ...`: _SET_BLIP_TYPE_ENABLED(tipo, 0) uma vez para cada (ícones da história).
    pub esconder: Vec<u32>,
    /// `blip_minimapa = 0|1`: _SET_SHOW_MINIMAP_OVERRIDE(valor) uma vez. Vazio = não chama.
    pub minimapa: Option<bool>,
    /// `blip_so_mapa = 0|1` (padrão 0): tira dos blips do 6M os canais de exibição que não são mapa/minimapa
    /// (byte +0xA9, ver `canais.rs`). ASSUMIDO que isso tira o ícone 3D do mundo; não visto no jogo.
    pub so_mapa: bool,
    /// `blip_mascara = 0x13`: canais (bits 0..4 de +0xA9: radar, pausemap, canal2, compass, legend) que o blip
    /// mantém quando `blip_so_mapa = 1`. Sem valor: `canais::MASCARA_SO_MAPA`.
    pub mascara: Option<u8>,
}

fn hash_ou_nome(v: &str) -> Option<u32> {
    let v = v.trim();
    if v.is_empty() {
        return None;
    }
    if let Some(h) = v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
        return u32::from_str_radix(h, 16).ok().filter(|h| *h != 0);
    }
    v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_').then(|| crate::cru::joaat(v))
}

impl Config {
    /// Uma chave do `sixm.ini`. Devolve false se não for nossa ou o valor for ruim.
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        match k {
            "blips" => self.ligado = v.trim() == "1",
            "blip_estilo" => self.estilo = hash_ou_nome(v),
            "blip_gps" => self.gps = v.trim() == "1",
            "blip_esconder" => match v.split(',').filter(|s| !s.trim().is_empty()).map(hash_ou_nome).collect::<Option<Vec<u32>>>() {
                Some(l) => self.esconder = l,
                None => return false,
            },
            "blip_minimapa" => {
                self.minimapa = match v.trim() {
                    "0" => Some(false),
                    "1" => Some(true),
                    _ => None,
                }
            }
            "blip_so_mapa" => self.so_mapa = v.trim() == "1",
            "blip_mascara" => match u8::from_str_radix(v.trim().trim_start_matches("0x").trim_start_matches("0X"), 16) {
                Ok(m) if m & !crate::canais::MASCARA_CANAIS == 0 => self.mascara = Some(m),
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    /// Canais que `blip_so_mapa` deixa ligados (None = opção desligada).
    pub fn canais_so_mapa(&self) -> Option<u8> {
        self.so_mapa.then(|| self.mascara.unwrap_or(crate::canais::MASCARA_SO_MAPA))
    }

    pub fn descrever(&self) -> String {
        format!(
            "blips={} blip_estilo={} blip_gps={} blip_esconder={} blip_minimapa={} blip_so_mapa={}",
            self.ligado as u8,
            self.estilo.map_or("(nenhum)".into(), |h| format!("{h:#010x}")),
            self.gps as u8,
            self.esconder.len(),
            self.minimapa.map_or("-".into(), |b| (b as u8).to_string()),
            self.canais_so_mapa().map_or("0".into(), |m| format!("1(canais {m:#04x})"))
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blip {
    pub pos: [f32; 3],
    /// SET_BLIP_SPRITE(hash); 0 = não chama.
    pub sprite: u32,
    /// _BLIP_OVERRIDE_COLOUR(1, cor); None = não chama.
    pub cor: Option<i32>,
    /// SET_BLIP_SCALE; None = não chama.
    pub escala: Option<f32>,
    /// Hash do BLIP_ADD_FOR_COORDS; None = `blip_estilo` do ini.
    pub estilo: Option<u32>,
    /// _BLIP_SET_TEXT_BY_HASH(handle, hash do texto); 0 = não chama. Hash de texto real: ver `nome` no `N blips`.
    pub nome: u32,
    /// (desenho, fundo) em RRGGBBAA: escritos em +0xF0/+0xF4 logo depois de criar (confirmado no jogo, v68i).
    pub cores: Option<(u32, u32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Por(u32, Blip),
    Tirar(u32),
    Gps(Option<[f32; 3]>),
}

/// Lê os eventos `__lv:blip`, `__lv:blip_remove`, `__lv:waypoint`. Qualquer coisa estranha = None.
pub fn parse_evento(nome: &str, args: &str) -> Option<Pedido> {
    let a = crate::combat::parse_numbers(args)?;
    let pos_ok = |p: &[f64]| p.iter().all(|v| v.abs() < 100_000.0);
    let id = |v: f64| (v >= 0.0 && v <= u32::MAX as f64 && v.fract() == 0.0).then_some(v as u32);
    let hash = |v: f64| (v >= 0.0 && v <= u32::MAX as f64 && v.fract() == 0.0).then_some(v as u32);
    match nome {
        "__lv:blip" if a.len() >= 4 && pos_ok(&a[1..4]) => {
            let sprite = a.get(4).map_or(Some(0), |v| hash(*v))?;
            let cor = match a.get(5) {
                Some(v) if *v >= 0.0 && *v <= 1_000_000.0 && v.fract() == 0.0 => Some(*v as i32),
                Some(v) if *v < 0.0 => None,
                None => None,
                _ => return None,
            };
            let escala = match a.get(6) {
                Some(v) if *v > 0.0 && *v <= 10.0 => Some(*v as f32),
                Some(v) if *v == 0.0 => None,
                None => None,
                _ => return None,
            };
            let estilo = a.get(7).map_or(Some(0), |v| hash(*v))?;
            let nome = a.get(8).map_or(Some(0), |v| hash(*v))?;
            let cores = match (a.get(9), a.get(10)) {
                (Some(i), Some(f)) => Some((hash(*i)?, hash(*f)?)),
                (None, None) => None,
                _ => return None,
            };
            Some(Pedido::Por(
                id(a[0])?,
                Blip { pos: [a[1] as f32, a[2] as f32, a[3] as f32], sprite, cor, escala, estilo: (estilo != 0).then_some(estilo), nome, cores },
            ))
        }
        "__lv:blip_remove" if a.len() == 1 => Some(Pedido::Tirar(id(a[0])?)),
        "__lv:waypoint" if a.is_empty() => Some(Pedido::Gps(None)),
        "__lv:waypoint" if a.len() >= 3 && pos_ok(&a[..3]) => Some(Pedido::Gps(Some([a[0] as f32, a[1] as f32, a[2] as f32]))),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Acao {
    Esconder(u32),
    Minimapa(bool),
    Gps(Option<[f32; 3]>),
    Tirar { id: u32, handle: i32 },
    Criar { id: u32, blip: Blip, estilo: u32 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Resultado {
    /// Feito; para `Criar`, o handle devolvido pelo jogo.
    Feito(i32),
    /// O script deste tick não tem handler (0x00A54D90 deu 0): tentar no próximo tick.
    Esperar,
    Falhou(String),
}

/// O que falta fazer, separado do jogo (testado sem o jogo).
#[derive(Debug, Default)]
pub struct Fila {
    cfg: Config,
    iniciais: Vec<Acao>,
    desejados: BTreeMap<u32, Blip>,
    criados: BTreeMap<u32, (i32, Blip)>,
    /// ids que falharam ao criar (não tenta de novo até o servidor mandar outro pedido para eles).
    falhos: BTreeMap<u32, Blip>,
    gps: Option<Option<[f32; 3]>>,
    sem_estilo_avisado: bool,
    /// v189: pedidos recusados por passar de MAX_BLIPS (o log de 20/12 tinha 760 linhas iguais em ~100 s).
    recusados: u64,
}

/// v189: linhas de "recusado" escritas: as primeiras, depois 1 resumo a cada RECUSADO_RESUMO.
pub const RECUSADO_LINHAS: u64 = 3;
pub const RECUSADO_RESUMO: u64 = 200;

impl Fila {
    pub fn nova(cfg: Config) -> Fila {
        let mut iniciais: Vec<Acao> = cfg.esconder.iter().map(|h| Acao::Esconder(*h)).collect();
        if let Some(m) = cfg.minimapa {
            iniciais.push(Acao::Minimapa(m));
        }
        Fila { cfg, iniciais, ..Default::default() }
    }

    /// Devolve uma linha para o log quando o pedido é recusado ou ignorado.
    pub fn pedir(&mut self, p: Pedido) -> Option<String> {
        match p {
            Pedido::Por(id, b) => {
                if !self.desejados.contains_key(&id) && self.desejados.len() >= MAX_BLIPS {
                    self.recusados += 1;
                    let n = self.recusados;
                    if n <= RECUSADO_LINHAS {
                        return Some(format!("blip: {id} recusado (maximo {MAX_BLIPS}){}", if n == RECUSADO_LINHAS { format!("; os proximos so viram 1 linha a cada {RECUSADO_RESUMO}") } else { String::new() }));
                    }
                    if n.is_multiple_of(RECUSADO_RESUMO) {
                        return Some(format!("blip: {n} pedidos recusados ate agora (maximo {MAX_BLIPS}; ultimo {id})"));
                    }
                    return None;
                }
                self.falhos.remove(&id);
                self.desejados.insert(id, b);
                None
            }
            Pedido::Tirar(id) => {
                self.desejados.remove(&id);
                self.falhos.remove(&id);
                None
            }
            Pedido::Gps(g) => {
                if !self.cfg.gps {
                    return Some("blip: waypoint ignorado (blip_gps = 0)".into());
                }
                self.gps = Some(g);
                None
            }
        }
    }

    /// Próxima chamada a fazer (uma por tick). `aviso` recebe uma linha de log quando há algo parado.
    pub fn proxima(&mut self, aviso: &mut Vec<String>) -> Option<Acao> {
        if let Some(a) = self.iniciais.first() {
            return Some(a.clone());
        }
        if let Some(g) = self.gps {
            return Some(Acao::Gps(g));
        }
        // Tirar antes de criar: um blip que mudou é tirado e criado de novo.
        for (id, (h, b)) in &self.criados {
            if self.desejados.get(id) != Some(b) {
                return Some(Acao::Tirar { id: *id, handle: *h });
            }
        }
        for (id, b) in &self.desejados {
            if self.criados.contains_key(id) || self.falhos.contains_key(id) {
                continue;
            }
            match b.estilo.or(self.cfg.estilo) {
                Some(estilo) => return Some(Acao::Criar { id: *id, blip: *b, estilo }),
                None => {
                    if !self.sem_estilo_avisado {
                        self.sem_estilo_avisado = true;
                        aviso.push("blip: sem blip_estilo no sixm.ini (valor DESCONHECIDO; ver multiplayer/docs/blips.md); nada sera criado".into());
                    }
                }
            }
        }
        None
    }

    pub fn resultado(&mut self, a: &Acao, r: &Resultado) -> Option<String> {
        if *r == Resultado::Esperar {
            return None;
        }
        let erro = match r {
            Resultado::Falhou(e) => Some(e.clone()),
            _ => None,
        };
        let linha = match a {
            Acao::Esconder(h) => {
                self.iniciais.retain(|x| x != a);
                format!("blip: _SET_BLIP_TYPE_ENABLED({h:#010x}, 0)")
            }
            Acao::Minimapa(m) => {
                self.iniciais.retain(|x| x != a);
                format!("blip: _SET_SHOW_MINIMAP_OVERRIDE({})", *m as u8)
            }
            Acao::Gps(g) => {
                if self.gps == Some(*g) {
                    self.gps = None;
                }
                match g {
                    Some(p) => format!("blip: waypoint em {:.1} {:.1} {:.1}", p[0], p[1], p[2]),
                    None => "blip: waypoint desligado".into(),
                }
            }
            Acao::Tirar { id, handle } => {
                // Mesmo com erro: não tenta tirar duas vezes o mesmo handle.
                self.criados.remove(id);
                format!("blip: {id} (handle {handle}) tirado")
            }
            Acao::Criar { id, blip, estilo } => match r {
                Resultado::Feito(h) if *h != 0 => {
                    self.criados.insert(*id, (*h, *blip));
                    format!("blip: {id} criado em {:.1} {:.1} {:.1} (estilo {estilo:#010x}) -> handle {h}", blip.pos[0], blip.pos[1], blip.pos[2])
                }
                _ => {
                    self.falhos.insert(*id, *blip);
                    let e = erro.clone().unwrap_or_else(|| "o jogo devolveu 0 (estilo nao existe?)".into());
                    return Some(format!("blip: {id} NAO criado com estilo {estilo:#010x}: {e}"));
                }
            },
        };
        Some(match erro {
            Some(e) => format!("{linha}: ERRO {e}"),
            None => linha,
        })
    }

    pub fn handles(&self) -> Vec<i32> {
        self.criados.values().map(|(h, _)| *h).collect()
    }

    pub fn criados(&self) -> usize {
        self.criados.len()
    }
}

/// O jogo, visto pelo executor (falso nos testes).
pub trait Jogo {
    /// Resultado de 0x00A54D90 neste tick (0 = o script deste tick não tem handler).
    fn handler_atual(&mut self) -> u64;
    fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4];
}

fn f(v: f32) -> u64 {
    v.to_bits() as u64
}

/// Faz uma ação. As que chegam no handler do script só rodam se ele não for nulo NESTE tick.
pub fn executar(a: &Acao, j: &mut dyn Jogo) -> Resultado {
    let precisa_handler = matches!(a, Acao::Criar { .. } | Acao::Tirar { .. });
    if precisa_handler && j.handler_atual() == 0 {
        return Resultado::Esperar;
    }
    match a {
        Acao::Esconder(h) => {
            j.chamar(SET_BLIP_TYPE_ENABLED, &[*h as u64, 0]);
            Resultado::Feito(0)
        }
        Acao::Minimapa(m) => {
            j.chamar(SET_SHOW_MINIMAP_OVERRIDE, &[*m as u64]);
            Resultado::Feito(0)
        }
        Acao::Gps(Some(p)) => {
            j.chamar(SET_NEW_WAYPOINT_AT_COORD, &[f(p[0]), f(p[1]), f(p[2]), 0]);
            Resultado::Feito(0)
        }
        Acao::Gps(None) => {
            j.chamar(SET_WAYPOINT_OFF, &[]);
            Resultado::Feito(0)
        }
        Acao::Tirar { handle, .. } => {
            // REMOVE_BLIP(Blip*): a célula 0 é o endereço da variável do blip.
            let mut var: u64 = *handle as u32 as u64;
            j.chamar(REMOVE_BLIP, &[&mut var as *mut u64 as u64]);
            Resultado::Feito(0)
        }
        Acao::Criar { blip, estilo, .. } => {
            let p = blip.pos;
            let r = j.chamar(BLIP_ADD_FOR_COORDS, &[*estilo as u64, f(p[0]) | f(p[1]) << 32, f(p[2])]);
            let h = r[0] as u32 as i32;
            if h == 0 {
                return Resultado::Falhou("o jogo devolveu 0 (estilo nao existe?)".into());
            }
            let hc = h as u32 as u64;
            if blip.sprite != 0 {
                j.chamar(SET_BLIP_SPRITE, &[hc, blip.sprite as u64, 0]);
            }
            if blip.nome != 0 {
                j.chamar(BLIP_SET_TEXT_BY_HASH, &[hc, blip.nome as u64]);
            }
            if let Some(s) = blip.escala {
                j.chamar(SET_BLIP_SCALE, &[hc, f(s)]);
            }
            if let Some(c) = blip.cor {
                j.chamar(BLIP_OVERRIDE_COLOUR, &[hc, 1, c as u32 as u64]);
            }
            Resultado::Feito(h)
        }
    }
}

/// True quando o handler em `base + rva` tem `mov rcx, <hash>` (48 B9 imm64), como todo handler do arquivo.
pub fn conferir(mem: &dyn crate::mem::Mem, base: u64, n: &Nat) -> bool {
    if n.rva < crate::game::BUILD.text_rva.0 || n.rva >= crate::game::BUILD.text_rva.1 {
        return false;
    }
    let Some(code) = mem.bytes(base + n.rva as u64, 0x100) else { return false };
    let mut pat = [0x48u8, 0xB9, 0, 0, 0, 0, 0, 0, 0, 0];
    pat[2..].copy_from_slice(&n.hash.to_le_bytes());
    code.windows(10).any(|w| w == pat)
}

pub fn conferir_handler_atual(mem: &dyn crate::mem::Mem, base: u64) -> bool {
    mem.bytes(base + HANDLER_ATUAL as u64, HANDLER_ATUAL_BYTES.len()).is_some_and(|b| b == HANDLER_ATUAL_BYTES)
}

/// Roda a fila de dentro do gancho do interpretador (como `cru::vivo`).
#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    /// Uma chamada a cada 50 ms basta (poucos blips, nada por quadro).
    const INTERVALO_MS: u64 = 50;
    const MAX_LINHAS: usize = 256;

    struct Vivo {
        fila: Fila,
        inicio: Instant,
        log: Vec<String>,
        esperas: u64,
    }

    static LIGADO: AtomicBool = AtomicBool::new(false);
    static ULTIMO_MS: AtomicU64 = AtomicU64::new(0);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);

    struct Real {
        base: u64,
    }

    impl Jogo for Real {
        fn handler_atual(&mut self) -> u64 {
            // SAFETY: bytes conferidos por `iniciar`; função sem argumentos que só lê o TLS e o mapa de threads.
            let fun: unsafe extern "system" fn() -> u64 = unsafe { std::mem::transmute((self.base + HANDLER_ATUAL as u64) as usize) };
            unsafe { fun() }
        }
        fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4] {
            // SAFETY: handler conferido por `iniciar`; células como lidas do handler no arquivo; thread de script.
            unsafe { hook::call_native(self.base, n.rva, celulas) }
        }
    }

    /// Confere as nativas e a função do handler na imagem viva. (pronto, linhas de log)
    pub fn iniciar(cfg: &Config, mem: &dyn crate::mem::Mem, base: u64) -> (bool, Vec<String>) {
        LIGADO.store(false, Ordering::Release);
        if let Ok(mut e) = ESTADO.lock() {
            *e = None;
        }
        let mut linhas = vec![format!("blip: {} (experimental, nunca rodou no jogo)", cfg.descrever())];
        if let Some(n) = TODAS.iter().find(|n| !conferir(mem, base, n)) {
            linhas.push(format!("blip: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome));
            return (false, linhas);
        }
        if !conferir_handler_atual(mem, base) {
            linhas.push(format!("blip: PARADO: os bytes em {HANDLER_ATUAL:#010x} (handler do script atual) nao sao os do arquivo"));
            return (false, linhas);
        }
        let nomes: Vec<&str> = TODAS.iter().map(|n| n.nome).collect();
        linhas.push(format!("blip: pode chamar: {}", nomes.join(", ")));
        linhas.extend(crate::canais::vivo::configurar(cfg.canais_so_mapa(), mem, base));
        match ESTADO.lock() {
            Ok(mut e) => *e = Some(Vivo { fila: Fila::nova(cfg.clone()), inicio: Instant::now(), log: Vec::new(), esperas: 0 }),
            Err(_) => return (false, linhas),
        }
        (true, linhas)
    }

    pub fn ligar(sim: bool) {
        LIGADO.store(sim, Ordering::Release);
    }

    /// True depois de um `iniciar` que deu certo.
    pub fn pronto() -> bool {
        ESTADO.lock().map(|e| e.is_some()).unwrap_or(false)
    }

    pub fn pedir(p: Pedido) {
        if let Ok(mut e) = ESTADO.lock() {
            if let Some(v) = e.as_mut() {
                if let Some(l) = v.fila.pedir(p) {
                    v.log.push(l);
                }
            }
        }
    }

    /// Handles dos blips do 6M (para `icones.rs` não esconder).
    pub fn handles() -> Vec<i32> {
        ESTADO.try_lock().ok().and_then(|e| e.as_ref().map(|v| v.fila.handles())).unwrap_or_default()
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|v| std::mem::take(&mut v.log))).unwrap_or_default()
    }

    /// Cores logo depois de criar: acha o blip no pool e grava +0xF0 (desenho) e +0xF4 (fundo).
    fn pintar(base: u64, h: i32, icone: u32, fundo: u32) -> String {
        match crate::icones::ler(&crate::win::SelfMem, base).ok().and_then(|v| v.into_iter().find(|i| i.handle == h)) {
            Some(it) => {
                for (o, c) in [(0xF0u64, icone), (0xF4, fundo)] {
                    // SAFETY: blip vivo do pool, criado por nós agora; campos de cor u32 alinhados dentro do item.
                    let w = unsafe { &*((it.addr + o) as *const std::sync::atomic::AtomicU32) };
                    w.store(crate::icones::rgba_para_u32(c), Ordering::SeqCst);
                }
                format!("blip: handle {h:#x} cores {icone:#010x} / {fundo:#010x}")
            }
            None => format!("blip: handle {h:#x} nao achado no pool para pintar"),
        }
    }

    pub fn script_tick(base: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(v) = g.as_mut() else { return };
        // canais.rs: medição `blipmundo`/`blipcanal`/`blipcanalteste` e `blip_so_mapa` (só atômicos quando não há nada a fazer).
        if crate::canais::vivo::precisa() {
            let nossos = v.fila.handles();
            v.log.extend(crate::canais::vivo::script_tick(base, &nossos));
        }
        let agora = v.inicio.elapsed().as_millis() as u64 + INTERVALO_MS;
        if agora < ULTIMO_MS.load(Ordering::Relaxed) + INTERVALO_MS {
            return;
        }
        ULTIMO_MS.store(agora, Ordering::Relaxed);
        let mut avisos = Vec::new();
        let acao = v.fila.proxima(&mut avisos);
        v.log.extend(avisos);
        let Some(acao) = acao else { return };
        let r = executar(&acao, &mut Real { base });
        if let (Acao::Criar { blip, .. }, Resultado::Feito(h)) = (&acao, &r) {
            if let Some((i, f)) = blip.cores {
                v.log.push(pintar(base, *h, i, f));
            }
        }
        if r == Resultado::Esperar {
            // Tenta de novo já no próximo tick (outro thread de script), como carro.rs (455e497): com o
            // intervalo de 50 ms caía sempre no mesmo primeiro thread, que não tem handler.
            ULTIMO_MS.store(0, Ordering::Relaxed);
            v.esperas += 1;
            if v.esperas == 1 || v.esperas % 20000 == 0 {
                v.log.push(format!("blip: esperando um script com handler ({} ticks sem)", v.esperas));
            }
        }
        if let Some(l) = v.fila.resultado(&acao, &r) {
            if v.log.len() < MAX_LINHAS {
                v.log.push(l);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabela_bate_com_o_catalogo_e_fica_no_codigo() {
        for (i, n) in TODAS.iter().enumerate() {
            assert!(n.rva >= crate::game::BUILD.text_rva.0 && n.rva < crate::game::BUILD.text_rva.1, "{}", n.nome);
            assert!(TODAS.iter().filter(|m| m.rva == n.rva || m.hash == n.hash).count() == 1, "{i} repetida");
        }
        // nunca as do "padrao do crash" sem a trava: so Criar/Tirar chegam no handler
        assert!(HANDLER_ATUAL_BYTES[0] == 0x56 && HANDLER_ATUAL_BYTES.len() == 0x2F);
    }

    #[test]
    fn ini() {
        let mut c = Config::default();
        assert!(c.set("blips", "1") && c.ligado);
        assert!(c.set("blip_estilo", "0x1234ABCD") && c.estilo == Some(0x1234_ABCD));
        assert!(c.set("blip_estilo", "story000") && c.estilo == Some(0x5B5E_EFFE));
        assert!(c.set("blip_estilo", "") && c.estilo.is_none());
        assert!(c.set("blip_esconder", "0x10, story000") && c.esconder == vec![0x10, 0x5B5E_EFFE]);
        assert!(!c.set("blip_esconder", "a b"));
        assert!(c.set("blip_minimapa", "0") && c.minimapa == Some(false));
        assert!(c.set("blip_minimapa", "") && c.minimapa.is_none());
        assert!(!c.set("outra", "1"));
        // so_mapa: desligado por padrao; ligado sem mascara = canais::MASCARA_SO_MAPA; mascara so com bits 0..4
        assert_eq!(c.canais_so_mapa(), None);
        assert!(c.set("blip_so_mapa", "1") && c.canais_so_mapa() == Some(crate::canais::MASCARA_SO_MAPA));
        assert!(c.set("blip_mascara", "0x0B") && c.canais_so_mapa() == Some(0x0B));
        assert!(!c.set("blip_mascara", "0x20") && !c.set("blip_mascara", "zz"));
        assert!(c.set("blip_so_mapa", "0") && c.canais_so_mapa().is_none());
        assert!(c.descrever().contains("blip_so_mapa=0"));
    }

    #[test]
    fn eventos() {
        assert_eq!(
            parse_evento("__lv:blip", "[7,-2395.5,-3500,9.2]"),
            Some(Pedido::Por(7, Blip { pos: [-2395.5, -3500.0, 9.2], sprite: 0, cor: None, escala: None, estilo: None, nome: 0, cores: None }))
        );
        assert_eq!(
            parse_evento("__lv:blip", "[7,1,2,3,4294967295,5,0.8,16]"),
            Some(Pedido::Por(7, Blip { pos: [1.0, 2.0, 3.0], sprite: u32::MAX, cor: Some(5), escala: Some(0.8), estilo: Some(16), nome: 0, cores: None }))
        );
        assert_eq!(parse_evento("__lv:blip", "[7,1,2,3,0,-1,0,0]").map(|p| matches!(p, Pedido::Por(_, b) if b.cor.is_none() && b.escala.is_none())), Some(true));
        assert_eq!(parse_evento("__lv:blip", "[7,1,2]"), None);
        assert_eq!(parse_evento("__lv:blip", "[-1,1,2,3]"), None);
        assert_eq!(parse_evento("__lv:blip", "[1,1e9,2,3]"), None);
        assert_eq!(parse_evento("__lv:blip", "[1,1,2,3,0.5]"), None);
        assert_eq!(parse_evento("__lv:blip", "[1,1,2,3,0,0,99]"), None);
        assert_eq!(parse_evento("__lv:blip_remove", "[7]"), Some(Pedido::Tirar(7)));
        assert_eq!(parse_evento("__lv:waypoint", "[]"), Some(Pedido::Gps(None)));
        assert_eq!(parse_evento("__lv:waypoint", "[1,2,3]"), Some(Pedido::Gps(Some([1.0, 2.0, 3.0]))));
        assert_eq!(parse_evento("__lv:teleport", "[1,2,3]"), None);
    }

    #[derive(Default)]
    struct Falso {
        handler: u64,
        handle: u64,
        chamadas: Vec<(&'static str, Vec<u64>)>,
    }
    impl Jogo for Falso {
        fn handler_atual(&mut self) -> u64 {
            self.handler
        }
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            let mut c = c.to_vec();
            if n == REMOVE_BLIP {
                // o executor passa um ponteiro; o teste confere o valor apontado
                c[0] = unsafe { *(c[0] as *const u64) };
            }
            self.chamadas.push((n.nome, c));
            [if n == BLIP_ADD_FOR_COORDS { self.handle } else { 0 }, 0, 0, 0]
        }
    }

    fn rodar(fila: &mut Fila, j: &mut Falso) -> Vec<String> {
        let mut log = Vec::new();
        for _ in 0..20 {
            let Some(a) = fila.proxima(&mut log) else { break };
            let r = executar(&a, j);
            if r == Resultado::Esperar {
                break;
            }
            log.extend(fila.resultado(&a, &r));
        }
        log
    }

    #[test]
    fn sem_estilo_nada_e_criado_e_sem_handler_nada_e_chamado() {
        let mut fila = Fila::nova(Config { ligado: true, ..Default::default() });
        fila.pedir(Pedido::Por(1, Blip { pos: [1.0, 2.0, 3.0], sprite: 0, cor: None, escala: None, estilo: None, nome: 0, cores: None }));
        let mut j = Falso { handler: 0x1000, handle: 5, ..Default::default() };
        let log = rodar(&mut fila, &mut j);
        assert!(j.chamadas.is_empty() && log.len() == 1 && log[0].contains("sem blip_estilo"));

        let mut fila = Fila::nova(Config { ligado: true, estilo: Some(0xAB), ..Default::default() });
        fila.pedir(Pedido::Por(1, Blip { pos: [1.0, 2.0, 3.0], sprite: 0, cor: None, escala: None, estilo: None, nome: 0, cores: None }));
        let mut j = Falso { handler: 0, handle: 5, ..Default::default() };
        rodar(&mut fila, &mut j);
        assert!(j.chamadas.is_empty(), "handler nulo: nunca chama BLIP_ADD_FOR_COORDS");
        j.handler = 0x1000;
        rodar(&mut fila, &mut j);
        assert_eq!(j.chamadas.len(), 1);
    }

    #[test]
    fn criar_mudar_tirar_e_gps() {
        let cfg = Config { ligado: true, estilo: Some(0xAB), gps: true, esconder: vec![0x77], minimapa: Some(false), ..Config::default() };
        let mut fila = Fila::nova(cfg);
        let b = Blip { pos: [1.5, -2.0, 3.0], sprite: 0x99, cor: Some(4), escala: Some(0.8), estilo: None, nome: 0, cores: None };
        fila.pedir(Pedido::Por(1, b));
        fila.pedir(Pedido::Gps(Some([10.0, 20.0, 30.0])));
        let mut j = Falso { handler: 0x1000, handle: 0x42, ..Default::default() };
        let log = rodar(&mut fila, &mut j);
        let nomes: Vec<&str> = j.chamadas.iter().map(|c| c.0).collect();
        assert_eq!(
            nomes,
            ["_SET_BLIP_TYPE_ENABLED", "_SET_SHOW_MINIMAP_OVERRIDE", "_SET_NEW_WAYPOINT_AT_COORD", "BLIP_ADD_FOR_COORDS", "SET_BLIP_SPRITE", "SET_BLIP_SCALE", "_BLIP_OVERRIDE_COLOUR"]
        );
        assert_eq!(j.chamadas[0].1, vec![0x77, 0]);
        assert_eq!(j.chamadas[2].1, vec![10f32.to_bits() as u64, 20f32.to_bits() as u64, 30f32.to_bits() as u64, 0]);
        assert_eq!(j.chamadas[3].1, vec![0xAB, 1.5f32.to_bits() as u64 | ((-2f32).to_bits() as u64) << 32, 3f32.to_bits() as u64]);
        assert_eq!(j.chamadas[4].1, vec![0x42, 0x99, 0]);
        assert_eq!(j.chamadas[6].1, vec![0x42, 1, 4]);
        assert!(log.iter().any(|l| l.contains("handle 66")));
        assert_eq!(fila.criados(), 1);

        // mesmo pedido de novo: nada; pedido diferente: tira e cria
        j.chamadas.clear();
        fila.pedir(Pedido::Por(1, b));
        rodar(&mut fila, &mut j);
        assert!(j.chamadas.is_empty());
        fila.pedir(Pedido::Por(1, Blip { pos: [9.0, 9.0, 9.0], ..b }));
        rodar(&mut fila, &mut j);
        assert_eq!(j.chamadas[0], ("REMOVE_BLIP", vec![0x42]));
        assert_eq!(j.chamadas[1].0, "BLIP_ADD_FOR_COORDS");

        j.chamadas.clear();
        fila.pedir(Pedido::Tirar(1));
        fila.pedir(Pedido::Gps(None));
        rodar(&mut fila, &mut j);
        let nomes: Vec<&str> = j.chamadas.iter().map(|c| c.0).collect();
        assert_eq!(nomes, ["SET_WAYPOINT_OFF", "REMOVE_BLIP"]);
        assert_eq!(fila.criados(), 0);
    }

    #[test]
    fn handle_zero_nao_tenta_de_novo_e_limite() {
        let mut fila = Fila::nova(Config { ligado: true, estilo: Some(0xAB), ..Default::default() });
        fila.pedir(Pedido::Por(1, Blip { pos: [0.0; 3], sprite: 0, cor: None, escala: None, estilo: None, nome: 0, cores: None }));
        let mut j = Falso { handler: 1, handle: 0, ..Default::default() };
        let log = rodar(&mut fila, &mut j);
        assert_eq!(j.chamadas.len(), 1);
        assert!(log[0].contains("NAO criado"));
        rodar(&mut fila, &mut j);
        assert_eq!(j.chamadas.len(), 1, "nao insiste no mesmo estilo");
        for i in 2..=MAX_BLIPS as u32 {
            assert!(fila.pedir(Pedido::Por(i, Blip { pos: [0.0; 3], sprite: 0, cor: None, escala: None, estilo: None, nome: 0, cores: None })).is_none());
        }
        assert!(fila.pedir(Pedido::Por(999, Blip { pos: [0.0; 3], sprite: 0, cor: None, escala: None, estilo: None, nome: 0, cores: None })).is_some());
        let mut f2 = Fila::nova(Config::default());
        assert!(f2.pedir(Pedido::Gps(None)).unwrap().contains("blip_gps = 0"));
    }

    #[test]
    fn recusado_nao_inunda_o_log() {
        // v189: o log de 20/12 tinha 760 "recusado (maximo 64)" em ~100 s
        let b = Blip { pos: [0.0; 3], sprite: 0, cor: None, escala: None, estilo: None, nome: 0, cores: None };
        let mut fila = Fila::nova(Config { ligado: true, ..Default::default() });
        for i in 0..MAX_BLIPS as u32 {
            assert!(fila.pedir(Pedido::Por(i, b)).is_none());
        }
        let linhas: Vec<String> = (0..1000u32).filter_map(|i| fila.pedir(Pedido::Por(1000 + i, b))).collect();
        assert_eq!(linhas.len() as u64, RECUSADO_LINHAS + 1000 / RECUSADO_RESUMO, "{linhas:?}");
        assert!(linhas[0].contains("1000 recusado (maximo 64)"));
        assert!(linhas.last().unwrap().contains("1000 pedidos recusados"));
        // um id que já existe continua aceito (atualiza), sem linha
        assert!(fila.pedir(Pedido::Por(3, b)).is_none());
    }
}
