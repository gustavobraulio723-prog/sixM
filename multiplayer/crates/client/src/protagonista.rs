//! Protagonista pelo sexo do personagem do servidor (masculino = Jason, feminino = Lucia).
//!
//! v140: caminho A (troca SÍNCRONA no ped que já existe). NUNCA rodou no jogo neste formato.
//!
//! Por que o v137c caiu (caminho B, `_CHANGE_PLAYER_PERSCHAR_ASYNC`): MEDIDO no log do v137c a chamada voltou
//! (`resposta 0x264070000`) e o jogo caiu depois (0xC0000005, sem endereço no log). [file] O que a nativa faz
//! além da troca (exe e95020b2...8993, capstone): 0x0451BCD0 chama 0x058F67F0 (_CREATE_PERSISTENT_CHARACTER),
//! solta o evento 0x1E3 e 0x0192D3C0, que pega o contexto do script atual em TLS (`gs:[0x58]->[0]+0x1478`,
//! 0x0192D3F9..0F), procura o recurso `scriptResId` na tabela do programa desse script (+0x148/+0x144,
//! 0x0192D41A..98) e aloca um objeto de espera num pool do thread (TLS+0x1470, 0x0192D525..0x0192D6E9; pool vazio
//! = `int3` em 0x0192D56E). Esse objeto (o `0x264070000` devolvido) vai para a lista de ouvintes do
//! CPlayerSwitchMgr (0x0284AAA8 -> 0x058ED440) e é avisado num quadro DEPOIS (0x0284AB90 -> 0x0192DF70), fora do
//! nosso tick, ligado a um script qualquer que estava rodando quando chamamos (o 6M mata/troca scripts). Se o
//! protagonista não estava pronto, a troca em si também acontece depois (0x0284AB50 -> 0x016C3F40 e o tick
//! 0x01CA1F10), sem as nossas guardas. O ponto exato do crash NÃO foi medido (o log para na linha do pedido).
//!
//! Caminho A (este): `CHANGE_PLAYER_PED` 0x0AB768C90340657C, handler 0x044FCEA0 -> 0x0451BC50 -> 0x0284A940.
//! - VISE `docs/re-deep/player-swap-and-mods-1.0.2.1.md` §1.2/§1.4 (MIT): sem 0x0192D3C0 e sem objeto de espera;
//!   células (u8 jogador 0, Ped 2 células, BOOL, BOOL, BOOL). Conferido no exe: 0x044FCEC1..0x044FCEED.
//! - ViceHook `docs/research/player-model.md` (MIT), MEDIDO no jogo (1.0.2.1, larp e VIctory): a troca é imediata
//!   (PLAYER_PED_ID já é o novo ped quando a nativa volta); o próprio jogo chama com `(jogador, ped, FALSE, TRUE,
//!   FALSE)` (programa 0x96db713f, f_f56); o protagonista de folga fica escondido em (4000, 4000, 2500).
//!   `menu/menu.cpp` (backToOwn): leva o ped alvo para onde o jogador está, esconde o atual, mostra o alvo e troca.
//! - Achar o ped do alvo (VISE §1.3, stubs conferidos no exe, hash no próprio handler):
//!   `_GET_PARTNER_PLAYER_CHARACTER_HASH` 0x045009E0 () -> i32; `_GET_PARTNER_PED` 0x04500980 () -> Ped;
//!   `_IS_PERSISTENT_CHARACTER_ENTITY_READY` 0x04BD1E70 (u32) -> BOOL (0x04BE6D70: info+0x180 -> +0x38 -> +0xC0/+0xCC);
//!   `_QUERY_PERSCHAR_INDEX_FROM_HASH` 0x04BD3B00 (u32) -> PersChar; `_GET_PERSCHAR_PED_INDEX` 0x04BCE040
//!   (PersChar) -> Ped; `_FORCE_SPAWN_PERSCHAR` 0x04BCA310 (PersChar) -> Ped (0x016C3EC0: devolve o ped se existe,
//!   senão pede a criação a 0x016C3F40 e devolve 0); `_CREATE_PERSISTENT_CHARACTER` 0x04BC9120 (u32) -> PersChar.
//! - persChar: player_jason = 0x072B3FF4, player_lucia = 0xD058819F. `g_bPlayerSwitchInProgress` byte 0x0A9515A0.
//! - Esconder/mostrar (ViceHook `park`): SET_ENTITY_VISIBLE 0x03C14F80 (Entity, BOOL), FREEZE_ENTITY_POSITION
//!   0x03C08A00 (Entity, BOOL), SET_ENTITY_COLLISION 0x03C134D0 (Entity, BOOL, BOOL, BOOL); SET_ENTITY_HEADING
//!   0x03C13B80 (Entity, f32 @+0x10; conferido 0x03C13BA6). Hashes do catálogo do ViceHook
//!   `data/natives-1794606036.json` (mesmo build), conferidos na imagem viva ao ligar.
//!
//! Guarda contra crash (como as do esc.rs): `sixm-protagonista-guarda.txt` é gravado ANTES da primeira chamada que
//! mexe no jogo e apagado 30 s depois do fim, no reload e quando o processo fecha normal (DLL_PROCESS_DETACH, com a
//! troca já terminada). Se existir ao abrir, a última troca não chegou aos 30 s: queda OU jogo fechado sem o DETACH.
//! v155: MEDIDO no v154c: uma guarda que sobrou (não se sabe se caiu) desligou a troca na versão inteira e o
//! personagem masculino nasceu Lucia. Agora `sixm-protagonista-caiu.txt` conta as quedas suspeitas da versão
//! (`versao X` + `quedas N`): a troca tenta de novo até `QUEDAS_MAX` e só então fica desligada nesta versão
//! (outra versão tenta de novo; uma troca que passa dos 30 s zera a conta).
//!
//! Leitura do protagonista de verdade (`SixmGetProtagonist()` -> 'jason'/'lucia'/nil): `_GET_PLAYER_CHARACTER_HASH`
//! lido a cada 2 s num tick de script de verdade e depois de toda tentativa de troca.

use crate::hud::Nat;
use std::sync::atomic::{AtomicU32, Ordering};

pub const JASON: u32 = 0x072B_3FF4;
pub const LUCIA: u32 = 0xD058_819F;
pub const TROCA_EM_ANDAMENTO: u32 = 0x0A95_15A0;

