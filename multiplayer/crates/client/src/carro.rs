//! Carros dentro do jogo: criar um carro na frente do jogador e pôr ele dentro (`N carro <modelo>`),
//! apagar (`N apagarcarro`), trancar (`N trancarcarro <n>`), ler em que carro/assento o jogador está,
//! e desenhar os veículos que o servidor cria (`CreateVehicle`, entidades `EntityKind::Vehicle` do
//! protocolo lv). DESLIGADO por padrão (`carros = 0`, `carros_remotos = 0` no `sixm.ini`).
//!
//! Estado 2026-12-15: NADA disto rodou no jogo. Natives e células medidas no arquivo (ver `game::carro`);
//! o conteúdo do bloco de criação, o hash do tipo da tarefa e o layout da tarefa vêm da VISE
//! (`docs/re-deep/entity-lifecycle-1.0.2.1.md` 2.3-2.5, testado por eles no jogo, não por nós).
//!
//! Fluxo de um carro: IS_MODEL_A_VEHICLE -> REQUEST_MODEL até HAS_MODEL_LOADED -> token do tipo
//! "veículo" do programa de script atual -> `_CREATE_VEHICLE_FROM_SETUP_ASYNC` (devolve uma tarefa,
//! que é presa com o mesmo pino dos bonecos) -> espera a tarefa (status 5, entidade em +0x28) ou acha
//! por GET_CLOSEST_VEHICLE com o mesmo modelo -> visível -> SET_PED_INTO_VEHICLE no assento do motorista
//! (_GET_DRIVER_SEAT_INDEX). Só apagamos carros que nós criamos (a VISE viu DELETE_VEHICLE derrubar o
//! jogo em carros do mundo).
//!
//! Modelos: o jogo identifica um modelo pelo MurmurHash3 de 64 bits do nome em minúsculas
//! (`game::carro::MODEL_HASH_FN`, conferido no arquivo). `N carro` aceita um nome ou `0x` + 16 hex.

use crate::game::carro as g;
use std::collections::BTreeMap;

pub type Nat = g::Nat;
pub type Entidade = (u64, u64);

/// Hash de modelo do jogo (MurmurHash3_x64_128, semente 0, nome com A-Z -> a-z e '\' -> '/', 64 bits de baixo).
pub fn model_hash(nome: &str) -> u64 {
    const C1: u64 = 0x87C3_7B91_1142_53D5;
    const C2: u64 = 0x4CF5_AD43_2745_937F;
    fn fmix(mut k: u64) -> u64 {
        k ^= k >> 33;
        k = k.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
        k ^= k >> 33;
        k = k.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
        k ^ (k >> 33)
    }
    let d: Vec<u8> = nome.bytes().map(|b| if b == b'\\' { b'/' } else { b.to_ascii_lowercase() }).collect();
    let (mut h1, mut h2) = (0u64, 0u64);
    let blocos = d.len() / 16;
    let le = |s: &[u8]| s.iter().rev().fold(0u64, |a, b| (a << 8) | *b as u64);
    for i in 0..blocos {
        let k1 = le(&d[i * 16..i * 16 + 8]).wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
        h1 ^= k1;
        h1 = h1.rotate_left(27).wrapping_add(h2).wrapping_mul(5).wrapping_add(0x52DC_E729);
        let k2 = le(&d[i * 16 + 8..i * 16 + 16]).wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
        h2 ^= k2;
        h2 = h2.rotate_left(31).wrapping_add(h1).wrapping_mul(5).wrapping_add(0x3849_5AB5);
    }
    let resto = &d[blocos * 16..];
    if resto.len() > 8 {
        h2 ^= le(&resto[8..]).wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
    }
    if !resto.is_empty() {
        h1 ^= le(&resto[..resto.len().min(8)]).wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
    }
    h1 ^= d.len() as u64;
    h2 ^= d.len() as u64;
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    fmix(h1).wrapping_add(fmix(h2))
}

/// Nomes de veículos da tabela da VISE (`scarlett-1.0.2.1-assets.md` 2.2) que NÓS achamos no exe do
/// dono (2026-12-15): `true` = o hash de 64 bits aparece no exe (constante usada pelo código);
/// `false` = só o nome aparece como texto (pode ser palavra solta, prova fraca). Sem trens, reboques e
/// variantes de dano. Outros nomes também podem funcionar: `IS_MODEL_A_VEHICLE` confere antes.
pub const MODELOS: [(&str, &str, bool); 77] = [
    ("eboost", "bicycles", true),
    ("mobilityscooter", "bicycles", true),
    ("airgator", "boats_watercraft", true),
    ("cretacean", "boats_watercraft", true),
    ("dibnah", "boats_watercraft", true),
    ("fortune", "boats_watercraft", true),
    ("hemming", "boats_watercraft", false),
    ("jetmax", "boats_watercraft", true),
    ("kayak", "boats_watercraft", true),
    ("nepa", "boats_watercraft", true),
    ("pontoon", "boats_watercraft", true),
    ("seacab", "boats_watercraft", true),
    ("yakuruna", "boats_watercraft", true),
    ("hauler", "commercial", true),
    ("mb210", "commercial", false),
    ("packer", "commercial", true),
    ("phantom3", "commercial", true),
    ("stockade", "commercial", true),
    ("ambulance", "emergency", true),
    ("coastguard", "emergency", true),
    ("annihilator", "helicopters", true),
    ("buzzard", "helicopters", true),
    ("bulldozer", "industrial", false),
    ("crane", "industrial", true),
    ("digger", "industrial", false),
    ("dump", "industrial", false),
    ("forklift", "industrial", true),
    ("telehandler", "industrial", true),
    ("apc", "military", true),
    ("brigade", "military", true),
    ("lazer", "military", true),
    ("rhino", "military", true),
    ("double", "motorcycles", false),
    ("sanchez", "motorcycles", true),
    ("picador", "muscle", false),
    ("blast", "off_road", true),
    ("dzy80", "off_road", true),
    ("kamacho", "off_road", false),
    ("rancher", "off_road", false),
    ("rebel", "off_road", false),
    ("riata", "off_road", false),
    ("swamp", "off_road", true),
    ("bison", "pickups_trucks", false),
    ("bison1800", "pickups_trucks", false),
    ("bison3800", "pickups_trucks", false),
    ("bison900", "pickups_trucks", false),
    ("bobcatxl", "pickups_trucks", false),
    ("caracara4x4", "pickups_trucks", false),
    ("contender", "pickups_trucks", false),
    ("ganado", "pickups_trucks", false),
    ("montagnepu", "pickups_trucks", false),
    ("reclaimer", "pickups_trucks", false),
    ("reclaimerclassic", "pickups_trucks", false),
    ("sandking_4dr", "pickups_trucks", false),
    ("sandkingxt", "pickups_trucks", false),
    ("walton", "pickups_trucks", false),
    ("yosemite", "pickups_trucks", false),
    ("yosemite1500", "pickups_trucks", false),
    ("216cstreamer", "planes", true),
    ("airmule", "planes", true),
    ("dodo", "planes", true),
    ("duster", "planes", true),
    ("jet", "planes", true),
    ("jet2", "planes", true),
    ("mammatus", "planes", true),
    ("nimbus", "planes", true),
    ("shamal", "planes", true),
    ("moocher", "sedans", true),
    ("stanierg2", "sedans", true),
    ("airbus", "service", true),
    ("bus2", "service", true),
    ("coach", "service", true),
    ("rentalbus", "service", true),
    ("akane", "sports", true),
    ("airtug", "utility", true),
    ("caddy", "utility", false),
    ("sprayer", "utility", true),
];

