//! HUD limpo de RP (como no FiveM): esconder o HUD da história, mexer no minimapa.
//! DESLIGADO por padrão (`hud = 0`). Estado 2026-12-15: medido NO ARQUIVO, NADA rodou no jogo.
//!
//! [file] Medido no exe (SHA-256 e95020b2...8993, objdump + capstone, 15/12). Para todas as nativas abaixo a busca
//! de chamadas diretas de 4 níveis NÃO chega em 0x00A54D90 / 0x04F61E80 / 0x04F61F00 (a mesma busca acha o
//! PAUSE_CLOCK, conferido como controle). Frame da nativa: [frame] = células, [frame+8] = resultado.
//! - _SET_SHOW_MINIMAP_OVERRIDE 0x044C3CF0: célula 0 = BOOL (`cmp dword [rax],0; setne cl`) -> 0x044ED850, que grava
//!   o byte `[g_minimapMgr + 0x488]` (getter 0x0178A960 = `mov rax,[0x074FC260]`). Quem LÊ esse byte não foi achado
//!   (nenhum `+0x488` perto dos 600+ usos do global): o efeito de 0 / 1 é DESCONHECIDO. Por isso `hud_radar` tem
//!   3 valores (-1 = não mexe).
//! - _STOP_ALL_HUD_MESSAGES_OF_TYPE 0x044BD000: célula 0 = int tipo -> 0x044F7B90 -> 0x0225D2C0(hudMsgMgr, tipo):
//!   põe o pedido {3, tipo} numa fila em hudMsgMgr+0x1418. hudMsgMgr = u64 em RVA 0x09E249B0 (0x01390610).
//! - Lista de mensagens ativas (lida em 0x0225D2F0): contagem u32 em hudMsgMgr+0x143C, ponteiro u64 do array em
//!   +0x1440, entradas u64 (podem ser 0), tipo u32 em entrada+0x48 (o jogo compara com 7). NÃO medido: se esse
//!   tipo é o mesmo número que o STOP recebe (hipótese: é; a receita confere).
//! - _SET_MISSION_HUD_OBJECTIVE_VISIBLE 0x044CDBF0 / _LIST_VISIBLE 0x044CDB00 / _NOTIFICATION_VISIBLE 0x044CDBA0:
//!   célula 0 = BOOL -> funções que só agem se o u64 em RVA 0x09E24DE0 (HUD de missão) != 0. Sem HUD de missão = nada.
//! - _SET_IDENTITY_DISCOVERY_FEED_ENABLED 0x04506300: célula 0 = BOOL -> 0x04512960 grava o byte RVA 0x06D318A4.
//! - _CLEAR_CACHED_OBJECTIVE 0x044BC7A0: sem célula (já usada pelo `cru_hud`).
//! - _GET_PAUSE_STATE_FLAGS 0x03E86BE0: sem célula, resultado u8 (bits de 0x03EB0870) — só leitura, para o log.
//! - _IS_UI_MESSAGE_QUEUE_EMPTY 0x044C0B60 / _GET_IS_UI_FEED_SETTING_ENABLED 0x044BECB0: sem célula, BOOL — só log.
//! NÃO EXISTEM no catálogo deste jogo: HIDE_HUD_COMPONENT_THIS_FRAME, DISPLAY_RADAR, DISPLAY_HUD, THEFEED_*,
//! CLEAR_HELP, SET_BIGMAP_ACTIVE, HIDE_AREA/STREET_NAME. Sem nativa medida: mapa grande, nome de rua/área, dinheiro
//! da história na tela, itens do menu de pausa. CLEAR_FLOATING_HELP (int id, int) existe mas o id é chave de uma
//! tabela de hash (0x0019BAD0) que não sabemos preencher: não é usada.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nat {
    pub nome: &'static str,
    pub hash: u64,
    pub rva: u32,
}