pub const GET_PLAYER_CHARACTER_HASH: Nat = Nat { nome: "_GET_PLAYER_CHARACTER_HASH", hash: 0x6BB6_83FC_651C_CE47, rva: 0x0450_0A90 };
pub const CHANGE_PLAYER_PED: Nat = Nat { nome: "CHANGE_PLAYER_PED", hash: 0x0AB7_68C9_0340_657C, rva: 0x044F_CEA0 };
pub const GET_PARTNER_CHARACTER_HASH: Nat = Nat { nome: "_GET_PARTNER_PLAYER_CHARACTER_HASH", hash: 0xD619_914E_19AA_62DD, rva: 0x0450_09E0 };
pub const GET_PARTNER_PED: Nat = Nat { nome: "_GET_PARTNER_PED", hash: 0xDA47_D31E_9BE2_9968, rva: 0x0450_0980 };
pub const PERSCHAR_PRONTO: Nat = Nat { nome: "_IS_PERSISTENT_CHARACTER_ENTITY_READY", hash: 0xCD06_4290_5E05_5F22, rva: 0x04BD_1E70 };
pub const PERSCHAR_DO_HASH: Nat = Nat { nome: "_QUERY_PERSCHAR_INDEX_FROM_HASH", hash: 0xCFF4_391A_EED2_20A9, rva: 0x04BD_3B00 };
pub const PERSCHAR_PED: Nat = Nat { nome: "_GET_PERSCHAR_PED_INDEX", hash: 0x9351_E011_CE38_F58E, rva: 0x04BC_E040 };
pub const PERSCHAR_FORCAR: Nat = Nat { nome: "_FORCE_SPAWN_PERSCHAR", hash: 0x8866_8B8D_F352_3C56, rva: 0x04BC_A310 };
pub const PERSCHAR_CRIAR: Nat = Nat { nome: "_CREATE_PERSISTENT_CHARACTER", hash: 0x9A7C_26AE_B089_1C98, rva: 0x04BC_9120 };
pub const PLAYER_PED_ID: Nat = Nat { nome: "PLAYER_PED_ID", hash: 0x6471_F11F_F69D_8A77, rva: 0x0450_4480 };
pub const GET_ENTITY_COORDS: Nat = Nat { nome: "GET_ENTITY_COORDS", hash: 0x6C66_0BB2_5792_A0F9, rva: 0x03C0_9D00 };
pub const GET_ENTITY_HEADING: Nat = Nat { nome: "GET_ENTITY_HEADING", hash: 0x91D0_AAF8_3DCF_226A, rva: 0x03C0_9ED0 };
pub const SET_ENTITY_HEADING: Nat = Nat { nome: "SET_ENTITY_HEADING", hash: 0xBA3B_9AE4_30D4_63F9, rva: 0x03C1_3B80 };
pub const IS_ENTITY_DEAD: Nat = crate::vida::IS_ENTITY_DEAD;
pub const IS_PED_IN_ANY_VEHICLE: Nat = Nat { nome: "IS_PED_IN_ANY_VEHICLE", hash: 0xE2DA_35F4_6685_4298, rva: 0x04BF_5E90 };
pub const SET_ENTITY_VISIBLE: Nat = Nat { nome: "SET_ENTITY_VISIBLE", hash: 0x37B2_7ED0_E86B_4B03, rva: 0x03C1_4F80 };
pub const FREEZE_ENTITY_POSITION: Nat = Nat { nome: "FREEZE_ENTITY_POSITION", hash: 0x294E_68AB_8261_0485, rva: 0x03C0_8A00 };
pub const SET_ENTITY_COLLISION: Nat = Nat { nome: "SET_ENTITY_COLLISION", hash: 0xF6BA_C473_0990_7DF6, rva: 0x03C1_34D0 };
pub const SET_COORDS: u32 = crate::game::native::SET_ENTITY_COORDS_NO_OFFSET_DEFERRED;
pub const TODAS: [Nat; 18] = [
    GET_PLAYER_CHARACTER_HASH,
    CHANGE_PLAYER_PED,
    GET_PARTNER_CHARACTER_HASH,
    GET_PARTNER_PED,
    PERSCHAR_PRONTO,
    PERSCHAR_DO_HASH,
    PERSCHAR_PED,
    PERSCHAR_FORCAR,
    PERSCHAR_CRIAR,
    PLAYER_PED_ID,
    GET_ENTITY_COORDS,
    GET_ENTITY_HEADING,
    SET_ENTITY_HEADING,
    IS_ENTITY_DEAD,
    IS_PED_IN_ANY_VEHICLE,
    SET_ENTITY_VISIBLE,
    FREEZE_ENTITY_POSITION,
    SET_ENTITY_COLLISION,
];

pub const GUARDA_ARQUIVO: &str = "sixm-protagonista-guarda.txt";
pub const CAIU_ARQUIVO: &str = "sixm-protagonista-caiu.txt";
/// O jogo tem que seguir vivo este tempo depois do fim da troca para a guarda sair.
pub const GUARDA_SEGUNDOS: u64 = 30;

/// `protagonista = 0|1` no ini (padrão 1). Publicado por `net::parse_ini`.
static CONFIG_LIGADO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub fn publicar_config(ligado: bool) {
    CONFIG_LIGADO.store(ligado, Ordering::Release);
}
pub fn config_ligado() -> bool {
    CONFIG_LIGADO.load(Ordering::Acquire)
}

/// Último protagonista lido no jogo (`_GET_PLAYER_CHARACTER_HASH`); 0 = ainda não lido.
#[cfg_attr(test, allow(dead_code))]
static REAL: AtomicU32 = AtomicU32::new(0);
#[cfg(test)]
thread_local! {
    /// Testes: cada teste (thread) tem o seu (os testes rodam juntos).
    static REAL_TESTE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}
pub fn anotar_real(h: u32) {
    #[cfg(test)]
    REAL_TESTE.with(|c| c.set(h));
    #[cfg(not(test))]
    REAL.store(h, Ordering::Release);
}
pub fn real_hash() -> u32 {
    #[cfg(test)]
    return REAL_TESTE.with(|c| c.get());
    #[cfg(not(test))]
    REAL.load(Ordering::Acquire)
}
/// Para os scripts: "jason", "lucia", outro hash em hex ou None (ainda não lido).
pub fn real() -> Option<String> {
    match real_hash() {
        0 => None,
        JASON => Some("jason".into()),
        LUCIA => Some("lucia".into()),
        x => Some(format!("{x:#010x}")),
    }
}

/// "M"/"masculino"/"jason" -> Jason; "F"/"feminino"/"lucia" -> Lucia.
pub fn alvo_de(v: &str) -> Option<u32> {
    match v.trim().to_ascii_lowercase().as_str() {
        "m" | "masculino" | "homem" | "male" | "jason" => Some(JASON),
        "f" | "feminino" | "mulher" | "female" | "lucia" => Some(LUCIA),
        _ => None,
    }
}

pub fn nome(h: u32) -> String {
    match h {
        JASON => "Jason".into(),
        LUCIA => "Lucia".into(),
        0 => "nenhum".into(),
        x => format!("{x:#010x}"),
    }
}

/// v155: quedas suspeitas (guarda que sobrou) por versão até a troca ficar desligada nesta versão.
pub const QUEDAS_MAX: u32 = 2;

/// `sixm-protagonista-caiu.txt`: `versao X` e `quedas N` (arquivo antigo, sem `quedas`: 1).
fn ler_caiu(t: &str) -> (String, u32) {
    let (mut v, mut n) = (String::new(), 1);
    for l in t.lines().map(str::trim) {
        if let Some(x) = l.strip_prefix("versao ") {
            v = x.trim().to_string();
        } else if let Some(q) = l.strip_prefix("quedas ") {
            if let Ok(q) = q.trim().parse::<u32>() {
                n = q.max(1);
            }
        }
    }
    (v, n)
}