/// Modelo pedido no console: `0x` + hex (64 bits) ou um nome `[a-z0-9_]`.
pub fn modelo(arg: &str) -> Option<u64> {
    let a = arg.trim();
    if let Some(h) = a.strip_prefix("0x").or_else(|| a.strip_prefix("0X")) {
        return u64::from_str_radix(h, 16).ok().filter(|h| *h != 0);
    }
    (!a.is_empty() && a.len() <= 64 && a.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'/')).then(|| model_hash(a))
}

/// Nome conhecido de um hash (só para o log).
pub fn nome_do_modelo(h: u64) -> String {
    MODELOS.iter().find(|(n, _, _)| model_hash(n) == h).map_or_else(|| format!("{h:#018x}"), |(n, _, _)| n.to_string())
}

/// As 14 células de `_CREATE_VEHICLE_FROM_SETUP_ASYNC`. Bloco de 0x60 bytes (células 0..11) com os valores
/// da VISE 2.3; célula 12 = 0; célula 13 = token do tipo veículo. [file] o handler copia as 12 células e
/// lê a 12 (ponteiro) e a 13 (u32) à parte; a função interna lê a posição em +0x20.
pub fn celulas_criar(model: u64, pos: [f32; 3], heading_rad: f32, token: u32) -> [u64; 14] {
    let b = |v: f32| v.to_bits() as u64;
    [
        model,
        0,
        0,
        0xFFFF_FFFF_0000_0000,
        b(pos[0]) | (b(pos[1]) << 32),
        b(pos[2]),
        b(heading_rad),
        0x1_0100,
        0,
        0,
        0xBF80_0000_0000_0000,
        0,
        0,
        token as u64,
    ]
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    /// `carros = 0|1`: comandos `carro`/`apagarcarro`/`trancarcarro` e leitura do carro do jogador.
    pub ligado: bool,
    /// `carros_remotos = 0|1`: criar no jogo os veículos que o servidor manda no snapshot.
    pub remotos: bool,
    /// `carro_trancar = n`: SET_VEHICLE_DOORS_LOCKED(carro, n) logo depois de criar. Vazio = não chama.
    /// O significado dos valores NÃO foi medido (no GTA V: 1 aberto, 2 trancado).
    pub trancar: Option<i32>,
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        match k {
            "carros" => self.ligado = v.trim() == "1",
            "carros_remotos" => self.remotos = v.trim() == "1",
            "carro_trancar" => self.trancar = v.trim().parse().ok(),
            _ => return false,
        }
        true
    }
    pub fn descrever(&self) -> String {
        format!(
            "carros={} carros_remotos={} carro_trancar={}",
            self.ligado as u8,
            self.remotos as u8,
            self.trancar.map_or("-".into(), |n| n.to_string())
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Criar { model: u64 },
    Apagar,
    Trancar(i32),
}

/// Um veículo do servidor (snapshot lv, `EntityKind::Vehicle`; o nome do modelo vem no campo nome).
#[derive(Clone, Debug, PartialEq)]
pub struct VeiculoServidor {
    pub id: u16,
    pub modelo: String,
    pub pos: [f32; 3],
    pub heading_deg: f32,
}

pub enum Criacao {
    /// O jogo aceitou; devolveu esta tarefa (já presa).
    Pedido(u64),
    /// Este script não tem o tipo "veículo" ou o TLS não deixa prender: tentar em outro tick.
    SemToken,
    Recusado(String),
}

/// O que o estado precisa do jogo (o real chama as natives; os testes usam um falso).
pub trait Jogo {
    fn chamar(&mut self, n: Nat, cel: &[u64]) -> [u64; 4];
    fn criar(&mut self, model: u64, pos: [f32; 3], heading_rad: f32) -> Criacao;
    /// (status, erro, entidade) da tarefa, ou None se não deu para ler.
    fn tarefa(&mut self, task: u64) -> Option<(u8, u64, Entidade)>;
    /// DELETE_VEHICLE com um ponteiro para a referência de 16 bytes.
    fn apagar(&mut self, e: Entidade);
    /// Direção para onde o jogador olha (x, y), lida da memória, se der.
    fn frente(&mut self) -> Option<[f32; 2]>;
}

fn f32b(v: f32) -> u64 {
    v.to_bits() as u64
}
fn vec_de(r: &[u64; 4]) -> [f32; 3] {
    [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)]
}
fn existe(j: &mut dyn Jogo, e: Entidade) -> bool {
    e != (0, 0) && j.chamar(g::DOES_ENTITY_EXIST, &[e.0, e.1])[0] & 1 != 0
}
fn modelo_de(j: &mut dyn Jogo, e: Entidade) -> u64 {
    j.chamar(g::GET_ENTITY_MODEL, &[e.0, e.1])[0]
}