pub const MINIMAPA: Nat = Nat { nome: "_SET_SHOW_MINIMAP_OVERRIDE", hash: 0xA1EA_197B_4968_2366, rva: 0x044C_3CF0 };
pub const PARAR_MSG: Nat = Nat { nome: "_STOP_ALL_HUD_MESSAGES_OF_TYPE", hash: 0xD462_AAF7_7241_4BFB, rva: 0x044B_D000 };
pub const OBJETIVO: Nat = Nat { nome: "_SET_MISSION_HUD_OBJECTIVE_VISIBLE", hash: 0xCFD6_BFD1_A35A_78BB, rva: 0x044C_DBF0 };
pub const LISTA: Nat = Nat { nome: "_SET_MISSION_HUD_LIST_VISIBLE", hash: 0x17C0_A88F_751A_05B8, rva: 0x044C_DB00 };
pub const NOTIFICACAO: Nat = Nat { nome: "_SET_MISSION_HUD_NOTIFICATION_VISIBLE", hash: 0x63DC_A37A_CEEB_4F2E, rva: 0x044C_DBA0 };
pub const FEED_IDENTIDADE: Nat = Nat { nome: "_SET_IDENTITY_DISCOVERY_FEED_ENABLED", hash: 0xA9E4_7CBA_BF8E_33DD, rva: 0x0450_6300 };
pub const LIMPAR_OBJETIVO: Nat = Nat { nome: "_CLEAR_CACHED_OBJECTIVE", hash: 0xD884_BE07_200F_2BE8, rva: 0x044B_C7A0 };
pub const PAUSA: Nat = Nat { nome: "_GET_PAUSE_STATE_FLAGS", hash: 0x720E_1FEE_B8C2_F549, rva: 0x03E8_6BE0 };

/// [file] v96c (capstone, exe e95020b2...8993; busca de chamadas de 4 níveis NÃO chega em 0x00A54D90 / 0x04F61E80 /
/// 0x04F61F00 em nenhuma das 4; a mesma busca ACHA esses alvos no REMOVE_BLIP e no _SET_OBJECTIVE_BLIP_ACTIVE, controle):
/// - SET_MINIMAP_HIDE_FOW 0x044C2820: célula 0 = BOOL (`cmp dword [rax],0; setne cl`) -> 0x044EF310 grava o byte
///   `[g_minimapMgr + 0x460]` (mesmo gerente 0x0178A960 do _SET_SHOW_MINIMAP_OVERRIDE). Quem lê o byte: NÃO medido.
/// - _SET_PAUSEMAP_ZONE_OVERRIDE_ACTIVE 0x044C38B0: célula 0 = BOOL -> 0x044EDC40 grava `[g_minimapMgr + 0x486]`.
/// - _CLEAR_PAUSEMAP_COORDS 0x044BD350: sem célula -> 0x044F7720 -> 0x022C9D50(g_minimapMgr).
/// - SET_WAYPOINT_OFF 0x044C4050: sem célula -> 0x036BFF20.
/// _SET_OBJECTIVE_BLIP_ACTIVE 0x044C3790 PRECISA de handler de script (0x044EDD50 -> 0x00A54D90): NÃO usado (crash sem handler).
pub const ESCONDER_FOW: Nat = Nat { nome: "SET_MINIMAP_HIDE_FOW", hash: 0x1B95_E258_670B_3C14, rva: 0x044C_2820 };
pub const ZONA_PAUSEMAP: Nat = Nat { nome: "_SET_PAUSEMAP_ZONE_OVERRIDE_ACTIVE", hash: 0x9398_7664_031A_ED3F, rva: 0x044C_38B0 };
pub const LIMPAR_PAUSEMAP: Nat = Nat { nome: "_CLEAR_PAUSEMAP_COORDS", hash: 0xBFD3_57D5_8360_B320, rva: 0x044B_D350 };
pub const GPS_OFF: Nat = Nat { nome: "SET_WAYPOINT_OFF", hash: 0xFDF2_CBC6_0573_BE17, rva: 0x044C_4050 };

/// `hud_gps_off`: só nos primeiros N ms do HUD (o marcador da história), para não apagar o GPS que o jogador marcar depois.
pub const GPS_OFF_MS: u64 = 90_000;

pub const TODAS: [Nat; 12] = [MINIMAPA, PARAR_MSG, OBJETIVO, LISTA, NOTIFICACAO, FEED_IDENTIDADE, LIMPAR_OBJETIVO, PAUSA, ESCONDER_FOW, ZONA_PAUSEMAP, LIMPAR_PAUSEMAP, GPS_OFF];