/// Decide pela guarda ao abrir. `guarda`: texto do arquivo de guarda (existia = a última troca não chegou aos
/// `GUARDA_SEGUNDOS`: queda ou jogo fechado); `caiu`: texto do arquivo de queda. Devolve (ligado, novo texto do
/// arquivo de queda: None = apagar, log).
pub fn decidir_guarda(guarda: Option<&str>, caiu: Option<&str>, versao: &str) -> (bool, Option<String>, Option<String>) {
    let antes = caiu.map(ler_caiu).filter(|(v, _)| v == versao).map(|(_, n)| n);
    let texto = |n: u32| format!("versao {versao}\nquedas {n}");
    if let Some(g) = guarda {
        let g = g.lines().next().unwrap_or("").trim();
        let n = antes.unwrap_or(0) + 1;
        if n >= QUEDAS_MAX {
            return (
                false,
                Some(texto(n)),
                Some(format!("protagonista: GUARDA: a troca nao chegou a {GUARDA_SEGUNDOS} s de novo ({g}); queda suspeita {n}/{QUEDAS_MAX} nesta versao ({versao}): troca DESLIGADA nesta versao. Apague {CAIU_ARQUIVO} para tentar de novo")),
            );
        }
        return (
            true,
            Some(texto(n)),
            Some(format!("protagonista: GUARDA: a ultima troca nao chegou a {GUARDA_SEGUNDOS} s ({g}): queda OU jogo fechado; queda suspeita {n}/{QUEDAS_MAX} nesta versao ({versao}), a troca TENTA de novo")),
        );
    }
    match (caiu, antes) {
        (_, Some(n)) if n >= QUEDAS_MAX => {
            (false, Some(texto(n)), Some(format!("protagonista: troca DESLIGADA nesta versao ({versao}): {n} quedas suspeitas numa troca ({CAIU_ARQUIVO})")))
        }
        (_, Some(n)) => (true, Some(texto(n)), Some(format!("protagonista: {n}/{QUEDAS_MAX} queda suspeita antes nesta versao ({versao}); a troca tenta de novo"))),
        (Some(_), None) => (true, None, Some(format!("protagonista: a queda antiga era de outra versao; {versao} tenta a troca de novo"))),
        (None, None) => (true, None, None),
    }
}

pub type Ped = [u64; 2];

fn vazio(p: Ped) -> bool {
    p[0] == 0 && p[1] == 0
}

pub trait Jogo {
    fn handler_atual(&mut self) -> u64;
    fn trocando(&mut self) -> bool;
    fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4];
    fn mover(&mut self, ped: Ped, p: [f32; 3]);
    /// Grava o arquivo de guarda. `false` = não deu: nada que mexe no jogo é chamado.
    fn guarda(&mut self, texto: &str) -> bool;
}

/// Intervalo entre conferências (ms).
pub const CONFERE_MS: u64 = 400;
/// Quanto espera o jogo criar o ped do alvo depois de pedir (ms).
pub const ESPERA_CRIAR_MS: u64 = 20_000;
/// Quanto espera o jogo mostrar a troca depois de CHANGE_PLAYER_PED (ViceHook: imediata).
pub const ESPERA_TROCA_MS: u64 = 2_000;
/// Chamadas de CHANGE_PLAYER_PED por pedido e por sessão do jogo.
pub const PEDIDOS_MAX: u8 = 2;
pub const TROCAS_SESSAO_MAX: u8 = 4;
/// Depois da troca: repete mostrar o novo / esconder o antigo e confere a posição por este tempo (ms).
pub const ACABAMENTO_MS: u64 = 3_000;
/// Longe disso (m) da posição de antes, o jogador é devolvido.
pub const DEVOLVER_M: f32 = 3.0;
/// v147: pedido parado (ticks barrados) há mais que isto: uma linha de log a cada ESPERA_LOG_MS dizendo o porquê.
pub const ESPERA_LOG_MS: u64 = 5_000;