const CARREGAR_MS: u64 = 20_000;
const SEM_TOKEN_MS: u64 = 15_000;
const ESPERA_MS: u64 = 12_000;
const DISTANCIA_FRENTE: f32 = 5.0;
pub const MAX_REMOTOS: usize = 16;
const MAX_LOG: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Dono {
    Meu,
    Remoto(u16),
}

#[derive(Clone, Debug, PartialEq)]
enum Fase {
    Carregar { desde: u64, ultimo_pedido: u64 },
    Criar { desde: u64 },
    Esperar { task: u64, pos: [f32; 3], desde: u64, ultimo: u64 },
}

#[derive(Clone, Debug)]
struct Trabalho {
    dono: Dono,
    model: u64,
    /// None = na frente do jogador.
    pos: Option<[f32; 3]>,
    heading_rad: f32,
    fase: Fase,
}

#[derive(Clone, Debug, PartialEq)]
struct Remoto {
    modelo: String,
    model: u64,
    pos: [f32; 3],
    heading_deg: f32,
    ent: Option<Entidade>,
    /// Posição/rumo que mandamos por último ao jogo.
    posto: Option<([f32; 3], f32)>,
    falhou: bool,
}

#[derive(Default)]
pub struct Carros {
    pub cfg: Config,
    fila: Vec<Pedido>,
    trabalho: Option<Trabalho>,
    meu: Option<(Entidade, u64)>,
    /// Ticks restantes de "visível + alpha 255" (chega ao script que esconder).
    mostrar: Vec<(Entidade, u32)>,
    /// Pôr o jogador no carro (entidade, quando, tentativas).
    sentar: Option<(Entidade, u64, u32)>,
    /// Apagar em andamento: (entidade, fase 0 = tirar o jogador, 1 = apagar, 2 = conferir, quando).
    apagando: Option<(Entidade, u8, u64)>,
    remotos: BTreeMap<u16, Remoto>,
    /// Veículos do servidor que sumiram do snapshot: apagar no próximo tick.
    fila_apagar_remoto: Vec<Entidade>,
    /// Carro e assento do jogador lidos por último (entidade, assento, modelo).
    pub local: Option<(Entidade, i32, u64)>,
    proxima_leitura: u64,
    pub log: Vec<String>,
}

impl Carros {
    pub fn novo(cfg: Config) -> Carros {
        Carros { cfg, ..Default::default() }
    }

    fn l(&mut self, s: String) {
        if self.log.len() < MAX_LOG {
            self.log.push(s);
        }
    }

    pub fn pedir(&mut self, p: Pedido) -> String {
        if !self.cfg.ligado {
            return "carros = 0 no sixm.ini: nada feito".into();
        }
        if self.fila.len() >= 4 {
            return "fila cheia".into();
        }
        let txt = match &p {
            Pedido::Criar { model } => format!("pedido: carro {}", nome_do_modelo(*model)),
            Pedido::Apagar => "pedido: apagar o carro".into(),
            Pedido::Trancar(n) => format!("pedido: trancar com {n}"),
        };
        self.fila.push(p);
        txt + " (ver linhas carro:)"
    }

    /// Veículos do servidor vistos no último snapshot (todos; quem sumiu é apagado).
    pub fn servidor(&mut self, lista: &[VeiculoServidor]) {
        if !self.cfg.remotos {
            return;
        }
        let mut novos = 0;
        for v in lista {
            if let Some(r) = self.remotos.get_mut(&v.id) {
                r.pos = v.pos;
                r.heading_deg = v.heading_deg;
                continue;
            }
            if self.remotos.len() >= MAX_REMOTOS {
                continue;
            }
            let Some(model) = modelo(&v.modelo) else { continue };
            self.remotos.insert(
                v.id,
                Remoto { modelo: v.modelo.clone(), model, pos: v.pos, heading_deg: v.heading_deg, ent: None, posto: None, falhou: false },
            );
            novos += 1;
        }
        if novos > 0 {
            self.l(format!("carro: {novos} veiculo(s) novo(s) do servidor"));
        }
        let vivos: Vec<u16> = lista.iter().map(|v| v.id).collect();
        let foram: Vec<u16> = self.remotos.keys().copied().filter(|id| !vivos.contains(id)).collect();
        for id in foram {
            if let Some(r) = self.remotos.remove(&id) {
                if let Some(e) = r.ent {
                    // apagado no próximo tick (precisa do jogo); por ora fica na lista de apagar
                    self.fila_apagar_remoto.push(e);
                }
            }
        }
    }

    /// Um passo, no gancho de scripts (a cada ~50 ms). `agora` em ms.
    pub fn tick(&mut self, j: &mut dyn Jogo, agora: u64) {
        let me = j.chamar(g::PLAYER_PED_ID, &[]);
        let me: Entidade = (me[0], me[1]);
        if me == (0, 0) {
            return;
        }
        for e in std::mem::take(&mut self.fila_apagar_remoto) {
            if existe(j, e) {
                j.apagar(e);
                self.l(format!("carro: veiculo do servidor saiu; DELETE_VEHICLE em {:#x}:{:#x}", e.0, e.1));
            }
        }
        self.mostrar_tick(j);
        if self.cfg.ligado {
            self.ler_local(j, me, agora);
            self.sentar_tick(j, me, agora);
            self.apagar_tick(j, me, agora);
        }
        if self.trabalho.is_none() && self.apagando.is_none() {
            self.proximo_pedido(j, me, agora);
        }
        if self.trabalho.is_none() && self.apagando.is_none() {
            self.proximo_remoto();
        }
        if self.trabalho.is_some() {
            self.trabalho_tick(j, me, agora);
        } else {
            self.segurar_remotos(j);
        }
    }