/// [file] Conversas de script (ligações da história, diálogo com legenda). Handlers lidos no exe:
/// - _IS_ANY_SCRIPTED_CONVERSATION_ONGOING 0x04BF53A0: célula 0 BOOL -> 0x04C07940: com 0 NÃO lê o script atual
///   (id 0 = qualquer script) -> 0x02AA6C70(gerente, id). Resultado BOOL (`movzx eax, al`).
/// - _STOP_ALL_SCRIPTED_CONVERSIONS 0x04BF0670: células 0..2 BOOL -> 0x04C10CA0(c0, c1, c2): com c0 = 0 o id fica 0
///   (sem 0x04F61E80) -> 0x05A507B0(gerente, c1, c2, 0): para cada conversa em gerente+0xA58 (qtd +0xB78) com dono
///   != 0 chama 0x01CF05D0(conversa, c1, c2, 0x10). c1/c2: significado NÃO medido; usamos 0.
/// - Gerente = u64 em RVA 0x0AB739C0 (lido nos dois caminhos). 0x05A507B0 lê +0xB78 sem testar nulo: só chamamos
///   com o gerente != 0 (lido da memória no laço principal).
pub const CONVERSA_ALGUMA: Nat = Nat { nome: "_IS_ANY_SCRIPTED_CONVERSATION_ONGOING", hash: 0xF9B4_2C6F_01A3_9E88, rva: 0x04BF_53A0 };
pub const CONVERSA_PARAR: Nat = Nat { nome: "_STOP_ALL_SCRIPTED_CONVERSIONS", hash: 0x4877_AC4C_C9AA_6EB7, rva: 0x04BF_0670 };
pub const CONVERSA_MGR: u32 = 0x0AB7_39C0;
/// Intervalo da leitura "tem conversa?".
pub const CONVERSA_MS: u64 = 250;


/// [file] Gerente de mensagens do HUD e a lista de mensagens ativas (ver o topo).
pub const MSG_MGR: u32 = 0x09E2_49B0;
pub const MSG_CONTAGEM: u64 = 0x143C;
pub const MSG_ARRAY: u64 = 0x1440;
pub const MSG_TIPO: u64 = 0x48;

/// Tipos de mensagem do HUD na tela agora (sem repetição, em ordem). None = leitura falhou.
pub fn ler_tipos(mem: &dyn crate::mem::Mem, base: u64) -> Option<Vec<u32>> {
    let mgr = mem.u64(base + MSG_MGR as u64)?;
    if mgr == 0 {
        return Some(Vec::new());
    }
    let n = mem.u32(mgr + MSG_CONTAGEM)?;
    if n == 0 {
        return Some(Vec::new());
    }
    if n > 256 {
        return None;
    }
    let arr = mem.u64(mgr + MSG_ARRAY)?;
    let mut v = Vec::new();
    for i in 0..n as u64 {
        let e = mem.u64(arr + i * 8)?;
        if e == 0 {
            continue;
        }
        let t = mem.u32(e + MSG_TIPO)?;
        if !v.contains(&t) {
            v.push(t);
        }
    }
    v.sort_unstable();
    Some(v)
}

/// Quais tipos de mensagem parar.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Parar {
    #[default]
    Nenhum,
    Lista(Vec<u32>),
    /// Todo tipo visto na lista de mensagens ativas.
    Todos,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// `hud = 0|1`. Com 0 nada é chamado nem lido.
    pub ligado: bool,
    /// `hud_radar = -1|0|1`: -1 não mexe; 0/1 = _SET_SHOW_MINIMAP_OVERRIDE(0/1) a cada segundo (efeito não medido).
    pub radar: i8,
    /// `hud_missao = 0|1`: objetivo, lista e notificação do HUD de missão invisíveis + objetivo guardado apagado.
    pub missao: bool,
    /// `hud_feed = 0|1`: desliga o feed de "identidade descoberta".
    pub feed: bool,
    /// `hud_mensagens = 0|1|2|3`: 1 loga os tipos de mensagem na tela; 2 também para os de `hud_parar`;
    /// 3 (v100) = como 2, mas a lista é lida NO thread de script a cada tick (ReadProcessMemory, sem nativa) e a
    /// mensagem (caixa de ajuda/tutorial da história) é parada no mesmo tick em que aparece. No 2 ela era lida a
    /// cada 200 ms no laço principal: a caixa piscava na tela (log v99c: tipo 4 volta a cada ~0,8 s).
    pub mensagens: u8,
    /// `hud_parar = 3, 7, ...` ou `todos`.
    pub parar: Parar,
    /// `hud_pausa = 0|1`: loga quando os bits de pausa mudam.
    pub pausa: bool,
    /// `hud_mapa = 0|1` (v96c): mapa inteiro: a cada 1 s SET_MINIMAP_HIDE_FOW(1), _SET_PAUSEMAP_ZONE_OVERRIDE_ACTIVE(0) e
    /// _CLEAR_PAUSEMAP_COORDS. Seguro (medido no arquivo); efeito na névoa/trava do prólogo NÃO medido no jogo.
    pub mapa: bool,
    /// `hud_gps_off = 0|1` (v96c): SET_WAYPOINT_OFF a cada 1 s só nos primeiros 90 s (tira a rota/marca da história).
    pub gps_off: bool,
    /// `hud_conversas = 0|1`: para toda conversa de script (ligação/diálogo/legenda) assim que aparece.
    pub conversas: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { ligado: false, radar: -1, missao: false, feed: false, mensagens: 0, parar: Parar::Nenhum, pausa: false, mapa: false, gps_off: false, conversas: false }
    }
}