/// v147: a troca pedida ainda não acabou de aparecer (a câmera de descida segura o último plano). Ver `Plano::segura_camera`.
static SEGURA_CAMERA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn segura_camera() -> bool {
    SEGURA_CAMERA.load(Ordering::Acquire)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fase {
    Buscar { criar_em: Option<u64> },
    Preparar,
    Trocar,
    Conferir { desde: u64 },
    Acabar { desde: u64 },
}

#[derive(Default)]
pub struct Plano {
    alvo: Option<u32>,
    fase: Option<Fase>,
    pedidos: u8,
    trocas_sessao: u8,
    ultimo: u64,
    onde: Option<([f32; 3], f32)>,
    antigo: Option<Ped>,
    alvo_onde: Option<[f32; 3]>,
    guarda_gravada: bool,
    /// v147: quando o pedido chegou (ms do plano) e a última linha de espera; contagem de ticks barrados
    /// [sem handler, troca do jogo, sem ped, morto/no carro].
    pedido_em: Option<u64>,
    espera_log: u64,
    barrados: [u32; 4],
    /// Último `_GET_PLAYER_CHARACTER_HASH` lido por este plano.
    pub visto: Option<u32>,
    /// O plano terminou depois de mexer no jogo (a guarda pode sair `GUARDA_SEGUNDOS` depois).
    pub terminou_mexendo: bool,
    pub log: Vec<String>,
}

fn coords(j: &mut dyn Jogo, p: Ped) -> Option<[f32; 3]> {
    let r = j.chamar(GET_ENTITY_COORDS, &[p[0], p[1], 1]);
    let v = [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)];
    (v.iter().all(|c| c.is_finite()) && (v[0].abs() > 2.0 || v[1].abs() > 2.0)).then_some(v)
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// ViceHook `park`: escondido, sem colisão, parado (ligar = true) ou o contrário.
fn estacionar(j: &mut dyn Jogo, p: Ped, ligar: bool) {
    let b = (!ligar) as u64;
    j.chamar(SET_ENTITY_VISIBLE, &[p[0], p[1], b]);
    j.chamar(SET_ENTITY_COLLISION, &[p[0], p[1], b, 0, 0]);
    j.chamar(FREEZE_ENTITY_POSITION, &[p[0], p[1], ligar as u64]);
}

impl Plano {
    pub fn pedir(&mut self, alvo: u32) {
        self.alvo = Some(alvo);
        self.fase = None;
        self.pedido_em = None;
        self.barrados = [0; 4];
        self.pedidos = 0;
        self.onde = None;
        self.antigo = None;
        self.alvo_onde = None;
    }

    pub fn ocupado(&self) -> bool {
        self.alvo.is_some()
    }

    /// v147: a câmera de descida segura o último plano enquanto isto for verdade (a troca ainda não aconteceu, ou
    /// aconteceu e o antigo ainda não foi escondido). Na fase Acabar o jogador já é o alvo e o antigo já sumiu.
    pub fn segura_camera(&self) -> bool {
        self.alvo.is_some() && !matches!(self.fase, Some(Fase::Acabar { .. }))
    }

    /// Conta um tick barrado e, a cada ESPERA_LOG_MS, diz no log o que está segurando o pedido.
    fn barrado(&mut self, agora: u64, i: usize) {
        self.barrados[i] = self.barrados[i].saturating_add(1);
        let desde = *self.pedido_em.get_or_insert(agora);
        if agora >= desde + ESPERA_LOG_MS && agora >= self.espera_log + ESPERA_LOG_MS {
            self.espera_log = agora;
            let [h, t, p, m] = self.barrados;
            self.log.push(format!(
                "protagonista: pedido esperando ha {} ms (ticks barrados: sem handler {h}, troca do jogo {t}, sem ped {p}, morto/carro {m})",
                agora - desde
            ));
        }
    }

    /// Fim do pedido. Depois de mexer, lê o protagonista de verdade e põe no log (e para os scripts).
    fn fim(&mut self, j: &mut dyn Jogo, l: String) {
        self.log.push(l);
        let alvo = self.alvo.take();
        self.fase = None;
        if self.guarda_gravada {
            self.terminou_mexendo = true;
            self.guarda_gravada = false;
        }
        if let Some(alvo) = alvo {
            let real = j.chamar(GET_PLAYER_CHARACTER_HASH, &[0])[0] as u32;
            self.visto = Some(real);
            let ok = if real == alvo { "OK" } else { "DIFERENTE do pedido" };
            self.log.push(format!("protagonista: REAL agora = {} (pedido {}: {ok})", nome(real), nome(alvo)));
        }
    }

    fn gravar_guarda(&mut self, j: &mut dyn Jogo, o_que: &str) -> bool {
        if self.guarda_gravada {
            return true;
        }
        let alvo = self.alvo.map(nome).unwrap_or_default();
        if j.guarda(&format!("{o_que} -> {alvo}")) {
            self.guarda_gravada = true;
            true
        } else {
            self.fim(j, "protagonista: RECUSADO: nao deu para gravar o arquivo de guarda contra crash".into());
            false
        }
    }

    /// O ped do alvo, se o jogo já tem (parceiro ou PersChar pronto). Só leitura.
    fn ped_do_alvo(j: &mut dyn Jogo, alvo: u32) -> Option<Ped> {
        let parceiro = j.chamar(GET_PARTNER_CHARACTER_HASH, &[])[0] as u32;
        if parceiro == alvo {
            let r = j.chamar(GET_PARTNER_PED, &[]);
            if !vazio([r[0], r[1]]) {
                return Some([r[0], r[1]]);
            }
        }
        if j.chamar(PERSCHAR_PRONTO, &[alvo as u64])[0] as u8 != 0 {
            let pc = j.chamar(PERSCHAR_DO_HASH, &[alvo as u64]);
            if !vazio([pc[0], pc[1]]) {
                let r = j.chamar(PERSCHAR_PED, &[pc[0], pc[1]]);
                if !vazio([r[0], r[1]]) {
                    return Some([r[0], r[1]]);
                }
            }
        }
        None
    }

    pub fn tick(&mut self, agora: u64, j: &mut dyn Jogo) {
        let Some(alvo) = self.alvo else { return };
        self.pedido_em.get_or_insert(agora);
        if agora < self.ultimo + CONFERE_MS {
            return;
        }
        // v147: MEDIDO no v146c (log v146-run): pedido em ~81 s, ped achado só em 197 s, CHANGE em 213 s e "pronto" em
        // 238 s (o Acabar de 3 s levou 23 s). Antes, `ultimo` era marcado ANTES de conferir o handler: o tick que chega
        // primeiro depois de 400 ms (quase sempre o nosso thread, sem programa = handler 0) gastava a vez e o tick do
        // script de verdade, logo depois, saía pelo intervalo. Agora só um tick que passa pelas guardas gasta a vez.
        if j.handler_atual() == 0 {
            self.barrado(agora, 0);
            return;
        }
        if j.trocando() {
            self.barrado(agora, 1);
            return;
        }
        let eu = j.chamar(PLAYER_PED_ID, &[]);
        let eu: Ped = [eu[0], eu[1]];
        if vazio(eu) {
            self.barrado(agora, 2);
            return;
        }
        self.ultimo = agora;
        let atual = j.chamar(GET_PLAYER_CHARACTER_HASH, &[0])[0] as u32;
        self.visto = Some(atual);
        let fase = self.fase.unwrap_or(Fase::Buscar { criar_em: None });

        let mut fase = fase;
        if let Fase::Conferir { desde } = fase {
            if atual == alvo {
                self.log.push(format!("protagonista: CHANGE_PLAYER_PED feito: agora e {} ({} ms)", nome(alvo), agora.saturating_sub(desde)));
                // v147: o primeiro acabamento (esconder o antigo, conferir a posição) neste mesmo tick, não 400 ms depois
                fase = Fase::Acabar { desde: agora };
                self.fase = Some(fase);
            } else if agora >= desde + ESPERA_TROCA_MS {
                if self.pedidos >= PEDIDOS_MAX || self.trocas_sessao >= TROCAS_SESSAO_MAX {
                    self.desfazer_preparo(j);
                    let l = format!("protagonista: o jogo nao trocou para {} depois de {} pedido(s) (segue {})", nome(alvo), self.pedidos, nome(atual));
                    self.fim(j, l);
                } else {
                    self.fase = Some(Fase::Trocar);
                }
            }
            if !matches!(fase, Fase::Acabar { .. }) {
                return;
            }
        }
        if let Fase::Acabar { desde } = fase {
            // O novo ped à mostra e solto; o antigo escondido onde o alvo estava; o jogador onde estava antes.
            estacionar(j, eu, false);
            if let Some(old) = self.antigo.filter(|o| *o != eu) {
                estacionar(j, old, true);
                if let Some(p) = self.alvo_onde {
                    j.mover(old, p);
                }
            }
            if let Some((p, h)) = self.onde {
                if coords(j, eu).is_some_and(|c| dist(c, p) > DEVOLVER_M) {
                    j.mover(eu, p);
                    j.chamar(SET_ENTITY_HEADING, &[eu[0], eu[1], h.to_bits() as u64]);
                }
            }
            if agora >= desde + ACABAMENTO_MS {
                let onde = self.onde.map(|(p, _)| format!(" em ({:.1}, {:.1}, {:.1})", p[0], p[1], p[2])).unwrap_or_default();
                self.fim(j, format!("protagonista: pronto: o jogador e {}{onde}", nome(alvo)));
            }
            return;
        }

        if atual == alvo {
            self.fim(j, format!("protagonista: ja e {} (nada a trocar)", nome(alvo)));
            return;
        }
        // Guardas de toda chamada que mexe: vivo, a pé.
        if j.chamar(IS_ENTITY_DEAD, &[eu[0], eu[1]])[0] as u8 != 0 || j.chamar(IS_PED_IN_ANY_VEHICLE, &[eu[0], eu[1], 0, 0, 0])[0] & 1 != 0 {
            self.barrado(agora, 3);
            return; // espera (morto / no carro): o pedido continua
        }
        if self.trocas_sessao >= TROCAS_SESSAO_MAX {
            self.fim(j, format!("protagonista: limite de {TROCAS_SESSAO_MAX} trocas nesta sessao; segue {}", nome(atual)));
            return;
        }

        match fase {
            Fase::Buscar { criar_em } => {
                if Self::ped_do_alvo(j, alvo).is_some() {
                    self.fase = Some(Fase::Preparar);
                    self.tick_preparar(j, alvo, eu);
                    return;
                }
                match criar_em {
                    None => {
                        if !self.gravar_guarda(j, "pedindo o ped") {
                            return;
                        }
                        let mut pc = j.chamar(PERSCHAR_DO_HASH, &[alvo as u64]);
                        let mut criou = "";
                        if vazio([pc[0], pc[1]]) {
                            pc = j.chamar(PERSCHAR_CRIAR, &[alvo as u64]);
                            criou = " (PersChar criado)";
                        }
                        if vazio([pc[0], pc[1]]) {
                            self.fim(j, format!("protagonista: o jogo nao tem o PersChar de {}; segue {}", nome(alvo), nome(atual)));
                            return;
                        }
                        let r = j.chamar(PERSCHAR_FORCAR, &[pc[0], pc[1]]);
                        self.log.push(format!("protagonista: {} nao esta no mundo; pedi o ped ao jogo{criou} (resposta {:#x})", nome(alvo), r[0]));
                        self.fase = Some(Fase::Buscar { criar_em: Some(agora) });
                    }
                    Some(t) if agora >= t + ESPERA_CRIAR_MS => {
                        self.fim(j, format!("protagonista: o jogo nao criou o ped de {} em {} s; segue {}", nome(alvo), ESPERA_CRIAR_MS / 1000, nome(atual)));
                    }
                    Some(_) => self.fase = Some(Fase::Buscar { criar_em }),
                }
            }
            Fase::Preparar => self.tick_preparar(j, alvo, eu),
            Fase::Trocar => {
                // O ped é buscado de novo NESTE tick (o handle vem do script que está rodando agora).
                let Some(ped) = Self::ped_do_alvo(j, alvo) else {
                    self.fase = Some(Fase::Buscar { criar_em: None });
                    return;
                };
                if !self.gravar_guarda(j, "CHANGE_PLAYER_PED") {
                    return;
                }
                // Argumentos do próprio jogo (ViceHook: programa 0x96db713f): (jogador 0, ped, FALSE, TRUE, FALSE).
                let r = j.chamar(CHANGE_PLAYER_PED, &[0, ped[0], ped[1], 0, 1, 0]);
                self.pedidos += 1;
                self.trocas_sessao += 1;
                self.fase = Some(Fase::Conferir { desde: agora });
                self.log.push(format!("protagonista: CHANGE_PLAYER_PED {} -> {} ({}/{PEDIDOS_MAX}, resposta {})", nome(atual), nome(alvo), self.pedidos, r[0] as u8));
            }
            Fase::Conferir { .. } | Fase::Acabar { .. } => {}
        }
    }

    /// Guarda onde o jogador está, leva o ped do alvo para lá e o mostra (ViceHook backToOwn). Troca no próximo tick.
    fn tick_preparar(&mut self, j: &mut dyn Jogo, alvo: u32, eu: Ped) {
        let Some(ped) = Self::ped_do_alvo(j, alvo) else {
            self.fase = Some(Fase::Buscar { criar_em: None });
            return;
        };
        if self.onde.is_none() {
            if let Some(p) = coords(j, eu) {
                let h = f32::from_bits(j.chamar(GET_ENTITY_HEADING, &[eu[0], eu[1]])[0] as u32);
                self.onde = Some((p, if h.is_finite() { h } else { 0.0 }));
            }
        }
        if self.antigo.is_none() {
            self.antigo = Some(eu);
        }
        if self.alvo_onde.is_none() {
            self.alvo_onde = coords(j, ped);
        }
        if !self.gravar_guarda(j, "preparando a troca") {
            return;
        }
        estacionar(j, ped, false);
        if let Some((p, h)) = self.onde {
            j.mover(ped, p);
            j.chamar(SET_ENTITY_HEADING, &[ped[0], ped[1], h.to_bits() as u64]);
        }
        let de = self.alvo_onde.map(|p| format!("({:.1}, {:.1}, {:.1})", p[0], p[1], p[2])).unwrap_or_else(|| "?".into());
        self.log.push(format!("protagonista: ped de {} achado em {de}; levado ate o jogador, troca no proximo tick", nome(alvo)));
        self.fase = Some(Fase::Trocar);
    }

    /// A troca não saiu: o ped do alvo volta a ficar escondido onde estava.
    fn desfazer_preparo(&mut self, j: &mut dyn Jogo) {
        let Some(alvo) = self.alvo else { return };
        if let Some(ped) = Self::ped_do_alvo(j, alvo) {
            estacionar(j, ped, true);
            if let Some(p) = self.alvo_onde {
                j.mover(ped, p);
            }
        }
    }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    static PRONTO: AtomicBool = AtomicBool::new(false);
    /// v155: só a leitura do protagonista (SixmGetProtagonist) - liga mesmo com a troca desligada (a loja de roupas
    /// precisa saber o corpo de verdade; no v154c, com a troca desligada, o Lua nunca recebia o corpo).
    static LER: AtomicBool = AtomicBool::new(false);
    static OCUPADO: AtomicBool = AtomicBool::new(false);
    static ESTADO: Mutex<Option<(Plano, Instant)>> = Mutex::new(None);
    /// (guarda, caiu)
    static GUARDA: Mutex<Option<(PathBuf, PathBuf)>> = Mutex::new(None);
    /// Quando o plano terminou depois de mexer no jogo (a guarda sai `GUARDA_SEGUNDOS` depois).
    static SOLTAR: Mutex<Option<Instant>> = Mutex::new(None);
    /// Leitura periódica do protagonista (só leitura, num tick com handler).
    static LEITURA: Mutex<Option<Instant>> = Mutex::new(None);
    const LER_A_CADA: Duration = Duration::from_secs(2);

    struct Real {
        base: u64,
    }
    impl Jogo for Real {
        fn handler_atual(&mut self) -> u64 {
            // SAFETY: mesmo handler que a câmera usa (bytes de 0x00A54D90 conferidos pelo blip.rs/camera.rs).
            let f: unsafe extern "system" fn() -> u64 = unsafe { std::mem::transmute((self.base + crate::blip::HANDLER_ATUAL as u64) as usize) };
            unsafe { f() }
        }
        fn trocando(&mut self) -> bool {
            // SAFETY: byte global do executável conferido (RVA dentro da imagem).
            unsafe { std::ptr::read_volatile((self.base + TROCA_EM_ANDAMENTO as u64) as *const u8) != 0 }
        }
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            // SAFETY: hashes conferidos por `iniciar`; células como a VISE/ViceHook dão; thread de script de verdade.
            unsafe { hook::call_native(self.base, n.rva, c) }
        }
        fn mover(&mut self, ped: Ped, p: [f32; 3]) {
            let c0 = p[0].to_bits() as u64 | (p[1].to_bits() as u64) << 32;
            let args = [ped[0], ped[1], c0, p[2].to_bits() as u64, 0, 1, 1, (-1.0f32).to_bits() as u64];
            unsafe { hook::call_native(self.base, SET_COORDS, &args) };
        }
        fn guarda(&mut self, texto: &str) -> bool {
            let Some(p) = GUARDA.lock().ok().and_then(|g| g.as_ref().map(|(g, _)| g.clone())) else { return false };
            std::fs::write(&p, format!("{texto}\n")).is_ok()
        }
    }

    pub fn iniciar(mem: &dyn crate::mem::Mem, base: u64, dir: &std::path::Path) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        LER.store(false, Ordering::Release);
        let mut log = Vec::new();
        let guarda = dir.join(GUARDA_ARQUIVO);
        let caiu = dir.join(CAIU_ARQUIVO);
        let versao = option_env!("SIXM_BUILD_TAG").unwrap_or("untagged");
        let g = std::fs::read_to_string(&guarda).ok();
        let c = std::fs::read_to_string(&caiu).ok();
        let (ligado, novo_caiu, linha) = decidir_guarda(g.as_deref(), c.as_deref(), versao);
        let _ = std::fs::remove_file(&guarda);
        match novo_caiu {
            Some(t) => {
                let _ = std::fs::write(&caiu, format!("{t}\n"));
            }
            None => {
                let _ = std::fs::remove_file(&caiu);
            }
        }
        log.extend(linha);
        if let Ok(mut e) = GUARDA.lock() {
            *e = Some((guarda.clone(), caiu.clone()));
        }
        // v155: a leitura (só leitura) liga sempre que a nativa e o handler batem, com ou sem troca.
        if crate::cru::conferir_hash(mem, base, GET_PLAYER_CHARACTER_HASH.rva, GET_PLAYER_CHARACTER_HASH.hash) && crate::blip::conferir_handler_atual(mem, base) {
            if let Ok(mut e) = ESTADO.lock() {
                *e = Some((Plano::default(), Instant::now()));
            }
            LER.store(true, Ordering::Release);
        } else {
            log.push("protagonista: PARADO: _GET_PLAYER_CHARACTER_HASH ou o handler nao batem; SixmGetProtagonist fica nil".into());
            return log;
        }
        if !config_ligado() {
            log.push("protagonista: protagonista = 0 no ini; SixmSetProtagonist nao troca (SixmGetProtagonist le o corpo)".into());
            return log;
        }
        if !ligado {
            log.push("protagonista: troca desligada; SixmGetProtagonist segue lendo o corpo de verdade".into());
            return log;
        }
        if let Some(n) = TODAS.iter().find(|n| !crate::cru::conferir_hash(mem, base, n.rva, n.hash)) {
            log.push(format!("protagonista: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome));
            return log;
        }
        if !crate::blip::conferir_handler_atual(mem, base) {
            log.push("protagonista: PARADO: a funcao do handler do script nao bate".into());
            return log;
        }
        PRONTO.store(true, Ordering::Release);
        log.push(format!(
            "protagonista: nativas conferidas; SixmSetProtagonist ligado (masculino = Jason, feminino = Lucia; CHANGE_PLAYER_PED sincrono, guarda {GUARDA_ARQUIVO})"
        ));
        log
    }

    pub fn pedir(alvo: u32) -> bool {
        if !PRONTO.load(Ordering::Acquire) {
            return false;
        }
        if let Ok(mut e) = ESTADO.lock() {
            if let Some((p, inicio)) = e.as_mut() {
                p.pedir(alvo);
                p.log.push(format!("protagonista: pedido {} (script; t {} ms)", nome(alvo), inicio.elapsed().as_millis()));
                SEGURA_CAMERA.store(true, Ordering::Release);
                OCUPADO.store(true, Ordering::Release);
                return true;
            }
        }
        false
    }

    /// Linhas de log; apaga a guarda quando o jogo seguiu vivo `GUARDA_SEGUNDOS` depois do fim. Laço principal.
    pub fn drenar() -> Vec<String> {
        let mut v = ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|(p, _)| std::mem::take(&mut p.log))).unwrap_or_default();
        if let Ok(mut s) = SOLTAR.try_lock() {
            if s.is_some_and(|t| t.elapsed().as_secs() >= GUARDA_SEGUNDOS) {
                *s = None;
                if let Some((g, c)) = GUARDA.lock().ok().and_then(|g| g.clone()) {
                    let _ = std::fs::remove_file(g);
                    // v155: a troca passou: as quedas suspeitas de antes nesta versão (se havia) são zeradas.
                    if std::fs::remove_file(c).is_ok() {
                        v.push("protagonista: contagem de quedas suspeitas zerada (a troca passou dos 30 s)".into());
                    }
                }
                v.push(format!("protagonista: o jogo seguiu {GUARDA_SEGUNDOS} s depois da troca; guarda apagada"));
            }
        }
        v
    }

    /// v155: saída normal (reload / processo fechando sem queda): a guarda sai se a troca não está no meio.
    /// Chamado também do DllMain (DLL_PROCESS_DETACH): só `try_lock` (outra thread morta pode ter deixado um lock).
    /// Devolve a linha de log (None: não havia guarda).
    pub fn soltar_ao_sair(motivo: &str) -> Option<String> {
        let (g, _) = GUARDA.try_lock().ok().and_then(|g| g.clone())?;
        if OCUPADO.load(Ordering::Acquire) {
            return g.exists().then(|| format!("protagonista: {motivo} no meio da troca; a guarda fica (conta como queda suspeita)"));
        }
        std::fs::remove_file(&g).ok()?;
        if let Ok(mut s) = SOLTAR.try_lock() {
            *s = None;
        }
        Some(format!("protagonista: {motivo} com a troca terminada; guarda apagada (nao foi queda)"))
    }

    pub fn script_tick(base: u64) {
        if !LER.load(Ordering::Acquire) {
            return;
        }
        if !OCUPADO.load(Ordering::Acquire) {
            // Só leitura, a cada 2 s, para SixmGetProtagonist (mudanças pelo próprio jogo também aparecem).
            let Ok(mut l) = LEITURA.try_lock() else { return };
            if l.is_some_and(|t| t.elapsed() < LER_A_CADA) {
                return;
            }
            let mut j = Real { base };
            if j.handler_atual() == 0 || j.trocando() {
                return;
            }
            *l = Some(Instant::now());
            let h = j.chamar(GET_PLAYER_CHARACTER_HASH, &[0])[0] as u32;
            let antes = REAL.swap(h, Ordering::AcqRel);
            if antes != h {
                if let Ok(mut e) = ESTADO.try_lock() {
                    if let Some((p, _)) = e.as_mut() {
                        p.log.push(format!("protagonista: lido no jogo: {} (antes {})", nome(h), nome(antes)));
                    }
                }
            }
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some((p, inicio)) = g.as_mut() else { return };
        let agora = inicio.elapsed().as_millis() as u64 + CONFERE_MS;
        p.tick(agora, &mut Real { base });
        if let Some(h) = p.visto {
            anotar_real(h);
        }
        if std::mem::take(&mut p.terminou_mexendo) {
            if let Ok(mut s) = SOLTAR.try_lock() {
                *s = Some(Instant::now());
            }
        }
        SEGURA_CAMERA.store(p.segura_camera(), Ordering::Release);
        OCUPADO.store(p.ocupado(), Ordering::Release);
    }
}