    fn mostrar_tick(&mut self, j: &mut dyn Jogo) {
        for (e, n) in self.mostrar.iter_mut() {
            j.chamar(g::SET_ENTITY_VISIBLE, &[e.0, e.1, 1]);
            j.chamar(g::SET_ENTITY_ALPHA, &[e.0, e.1, 255, 0]);
            *n -= 1;
        }
        self.mostrar.retain(|(_, n)| *n > 0);
    }

    fn ler_local(&mut self, j: &mut dyn Jogo, me: Entidade, agora: u64) {
        if agora < self.proxima_leitura {
            return;
        }
        self.proxima_leitura = agora + 500;
        let v = j.chamar(g::GET_VEHICLE_PED_IS_USING, &[me.0, me.1, 0]);
        let v: Entidade = (v[0], v[1]);
        let agora_local = if v == (0, 0) {
            None
        } else {
            let assento = j.chamar(g::GET_SEAT_PED_IS_USING, &[me.0, me.1])[0] as i32;
            Some((v, assento, modelo_de(j, v)))
        };
        if agora_local != self.local {
            let txt = match agora_local {
                None => "carro: jogador a pe".to_string(),
                Some((v, s, m)) => format!(
                    "carro: jogador num veiculo {:#x}:{:#x} modelo {} assento {s}{}",
                    v.0,
                    v.1,
                    nome_do_modelo(m),
                    if self.meu.is_some_and(|(e, _)| e == v) { " (o que criamos)" } else { "" }
                ),
            };
            self.local = agora_local;
            self.l(txt);
        }
    }

    fn sentar_tick(&mut self, j: &mut dyn Jogo, me: Entidade, agora: u64) {
        let Some((v, quando, tentativas)) = self.sentar else { return };
        if agora < quando {
            return;
        }
        let dentro = j.chamar(g::GET_VEHICLE_PED_IS_USING, &[me.0, me.1, 0]);
        if (dentro[0], dentro[1]) == v {
            let assento = j.chamar(g::GET_SEAT_PED_IS_USING, &[me.0, me.1])[0] as i32;
            self.l(format!("carro: jogador DENTRO do carro (assento {assento}) depois de {tentativas} tentativa(s)"));
            self.sentar = None;
            return;
        }
        if tentativas >= 3 || !existe(j, v) {
            self.l(format!("carro: SET_PED_INTO_VEHICLE nao pos o jogador no carro ({tentativas} tentativas)"));
            self.sentar = None;
            return;
        }
        let assento = j.chamar(g::GET_DRIVER_SEAT_INDEX, &[v.0, v.1])[0] as i32;
        j.chamar(g::SET_PED_INTO_VEHICLE, &[me.0, me.1, v.0, v.1, assento as u32 as u64]);
        self.l(format!("carro: SET_PED_INTO_VEHICLE assento {assento} (motorista segundo _GET_DRIVER_SEAT_INDEX)"));
        self.sentar = Some((v, agora + 600, tentativas + 1));
    }

    fn apagar_tick(&mut self, j: &mut dyn Jogo, me: Entidade, agora: u64) {
        let Some((v, fase, quando)) = self.apagando else { return };
        if agora < quando {
            return;
        }
        match fase {
            0 => {
                let dentro = j.chamar(g::GET_VEHICLE_PED_IS_USING, &[me.0, me.1, 0]);
                if (dentro[0], dentro[1]) == v {
                    j.chamar(g::WARP_PED_OUT_OF_VEHICLE, &[me.0, me.1]);
                    self.l("carro: jogador estava dentro; _WARP_PED_OUT_OF_VEHICLE".into());
                    self.apagando = Some((v, 1, agora + 500));
                } else {
                    self.apagando = Some((v, 1, agora));
                }
            }
            1 => {
                let dentro = j.chamar(g::GET_VEHICLE_PED_IS_USING, &[me.0, me.1, 0]);
                if (dentro[0], dentro[1]) == v {
                    self.l("carro: jogador continua dentro; NAO apaguei (a VISE manda tirar quem esta dentro antes)".into());
                    self.apagando = None;
                    return;
                }
                j.apagar(v);
                self.l(format!("carro: DELETE_VEHICLE em {:#x}:{:#x}", v.0, v.1));
                self.apagando = Some((v, 2, agora + 1000));
            }
            _ => {
                let ainda = existe(j, v);
                self.l(format!("carro: depois de 1 s o carro {}", if ainda { "AINDA EXISTE (o jogo nao apagou)" } else { "sumiu (apagado)" }));
                if !ainda {
                    self.meu = None;
                }
                self.apagando = None;
            }
        }
    }

    fn proximo_pedido(&mut self, j: &mut dyn Jogo, _me: Entidade, agora: u64) {
        if self.fila.is_empty() {
            return;
        }
        match self.fila.remove(0) {
            Pedido::Criar { model } => {
                if let Some((v, _)) = self.meu {
                    // um carro por jogador, como o /car do FiveM: apaga o anterior primeiro
                    self.fila.insert(0, Pedido::Criar { model });
                    if existe(j, v) {
                        self.l("carro: apagando o carro anterior antes de criar outro".into());
                        self.apagando = Some((v, 0, agora));
                    } else {
                        self.meu = None;
                    }
                    return;
                }
                if j.chamar(g::IS_MODEL_A_VEHICLE, &[model])[0] & 1 == 0 {
                    self.l(format!("carro: {} NAO e um veiculo para o jogo (IS_MODEL_A_VEHICLE = 0)", nome_do_modelo(model)));
                    return;
                }
                self.trabalho = Some(Trabalho { dono: Dono::Meu, model, pos: None, heading_rad: 0.0, fase: Fase::Carregar { desde: agora, ultimo_pedido: 0 } });
            }
            Pedido::Apagar => match self.meu {
                Some((v, _)) if existe(j, v) => self.apagando = Some((v, 0, agora)),
                Some(_) => {
                    self.meu = None;
                    self.l("carro: o carro que criamos ja nao existe".into());
                }
                None => self.l("carro: nenhum carro criado por nos para apagar (so apagamos os nossos)".into()),
            },
            Pedido::Trancar(n) => match self.meu {
                Some((v, _)) if existe(j, v) => {
                    let antes = j.chamar(g::GET_VEHICLE_DOOR_LOCK_STATUS, &[v.0, v.1])[0] as i32;
                    j.chamar(g::SET_VEHICLE_DOORS_LOCKED, &[v.0, v.1, n as u32 as u64]);
                    let depois = j.chamar(g::GET_VEHICLE_DOOR_LOCK_STATUS, &[v.0, v.1])[0] as i32;
                    self.l(format!("carro: SET_VEHICLE_DOORS_LOCKED({n}); status da tranca antes {antes}, depois {depois}"));
                }
                _ => self.l("carro: nenhum carro nosso para trancar".into()),
            },
        }
    }