pub fn parse_parar(v: &str) -> Option<Parar> {
    let v = v.trim();
    if v.is_empty() || v == "0" || v.eq_ignore_ascii_case("off") || v.eq_ignore_ascii_case("nenhum") {
        return Some(Parar::Nenhum);
    }
    if v.eq_ignore_ascii_case("todos") || v.eq_ignore_ascii_case("all") {
        return Some(Parar::Todos);
    }
    let mut l = Vec::new();
    for p in v.split(',') {
        let p = p.trim();
        let n = match p.strip_prefix("0x") {
            Some(h) => u32::from_str_radix(h, 16).ok()?,
            None => p.parse().ok()?,
        };
        if !l.contains(&n) {
            l.push(n);
        }
    }
    Some(Parar::Lista(l))
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        let b = v.trim() == "1";
        match k {
            "hud" => self.ligado = b,
            "hud_radar" => match v.trim() {
                "-1" | "" => self.radar = -1,
                "0" => self.radar = 0,
                "1" => self.radar = 1,
                _ => return false,
            },
            "hud_missao" => self.missao = b,
            "hud_feed" => self.feed = b,
            "hud_mensagens" => match v.trim().parse::<u8>() {
                Ok(n @ 0..=3) => self.mensagens = n,
                _ => return false,
            },
            "hud_parar" => match parse_parar(v) {
                Some(p) => self.parar = p,
                None => return false,
            },
            "hud_pausa" => self.pausa = b,
            "hud_mapa" => self.mapa = b,
            "hud_gps_off" => self.gps_off = b,
            "hud_conversas" => match v.trim() {
                "0" | "1" => self.conversas = b,
                _ => return false,
            },
            _ => return false,
        }
        true
    }
    pub fn descrever(&self) -> String {
        format!(
            "hud={} radar={} missao={} feed={} mensagens={} parar={:?} pausa={} mapa={} gps_off={} conversas={}",
            self.ligado as u8, self.radar, self.missao as u8, self.feed as u8, self.mensagens, self.parar, self.pausa as u8, self.mapa as u8, self.gps_off as u8, self.conversas as u8
        )
    }
}

/// Pedidos do console: `hud` (estado), `radar 0|1|off`, `hudmsg <tipos>|todos|off`, `hudmissao 0|1`.
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Estado,
    Radar(i8),
    Parar(Parar),
    Missao(bool),
}

pub fn parse_cmd(nome: &str, a: &[&str]) -> Option<Pedido> {
    match (nome, a) {
        ("hud", []) => Some(Pedido::Estado),
        ("radar", [v]) => match *v {
            "0" => Some(Pedido::Radar(0)),
            "1" => Some(Pedido::Radar(1)),
            v if v.eq_ignore_ascii_case("off") || v == "-1" => Some(Pedido::Radar(-1)),
            _ => None,
        },
        ("hudmsg", [v]) => parse_parar(v).map(Pedido::Parar),
        ("hudmissao", [v]) => match *v {
            "0" => Some(Pedido::Missao(false)),
            "1" => Some(Pedido::Missao(true)),
            _ => None,
        },
        _ => None,
    }
}

pub trait Jogo {
    fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4];
}