#[cfg(windows)]
pub fn pedir(alvo: u32) -> bool {
    vivo::pedir(alvo)
}
#[cfg(not(windows))]
pub fn pedir(_: u32) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const JASON_PED: Ped = [0x51, 0x52];
    const EU: Ped = [7, 8];

    #[derive(Default)]
    struct Falso {
        handler: u64,
        atual: u32,
        parceiro: u32,
        /// O ped do Jason já existe no mundo.
        existe: bool,
        /// Depois do _FORCE_SPAWN_PERSCHAR o ped aparece.
        criar_aparece: bool,
        troca_funciona: bool,
        morto: bool,
        no_carro: bool,
        guarda_ok: bool,
        guardas: Vec<String>,
        chamadas: Vec<&'static str>,
        movidos: Vec<(Ped, [f32; 3])>,
    }
    impl Falso {
        fn novo() -> Self {
            Falso { handler: 5, atual: LUCIA, parceiro: JASON, troca_funciona: true, guarda_ok: true, ..Default::default() }
        }
        fn conta(&self, n: &str) -> usize {
            self.chamadas.iter().filter(|c| **c == n).count()
        }
    }
    impl Jogo for Falso {
        fn handler_atual(&mut self) -> u64 {
            self.handler
        }
        fn trocando(&mut self) -> bool {
            false
        }
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            self.chamadas.push(n.nome);
            let ped = |b: bool| if b { [JASON_PED[0], JASON_PED[1], 0, 0] } else { [0; 4] };
            match n.nome {
                "_GET_PLAYER_CHARACTER_HASH" => [self.atual as u64, 0, 0, 0],
                "_GET_PARTNER_PLAYER_CHARACTER_HASH" => [self.parceiro as u64, 0, 0, 0],
                "_GET_PARTNER_PED" => ped(self.existe),
                "_IS_PERSISTENT_CHARACTER_ENTITY_READY" => [self.existe as u64, 0, 0, 0],
                "_QUERY_PERSCHAR_INDEX_FROM_HASH" => [0x99, 1, 0, 0],
                "_GET_PERSCHAR_PED_INDEX" => ped(self.existe),
                "_FORCE_SPAWN_PERSCHAR" => {
                    if self.criar_aparece {
                        self.existe = true;
                    }
                    [0; 4]
                }
                "PLAYER_PED_ID" if self.atual == JASON => [JASON_PED[0], JASON_PED[1], 0, 0],
                "PLAYER_PED_ID" => [EU[0], EU[1], 0, 0],
                "GET_ENTITY_COORDS" if c[0] == EU[0] => [(10.0f32.to_bits() as u64) | (20.0f32.to_bits() as u64) << 32, 5.0f32.to_bits() as u64, 0, 0],
                "GET_ENTITY_COORDS" => [(4000.0f32.to_bits() as u64) | (4000.0f32.to_bits() as u64) << 32, 2500.0f32.to_bits() as u64, 0, 0],
                "IS_ENTITY_DEAD" => [self.morto as u64, 0, 0, 0],
                "IS_PED_IN_ANY_VEHICLE" => [self.no_carro as u64, 0, 0, 0],
                "CHANGE_PLAYER_PED" => {
                    assert_eq!(c, &[0, JASON_PED[0], JASON_PED[1], 0, 1, 0], "argumentos do proprio jogo");
                    assert!(!self.guardas.is_empty(), "guarda gravada antes da troca");
                    if self.troca_funciona {
                        self.atual = JASON;
                    }
                    [self.troca_funciona as u64, 0, 0, 0]
                }
                "_CHANGE_PLAYER_PERSCHAR_ASYNC" => panic!("caminho assincrono nunca mais"),
                _ => [0; 4],
            }
        }
        fn mover(&mut self, p: Ped, v: [f32; 3]) {
            self.movidos.push((p, v));
        }
        fn guarda(&mut self, t: &str) -> bool {
            self.guardas.push(t.into());
            self.guarda_ok
        }
    }

    fn rodar(p: &mut Plano, j: &mut Falso, ate: u64) {
        let mut t = 1000;
        while t < ate && p.ocupado() {
            p.tick(t, j);
            t += 500;
        }
    }

    #[test]
    fn troca_para_jason_que_ja_existe_e_fica_no_lugar() {
        let mut p = Plano::default();
        let mut j = Falso { existe: true, handler: 0, ..Falso::novo() };
        p.pedir(alvo_de("M").unwrap());
        p.tick(1000, &mut j);
        assert!(j.chamadas.is_empty(), "sem script de verdade nao chama nada");
        j.handler = 5;
        rodar(&mut p, &mut j, 20_000);
        assert!(!p.ocupado());
        assert_eq!(j.conta("CHANGE_PLAYER_PED"), 1);
        assert_eq!(j.conta("_FORCE_SPAWN_PERSCHAR"), 0);
        // Jason levado ate o jogador antes; o antigo (Lucia) escondido onde o Jason estava
        assert!(j.movidos.contains(&(JASON_PED, [10.0, 20.0, 5.0])));
        assert!(j.movidos.contains(&(EU, [4000.0, 4000.0, 2500.0])));
        assert!(p.terminou_mexendo && p.log.iter().any(|l| l.contains("pronto: o jogador e Jason")), "{:?}", p.log);
        // o protagonista de verdade e lido no fim e vai para os scripts
        assert_eq!(p.visto, Some(JASON));
        assert!(p.log.iter().any(|l| l.contains("REAL agora = Jason (pedido Jason: OK)")), "{:?}", p.log);
    }

    #[test]
    fn pede_o_ped_quando_nao_existe_e_espera() {
        let mut p = Plano::default();
        let mut j = Falso { parceiro: 0, criar_aparece: true, ..Falso::novo() };
        p.pedir(JASON);
        rodar(&mut p, &mut j, 30_000);
        assert_eq!(j.conta("_FORCE_SPAWN_PERSCHAR"), 1);
        assert_eq!(j.conta("CHANGE_PLAYER_PED"), 1);
        assert_eq!(j.atual, JASON);
        let mut p = Plano::default();
        let mut j = Falso { parceiro: 0, criar_aparece: false, ..Falso::novo() };
        p.pedir(JASON);
        rodar(&mut p, &mut j, 60_000);
        assert_eq!(j.conta("CHANGE_PLAYER_PED"), 0);
        assert!(p.log.iter().any(|l| l.contains("nao criou o ped")), "{:?}", p.log);
        assert!(p.log.iter().any(|l| l.contains("REAL agora = Lucia (pedido Jason: DIFERENTE")), "{:?}", p.log);
    }

    #[test]
    fn guardas_morto_carro_guarda_e_limites() {
        // morto / no carro: espera, nunca troca
        for (morto, carro) in [(true, false), (false, true)] {
            let mut p = Plano::default();
            let mut j = Falso { existe: true, morto, no_carro: carro, ..Falso::novo() };
            p.pedir(JASON);
            rodar(&mut p, &mut j, 10_000);
            assert_eq!(j.conta("CHANGE_PLAYER_PED"), 0);
            assert!(j.guardas.is_empty() && p.ocupado());
        }
        // sem arquivo de guarda: recusa
        let mut p = Plano::default();
        let mut j = Falso { existe: true, guarda_ok: false, ..Falso::novo() };
        p.pedir(JASON);
        rodar(&mut p, &mut j, 10_000);
        assert_eq!(j.conta("CHANGE_PLAYER_PED"), 0);
        assert!(!p.ocupado() && p.log.iter().any(|l| l.contains("RECUSADO")));
        // o jogo nao troca: no maximo PEDIDOS_MAX chamadas, e o Jason volta a ficar escondido
        let mut p = Plano::default();
        let mut j = Falso { existe: true, troca_funciona: false, ..Falso::novo() };
        p.pedir(JASON);
        rodar(&mut p, &mut j, 60_000);
        assert_eq!(j.conta("CHANGE_PLAYER_PED"), PEDIDOS_MAX as usize);
        assert!(p.log.iter().any(|l| l.contains("nao trocou")));
        assert!(j.movidos.last() == Some(&(JASON_PED, [4000.0, 4000.0, 2500.0])));
        // limite por sessao
        for _ in 0..3 {
            p.pedir(JASON);
            rodar(&mut p, &mut j, 60_000);
        }
        assert_eq!(j.conta("CHANGE_PLAYER_PED"), TROCAS_SESSAO_MAX as usize);
        // ja e o alvo: nada
        let mut p = Plano::default();
        let mut j = Falso { existe: true, ..Falso::novo() };
        p.pedir(LUCIA);
        rodar(&mut p, &mut j, 5_000);
        assert!(j.guardas.is_empty() && j.conta("CHANGE_PLAYER_PED") == 0 && !p.terminou_mexendo);
        assert_eq!(alvo_de("feminino"), Some(LUCIA));
        assert_eq!(alvo_de("x"), None);
    }

    /// v147 (v146c: troca 2 minutos atrasada): o nosso thread (handler 0) chega primeiro em todo quadro; o tick do
    /// script de verdade vem logo depois no mesmo instante. O tick sem handler não pode gastar a vez.
    #[test]
    fn tick_sem_handler_nao_gasta_a_vez_e_a_troca_sai_em_um_segundo() {
        let mut p = Plano::default();
        let mut j = Falso { existe: true, ..Falso::novo() };
        p.pedir(JASON);
        assert!(p.segura_camera());
        let mut t = 1000;
        let mut trocou_em = None;
        while t < 10_000 && p.ocupado() {
            j.handler = 0;
            p.tick(t, &mut j);
            j.handler = 5;
            p.tick(t, &mut j);
            if trocou_em.is_none() && j.atual == JASON {
                trocou_em = Some(t);
                // o antigo (Lucia) já escondido no mesmo tick da confirmação; a câmera já pode soltar
            }
            t += 16;
        }
        let trocou_em = trocou_em.expect("trocou");
        assert!(trocou_em <= 1000 + 2 * CONFERE_MS + 16, "troca em {trocou_em} ms");
        assert!(!p.ocupado() && p.log.iter().any(|l| l.contains("pronto: o jogador e Jason")), "{:?}", p.log);
        assert!(!p.segura_camera());
        assert!(!p.log.iter().any(|l| l.contains("esperando ha")), "{:?}", p.log);
    }

    #[test]
    fn confirmacao_esconde_o_antigo_no_mesmo_tick_e_solta_a_camera() {
        let mut p = Plano::default();
        let mut j = Falso { existe: true, ..Falso::novo() };
        p.pedir(JASON);
        let mut t = 1000;
        while j.conta("CHANGE_PLAYER_PED") == 0 {
            p.tick(t, &mut j);
            t += CONFERE_MS;
        }
        assert!(p.segura_camera(), "CHANGE chamado, ainda nao conferido");
        let movidos = j.movidos.len();
        p.tick(t, &mut j);
        assert!(p.log.iter().any(|l| l.contains("CHANGE_PLAYER_PED feito")));
        assert!(j.movidos[movidos..].contains(&(EU, [4000.0, 4000.0, 2500.0])), "Lucia escondida ja na confirmacao");
        assert!(!p.segura_camera() && p.ocupado());
    }

    #[test]
    fn pedido_preso_diz_no_log_o_porque() {
        let mut p = Plano::default();
        let mut j = Falso { existe: true, handler: 0, ..Falso::novo() };
        p.pedir(JASON);
        let mut t = 1000;
        while t < 1000 + ESPERA_LOG_MS + 1000 {
            p.tick(t, &mut j);
            t += 100;
        }
        assert!(j.chamadas.is_empty());
        assert!(p.log.iter().any(|l| l.contains("esperando ha") && l.contains("sem handler 5") && l.contains("troca do jogo 0")), "{:?}", p.log);
        assert!(p.segura_camera());
    }

    #[test]
    fn guarda_de_crash_ao_abrir() {
        // v155: a 1a guarda que sobrou (queda OU jogo fechado) NAO desliga a troca: conta 1/2 e tenta de novo
        let (l, c, log) = decidir_guarda(Some("CHANGE_PLAYER_PED -> Jason\n"), None, "v140c");
        assert!(l && c.as_deref() == Some("versao v140c\nquedas 1"), "{c:?}");
        assert!(log.unwrap().contains("1/2") );
        // a 2a guarda na mesma versao desliga
        let (l, c, log) = decidir_guarda(Some("CHANGE_PLAYER_PED -> Jason\n"), Some("versao v140c\nquedas 1\n"), "v140c");
        assert!(!l && c.as_deref() == Some("versao v140c\nquedas 2") && log.unwrap().contains("DESLIGADA"));
        // sem guarda: 1 queda antes tenta; 2 ficam desligadas
        let (l, c, log) = decidir_guarda(None, Some("versao v140c\nquedas 1\n"), "v140c");
        assert!(l && c.is_some() && log.unwrap().contains("tenta"));
        let (l, c, _) = decidir_guarda(None, Some("versao v140c\nquedas 2\n"), "v140c");
        assert!(!l && c.is_some());
        // arquivo antigo (v154c, so "versao X"): conta 1 e tenta de novo (o caso medido no v154c)
        let (l, c, _) = decidir_guarda(None, Some("versao v154c\n"), "v154c");
        assert!(l && c.as_deref() == Some("versao v154c\nquedas 1"));
        let (l, c, _) = decidir_guarda(Some("x"), Some("versao v154c\n"), "v154c");
        assert!(!l && c.as_deref() == Some("versao v154c\nquedas 2"));
        // queda de outra versao: apaga e tenta; guarda nova numa versao nova conta do zero
        let (l, c, log) = decidir_guarda(None, Some("versao v140c\nquedas 5"), "v141c");
        assert!(l && c.is_none() && log.is_some());
        let (l, c, _) = decidir_guarda(Some("x"), Some("versao v140c\nquedas 5"), "v141c");
        assert!(l && c.as_deref() == Some("versao v141c\nquedas 1"));
        let (l, c, log) = decidir_guarda(None, None, "v141c");
        assert!(l && c.is_none() && log.is_none());
    }

    #[test]
    fn real_para_os_scripts_e_fontes() {
        anotar_real(0);
        assert_eq!(real(), None);
        anotar_real(JASON);
        assert_eq!(real().as_deref(), Some("jason"));
        anotar_real(LUCIA);
        assert_eq!(real().as_deref(), Some("lucia"));
        assert_eq!(CHANGE_PLAYER_PED.rva, 0x044F_CEA0);
        assert_eq!(IS_PED_IN_ANY_VEHICLE.rva, crate::cena::IS_PED_IN_ANY_VEHICLE.rva);
        assert_eq!(FREEZE_ENTITY_POSITION.rva, crate::dev::FREEZE_ENTITY_POSITION.rva);
        assert_eq!(SET_ENTITY_COLLISION.hash, crate::dev::SET_ENTITY_COLLISION.hash);
        assert_eq!(SET_ENTITY_VISIBLE.rva, crate::game::native::SET_ENTITY_VISIBLE);
        assert!(TODAS.iter().all(|n| n.nome != "_CHANGE_PLAYER_PERSCHAR_ASYNC"));
    }
}