    fn proximo_remoto(&mut self) {
        let Some((id, r)) = self.remotos.iter().find(|(_, r)| r.ent.is_none() && !r.falhou) else { return };
        self.trabalho = Some(Trabalho {
            dono: Dono::Remoto(*id),
            model: r.model,
            pos: Some(r.pos),
            heading_rad: r.heading_deg.to_radians(),
            fase: Fase::Carregar { desde: u64::MAX, ultimo_pedido: 0 },
        });
    }

    fn falhar(&mut self, t: &Trabalho, motivo: String) {
        let quem = match t.dono {
            Dono::Meu => "carro".to_string(),
            Dono::Remoto(id) => format!("veiculo do servidor #{id}"),
        };
        self.l(format!("carro: {quem} {}: {motivo}", nome_do_modelo(t.model)));
        if let Dono::Remoto(id) = t.dono {
            if let Some(r) = self.remotos.get_mut(&id) {
                r.falhou = true;
            }
        }
    }

    fn trabalho_tick(&mut self, j: &mut dyn Jogo, me: Entidade, agora: u64) {
        let Some(mut t) = self.trabalho.take() else { return };
        if let Dono::Remoto(id) = t.dono {
            if !self.remotos.contains_key(&id) {
                return; // saiu antes de nascer (a tarefa, se houver, fica com o jogo)
            }
        }
        match t.fase.clone() {
            Fase::Carregar { desde, ultimo_pedido } => {
                let desde = if desde == u64::MAX { agora } else { desde };
                if j.chamar(g::HAS_MODEL_LOADED, &[t.model])[0] & 1 != 0 {
                    self.l(format!("carro: modelo {} carregado", nome_do_modelo(t.model)));
                    t.fase = Fase::Criar { desde: agora };
                } else if agora > desde + CARREGAR_MS {
                    return self.falhar(&t, format!("modelo nao carregou em {} s", CARREGAR_MS / 1000));
                } else {
                    let mut ultimo = ultimo_pedido;
                    if ultimo == 0 || agora >= ultimo + 1000 {
                        if ultimo == 0 && t.dono != Dono::Meu && j.chamar(g::IS_MODEL_A_VEHICLE, &[t.model])[0] & 1 == 0 {
                            return self.falhar(&t, "nao e um veiculo para o jogo (IS_MODEL_A_VEHICLE = 0)".into());
                        }
                        j.chamar(g::REQUEST_MODEL, &[t.model]);
                        ultimo = agora;
                    }
                    t.fase = Fase::Carregar { desde, ultimo_pedido: ultimo };
                }
            }
            Fase::Criar { desde } => {
                let (pos, heading) = match t.pos {
                    Some(p) => (p, t.heading_rad),
                    None => {
                        let p = vec_de(&j.chamar(g::GET_ENTITY_COORDS, &[me.0, me.1, 1]));
                        let h = f32::from_bits(j.chamar(g::GET_ENTITY_HEADING, &[me.0, me.1])[0] as u32);
                        if !p.iter().all(|v| v.is_finite()) || !h.is_finite() {
                            self.trabalho = Some(t);
                            return;
                        }
                        // frente lida da memória; senão pelo rumo (0 = +y, anti-horário como no GTA V)
                        let f = j.frente().unwrap_or([-h.sin(), h.cos()]);
                        ([p[0] + f[0] * DISTANCIA_FRENTE, p[1] + f[1] * DISTANCIA_FRENTE, p[2]], h)
                    }
                };
                match j.criar(t.model, pos, heading) {
                    Criacao::Pedido(task) => {
                        self.l(format!("carro: o jogo aceitou o pedido (tarefa {task:#x}) em {:.1} {:.1} {:.1}", pos[0], pos[1], pos[2]));
                        t.fase = Fase::Esperar { task, pos, desde: agora, ultimo: 0 };
                    }
                    Criacao::SemToken => {
                        if agora > desde + SEM_TOKEN_MS {
                            return self.falhar(&t, format!("nenhum script deixou criar veiculo em {} s", SEM_TOKEN_MS / 1000));
                        }
                    }
                    Criacao::Recusado(m) => return self.falhar(&t, format!("recusado: {m}")),
                }
            }
            Fase::Esperar { task, pos, desde, ultimo } => {
                if agora < ultimo + 250 {
                    self.trabalho = Some(t);
                    return;
                }
                t.fase = Fase::Esperar { task, pos, desde, ultimo: agora };
                let mut achado = None;
                if let Some((status, erro, e)) = j.tarefa(task) {
                    if status == g::TASK_DONE && erro != 0 {
                        return self.falhar(&t, format!("o jogo recusou (erro {erro:#x} na tarefa)"));
                    }
                    if status == g::TASK_DONE && existe(j, e) && modelo_de(j, e) == t.model {
                        achado = Some((e, "tarefa"));
                    }
                }
                if achado.is_none() {
                    let (c0, c1) = (f32b(pos[0]) | (f32b(pos[1]) << 32), f32b(pos[2]));
                    let r = j.chamar(g::GET_CLOSEST_VEHICLE, &[c0, c1, f32b(8.0), t.model, 0]);
                    let e = (r[0], r[1]);
                    let ja = self.meu.is_some_and(|(m, _)| m == e) || self.remotos.values().any(|r| r.ent == Some(e));
                    if !ja && existe(j, e) && modelo_de(j, e) == t.model {
                        achado = Some((e, "GET_CLOSEST_VEHICLE"));
                    }
                }
                match achado {
                    Some((e, como)) => {
                        let veiculo = j.chamar(g::IS_ENTITY_A_VEHICLE, &[e.0, e.1])[0] & 1;
                        self.l(format!(
                            "carro: novo veiculo {:#x}:{:#x} no mundo ({como}, {:.1} s, IS_ENTITY_A_VEHICLE = {veiculo})",
                            e.0,
                            e.1,
                            (agora - desde) as f32 / 1000.0
                        ));
                        self.mostrar.push((e, 20));
                        match t.dono {
                            Dono::Meu => {
                                self.meu = Some((e, t.model));
                                self.sentar = Some((e, agora + 100, 0));
                                if let Some(n) = self.cfg.trancar {
                                    self.fila.push(Pedido::Trancar(n));
                                }
                            }
                            Dono::Remoto(id) => {
                                if let Some(r) = self.remotos.get_mut(&id) {
                                    r.ent = Some(e);
                                }
                            }
                        }
                        return;
                    }
                    None if agora > desde + ESPERA_MS => {
                        return self.falhar(&t, format!("o carro nao apareceu em {} s", ESPERA_MS / 1000));
                    }
                    None => {}
                }
            }
        }
        self.trabalho = Some(t);
    }