/// Intervalo das coisas "a cada quadro" (mensagens, HUD de missão). O gancho roda várias vezes por quadro.
pub const RAPIDO_MS: u64 = 50;
pub const LENTO_MS: u64 = 1000;

#[derive(Debug)]
pub struct Plano {
    pub cfg: Config,
    tipos: Vec<u32>,
    ultimo_rapido: Option<u64>,
    ultimo_lento: Option<u64>,
    pausa: Option<u8>,
    paradas: u64,
    /// Gerente de conversas != 0 (lido no laço principal). Sem isso as nativas de conversa não são chamadas.
    conversa_mgr: bool,
    ultimo_conversa: Option<u64>,
    conversas_paradas: u64,
    /// v100: último STOP por tipo (tipo, ms).
    parado_em: Vec<(u32, u64)>,
}

impl Plano {
    pub fn novo(cfg: Config) -> Plano {
        Plano { cfg, tipos: Vec::new(), ultimo_rapido: None, ultimo_lento: None, pausa: None, paradas: 0, conversa_mgr: false, ultimo_conversa: None, conversas_paradas: 0, parado_em: Vec::new() }
    }

    /// Tipos vistos agora (lidos da memória no laço principal). Devolve linha de log quando muda.
    pub fn set_tipos(&mut self, t: Vec<u32>) -> Option<String> {
        if t == self.tipos {
            return None;
        }
        let l = (self.cfg.mensagens >= 1).then(|| format!("hud: tipos de mensagem na tela agora: {:?} (antes {:?})", t, self.tipos));
        self.tipos = t;
        l
    }

    pub fn set_conversa_mgr(&mut self, ok: bool) {
        self.conversa_mgr = ok;
    }

    pub fn pedir(&mut self, p: Pedido) -> String {
        match p {
            Pedido::Estado => format!("hud: {} tipos_na_tela={:?} paradas={}", self.cfg.descrever(), self.tipos, self.paradas),
            Pedido::Radar(r) => {
                self.cfg.radar = r;
                self.ultimo_lento = None;
                format!("hud: radar = {r}")
            }
            Pedido::Parar(p) => {
                if p != Parar::Nenhum && self.cfg.mensagens < 2 {
                    self.cfg.mensagens = 2;
                }
                self.cfg.parar = p;
                format!("hud: parar = {:?}", self.cfg.parar)
            }
            Pedido::Missao(m) => {
                self.cfg.missao = m;
                self.ultimo_lento = None;
                format!("hud: missao = {}", m as u8)
            }
        }
    }