    /// Veículos do servidor: move quando o servidor muda a posição (> 0,3 m ou > 3 graus).
    fn segurar_remotos(&mut self, j: &mut dyn Jogo) {
        for r in self.remotos.values_mut() {
            let Some(e) = r.ent else { continue };
            let mudou = match r.posto {
                None => true,
                Some((p, h)) => {
                    let d = ((p[0] - r.pos[0]).powi(2) + (p[1] - r.pos[1]).powi(2) + (p[2] - r.pos[2]).powi(2)).sqrt();
                    d > 0.3 || (h - r.heading_deg).abs() > 3.0
                }
            };
            if !mudou {
                continue;
            }
            let (c0, c1) = (f32b(r.pos[0]) | (f32b(r.pos[1]) << 32), f32b(r.pos[2]));
            j.chamar(
                g::SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED,
                &[e.0, e.1, c0, c1, f32b(r.heading_deg.to_radians()), 1, 1, f32b(-1.0)],
            );
            r.posto = Some((r.pos, r.heading_deg));
        }
    }

    pub fn resumo(&self) -> String {
        format!(
            "meu carro {}, {} veiculo(s) do servidor ({} no jogo)",
            self.meu.map_or("nenhum".to_string(), |(e, m)| format!("{} {:#x}:{:#x}", nome_do_modelo(m), e.0, e.1)),
            self.remotos.len(),
            self.remotos.values().filter(|r| r.ent.is_some()).count()
        )
    }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use crate::mem::Mem;
    use crate::win::SelfMem;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    const INTERVALO_MS: u64 = 50;
    static LIGADO: AtomicBool = AtomicBool::new(false);
    static ULTIMO_MS: AtomicU64 = AtomicU64::new(0);
    static ESTADO: Mutex<Option<(Carros, Instant)>> = Mutex::new(None);

    struct Real {
        base: u64,
        thread: u64,
    }

    impl Jogo for Real {
        fn chamar(&mut self, n: Nat, cel: &[u64]) -> [u64; 4] {
            // SAFETY: handler conferido em `iniciar`; células lidas do handler no arquivo; thread de script.
            unsafe { hook::call_native(self.base, n.0, cel) }
        }
        fn criar(&mut self, model: u64, pos: [f32; 3], heading_rad: f32) -> Criacao {
            // SAFETY: dentro do gancho do interpretador, build conferido.
            match unsafe { crate::spawn::create_vehicle(self.base, self.thread, model, pos, heading_rad) } {
                crate::spawn::Outcome::Queued { task, .. } => Criacao::Pedido(task),
                crate::spawn::Outcome::NoToken => Criacao::SemToken,
                crate::spawn::Outcome::Refused(m) => Criacao::Recusado(m.to_string()),
            }
        }
        fn tarefa(&mut self, task: u64) -> Option<(u8, u64, Entidade)> {
            if task < 0x10000 {
                return None;
            }
            let m = SelfMem;
            Some((m.u8(task + g::TASK_STATUS)?, m.u64(task + g::TASK_ERROR)?, (m.u64(task + g::TASK_RESULT)?, m.u64(task + g::TASK_RESULT + 8)?)))
        }
        fn apagar(&mut self, e: Entidade) {
            #[repr(C, align(16))]
            struct Ref([u64; 2]);
            let mut r = Ref([e.0, e.1]);
            // SAFETY: DELETE_VEHICLE lê um ponteiro para 16 bytes e grava zeros neles; `r` vive até o fim.
            unsafe { hook::call_native(self.base, g::DELETE_VEHICLE.0, &[r.0.as_mut_ptr() as u64]) };
        }
        fn frente(&mut self) -> Option<[f32; 2]> {
            let ped = crate::game::local_ped(&SelfMem, self.base)?;
            let d = crate::game::read_heading_deg(&SelfMem, self.base, &ped)?.to_radians();
            Some([d.cos(), d.sin()])
        }
    }

    /// Confere as natives e o pino na imagem viva. (pronto, linhas de log)
    pub fn iniciar(cfg: &Config, mem: &dyn Mem, base: u64) -> (bool, Vec<String>) {
        LIGADO.store(false, Ordering::Release);
        let mut linhas = vec![format!("carro: {} (experimental, nunca rodou no jogo)", cfg.descrever())];
        if let Some((nome, n)) = g::TODAS.iter().find(|(_, n)| !crate::cru::conferir_hash(mem, base, n.0, n.1)) {
            linhas.push(format!("carro: PARADO: o codigo em {:#010x} nao tem o hash de {nome}", n.0));
            return (false, linhas);
        }
        if !crate::spawn::pin_helper_matches(base) {
            linhas.push("carro: PARADO: o pino das tarefas (0x0381A110) nao tem os bytes medidos".into());
            return (false, linhas);
        }
        linhas.push(format!("carro: {} natives conferidas; {} seguradores de tarefa livres", g::TODAS.len(), crate::spawn::holders_left()));
        match ESTADO.lock() {
            Ok(mut e) => *e = Some((Carros::novo(cfg.clone()), Instant::now())),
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
                Some((c, _)) => c.pedir(p),
                None => "carros parado".into(),
            },
            Err(_) => "trava".into(),
        }
    }

    pub fn servidor(lista: &[VeiculoServidor]) {
        if let Ok(mut e) = ESTADO.lock() {
            if let Some((c, _)) = e.as_mut() {
                c.servidor(lista);
            }
        }
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|(c, _)| std::mem::take(&mut c.log))).unwrap_or_default()
    }

    pub fn script_tick(base: u64, thread: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some((c, inicio)) = g.as_mut() else { return };
        let agora = inicio.elapsed().as_millis() as u64 + INTERVALO_MS;
        let ultimo = ULTIMO_MS.load(Ordering::Relaxed);
        if agora < ultimo + INTERVALO_MS {
            return;
        }
        ULTIMO_MS.store(agora, Ordering::Relaxed);
        c.tick(&mut Real { base, thread }, agora);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_igual_ao_do_jogo() {
        // valores que a VISE conferiu no jogo (scripts/lib/vise_helpers.luau KNOWN_MODEL_HASHES)
        for (n, h) in [
            ("banshee", 0x4892_BE1F_9E76_DE37u64),
            ("cheetah2", 0xA7F6_AF9F_0637_077C),
            ("rhino", 0x833F_7939_ECB6_A4E3),
            ("akane", 0x81C1_7FD1_616D_25F4),
            ("airgator", 0x1088_0FEC_5B24_5C35),
            ("hydra", 0xE056_CAF6_ED88_3052),
            ("sandking_4dr", 0x5414_B212_485D_F7C9),
            ("trailergooseneck", 0x524E_E43F_2896_3650),
            ("player_zero", 0xC2EF_4E30_28B7_EF11),
            ("a_c_alligator_01", 0xE164_99EB_1B7A_6734),
        ] {
            assert_eq!(model_hash(n), h, "{n}");
        }
        assert_eq!(model_hash("BANSHEE"), model_hash("banshee"));
        assert_eq!(model_hash("a\\b"), model_hash("a/b"));
        // hashes que nós achamos como constantes no exe (u64)
        assert_eq!(model_hash("stanierg2"), 0xBF0A_70C5_2349_C98F);
        assert_eq!(model_hash("ambulance"), 0x3B06_70BE_A710_2573);
    }

    #[test]
    fn modelo_do_console() {
        assert_eq!(modelo("akane"), Some(0x81C1_7FD1_616D_25F4));
        assert_eq!(modelo("0x81C17FD1616D25F4"), Some(0x81C1_7FD1_616D_25F4));
        assert_eq!(modelo("0x0"), None);
        assert_eq!(modelo(""), None);
        assert_eq!(modelo("a b"), None);
        assert_eq!(nome_do_modelo(model_hash("stanierg2")), "stanierg2");
        assert_eq!(nome_do_modelo(1), "0x0000000000000001");
        assert!(MODELOS.iter().all(|(n, _, _)| modelo(n).is_some()));
    }

    #[test]
    fn celulas_da_vise() {
        let c = celulas_criar(0x11, [1.0, 2.0, 3.0], 0.5, 4321);
        assert_eq!(c[0], 0x11);
        assert_eq!(c[3], 0xFFFF_FFFF_0000_0000);
        assert_eq!(c[4], 1.0f32.to_bits() as u64 | (2.0f32.to_bits() as u64) << 32);
        assert_eq!(c[5], 3.0f32.to_bits() as u64);
        assert_eq!(c[6], 0.5f32.to_bits() as u64);
        assert_eq!(c[7], 0x10100);
        assert_eq!(c[10] >> 32, (-1.0f32).to_bits() as u64);
        assert_eq!(&c[11..13], &[0, 0]);
        assert_eq!(c[13], 4321);
    }

    #[test]
    fn ini() {
        let mut c = Config::default();
        assert!(c.set("carros", "1") && c.ligado);
        assert!(c.set("carros_remotos", "1") && c.remotos);
        assert!(c.set("carro_trancar", "2") && c.trancar == Some(2));
        assert!(c.set("carro_trancar", "") && c.trancar.is_none());
        assert!(!c.set("outra", "1"));
    }

    const ME: Entidade = (0xAAAA, 0x1);
    const CARRO: Entidade = (0xCCCC, 0x2);

    #[derive(Default)]
    struct Falso {
        carregado: bool,
        token: bool,
        criado: bool,
        dentro: bool,
        existe: bool,
        apagou: u32,
        chamadas: Vec<u32>,
        model: u64,
        pos_criada: Option<[f32; 3]>,
    }
    impl Jogo for Falso {
        fn chamar(&mut self, n: Nat, cel: &[u64]) -> [u64; 4] {
            self.chamadas.push(n.0);
            match n {
                g::PLAYER_PED_ID => [ME.0, ME.1, 0, 0],
                g::IS_MODEL_A_VEHICLE => [1, 0, 0, 0],
                g::HAS_MODEL_LOADED => [self.carregado as u64, 0, 0, 0],
                g::GET_ENTITY_COORDS => [10.0f32.to_bits() as u64 | (20.0f32.to_bits() as u64) << 32, 5.0f32.to_bits() as u64, 0, 0],
                g::GET_ENTITY_HEADING => [0, 0, 0, 0],
                g::DOES_ENTITY_EXIST => [((cel[0], cel[1]) == CARRO && self.existe) as u64, 0, 0, 0],
                g::GET_ENTITY_MODEL => [if (cel[0], cel[1]) == CARRO { self.model } else { 0 }, 0, 0, 0],
                g::GET_VEHICLE_PED_IS_USING => if self.dentro { [CARRO.0, CARRO.1, 0, 0] } else { [0; 4] },
                g::SET_PED_INTO_VEHICLE => {
                    assert_eq!(&cel[..4], &[ME.0, ME.1, CARRO.0, CARRO.1]);
                    assert_eq!(cel[4], (-1i32) as u32 as u64);
                    self.dentro = true;
                    [0; 4]
                }
                g::GET_DRIVER_SEAT_INDEX => [(-1i64) as u64, 0, 0, 0],
                g::GET_SEAT_PED_IS_USING => [(-1i64) as u64, 0, 0, 0],
                g::WARP_PED_OUT_OF_VEHICLE => {
                    self.dentro = false;
                    [0; 4]
                }
                _ => [0; 4],
            }
        }
        fn criar(&mut self, model: u64, pos: [f32; 3], _h: f32) -> Criacao {
            if !self.token {
                return Criacao::SemToken;
            }
            self.model = model;
            self.criado = true;
            self.existe = true;
            self.pos_criada = Some(pos);
            Criacao::Pedido(0x5000)
        }
        fn tarefa(&mut self, _t: u64) -> Option<(u8, u64, Entidade)> {
            Some(if self.criado { (5, 0, CARRO) } else { (1, 0, (0, 0)) })
        }
        fn apagar(&mut self, e: Entidade) {
            assert_eq!(e, CARRO);
            self.apagou += 1;
            if !self.dentro {
                self.existe = false;
            }
        }
        fn frente(&mut self) -> Option<[f32; 2]> {
            Some([1.0, 0.0])
        }
    }

    fn rodar(c: &mut Carros, j: &mut Falso, de: u64, ate: u64) {
        let mut t = de;
        while t <= ate {
            c.tick(j, t);
            t += 50;
        }
    }

    #[test]
    fn cria_poe_dentro_e_apaga() {
        let mut c = Carros::novo(Config { ligado: true, remotos: false, trancar: None });
        let mut j = Falso::default();
        assert!(c.pedir(Pedido::Criar { model: model_hash("akane") }).starts_with("pedido"));
        rodar(&mut c, &mut j, 0, 1000);
        assert!(!j.criado, "sem modelo carregado nada é criado");
        assert!(j.chamadas.contains(&g::REQUEST_MODEL.0));
        j.carregado = true;
        rodar(&mut c, &mut j, 1050, 2000);
        assert!(!j.criado, "sem token espera");
        j.token = true;
        rodar(&mut c, &mut j, 2050, 5000);
        assert!(j.criado);
        assert_eq!(j.pos_criada, Some([15.0, 20.0, 5.0]), "5 m na frente (frente lida da memória)");
        assert!(j.dentro, "jogador no carro; log: {:?}", c.log);
        assert!(c.log.iter().any(|l| l.contains("DENTRO do carro")));
        assert!(c.local.is_some_and(|(e, s, _)| e == CARRO && s == -1));
        c.pedir(Pedido::Apagar);
        rodar(&mut c, &mut j, 5050, 8000);
        assert_eq!(j.apagou, 1);
        assert!(!j.dentro && !j.existe);
        assert!(c.log.iter().any(|l| l.contains("sumiu")), "{:?}", c.log);
        assert!(c.resumo().contains("nenhum"));
    }

    #[test]
    fn sem_carro_nada_a_apagar_e_desligado_nao_pede() {
        let mut c = Carros::novo(Config::default());
        assert!(c.pedir(Pedido::Apagar).contains("carros = 0"));
        let mut c = Carros::novo(Config { ligado: true, ..Default::default() });
        let mut j = Falso::default();
        c.pedir(Pedido::Apagar);
        rodar(&mut c, &mut j, 0, 200);
        assert_eq!(j.apagou, 0);
        assert!(c.log.iter().any(|l| l.contains("nenhum carro criado")));
    }

    #[test]
    fn desiste_sem_token() {
        let mut c = Carros::novo(Config { ligado: true, ..Default::default() });
        let mut j = Falso { carregado: true, ..Default::default() };
        c.pedir(Pedido::Criar { model: 7 });
        rodar(&mut c, &mut j, 0, 20_000);
        assert!(c.log.iter().any(|l| l.contains("nenhum script deixou")), "{:?}", c.log);
        assert!(c.trabalho.is_none());
    }

    #[test]
    fn veiculo_do_servidor_nasce_e_some() {
        let mut c = Carros::novo(Config { ligado: false, remotos: true, trancar: None });
        let mut j = Falso { carregado: true, token: true, ..Default::default() };
        let v = VeiculoServidor { id: 1001, modelo: "akane".into(), pos: [1.0, 2.0, 3.0], heading_deg: 90.0 };
        c.servidor(std::slice::from_ref(&v));
        rodar(&mut c, &mut j, 0, 2000);
        assert_eq!(j.pos_criada, Some([1.0, 2.0, 3.0]));
        assert!(c.remotos[&1001].ent == Some(CARRO));
        assert!(!j.dentro, "veículo do servidor não puxa o jogador");
        let antes = j.chamadas.iter().filter(|r| **r == g::SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED.0).count();
        assert_eq!(antes, 1, "posto uma vez");
        c.servidor(&[VeiculoServidor { pos: [5.0, 2.0, 3.0], ..v.clone() }]);
        rodar(&mut c, &mut j, 2050, 2200);
        let depois = j.chamadas.iter().filter(|r| **r == g::SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED.0).count();
        assert_eq!(depois, 2, "moveu quando o servidor moveu");
        c.servidor(&[]);
        rodar(&mut c, &mut j, 2250, 2400);
        assert_eq!(j.apagou, 1);
        assert!(c.remotos.is_empty());
    }
}