    pub fn tick(&mut self, agora: u64, j: &mut dyn Jogo) -> Vec<String> {
        let mut log = Vec::new();
        let rapido = self.ultimo_rapido.map_or(true, |t| agora >= t + RAPIDO_MS);
        let lento = self.ultimo_lento.map_or(true, |t| agora >= t + LENTO_MS);
        if self.cfg.conversas && self.conversa_mgr && self.ultimo_conversa.map_or(true, |t| agora >= t + CONVERSA_MS) {
            self.ultimo_conversa = Some(agora);
            if j.chamar(CONVERSA_ALGUMA, &[0])[0] & 0xFF == 1 {
                j.chamar(CONVERSA_PARAR, &[0, 0, 0]);
                self.conversas_paradas += 1;
                if self.conversas_paradas <= 5 || self.conversas_paradas % 100 == 0 {
                    log.push(format!("hud: conversa de script na tela -> _STOP_ALL_SCRIPTED_CONVERSIONS(0,0,0) (vez {})", self.conversas_paradas));
                }
            }
        }
        if rapido {
            self.ultimo_rapido = Some(agora);
        }
        if (rapido || self.cfg.mensagens >= 3) && self.cfg.mensagens >= 2 {
            {
                let alvo: Vec<u32> = match &self.cfg.parar {
                    Parar::Nenhum => Vec::new(),
                    Parar::Lista(l) => l.clone(),
                    Parar::Todos => self.tipos.clone(),
                };
                for t in alvo {
                    // Só quando esse tipo está na tela (ou a leitura ainda não viu nada e o tipo veio da lista).
                    // v100 (`hud_mensagens = 3`): o STOP só entra numa fila; o mesmo tipo não é pedido de novo antes de RAPIDO_MS.
                    let recente = self.parado_em.iter().any(|(x, q)| *x == t && agora < q + RAPIDO_MS);
                    if self.tipos.contains(&t) && !recente {
                        self.parado_em.retain(|(x, _)| *x != t);
                        self.parado_em.push((t, agora));
                        j.chamar(PARAR_MSG, &[t as u64]);
                        self.paradas += 1;
                        if self.paradas <= 5 || self.paradas % 500 == 0 {
                            log.push(format!("hud: _STOP_ALL_HUD_MESSAGES_OF_TYPE({t}) (vez {})", self.paradas));
                        }
                    }
                }
            }
        }
        if rapido {
            if self.cfg.missao {
                j.chamar(OBJETIVO, &[0]);
                j.chamar(LISTA, &[0]);
                j.chamar(NOTIFICACAO, &[0]);
            }
        }
        if lento {
            let primeira = self.ultimo_lento.is_none();
            self.ultimo_lento = Some(agora);
            if self.cfg.radar >= 0 {
                j.chamar(MINIMAPA, &[self.cfg.radar as u64]);
                if primeira {
                    log.push(format!("hud: _SET_SHOW_MINIMAP_OVERRIDE({})", self.cfg.radar));
                }
            }
            if self.cfg.missao {
                j.chamar(LIMPAR_OBJETIVO, &[]);
            }
            if self.cfg.feed {
                j.chamar(FEED_IDENTIDADE, &[0]);
            }
            if self.cfg.mapa {
                j.chamar(ESCONDER_FOW, &[1]);
                j.chamar(ZONA_PAUSEMAP, &[0]);
                j.chamar(LIMPAR_PAUSEMAP, &[]);
                if primeira {
                    log.push("hud: mapa inteiro: SET_MINIMAP_HIDE_FOW(1) + _SET_PAUSEMAP_ZONE_OVERRIDE_ACTIVE(0) + _CLEAR_PAUSEMAP_COORDS a cada 1 s".into());
                }
            }
            // v98c: UMA vez ao nascer (rota da história); depois nunca mais, para a marca do jogador ficar (v97c apagava a cada 1 s).
            if self.cfg.gps_off && primeira {
                j.chamar(GPS_OFF, &[]);
                log.push("hud: SET_WAYPOINT_OFF uma vez (rota da historia); marcas do jogador ficam".into());
            }
            if self.cfg.pausa {
                let f = j.chamar(PAUSA, &[])[0] as u8;
                if self.pausa != Some(f) {
                    log.push(format!("hud: pausa bits {:#04x} -> {:#04x}", self.pausa.unwrap_or(0), f));
                    self.pausa = Some(f);
                }
            }
        }
        log
    }
}

pub fn conferir(mem: &dyn crate::mem::Mem, base: u64, n: &Nat) -> bool {
    crate::cru::conferir_hash(mem, base, n.rva, n.hash)
}

/// `mov rsi, [rip+disp32]` (48 8B 35) em `rva` aponta para `alvo`.
pub fn conferir_rip(mem: &dyn crate::mem::Mem, base: u64, rva: u32, alvo: u32) -> bool {
    let mut b = [0u8; 7];
    if !mem.read(base + rva as u64, &mut b) || b[..3] != [0x48, 0x8B, 0x35] {
        return false;
    }
    let disp = i32::from_le_bytes([b[3], b[4], b[5], b[6]]) as i64;
    rva as i64 + 7 + disp == alvo as i64
}

/// Gerente de conversas existe (u64 != 0 em RVA CONVERSA_MGR).
pub fn ler_conversa_mgr(mem: &dyn crate::mem::Mem, base: u64) -> bool {
    mem.u64(base + CONVERSA_MGR as u64).map_or(false, |p| p != 0)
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

    static LIGADO: AtomicBool = AtomicBool::new(false);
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
        let mut linhas = vec![format!("hud: {} (experimental, nunca rodou no jogo)", cfg.descrever())];
        if let Some(n) = TODAS.iter().find(|n| !conferir(mem, base, n)) {
            linhas.push(format!("hud: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome));
            return (false, linhas);
        }
        let mut cfg = cfg.clone();
        if cfg.conversas {
            // Handlers + as duas leituras do gerente (`mov rsi,[rip+..]` em 0x04C10CA8 e 0x04C07946) conferidos.
            let ok = [CONVERSA_ALGUMA, CONVERSA_PARAR].iter().all(|n| conferir(mem, base, n))
                && conferir_rip(mem, base, 0x04C1_0CA8, CONVERSA_MGR)
                && conferir_rip(mem, base, 0x04C0_7946, CONVERSA_MGR);
            if !ok {
                cfg.conversas = false;
                linhas.push("hud: conversas DESLIGADO: bytes do exe nao batem".into());
            }
        }
        match ESTADO.lock() {
            Ok(mut e) => *e = Some(Vivo { plano: Plano::novo(cfg), inicio: Instant::now(), log: Vec::new() }),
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

    pub fn pedir(p: Pedido) -> String {
        match ESTADO.lock() {
            Ok(mut e) => match e.as_mut() {
                Some(v) => v.plano.pedir(p),
                None => "hud = 0 ou parado: nada feito".into(),
            },
            Err(_) => "hud: trava".into(),
        }
    }

    pub fn set_tipos(t: Vec<u32>) {
        if let Ok(mut e) = ESTADO.lock() {
            if let Some(v) = e.as_mut() {
                if let Some(l) = v.plano.set_tipos(t) {
                    v.log.push(l);
                }
            }
        }
    }

    pub fn set_conversa_mgr(ok: bool) {
        if let Ok(mut e) = ESTADO.lock() {
            if let Some(v) = e.as_mut() {
                v.plano.set_conversa_mgr(ok);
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
        let agora = v.inicio.elapsed().as_millis() as u64;
        if v.plano.cfg.mensagens >= 3 {
            // Leitura só de memória (ReadProcessMemory: ponteiro ruim = falha, não crash), mesmos offsets do laço.
            if let Some(t) = ler_tipos(&crate::win::SelfMem, base) {
                if let Some(l) = v.plano.set_tipos(t) {
                    v.log.push(l);
                }
            }
        }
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
        feitas: Vec<(&'static str, Vec<u64>)>,
    }
    impl Jogo for Falso {
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            self.feitas.push((n.nome, c.to_vec()));
            [0; 4]
        }
    }

    fn cfg(kv: &[(&str, &str)]) -> Config {
        let mut c = Config::default();
        for (k, v) in kv {
            assert!(c.set(k, v), "{k}");
        }
        c
    }

    #[test]
    fn desligado_por_padrao_e_nao_mexe_no_radar() {
        let c = Config::default();
        assert!(!c.ligado);
        assert_eq!(c.radar, -1);
        let mut p = Plano::novo(c);
        let mut j = Falso::default();
        p.tick(0, &mut j);
        assert!(j.feitas.is_empty());
    }

    #[test]
    fn ini_e_console() {
        let c = cfg(&[("hud", "1"), ("hud_radar", "0"), ("hud_parar", "3, 0x7"), ("hud_mensagens", "2")]);
        assert_eq!((c.ligado, c.radar, c.mensagens), (true, 0, 2));
        assert_eq!(c.parar, Parar::Lista(vec![3, 7]));
        assert!(!Config::default().set("hud_radar", "2"));
        assert!(Config::default().set("hud_mensagens", "3"));
        assert!(!Config::default().set("hud_mensagens", "4"));
        assert_eq!(parse_parar("todos"), Some(Parar::Todos));
        assert_eq!(parse_parar("x"), None);
        assert_eq!(parse_cmd("radar", &["off"]), Some(Pedido::Radar(-1)));
        assert_eq!(parse_cmd("hudmsg", &["4"]), Some(Pedido::Parar(Parar::Lista(vec![4]))));
        assert_eq!(parse_cmd("hud", &[]), Some(Pedido::Estado));
        assert_eq!(parse_cmd("radar", &["2"]), None);
    }

    #[test]
    fn mensagens_3_para_no_mesmo_tick_sem_repetir_a_fila() {
        let mut p = Plano::novo(cfg(&[("hud", "1"), ("hud_mensagens", "3"), ("hud_parar", "todos")]));
        let mut j = Falso::default();
        p.tick(0, &mut j);
        p.set_tipos(vec![4]);
        j.feitas.clear();
        p.tick(10, &mut j); // antes de 50 ms desde o ultimo tick rapido: mesmo assim para
        assert_eq!(j.feitas, vec![("_STOP_ALL_HUD_MESSAGES_OF_TYPE", vec![4])]);
        j.feitas.clear();
        p.tick(20, &mut j); // ainda na lista (fila nao andou): nao pede de novo
        assert!(j.feitas.is_empty());
        p.tick(70, &mut j);
        assert_eq!(j.feitas, vec![("_STOP_ALL_HUD_MESSAGES_OF_TYPE", vec![4])]);
    }

    #[test]
    fn para_so_tipos_na_tela_e_respeita_intervalos() {
        let mut p = Plano::novo(cfg(&[("hud", "1"), ("hud_mensagens", "2"), ("hud_parar", "todos"), ("hud_radar", "1")]));
        let mut j = Falso::default();
        p.tick(0, &mut j);
        assert_eq!(j.feitas, vec![("_SET_SHOW_MINIMAP_OVERRIDE", vec![1])]);
        assert!(p.set_tipos(vec![4, 7]).is_some());
        assert!(p.set_tipos(vec![4, 7]).is_none());
        j.feitas.clear();
        p.tick(10, &mut j); // antes de 50 ms: nada
        assert!(j.feitas.is_empty());
        p.tick(60, &mut j);
        assert_eq!(j.feitas, vec![("_STOP_ALL_HUD_MESSAGES_OF_TYPE", vec![4]), ("_STOP_ALL_HUD_MESSAGES_OF_TYPE", vec![7])]);
        // lista fixa: só o que está na tela
        p.pedir(Pedido::Parar(Parar::Lista(vec![7, 9])));
        j.feitas.clear();
        p.tick(120, &mut j);
        assert_eq!(j.feitas, vec![("_STOP_ALL_HUD_MESSAGES_OF_TYPE", vec![7])]);
    }

    #[test]
    fn missao_esconde_partes() {
        let mut p = Plano::novo(cfg(&[("hud", "1"), ("hud_missao", "1"), ("hud_feed", "1")]));
        let mut j = Falso::default();
        p.tick(0, &mut j);
        let nomes: Vec<_> = j.feitas.iter().map(|f| f.0).collect();
        assert_eq!(
            nomes,
            vec!["_SET_MISSION_HUD_OBJECTIVE_VISIBLE", "_SET_MISSION_HUD_LIST_VISIBLE", "_SET_MISSION_HUD_NOTIFICATION_VISIBLE", "_CLEAR_CACHED_OBJECTIVE", "_SET_IDENTITY_DISCOVERY_FEED_ENABLED"]
        );
        assert!(j.feitas.iter().all(|f| f.1.iter().all(|c| *c == 0)));
    }

    #[test]
    fn mapa_e_gps() {
        let mut p = Plano::novo(cfg(&[("hud", "1"), ("hud_mapa", "1"), ("hud_gps_off", "1")]));
        let mut j = Falso::default();
        p.tick(0, &mut j);
        assert_eq!(
            j.feitas,
            vec![("SET_MINIMAP_HIDE_FOW", vec![1]), ("_SET_PAUSEMAP_ZONE_OVERRIDE_ACTIVE", vec![0]), ("_CLEAR_PAUSEMAP_COORDS", vec![]), ("SET_WAYPOINT_OFF", vec![])]
        );
        j.feitas.clear();
        p.tick(1500, &mut j);
        assert!(j.feitas.iter().all(|f| f.0 != "SET_WAYPOINT_OFF"));
        assert!(j.feitas.iter().any(|f| f.0 == "SET_MINIMAP_HIDE_FOW"));
    }

    #[test]
    fn le_tipos_da_memoria() {
        let mut m = crate::mem::FakeMem::default();
        let base = 0x1_4000_0000u64;
        let mgr = 0x2000_0000u64;
        let arr = 0x3000_0000u64;
        m.put_u64(base + MSG_MGR as u64, mgr);
        m.put(mgr + MSG_CONTAGEM, (3u32).to_le_bytes().to_vec());
        m.put_u64(mgr + MSG_ARRAY, arr);
        m.put_u64(arr, 0x4000_0000);
        m.put_u64(arr + 8, 0);
        m.put_u64(arr + 16, 0x5000_0000);
        m.put(0x4000_0000 + MSG_TIPO, (7u32).to_le_bytes().to_vec());
        m.put(0x5000_0000 + MSG_TIPO, (3u32).to_le_bytes().to_vec());
        assert_eq!(ler_tipos(&m, base), Some(vec![3, 7]));
    }
}
