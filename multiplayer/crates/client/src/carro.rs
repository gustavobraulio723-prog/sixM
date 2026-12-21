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

use crate::estado::{self, Amostra, EstadoCarro, Ext, Suave};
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
    if let Some((n, _, _)) = MODELOS.iter().find(|(n, _, _)| model_hash(n) == h) {
        return n.to_string();
    }
    if let Some(n) = GTA6_MODELOS.iter().find(|n| model_hash(n) == h) {
        return n.to_string();
    }
    format!("{h:#018x}")
}

/// v189: carro do GTA VI usado quando o nome do FiveM (GTA V ou carro "addon" de servidor) não tem parecido: o kamacho,
/// o carro do servidor que apareceu no jogo (v175c, docs/BASES-FIVEM.md "Medido no jogo").
pub const PADRAO_GTA5: &str = "kamacho";

// v189: os 327 modelos do GTA VI (`GTA6_MODELOS`) e a tabela GTA V -> GTA VI (`GTA5_PARA_GTA6`), gerados da pesquisa
// (Kerosene MIT; escolhas nossas por classe). Ver o cabeçalho do arquivo.
include!("carros_gta6.rs");

/// v189: o nome existe no GTA VI (lista dos 327 tirada dos arquivos do jogo).
pub fn existe_no_gta6(nome: &str) -> bool {
    GTA6_MODELOS.binary_search(&nome).is_ok()
}

/// v189: nome do GTA V -> modelo do GTA VI (None = não é um nome do GTA V da tabela).
pub fn do_gta5(nome: &str) -> Option<&'static str> {
    GTA5_PARA_GTA6.binary_search_by(|(g5, _)| (*g5).cmp(nome)).ok().map(|i| GTA5_PARA_GTA6[i].1)
}

/// v189: carros "addon" de servidor (nomes inventados: x5custom, cybrtrk, nectarpuro32t...): classe por pedaço do nome.
/// Ordem importa: os mais específicos primeiro. None = sem pista (fica o kamacho).
fn classe_por_palavra(n: &str) -> Option<&'static str> {
    let tem = |k: &[&str]| k.iter().any(|x| n.contains(x));
    Some(if tem(&["heli", "maverick", "buzzard"]) {
        "maverick"
    } else if tem(&["jet", "plane", "aviao"]) && !tem(&["jetski"]) {
        "shamal"
    } else if tem(&["boat", "barco", "lancha", "jetski", "yacht"]) {
        "squalo"
    } else if tem(&["bike", "moto", "hayabusa", "ducati", "kawasaki", "yamaha", "harley", "ninja", "cb500", "xj6", "biz", "titan160", "r1250"]) {
        "sfb1000"
    } else if tem(&["truck", "trk", "pickup", "picape", "hilux", "raptor", "f150", "ranger", "amarok", "ram", "x5", "x6", "x7", "xls", "suv",
        "g63", "gwagon", "urus", "cayenne", "range", "rover", "jeep", "tahoe", "escalade", "4x4", "offroad"])
    {
        "kamacho"
    } else if tem(&["gtr", "lambo", "ferrari", "porsche", "911", "mclaren", "senna", "bugatti", "huracan", "aventador", "supra", "skyline",
        "evo", "rs6", "rs7", "r8", "m3", "m4", "m5", "amg", "corvette", "mustang", "camaro", "sport", "super", "drift", "race"])
    {
        "sultan"
    } else if tem(&["sedan", "civic", "corolla", "jetta", "golf", "classe", "police", "pol", "taxi"]) {
        "stanierg2"
    } else {
        return None;
    })
}

/// v189: hash do GTA V (joaat) -> nome, de tudo que os scripts deste cliente passaram por GetHashKey (`lembrar_nome`).
/// Servidor do FiveM costuma criar o carro com `CreateVehicle(joaat(nome), ...)`: chega aqui só o número.
static NOMES_JOAAT: std::sync::Mutex<Option<std::collections::HashMap<u32, String>>> = std::sync::Mutex::new(None);
const MAX_NOMES_JOAAT: usize = 4096;

/// v189: guarda o nome de um GetHashKey (só nomes com cara de modelo: letras, números, `_`, `+`, `-`; até 64).
pub fn lembrar_nome(nome: &str) {
    let n = nome.trim();
    if n.is_empty() || n.len() > 64 || !n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'+' || b == b'-') {
        return;
    }
    if let Ok(mut g) = NOMES_JOAAT.lock() {
        let m = g.get_or_insert_with(Default::default);
        if m.len() < MAX_NOMES_JOAAT {
            m.entry(crate::cru::joaat(n)).or_insert_with(|| n.to_ascii_lowercase());
        }
    }
}

/// v189: o nome de um hash joaat: os que os scripts passaram por GetHashKey, a tabela do GTA V e os nomes do GTA VI.
pub fn nome_por_joaat(h: u32) -> Option<String> {
    if let Some(n) = NOMES_JOAAT.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&h).cloned())) {
        return Some(n);
    }
    GTA5_PARA_GTA6
        .iter()
        .map(|(n, _)| *n)
        .chain(GTA6_MODELOS.iter().copied())
        .chain(MODELOS.iter().map(|(n, _, _)| *n))
        .find(|n| crate::cru::joaat(n) == h)
        .map(str::to_string)
}

/// v189: modelo que veio de um script do FiveM (nome do GTA V, carro addon, ou o hash joaat em decimal, com ou sem
/// sinal) -> nomes do GTA VI para tentar, em ordem (o primeiro que o jogo aceitar com IS_MODEL_A_VEHICLE fica).
/// Sempre termina no kamacho. Nome do GTA VI (os 327 de `GTA6_MODELOS`) fica sozinho; nome do GTA V vai para o da tabela
/// `GTA5_PARA_GTA6`; nome desconhecido é tentado como está (pode ser carro novo), depois a classe pelo nome, depois o kamacho.
pub fn candidatos(modelo: &str) -> Vec<String> {
    let bruto = modelo.trim();
    let nome = match bruto.parse::<i64>() {
        Ok(h) => match nome_por_joaat((h as u64 & 0xFFFF_FFFF) as u32) {
            Some(n) => n,
            None => return vec![PADRAO_GTA5.to_string()],
        },
        Err(_) => bruto.to_ascii_lowercase(),
    };
    if existe_no_gta6(&nome) {
        return vec![nome];
    }
    let mut v: Vec<String> = Vec::new();
    let mut por = |s: &str| {
        if !v.iter().any(|x| x == s) {
            v.push(s.to_string());
        }
    };
    if let Some(vi) = do_gta5(&nome) {
        por(vi);
    } else {
        if modelo_valido(&nome) {
            por(&nome);
        }
        let so_letras: String = nome.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        if let Some(vi) = classe_por_palavra(&so_letras) {
            por(vi);
        }
    }
    por(PADRAO_GTA5);
    v
}

/// v189: o nome como veio (hash joaat em decimal -> nome, se conhecido), sem trocar por carro do GTA VI.
pub fn nome_cru(modelo: &str) -> String {
    let m = modelo.trim();
    match m.parse::<i64>() {
        Ok(h) => nome_por_joaat((h as u64 & 0xFFFF_FFFF) as u32).unwrap_or_else(|| m.to_string()),
        Err(_) => m.to_string(),
    }
}

/// Nome que `modelo` aceita (letras/números/`_`/`/`, até 64).
fn modelo_valido(n: &str) -> bool {
    !n.is_empty() && n.len() <= 64 && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'/')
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

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// `carros = 0|1`: comandos `carro`/`apagarcarro`/`trancarcarro` e leitura do carro do jogador.
    pub ligado: bool,
    /// `carros_remotos = 0|1`: criar no jogo os veículos que o servidor manda no snapshot.
    pub remotos: bool,
    /// `carro_trancar = n`: SET_VEHICLE_DOORS_LOCKED(carro, n) logo depois de criar. Vazio = não chama.
    /// O significado dos valores NÃO foi medido (no GTA V: 1 aberto, 2 trancado).
    pub trancar: Option<i32>,
    /// `carros_jogadores = 0|1`: manda em que carro/assento o jogador está (com a pose do carro) e
    /// desenha os outros jogadores dentro dos carros deles (cria o carro, põe o boneco no assento,
    /// move o carro suave).
    pub jogadores: bool,
    /// `corpo = 0|1`: lê pulo/queda/ragdoll/mira do jogador local e manda.
    pub corpo: bool,
    /// `boneco_pulo = 0|1`: quando um jogador remoto pula, TASK_JUMP no boneco dele.
    pub pulo: bool,
    /// `carro_rot = 0|1` (padrão 1): SET_ENTITY_ROTATION nos carros dos jogadores (inclinação).
    pub rot: bool,
    /// `carro_vel = 0|1` (padrão 1): SET_ENTITY_VELOCITY nos carros dos jogadores (rodas girando).
    pub vel: bool,
    /// `carro_atraso = ms` (padrão 150): quanto atrás da última amostra o carro remoto é desenhado.
    pub atraso_ms: u32,
    /// v140 `carro_pendentes = 1|0|ver` (padrão 1): guarda da tabela de veículos pendentes do jogo (o 101º trava
    /// o jogo 30 s e fecha): não cria com 60+ na tabela; tira os nossos 3 s depois de aparecer e antes de apagar.
    /// `ver` = só olha e escreve no log (nunca chama o remove). Fontes em `game::carro::PENDENTES_*`.
    pub pendentes: u8,
    /// v140 `carro_sem_chave = 1|0` (padrão 1): carro criado por nós sem "Clone Key" (0, 1 s e 4 s depois de nascer).
    pub sem_chave: bool,
    /// v140 `carro_sem_rastreador = 1|0` (padrão 1): tira o rastreador dos carros que criamos.
    pub sem_rastreador: bool,
    /// v140 `carro_procurar_perto = 1|0` (padrão 1): GET_CLOSEST_VEHICLE como plano B para achar o carro criado,
    /// só 10 s depois do personagem existir (Kerosene viu essa native derrubar o jogo logo depois do load).
    pub perto: bool,
    /// v140 `carro_estado = 1|0` (padrão 1, só com `carros_jogadores = 1`): manda portas/pneus/janelas/saúde/preset
    /// do carro que dirigimos e aplica nas cópias dos carros dos outros.
    pub estado: bool,
    /// v157 `carro_fila = 1|0` (padrão 1): cria pela fila de veículos do jogo (0x04ABE250, sem tarefa de script, como o
    /// `VISE::_CREATE_VEHICLE`) e acha o carro por GET_CLOSEST_VEHICLE. 0 = só o caminho antigo (token + tarefa).
    pub fila: bool,
    /// v157 `carro_sentar_servidor = 1|0` (padrão 1): depois de mandar `/car` no chat, o primeiro veículo do servidor que
    /// aparecer a até 12 m do jogador (em 20 s) recebe o jogador no banco do motorista.
    pub sentar_servidor: bool,
    /// v189 `carros_gta5 = 1|0` (padrão 0, chave do dono do servidor): nome de carro do GTA V/addon -> carro parecido do
    /// GTA VI (`candidatos`, último recurso o kamacho). 0 = o nome vai ao jogo como veio (como antes da v189).
    pub gta5: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            ligado: false,
            remotos: false,
            trancar: None,
            jogadores: false,
            corpo: false,
            pulo: false,
            rot: true,
            vel: true,
            atraso_ms: 150,
            pendentes: 1,
            sem_chave: true,
            sem_rastreador: true,
            perto: true,
            estado: true,
            fila: true,
            sentar_servidor: true,
            gta5: false,
        }
    }
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        match k {
            "carros" => self.ligado = v.trim() == "1",
            "carros_remotos" => self.remotos = v.trim() == "1",
            "carro_trancar" => self.trancar = v.trim().parse().ok(),
            "carros_jogadores" => self.jogadores = v.trim() == "1",
            "corpo" => self.corpo = v.trim() == "1",
            "boneco_pulo" => self.pulo = v.trim() == "1",
            "carro_rot" => self.rot = v.trim() != "0",
            "carro_vel" => self.vel = v.trim() != "0",
            "carro_atraso" => self.atraso_ms = v.trim().parse::<u32>().map_or(150, |n| n.clamp(0, 1000)),
            "carro_pendentes" => {
                self.pendentes = match v.trim() {
                    "0" => 0,
                    "ver" | "2" => 2,
                    _ => 1,
                }
            }
            "carro_sem_chave" => self.sem_chave = v.trim() != "0",
            "carro_sem_rastreador" => self.sem_rastreador = v.trim() != "0",
            "carro_procurar_perto" => self.perto = v.trim() != "0",
            "carro_estado" => self.estado = v.trim() != "0",
            "carro_fila" => self.fila = v.trim() != "0",
            "carro_sentar_servidor" => self.sentar_servidor = v.trim() != "0",
            "carros_gta5" => self.gta5 = v.trim() == "1",
            _ => return false,
        }
        true
    }
    pub fn descrever(&self) -> String {
        format!(
            "carros={} carros_remotos={} carro_trancar={} carros_jogadores={} corpo={} boneco_pulo={} carro_rot={} carro_vel={} carro_atraso={} carro_pendentes={} carro_sem_chave={} carro_sem_rastreador={} carro_procurar_perto={} carro_estado={} carro_fila={} carro_sentar_servidor={} carros_gta5={}",
            self.ligado as u8,
            self.remotos as u8,
            self.trancar.map_or("-".into(), |n| n.to_string()),
            self.jogadores as u8,
            self.corpo as u8,
            self.pulo as u8,
            self.rot as u8,
            self.vel as u8,
            self.atraso_ms,
            ["0", "1", "ver"][self.pendentes.min(2) as usize],
            self.sem_chave as u8,
            self.sem_rastreador as u8,
            self.perto as u8,
            self.estado as u8,
            self.fila as u8,
            self.sentar_servidor as u8,
            self.gta5 as u8
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Criar { model: u64 },
    Apagar,
    Trancar(i32),
    /// v189: `CreateVehicle` do FiveM no cliente: modelos em ordem (o primeiro que o jogo aceitar), no ponto pedido,
    /// SEM pôr o jogador dentro (isso é o `TaskWarpPedIntoVehicle`/`SetPedIntoVehicle`, `pedir_sentar`).
    CriarEm { modelos: Vec<u64>, pos: [f32; 3], heading_rad: f32 },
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
    /// v157: a fila do jogo (0x04ABE250) tomou o pedido (status 5); não há tarefa: o carro é achado por
    /// GET_CLOSEST_VEHICLE perto do ponto pedido.
    Fila { id: u32 },
    /// v157: a fila não tomou agora (status e motivo para o log): tentar de novo daqui a pouco.
    Tentar(String),
}

/// v157: o pedido de 0xC0 bytes da fila de veículos (0x04ABE250), com os valores do `fill_request` da VISE
/// (MIT, core/src/vehicle_create.cpp; visto no jogo 1.0.2.1 por eles): modelo +0x00, região -1 em +0x1C,
/// posição em +0x20 (w = 0), rumo (radianos) em +0x30, bytes +0x3A = 1 e +0x45 = 1, raio de colocação 3 m em
/// +0x54, capacidade de peças 9 em +0x60, origem -1 em +0xB4. O ponteiro das peças (+0x68 -> +0x70, dentro do
/// próprio pedido) só dá para pôr com o endereço final: fica 0 aqui (com 0 peças em +0x64 o submit não o lê, [file]).
pub fn pedido_fila(model: u64, pos: [f32; 3], heading_rad: f32) -> [u8; g::FILA_PEDIDO_TAM] {
    let mut p = [0u8; g::FILA_PEDIDO_TAM];
    let mut put = |off: usize, b: &[u8]| p[off..off + b.len()].copy_from_slice(b);
    put(0x00, &model.to_le_bytes());
    put(0x1C, &(-1i32).to_le_bytes());
    put(0x20, &pos[0].to_le_bytes());
    put(0x24, &pos[1].to_le_bytes());
    put(0x28, &pos[2].to_le_bytes());
    put(0x30, &heading_rad.to_le_bytes());
    put(0x3A, &[1]);
    put(0x45, &[1]);
    put(0x54, &3.0f32.to_le_bytes());
    put(0x60, &9u32.to_le_bytes());
    put(0xB4, &(-1i32).to_le_bytes());
    p
}

/// v157: o texto do chat é o comando `/car` (com ou sem modelo)?
pub fn e_comando_car(texto: &str) -> bool {
    let t = texto.trim_start();
    match t.get(..4) {
        Some(c) if c.eq_ignore_ascii_case("/car") => {
            let resto = &t[4..];
            resto.is_empty() || resto.starts_with(char::is_whitespace)
        }
        _ => false,
    }
}

/// v157: quanto tempo depois de mandar `/car` o carro do servidor que aparecer perto recebe o jogador.
pub const SENTAR_SERVIDOR_MS: u64 = 20_000;
pub const SENTAR_SERVIDOR_DIST: f32 = 12.0;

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
    /// Linha de log: quantos programas de script têm o tipo "veículo", estado do TLS.
    fn diagnostico(&mut self) -> String {
        String::new()
    }
    /// (id do jogador, ped do boneco) de cada boneco que existe agora (puppet.rs).
    fn bonecos(&mut self) -> Vec<(u16, Entidade)>;
    /// Diz ao puppet.rs que o boneco deste jogador está num carro (não mover o ped).
    fn boneco_no_carro(&mut self, id: u16, sim: bool);
    /// v140: (capacidade, contagem) da tabela de veículos pendentes do jogo; None = não deu para ler.
    fn pendentes(&mut self) -> Option<(u32, u32)> {
        None
    }
    /// v140: tira `e` da tabela de pendentes se estiver lá (`so_ver` = nunca chama o remove).
    fn tirar_pendente(&mut self, _e: Entidade, _so_ver: bool) -> Tirar {
        Tirar::NaoLido
    }
    /// v140: preset do carro (componente de aparência +0x2E4); None = não deu para ler.
    fn preset(&mut self, _e: Entidade) -> Option<u32> {
        None
    }
}

/// O que aconteceu ao tirar um carro da tabela de pendentes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tirar {
    /// Sem tabela, sem objeto ou sem o remove conferido.
    NaoLido,
    /// Não estava na tabela (o jogo já terminou o carro): nada feito.
    NaoListado,
    /// Estava (id); `carro_pendentes = ver`: deixado lá.
    Visto(u32),
    /// Estava (id) e chamamos o remove do jogo; `ainda` = continua lá depois; `restam` = contagem depois.
    Tirado { id: u32, ainda: bool, restam: u32 },
}

/// Quando repetir o "sem chave" depois de nascer (ms): Kerosene `src/nokey.cpp:16-17,31` (0 s, 1 s e 4 s).
const DESTRAVAR_MS: [u64; 3] = [0, 1000, 4000];
/// GET_CLOSEST_VEHICLE só depois disto com o personagem existindo (Kerosene `research/visuals/NOTES.md:33-36`:
/// crash 0xC0000005 logo depois do load; eles passaram a esperar 10 s).
pub const PERTO_DEPOIS_DO_LOAD_MS: u64 = 10_000;
/// Estado do carro: ler/aplicar no máximo a cada tanto.
const ESTADO_MS: u64 = 500;

/// Portas/pneus/janelas/saúde de um carro, pelas natives de leitura (bit = índice 0..5). Preset à parte.
fn ler_estado(j: &mut dyn Jogo, v: Entidade) -> EstadoCarro {
    let mut s = EstadoCarro::default();
    for i in 0..6u64 {
        let bit = 1u8 << i;
        let b = |j: &mut dyn Jogo, n: Nat, cel: &[u64]| j.chamar(n, cel)[0] & 0xFF != 0;
        if b(j, g::IS_VEHICLE_DOOR_FULLY_OPEN, &[v.0, v.1, i]) {
            s.portas_abertas |= bit;
        }
        if b(j, g::IS_VEHICLE_DOOR_BROKEN, &[v.0, v.1, i]) {
            s.portas_quebradas |= bit;
        }
        if b(j, g::IS_VEHICLE_TYRE_BURST, &[v.0, v.1, i, 0]) {
            s.pneus |= bit;
        }
        if !b(j, g::IS_VEHICLE_WINDOW_INTACT, &[v.0, v.1, i]) {
            s.janelas |= bit;
        }
    }
    s.lataria = estado::saude(f32::from_bits(j.chamar(g::GET_VEHICLE_BODY_HEALTH, &[v.0, v.1])[0] as u32));
    s.motor = estado::saude(f32::from_bits(j.chamar(g::GET_VEHICLE_ENGINE_HEALTH, &[v.0, v.1])[0] as u32));
    s
}

/// Põe em `v` o que difere entre `tem` e `quer` (lógica do VI:MP `vehsync.h:279-318`). `portas` = pode mexer
/// nas portas abertas/fechadas (não enquanto o boneco entra). Devolve quantas chamadas fez.
fn aplicar_estado(j: &mut dyn Jogo, v: Entidade, tem: EstadoCarro, quer: &EstadoCarro, portas: bool) -> u32 {
    let mut tem = tem;
    let mut n = 0;
    if EstadoCarro::precisa_consertar(&tem, quer) {
        j.chamar(g::SET_VEHICLE_FIXED, &[v.0, v.1]);
        tem = EstadoCarro { preset: tem.preset, ..EstadoCarro::default() };
        n += 1;
    }
    if tem.lataria.abs_diff(quer.lataria) >= 8 {
        j.chamar(g::SET_VEHICLE_BODY_HEALTH, &[v.0, v.1, f32b(quer.lataria as f32 / 250.0)]);
        n += 1;
    }
    if tem.motor.abs_diff(quer.motor) >= 8 {
        j.chamar(g::SET_VEHICLE_ENGINE_HEALTH, &[v.0, v.1, f32b(quer.motor as f32 / 250.0)]);
        n += 1;
    }
    for i in 0..6u64 {
        let bit = 1u8 << i;
        if quer.portas_quebradas & bit != 0 {
            if tem.portas_quebradas & bit == 0 {
                j.chamar(g::SET_VEHICLE_DOOR_BROKEN, &[v.0, v.1, i, 1]);
                n += 1;
            }
        } else if portas && (quer.portas_abertas ^ tem.portas_abertas) & bit != 0 {
            if quer.portas_abertas & bit != 0 {
                j.chamar(g::SET_VEHICLE_DOOR_OPEN, &[v.0, v.1, i, 0, 0]);
            } else {
                j.chamar(g::SET_VEHICLE_DOOR_SHUT, &[v.0, v.1, i, 0]);
            }
            n += 1;
        }
        if quer.pneus & bit != 0 && tem.pneus & bit == 0 {
            j.chamar(g::SET_VEHICLE_TYRE_BURST, &[v.0, v.1, i, 0, f32b(1000.0)]);
            n += 1;
        }
        if quer.janelas & bit != 0 && tem.janelas & bit == 0 {
            j.chamar(g::REMOVE_VEHICLE_WINDOW, &[v.0, v.1, i]);
            n += 1;
        }
    }
    n
}

fn descrever_estado(s: &EstadoCarro) -> String {
    format!(
        "portas abertas {:06b} quebradas {:06b}, pneus {:06b}, janelas {:06b}, lataria {}/250, motor {}/250, preset {:#010x}",
        s.portas_abertas, s.portas_quebradas, s.pneus, s.janelas, s.lataria, s.motor, s.preset
    )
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
fn vec_cel(v: [f32; 3]) -> (u64, u64) {
    (f32b(v[0]) | (f32b(v[1]) << 32), f32b(v[2]))
}
fn distancia(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Um jogador remoto que está num carro (extensão do estado, `estado.rs`).
#[derive(Clone, Debug)]
struct JogCarro {
    modelo: u64,
    assento: i8,
    motorista: bool,
    suave: Suave,
    /// Carro no jogo. `dono` = nós criamos para este jogador e somos nós que movemos.
    ent: Option<Entidade>,
    dono: bool,
    falhou: bool,
    /// Boneco sentado: (ped, tentativas, próxima tentativa).
    sentado: Option<Entidade>,
    tentativas: u32,
    proxima: u64,
    visto_ms: u64,
    /// v140: o estado que o motorista mandou, o último que aplicamos, quando olhar de novo, preset já posto.
    estado_quer: Option<EstadoCarro>,
    estado_posto: Option<EstadoCarro>,
    estado_prox: u64,
    preset_feito: bool,
}

/// Quanto tempo sem notícia até um jogador de carro ser dado como fora (ms).
const JOGADOR_SUMIU_MS: u64 = 3000;
const MAX_TENTATIVAS_SENTAR: u32 = 5;

const CARREGAR_MS: u64 = 20_000;
const SEM_TOKEN_MS: u64 = 15_000;
const ESPERA_MS: u64 = 12_000;
/// v157: fila do jogo ocupada/recusou: tentar de novo depois disto.
const FILA_DE_NOVO_MS: u64 = 250;
const DISTANCIA_FRENTE: f32 = 5.0;
/// Distância quando o jogador já está num veículo (v74c: criar em cima do veículo atual derrubou o jogo).
const DISTANCIA_FRENTE_NO_CARRO: f32 = 9.0;
pub const MAX_REMOTOS: usize = 16;
const MAX_LOG: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Dono {
    Meu,
    Remoto(u16),
    /// Carro de um jogador remoto (extensão do estado).
    Jogador(u16),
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
    /// v189: próximos modelos a tentar se o jogo recusar este (nome do GTA V/addon -> `candidatos`).
    reserva: Vec<u64>,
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
    /// Jogadores remotos em carros (por id).
    jogadores: BTreeMap<u16, JogCarro>,
    /// Estado do corpo de cada jogador remoto (último visto), para achar a borda do pulo.
    corpo_remoto: BTreeMap<u16, u16>,
    /// Pulos pedidos (id) para o próximo tick.
    pulos: Vec<u16>,
    /// v195: mergulhos (esquiva do GTA VI) pedidos (id) para o próximo tick.
    mergulhos: Vec<u16>,
    /// Bonecos que saíram do carro: tirar do carro no próximo tick.
    descer: Vec<(u16, Entidade)>,
    /// O que mandamos ao servidor (atualizado a cada tick com `jogadores`/`corpo`).
    pub ext_local: Ext,
    ext_logado: Option<(Option<(u64, i8, bool)>, u16)>,
    /// Modelo do carro local lido por último (o carro não muda de modelo).
    modelo_cache: Option<(Entidade, u64)>,
    /// v134: conferência de GET_ENTITY_VELOCITY (o NativeDB do ViceHook chama 0x03C0AAB0 de
    /// VI_GET_ENTITY_BONE_POSITION_PACKED, "verified-descriptive"): última (pos, vel, instante) e se já disse no log.
    vel_prova: Option<([f32; 3], [f32; 3], std::time::Instant)>,
    vel_provado: bool,
    /// v140: desde quando o personagem existe (ms do tick); None = ainda não / sumiu (load).
    me_desde: Option<u64>,
    perto_adiado: bool,
    perto_diag: u64,
    /// v140: carros que criamos, para olhar a tabela de pendentes 3 s depois de aparecer.
    frescos: Vec<(Entidade, u64)>,
    /// v140: carros para tirar a chave/rastreador: (carro, nasceu, próximo passo em `DESTRAVAR_MS`).
    destravar: Vec<(Entidade, u64, usize)>,
    pend_esperando: bool,
    pend_log: u64,
    pend_olhado: u64,
    pend_maior: u32,
    pend_tirados: u32,
    /// v140: estado do carro que dirigimos (carro, estado, lido em).
    estado_local: Option<(Entidade, EstadoCarro, u64)>,
    estado_logado: Option<EstadoCarro>,
    /// v157: fila do jogo: não pedir de novo antes disto; último motivo de "não tomou".
    fila_prox: u64,
    fila_motivo: String,
    /// v157: o jogador mandou `/car`: até quando o próximo carro do servidor perto dele recebe o jogador.
    sentar_servidor_ate: Option<u64>,
    /// v157: carros que o DELETE_VEHICLE não tirou (fila sem dono de script): escondidos, nunca mais tocados.
    escondidos: u32,
    /// v189: o carro NOSSO que está sendo criado recebe o jogador quando aparecer (`N carro` sim; `CreateVehicle` do
    /// script só depois de `TaskWarpPedIntoVehicle`).
    sentar_meu: bool,
    /// v189: `TaskWarpPedIntoVehicle` num carro do servidor (id do snapshot, até quando vale).
    sentar_alvo: Option<(u16, u64)>,
    /// v189: último pedido de sentar (alvo, quando): o evento do servidor chega em todos os recursos; 1 s de folga.
    ultimo_sentar: Option<(Option<u16>, u64)>,
}

impl Carros {
    pub fn novo(cfg: Config) -> Carros {
        Carros { cfg, ..Default::default() }
    }

    /// v134: compara o que 0x03C0AAB0 devolve com a velocidade medida pela posição (uma vez, com o carro andando > 8 m/s).
    /// Velocidade de verdade: o módulo bate (±35%). Posição (o nome do NativeDB): o valor fica perto da posição do carro.
    fn provar_velocidade(&mut self, pos: [f32; 3], vel: [f32; 3]) {
        if self.vel_provado {
            return;
        }
        let agora = std::time::Instant::now();
        if let Some((p0, _, t0)) = self.vel_prova {
            let dt = agora.duration_since(t0).as_secs_f32();
            if dt < 0.25 {
                return;
            }
            let d = ((pos[0] - p0[0]).powi(2) + (pos[1] - p0[1]).powi(2) + (pos[2] - p0[2]).powi(2)).sqrt();
            let medida = d / dt;
            if medida > 8.0 && medida < 120.0 {
                let m = (vel[0].powi(2) + vel[1].powi(2) + vel[2].powi(2)).sqrt();
                let ate_pos = ((vel[0] - pos[0]).powi(2) + (vel[1] - pos[1]).powi(2) + (vel[2] - pos[2]).powi(2)).sqrt();
                let veredito = if (m - medida).abs() <= medida * 0.35 {
                    "BATE com a velocidade (o nome GET_ENTITY_VELOCITY esta certo)"
                } else if ate_pos < 5.0 {
                    "e a POSICAO do carro, nao a velocidade (o NativeDB do ViceHook tem razao; a extrapolacao dos carros remotos esta usando posicao)"
                } else {
                    "NAO bate com a velocidade nem com a posicao (conferir)"
                };
                self.l(format!("carro: conferencia de 0x03C0AAB0: devolveu ({:.1}, {:.1}, {:.1}) |{:.1}|, velocidade medida pela posicao {:.1} m/s: {veredito}", vel[0], vel[1], vel[2], m, medida));
                self.vel_provado = true;
                return;
            }
        }
        self.vel_prova = Some((pos, vel, agora));
    }

    fn l(&mut self, s: String) {
        if self.log.len() < MAX_LOG {
            self.log.push(s);
        }
    }

    /// v157: o jogador mandou `/car` no chat (o servidor cria o carro; quando ele aparecer perto, sentamos).
    pub fn pediu_car(&mut self, agora: u64) {
        if !self.cfg.remotos || !self.cfg.sentar_servidor {
            return;
        }
        self.sentar_servidor_ate = Some(agora + SENTAR_SERVIDOR_MS);
        self.l(format!("carro: /car mandado; o proximo carro do servidor a ate {SENTAR_SERVIDOR_DIST} m em {} s recebe o jogador", SENTAR_SERVIDOR_MS / 1000));
    }

    /// v189: `TaskWarpPedIntoVehicle`/`SetPedIntoVehicle` do FiveM no jogador: `servidor` = id do carro do servidor
    /// (snapshot); None = o carro criado pelo `CreateVehicle` do script. Só o banco do motorista (o assento do
    /// FiveM vai só para o log: o SET_PED_INTO_VEHICLE medido é usado com `_GET_DRIVER_SEAT_INDEX`).
    pub fn pedir_sentar(&mut self, servidor: Option<u16>, assento: i32, agora: u64) -> String {
        if self.ultimo_sentar.is_some_and(|(a, t)| a == servidor && agora < t + 1000) {
            return "pedido repetido (ignorado)".into();
        }
        self.ultimo_sentar = Some((servidor, agora));
        let extra = if assento != -1 { format!(" (assento {assento} pedido; vai no do motorista)") } else { String::new() };
        match servidor {
            Some(id) => {
                if !self.cfg.remotos {
                    return "carros_remotos = 0 no sixm.ini: carro do servidor nao aparece, nada feito".into();
                }
                self.sentar_alvo = Some((id, agora + SENTAR_SERVIDOR_MS));
                self.l(format!("carro: TaskWarpPedIntoVehicle no carro do servidor #{id}{extra}: senta quando ele existir (ate {} s)", SENTAR_SERVIDOR_MS / 1000));
                self.sentar_alvo_tick(agora);
                format!("sentar no carro do servidor #{id}")
            }
            None => {
                if !self.cfg.ligado {
                    return "carros = 0 no sixm.ini: nada feito".into();
                }
                match self.meu {
                    Some((v, _)) => {
                        self.sentar = Some((v, agora + 100, 0));
                        self.l(format!("carro: TaskWarpPedIntoVehicle no carro do script{extra}"));
                    }
                    None if matches!(self.trabalho, Some(Trabalho { dono: Dono::Meu, .. })) || self.fila.iter().any(|p| matches!(p, Pedido::CriarEm { .. })) => {
                        self.sentar_meu = true;
                        self.l(format!("carro: TaskWarpPedIntoVehicle: o carro do script ainda esta nascendo; senta quando aparecer{extra}"));
                    }
                    None => return "nenhum carro criado pelo script".into(),
                }
                "sentar no carro do script".into()
            }
        }
    }

    /// v189: o carro do servidor pedido no `TaskWarpPedIntoVehicle` já existe no jogo: senta.
    fn sentar_alvo_tick(&mut self, agora: u64) {
        let Some((id, ate)) = self.sentar_alvo else { return };
        if agora > ate {
            self.sentar_alvo = None;
            self.l(format!("carro: o carro do servidor #{id} nao apareceu em {} s: nao sentei", SENTAR_SERVIDOR_MS / 1000));
            return;
        }
        let Some(e) = self.remotos.get(&id).and_then(|r| r.ent) else { return };
        if self.sentar.is_none() {
            self.sentar_alvo = None;
            self.sentar_servidor_ate = None;
            self.sentar = Some((e, agora + 100, 0));
            self.l(format!("carro: carro do servidor #{id} no jogo: pondo o jogador no banco do motorista"));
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
            Pedido::CriarEm { modelos, pos, .. } => format!(
                "pedido: CreateVehicle {} em {:.1} {:.1} {:.1}",
                modelos.iter().map(|m| nome_do_modelo(*m)).collect::<Vec<_>>().join("/"),
                pos[0],
                pos[1],
                pos[2]
            ),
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
            // v189: nome do GTA V / addon / hash joaat do FiveM -> modelos do GTA VI em ordem (sempre termina no kamacho);
            // com `carros_gta5 = 0` só o nome como veio (o hash vira nome se algum GetHashKey o viu)
            let cands = if self.cfg.gta5 { candidatos(&v.modelo) } else { vec![nome_cru(&v.modelo)] };
            let mut hs: Vec<u64> = cands.iter().filter_map(|n| modelo(n)).collect();
            if hs.is_empty() {
                continue;
            }
            let model = hs.remove(0);
            if cands.first().map(String::as_str) != Some(v.modelo.trim()) {
                self.l(format!("carro: veiculo do servidor #{} modelo '{}' -> tentar {} (GTA V/addon -> GTA VI)", v.id, v.modelo, cands.join(", ")));
            }
            self.remotos.insert(
                v.id,
                Remoto { modelo: v.modelo.clone(), model, pos: v.pos, heading_deg: v.heading_deg, ent: None, posto: None, falhou: false, reserva: hs },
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

    /// Jogadores do último snapshot com a extensão deles (`agora` = ms do mesmo relógio do tick).
    /// Quem está num carro entra em `jogadores`; quem saiu do carro (ou do jogo) sai, e o boneco desce.
    pub fn jogadores(&mut self, lista: &[(u16, Option<Ext>)], agora: u64) {
        if !self.cfg.jogadores && !self.cfg.pulo && !crate::estado::BONECO_MIRA.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        for (id, ext) in lista {
            let corpo = ext.map_or(0, |e| e.corpo);
            let antes = self.corpo_remoto.insert(*id, corpo).unwrap_or(0);
            if (antes ^ corpo) & estado::CORPO_MIRA != 0 || (corpo & estado::CORPO_MIRA != 0 && antes == 0) {
                crate::estado::set_mirando(*id, corpo & estado::CORPO_MIRA != 0);
            }
            if antes != corpo {
                self.l(format!("carro: jogador {id} corpo {}", estado::descrever_corpo(corpo)));
            }
            if self.cfg.pulo && estado::gesto(antes, corpo) == Some(estado::Gesto::Pular) && !self.pulos.contains(id) {
                self.pulos.push(*id);
            }
            if self.cfg.pulo && estado::gesto(antes, corpo) == Some(estado::Gesto::Mergulhar) && !self.mergulhos.contains(id) {
                self.mergulhos.push(*id);
            }
            if !self.cfg.jogadores {
                continue;
            }
            let Some(c) = ext.and_then(|e| e.carro) else {
                self.sair(*id, "saiu do carro");
                continue;
            };
            let a = Amostra { t: agora as f64 / 1000.0, pos: c.pos, rot: c.rot, vel: c.vel };
            if let Some(jc) = self.jogadores.get_mut(id) {
                if jc.modelo == c.modelo && jc.assento == c.assento {
                    jc.suave.push(a);
                    jc.motorista = c.motorista;
                    jc.visto_ms = agora;
                    if c.estado.is_some() {
                        jc.estado_quer = c.estado;
                    }
                    continue;
                }
                self.sair(*id, "trocou de carro ou de assento");
            }
            if self.jogadores.len() >= MAX_REMOTOS {
                continue;
            }
            let mut suave = Suave::default();
            suave.push(a);
            self.l(format!(
                "carro: jogador {id} esta num {} (assento {}{}) em {:.1} {:.1} {:.1}",
                nome_do_modelo(c.modelo),
                c.assento,
                if c.motorista { ", motorista" } else { "" },
                c.pos[0],
                c.pos[1],
                c.pos[2]
            ));
            self.jogadores.insert(
                *id,
                JogCarro {
                    modelo: c.modelo,
                    assento: c.assento,
                    motorista: c.motorista,
                    suave,
                    ent: None,
                    dono: false,
                    falhou: false,
                    sentado: None,
                    tentativas: 0,
                    proxima: 0,
                    visto_ms: agora,
                    estado_quer: c.estado,
                    estado_posto: None,
                    estado_prox: 0,
                    preset_feito: false,
                },
            );
        }
        let vivos: Vec<u16> = lista.iter().map(|(id, _)| *id).collect();
        for id in self.corpo_remoto.keys().filter(|id| !vivos.contains(id)) {
            crate::estado::set_mirando(*id, false);
        }
        self.corpo_remoto.retain(|id, _| vivos.contains(id));
        let foram: Vec<u16> = self.jogadores.keys().copied().filter(|id| !vivos.contains(id)).collect();
        for id in foram {
            self.sair(id, "saiu da vista");
        }
    }

    /// O jogador `id` não está mais neste carro: boneco desce no próximo tick; o carro que criamos
    /// para ele é apagado (se ninguém mais estiver usando).
    fn sair(&mut self, id: u16, motivo: &str) {
        let Some(jc) = self.jogadores.remove(&id) else { return };
        self.l(format!("carro: jogador {id} {motivo}"));
        if let Some(p) = jc.sentado {
            self.descer.push((id, p));
        } else {
            self.descer.push((id, (0, 0)));
        }
        if let (Some(e), true) = (jc.ent, jc.dono) {
            // Outro jogador no mesmo carro (passageiro): passa a ser o dono.
            if let Some(outro) = self.jogadores.values_mut().find(|o| o.ent == Some(e)) {
                outro.dono = true;
            } else {
                self.fila_apagar_remoto.push(e);
            }
        }
    }

    /// Um passo, no gancho de scripts (a cada ~50 ms). `agora` em ms.
    pub fn tick(&mut self, j: &mut dyn Jogo, agora: u64) {
        let me = j.chamar(g::PLAYER_PED_ID, &[]);
        let me: Entidade = (me[0], me[1]);
        if me == (0, 0) {
            self.me_desde = None;
            return;
        }
        self.me_desde.get_or_insert(agora);
        for e in std::mem::take(&mut self.fila_apagar_remoto) {
            if existe(j, e) {
                if self.sentar.is_some_and(|(v, _, _)| v == e) {
                    self.sentar = None;
                }
                let dentro = j.chamar(g::GET_VEHICLE_PED_IS_USING, &[me.0, me.1, 0]);
                if (dentro[0], dentro[1]) == e {
                    j.chamar(g::WARP_PED_OUT_OF_VEHICLE, &[me.0, me.1]);
                    self.l("carro: jogador estava no veiculo do servidor que saiu; _WARP_PED_OUT_OF_VEHICLE".into());
                }
                self.apagar_nosso(j, e);
                self.l(format!("carro: veiculo do servidor saiu; DELETE_VEHICLE em {:#x}:{:#x}", e.0, e.1));
                if existe(j, e) {
                    self.esconder(j, me, e);
                    self.l("carro: ... continua existindo (carro da fila, sem dono de script): escondido".into());
                }
            }
        }
        self.pendentes_tick(j, agora);
        self.destravar_tick(j, agora);
        // Bonecos que saíram de um carro: tirar do carro e devolver ao puppet.rs (antes de apagar o carro).
        for (id, p) in std::mem::take(&mut self.descer) {
            if p != (0, 0) && j.chamar(g::GET_VEHICLE_PED_IS_USING, &[p.0, p.1, 0])[..2] != [0, 0] {
                j.chamar(g::WARP_PED_OUT_OF_VEHICLE, &[p.0, p.1]);
                self.l(format!("carro: boneco do jogador {id} tirado do carro (_WARP_PED_OUT_OF_VEHICLE)"));
            }
            j.boneco_no_carro(id, false);
        }
        self.mostrar_tick(j);
        if self.cfg.jogadores || self.cfg.corpo {
            self.ler_ext_local(j, me, agora);
        }
        if !self.mergulhos.is_empty() {
            let bonecos = j.bonecos();
            for id in std::mem::take(&mut self.mergulhos) {
                if self.jogadores.contains_key(&id) {
                    continue;
                }
                if let Some((_, p)) = bonecos.iter().find(|(b, _)| *b == id) {
                    // o mesmo mergulho do jogador: para o lado em que o boneco anda (parado: para trás)
                    let pos = vec_de(&j.chamar(g::GET_ENTITY_COORDS, &[p.0, p.1, 1]));
                    let vel = vec_de(&j.chamar(g::GET_ENTITY_VELOCITY, &[p.0, p.1, 0xFFFF_FFFF]));
                    let h = f32::from_bits(j.chamar(g::GET_ENTITY_HEADING, &[p.0, p.1])[0] as u32);
                    let ameaca = crate::esquiva::ameaca_mergulho(pos, vel, h);
                    crate::estado::marcar_mergulho(id);
                    j.chamar(g::TASK_PLAY_EVASIVE_ANIM_FROM_COORD, &crate::esquiva::celulas(*p, ameaca, 0));
                    self.l(format!("carro: mergulho (esquiva do GTA VI) no boneco do jogador {id}"));
                }
            }
        }
        if !self.pulos.is_empty() {
            let bonecos = j.bonecos();
            for id in std::mem::take(&mut self.pulos) {
                if self.jogadores.contains_key(&id) {
                    continue;
                }
                if let Some((_, p)) = bonecos.iter().find(|(b, _)| *b == id) {
                    j.chamar(g::TASK_JUMP, &[p.0, p.1]);
                    self.l(format!("carro: TASK_JUMP no boneco do jogador {id}"));
                }
            }
        }
        if self.cfg.ligado {
            self.ler_local(j, me, agora);
        }
        if self.cfg.ligado || self.cfg.remotos {
            self.sentar_alvo_tick(agora);
            self.sentar_tick(j, me, agora);
        }
        if self.cfg.ligado {
            self.apagar_tick(j, me, agora);
        }
        if self.trabalho.is_none() && self.apagando.is_none() {
            self.proximo_pedido(j, me, agora);
        }
        if self.trabalho.is_none() && self.apagando.is_none() {
            self.proximo_remoto(j);
        }
        if self.trabalho.is_none() && self.apagando.is_none() {
            self.proximo_jogador();
        }
        if self.trabalho.is_some() {
            self.trabalho_tick(j, me, agora);
        } else {
            self.segurar_remotos(j);
        }
        if !self.jogadores.is_empty() {
            self.jogadores_tick(j, agora);
        }
    }

    /// Lê em que carro/assento o jogador local está (com a pose do carro) e o estado do corpo.
    fn ler_ext_local(&mut self, j: &mut dyn Jogo, me: Entidade, agora: u64) {
        let mut ext = Ext::default();
        if self.cfg.corpo {
            let b = |j: &mut dyn Jogo, n: Nat, cel: &[u64]| j.chamar(n, cel)[0] & 1 != 0;
            if b(j, g::IS_PED_JUMPING, &[me.0, me.1]) {
                ext.corpo |= estado::CORPO_PULO;
            }
            if b(j, g::IS_PED_FALLING, &[me.0, me.1]) {
                ext.corpo |= estado::CORPO_QUEDA;
            }
            if b(j, g::IS_PED_RAGDOLL, &[me.0, me.1]) {
                ext.corpo |= estado::CORPO_RAGDOLL;
            }
            if b(j, g::IS_PLAYER_FREE_AIMING, &[0]) {
                ext.corpo |= estado::CORPO_MIRA;
            }
            if crate::esquiva::mergulhou_agora() {
                ext.corpo |= estado::CORPO_MERGULHO;
            }
        }
        if self.cfg.jogadores {
            let v = j.chamar(g::GET_VEHICLE_PED_IS_USING, &[me.0, me.1, 0]);
            let v: Entidade = (v[0], v[1]);
            if v != (0, 0) && !self.jogadores.values().any(|jc| jc.ent == Some(v)) {
                let modelo = match self.modelo_cache {
                    Some((e, m)) if e == v => m,
                    _ => {
                        let m = modelo_de(j, v);
                        self.modelo_cache = Some((v, m));
                        m
                    }
                };
                let assento = j.chamar(g::GET_SEAT_PED_IS_USING, &[me.0, me.1])[0] as i32;
                let motorista = assento == j.chamar(g::GET_DRIVER_SEAT_INDEX, &[v.0, v.1])[0] as i32;
                let pos = vec_de(&j.chamar(g::GET_ENTITY_COORDS, &[v.0, v.1, 1]));
                let rot = vec_de(&j.chamar(g::GET_ENTITY_ROTATION, &[v.0, v.1, 2]));
                let vel = vec_de(&j.chamar(g::GET_ENTITY_VELOCITY, &[v.0, v.1, 0xFFFF_FFFF]));
                self.provar_velocidade(pos, vel);
                // v140: só o motorista manda o estado do carro (a cópia dos outros segue o motorista).
                let estado = if self.cfg.estado && motorista {
                    match self.estado_local {
                        Some((e, s, quando)) if e == v && agora < quando + ESTADO_MS => Some(s),
                        _ => {
                            let mut s = ler_estado(j, v);
                            s.preset = j.preset(v).unwrap_or(0);
                            self.estado_local = Some((v, s, agora));
                            Some(s)
                        }
                    }
                } else {
                    None
                };
                if let Some(s) = estado {
                    if self.estado_logado.is_none_or(|o| o.diferente(&s) || o.preset != s.preset) {
                        self.l(format!("carro: estado do carro que dirigimos: {}", descrever_estado(&s)));
                        self.estado_logado = Some(s);
                    }
                }
                if modelo != 0 && pos.iter().chain(rot.iter()).chain(vel.iter()).all(|x| x.is_finite()) {
                    ext.carro = Some(estado::Carro { modelo, assento: assento.clamp(-128, 127) as i8, motorista, pos, rot, vel, estado });
                }
            }
        }
        let resumo = (ext.carro.map(|c| (c.modelo, c.assento, c.motorista)), ext.corpo);
        if self.ext_logado != Some(resumo) {
            self.l(match ext.carro {
                Some(c) => format!(
                    "carro: mandando: num {} assento {}{}, rot {:.2} {:.2} {:.2} rad, corpo {}",
                    nome_do_modelo(c.modelo),
                    c.assento,
                    if c.motorista { " (motorista)" } else { "" },
                    c.rot[0],
                    c.rot[1],
                    c.rot[2],
                    estado::descrever_corpo(ext.corpo)
                ),
                None => format!("carro: mandando: a pe, corpo {}", estado::descrever_corpo(ext.corpo)),
            });
            self.ext_logado = Some(resumo);
        }
        self.ext_local = ext;
    }

    /// Próximo jogador num carro que ainda não tem carro no jogo: usa o carro de outro jogador
    /// (mesmo modelo a menos de 5 m: o motorista dele) ou pede um novo.
    fn proximo_jogador(&mut self) {
        let ids: Vec<u16> = self.jogadores.iter().filter(|(_, jc)| jc.ent.is_none() && !jc.falhou).map(|(id, _)| *id).collect();
        for id in ids {
            let (modelo, pos) = {
                let jc = &self.jogadores[&id];
                let Some(p) = jc.suave.pose(f64::MAX, 0.0, 0.0) else { continue };
                (jc.modelo, p)
            };
            let junto = self
                .jogadores
                .iter()
                .filter(|(o, jc)| **o != id && jc.modelo == modelo && jc.ent.is_some())
                .find(|(_, jc)| jc.suave.pose(f64::MAX, 0.0, 0.0).is_some_and(|q| distancia(q.pos, pos.pos) < 5.0))
                .and_then(|(o, jc)| jc.ent.map(|e| (*o, e)));
            if let Some((outro, e)) = junto {
                self.l(format!("carro: jogador {id} esta no mesmo carro que o jogador {outro}"));
                let jc = self.jogadores.get_mut(&id).unwrap();
                jc.ent = Some(e);
                jc.dono = false;
                continue;
            }
            self.trabalho = Some(Trabalho {
                dono: Dono::Jogador(id),
                model: modelo,
                pos: Some(pos.pos),
                heading_rad: pos.rot[2],
                fase: Fase::Carregar { desde: u64::MAX, ultimo_pedido: 0 },
            });
            return;
        }
    }

    /// Senta os bonecos e move os carros dos jogadores (pose suave, `estado::Suave`).
    fn jogadores_tick(&mut self, j: &mut dyn Jogo, agora: u64) {
        let bonecos = j.bonecos();
        let t = agora as f64 / 1000.0;
        let atraso = self.cfg.atraso_ms as f64 / 1000.0;
        let mut log = Vec::new();
        let mut sumiram = Vec::new();
        for (id, jc) in self.jogadores.iter_mut() {
            let Some(e) = jc.ent else { continue };
            if agora > jc.visto_ms + JOGADOR_SUMIU_MS {
                sumiram.push(*id);
                continue;
            }
            if jc.dono && self.cfg.estado {
                if let Some(quer) = jc.estado_quer {
                    if !jc.preset_feito && quer.preset != 0 {
                        // Kerosene: o preset só pega num carro novo; uma vez, logo depois de criar.
                        jc.preset_feito = true;
                        j.chamar(g::APPLY_VEHICLE_PRESET_BY_HASH, &[e.0, e.1, quer.preset as u64]);
                        let lido = j.preset(e);
                        log.push(format!(
                            "carro: _APPLY_VEHICLE_PRESET_BY_HASH({:#010x}) no carro do jogador {id}; preset lido depois {}",
                            quer.preset,
                            lido.map_or("?".into(), |p| format!("{p:#010x}"))
                        ));
                    }
                    if agora >= jc.estado_prox && jc.estado_posto.is_none_or(|p| p.diferente(&quer)) {
                        jc.estado_prox = agora + ESTADO_MS;
                        let tem = ler_estado(j, e);
                        let n = aplicar_estado(j, e, tem, &quer, jc.sentado.is_some());
                        jc.estado_posto = Some(quer);
                        if n > 0 {
                            log.push(format!("carro: estado do carro do jogador {id}: {n} chamada(s) para {}", descrever_estado(&quer)));
                        }
                    }
                }
            }
            if jc.dono {
                if let Some(p) = jc.suave.pose(t, atraso, 0.5) {
                    let (c0, c1) = vec_cel(p.pos);
                    j.chamar(g::SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED, &[e.0, e.1, c0, c1, f32b(p.rot[2]), 1, 1, f32b(-1.0)]);
                    if self.cfg.rot {
                        let (r0, r1) = vec_cel(p.rot);
                        j.chamar(g::SET_ENTITY_ROTATION, &[e.0, e.1, r0, r1, 2, 1]);
                    }
                    if self.cfg.vel {
                        let (v0, v1) = vec_cel(p.vel);
                        j.chamar(g::SET_ENTITY_VELOCITY, &[e.0, e.1, v0, v1]);
                    }
                }
            }
            let Some((_, ped)) = bonecos.iter().find(|(b, _)| b == id).copied() else { continue };
            if jc.sentado == Some(ped) {
                continue;
            }
            j.boneco_no_carro(*id, true);
            if agora < jc.proxima {
                continue;
            }
            let dentro = j.chamar(g::GET_VEHICLE_PED_IS_USING, &[ped.0, ped.1, 0]);
            if (dentro[0], dentro[1]) == e {
                let s = j.chamar(g::GET_SEAT_PED_IS_USING, &[ped.0, ped.1])[0] as i32;
                log.push(format!("carro: boneco do jogador {id} sentado (assento {s}) depois de {} tentativa(s)", jc.tentativas));
                jc.sentado = Some(ped);
                continue;
            }
            if jc.tentativas >= MAX_TENTATIVAS_SENTAR {
                if jc.tentativas == MAX_TENTATIVAS_SENTAR {
                    log.push(format!("carro: SET_PED_INTO_VEHICLE nao sentou o boneco do jogador {id} ({} tentativas)", jc.tentativas));
                    jc.tentativas += 1;
                }
                continue;
            }
            let assento = if jc.motorista { j.chamar(g::GET_DRIVER_SEAT_INDEX, &[e.0, e.1])[0] as i32 } else { jc.assento as i32 };
            j.chamar(g::SET_PED_INTO_VEHICLE, &[ped.0, ped.1, e.0, e.1, assento as u32 as u64]);
            jc.tentativas += 1;
            jc.proxima = agora + 600;
            log.push(format!("carro: SET_PED_INTO_VEHICLE boneco do jogador {id} assento {assento}"));
        }
        for l in log {
            self.l(l);
        }
        for id in sumiram {
            self.sair(id, "sem noticias");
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
        if (dentro[0], dentro[1]) != (0, 0) {
            // v74c: ainda em outro veiculo. Tira uma vez (_WARP_PED_OUT_OF_VEHICLE, o mesmo do apagar) e
            // tenta de novo depois; se continuar dentro, NAO senta (SET_PED_INTO_VEHICLE assim derrubou o jogo).
            if tentativas == 0 {
                j.chamar(g::WARP_PED_OUT_OF_VEHICLE, &[me.0, me.1]);
                self.l("carro: jogador em outro veiculo; _WARP_PED_OUT_OF_VEHICLE antes de sentar".into());
                self.sentar = Some((v, agora + 700, 1));
            } else {
                self.l("carro: jogador continua em outro veiculo; NAO sentei (o carro novo fica parado ao lado)".into());
                self.sentar = None;
            }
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
                self.apagar_nosso(j, v);
                self.l(format!("carro: DELETE_VEHICLE em {:#x}:{:#x}", v.0, v.1));
                self.apagando = Some((v, 2, agora + 1000));
            }
            _ => {
                let ainda = existe(j, v);
                if ainda {
                    // v157: carro da fila (sem dono de script): o DELETE_VEHICLE do jogo só apaga o que é do script que
                    // chama ([file] 0x01D291E0 compara o dono com 0x00A54D90 e sai). Esconde e esquece; senão o próximo
                    // `N carro` ficaria preso tentando apagar este.
                    self.esconder(j, me, v);
                    self.l("carro: depois de 1 s o carro AINDA EXISTE (o jogo nao apagou): escondido e esquecido".into());
                } else {
                    self.l("carro: depois de 1 s o carro sumiu (apagado)".into());
                }
                self.meu = None;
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
                self.sentar_meu = true;
                self.trabalho = Some(Trabalho { dono: Dono::Meu, model, pos: None, heading_rad: 0.0, fase: Fase::Carregar { desde: agora, ultimo_pedido: 0 } });
            }
            Pedido::CriarEm { modelos, pos, heading_rad } => {
                if let Some((v, _)) = self.meu {
                    // v189: igual ao `N carro`: um carro de script por jogador; o anterior sai antes
                    self.fila.insert(0, Pedido::CriarEm { modelos, pos, heading_rad });
                    if existe(j, v) {
                        self.l("carro: CreateVehicle: apagando o carro anterior criado por script antes de criar outro".into());
                        self.apagando = Some((v, 0, agora));
                    } else {
                        self.meu = None;
                    }
                    return;
                }
                // o primeiro modelo que o jogo reconhece (nome do GTA V -> GTA VI, depois o kamacho)
                let Some(i) = modelos.iter().position(|m| j.chamar(g::IS_MODEL_A_VEHICLE, &[*m])[0] & 1 != 0) else {
                    let nomes: Vec<String> = modelos.iter().map(|m| nome_do_modelo(*m)).collect();
                    self.l(format!("carro: CreateVehicle: nenhum destes e veiculo para o jogo: {}", nomes.join(", ")));
                    return;
                };
                if i > 0 {
                    self.l(format!("carro: CreateVehicle: {} recusado pelo jogo; usando {}", nome_do_modelo(modelos[0]), nome_do_modelo(modelos[i])));
                }
                self.sentar_meu = false;
                let fase = Fase::Carregar { desde: agora, ultimo_pedido: 0 };
                self.trabalho = Some(Trabalho { dono: Dono::Meu, model: modelos[i], pos: Some(pos), heading_rad, fase });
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

    /// Apaga um carro nosso: antes tira da tabela de pendentes (apagar NÃO tira o id: ReVIved a106:38).
    fn apagar_nosso(&mut self, j: &mut dyn Jogo, e: Entidade) {
        self.frescos.retain(|(f, _)| *f != e);
        self.destravar.retain(|(d, _, _)| *d != e);
        self.tirar_pendente(j, e, "antes de apagar");
        j.apagar(e);
    }

    /// v157: um carro que o DELETE_VEHICLE não tirou: invisível e 200 m para baixo (fora do caminho), se o jogador
    /// não estiver dentro. NÃO medido: o que o jogo faz com um veículo debaixo do mapa (esperado: some/limpa).
    fn esconder(&mut self, j: &mut dyn Jogo, me: Entidade, e: Entidade) {
        self.mostrar.retain(|(m, _)| *m != e);
        self.escondidos += 1;
        j.chamar(g::SET_ENTITY_VISIBLE, &[e.0, e.1, 0]);
        let dentro = j.chamar(g::GET_VEHICLE_PED_IS_USING, &[me.0, me.1, 0]);
        if (dentro[0], dentro[1]) == e {
            self.l("carro: jogador dentro do carro a esconder: so invisivel (nao movido)".into());
            return;
        }
        let p = vec_de(&j.chamar(g::GET_ENTITY_COORDS, &[e.0, e.1, 1]));
        if p.iter().all(|v| v.is_finite()) {
            let (c0, c1) = vec_cel([p[0], p[1], p[2] - 200.0]);
            j.chamar(g::SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED, &[e.0, e.1, c0, c1, f32b(0.0), 1, 1, f32b(-1.0)]);
        }
    }

    fn tirar_pendente(&mut self, j: &mut dyn Jogo, e: Entidade, quando: &str) {
        if self.cfg.pendentes == 0 {
            return;
        }
        match j.tirar_pendente(e, self.cfg.pendentes == 2) {
            Tirar::NaoLido | Tirar::NaoListado => {}
            Tirar::Visto(id) => self.l(format!("carro: pendentes: um carro nosso (id {id:#010x}) ainda esta na tabela {quando} (ver: deixado la)")),
            Tirar::Tirado { id, ainda, restam } => {
                self.pend_tirados += 1;
                self.l(format!(
                    "carro: pendentes: um carro nosso (id {id:#010x}) ainda estava na tabela {quando}: tirado com 0x03F30D40{} ({} ate agora, {restam} na tabela)",
                    if ainda { " (CONTINUA la)" } else { "" },
                    self.pend_tirados
                ));
            }
        }
    }

    /// 3 s depois de aparecer, um carro nosso que o jogo não terminou sai da tabela; a cada 5 s, o maior número visto.
    fn pendentes_tick(&mut self, j: &mut dyn Jogo, agora: u64) {
        if self.cfg.pendentes == 0 {
            return;
        }
        let (prontos, resto): (Vec<_>, Vec<_>) = std::mem::take(&mut self.frescos).into_iter().partition(|(_, t)| agora >= t + g::PENDENTE_TIRAR_MS);
        self.frescos = resto;
        for (e, _) in prontos {
            if existe(j, e) {
                self.tirar_pendente(j, e, "3 s depois de aparecer");
            }
        }
        if agora >= self.pend_olhado + 5000 {
            self.pend_olhado = agora;
            if let Some((cap, n)) = j.pendentes() {
                if n >= 10 && n > self.pend_maior {
                    self.pend_maior = n;
                    self.l(format!("carro: pendentes: {n} veiculos nao terminados na tabela do jogo (de {cap}), o maior ate agora"));
                }
            }
        }
    }

    /// Sem "Clone Key" e sem rastreador nos carros que criamos (Kerosene `src/nokey.cpp:8-17`, `src/trackers.cpp:12-14`).
    fn destravar_tick(&mut self, j: &mut dyn Jogo, agora: u64) {
        let mut i = 0;
        while i < self.destravar.len() {
            let (e, nasceu, passo) = self.destravar[i];
            if agora < nasceu + DESTRAVAR_MS[passo] {
                i += 1;
                continue;
            }
            if !existe(j, e) {
                self.destravar.remove(i);
                continue;
            }
            if self.cfg.sem_chave {
                // `carro_trancar` escolhido pelo dono vale mais que o "destrancado" (1) do Kerosene.
                if self.cfg.trancar.is_none() {
                    j.chamar(g::SET_VEHICLE_DOORS_LOCKED, &[e.0, e.1, 1]);
                }
                j.chamar(g::SET_VEHICLE_NEEDS_KEYS, &[e.0, e.1, 0]);
                j.chamar(g::SET_VEHICLE_NEVER_UNLOCKS, &[e.0, e.1, 0]);
            }
            let rastreador = self.cfg.sem_rastreador && passo != 1;
            if rastreador {
                for item in g::RASTREADORES {
                    j.chamar(g::REMOVE_MOD_ITEM_FROM_VEHICLE, &[e.0, e.1, item as u64]);
                }
            }
            if passo == 0 {
                let tranca = j.chamar(g::GET_VEHICLE_DOOR_LOCK_STATUS, &[e.0, e.1])[0] as i32;
                self.l(format!(
                    "carro: {:#x}:{:#x}{}{}; status da tranca {tranca} (repete em 1 s e 4 s)",
                    e.0,
                    e.1,
                    if self.cfg.sem_chave { " sem chave: 0xE0EF4FFB6A7C23C7(0) + 0xEF7185CF3B34C7C6(0)" } else { "" },
                    if rastreador { ", sem rastreador: 0xBAF45734DD937C4E com 5 rastreadores + slot tracker" } else { "" }
                ));
            }
            if passo + 1 < DESTRAVAR_MS.len() {
                self.destravar[i].2 = passo + 1;
                i += 1;
            } else {
                self.destravar.remove(i);
            }
        }
    }

    fn proximo_remoto(&mut self, j: &mut dyn Jogo) {
        let Some(id) = self.remotos.iter().find(|(_, r)| r.ent.is_none() && !r.falhou).map(|(id, _)| *id) else { return };
        // v189: nome do GTA V/addon: se o jogo não reconhece este modelo, o próximo da lista (`candidatos`, termina no kamacho)
        let mut troca = Vec::new();
        if let Some(r) = self.remotos.get_mut(&id) {
            while !r.reserva.is_empty() && j.chamar(g::IS_MODEL_A_VEHICLE, &[r.model])[0] & 1 == 0 {
                let m = r.reserva.remove(0);
                troca.push(format!("carro: veiculo do servidor #{id}: {} nao e veiculo para o jogo; tentando {}", nome_do_modelo(r.model), nome_do_modelo(m)));
                r.model = m;
            }
        }
        for l in troca {
            self.l(l);
        }
        let Some((id, r)) = self.remotos.get_key_value(&id) else { return };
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
            Dono::Jogador(id) => format!("carro do jogador {id}"),
        };
        self.l(format!("carro: {quem} {}: {motivo}", nome_do_modelo(t.model)));
        if let Dono::Remoto(id) = t.dono {
            if let Some(r) = self.remotos.get_mut(&id) {
                r.falhou = true;
            }
        }
        if let Dono::Jogador(id) = t.dono {
            if let Some(jc) = self.jogadores.get_mut(&id) {
                jc.falhou = true;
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
        if let Dono::Jogador(id) = t.dono {
            if !self.jogadores.get(&id).is_some_and(|jc| jc.modelo == t.model) {
                return;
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
                            return self.falhar(&t, "nao e um veiculo para o jogo (IS_MODEL_A_VEHICLE = 0); se o script veio do FiveM, o nome pode ser de um carro do GTA V que nao existe no GTA VI: troque por um nome do GTA VI (ex.: kamacho, sanchez, bison)".into());
                        }
                        j.chamar(g::REQUEST_MODEL, &[t.model]);
                        ultimo = agora;
                    }
                    t.fase = Fase::Carregar { desde, ultimo_pedido: ultimo };
                }
            }
            Fase::Criar { desde } => {
                if self.cfg.pendentes != 0 {
                    let tabela = j.pendentes();
                    if !g::ha_espaco(tabela) {
                        let n = tabela.map_or(0, |t| t.1);
                        if !self.pend_esperando || agora >= self.pend_log + 5000 {
                            self.pend_log = agora;
                            self.l(format!(
                                "carro: pendentes: {n} veiculos nao terminados na tabela do jogo (de {}): {} espera (nao criamos com {} ou mais)",
                                g::PENDENTES_CAPACIDADE,
                                nome_do_modelo(t.model),
                                g::PENDENTES_MAX
                            ));
                        }
                        self.pend_esperando = true;
                        t.fase = Fase::Criar { desde: agora };
                        self.trabalho = Some(t);
                        return;
                    }
                    if self.pend_esperando {
                        self.pend_esperando = false;
                        self.l(format!("carro: pendentes: espaco de novo ({} na tabela): criando", tabela.map_or(0, |t| t.1)));
                    }
                }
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
                        // v74c: num veiculo, mais longe (nao nascer em cima do veiculo atual)
                        let usando = j.chamar(g::GET_VEHICLE_PED_IS_USING, &[me.0, me.1, 0]);
                        let d = if (usando[0], usando[1]) != (0, 0) { DISTANCIA_FRENTE_NO_CARRO } else { DISTANCIA_FRENTE };
                        ([p[0] + f[0] * d, p[1] + f[1] * d, p[2]], h)
                    }
                };
                if agora < self.fila_prox {
                    self.trabalho = Some(t);
                    return;
                }
                match j.criar(t.model, pos, heading) {
                    Criacao::Pedido(task) => {
                        self.l(format!("carro: o jogo aceitou o pedido (tarefa {task:#x}) em {:.1} {:.1} {:.1}", pos[0], pos[1], pos[2]));
                        t.fase = Fase::Esperar { task, pos, desde: agora, ultimo: 0 };
                    }
                    Criacao::Fila { id } => {
                        self.l(format!(
                            "carro: fila 0x04ABE250 tomou o pedido (id {id:#x}, status 5) de {} em {:.1} {:.1} {:.1}; sem tarefa: procurando com GET_CLOSEST_VEHICLE",
                            nome_do_modelo(t.model),
                            pos[0],
                            pos[1],
                            pos[2]
                        ));
                        self.fila_motivo.clear();
                        t.fase = Fase::Esperar { task: 0, pos, desde: agora, ultimo: 0 };
                    }
                    Criacao::Tentar(m) => {
                        self.fila_prox = agora + FILA_DE_NOVO_MS;
                        if self.fila_motivo != m {
                            self.l(format!("carro: fila 0x04ABE250 nao tomou agora: {m} (tento a cada {FILA_DE_NOVO_MS} ms)"));
                            self.fila_motivo = m.clone();
                        }
                        if agora > desde + SEM_TOKEN_MS {
                            self.fila_motivo.clear();
                            return self.falhar(&t, format!("a fila do jogo nao tomou o pedido em {} s (ultimo: {m})", SEM_TOKEN_MS / 1000));
                        }
                    }
                    Criacao::SemToken => {
                        if agora > desde + SEM_TOKEN_MS {
                            return self.falhar(&t, format!("nenhum script deixou criar veiculo em {} s ({})", SEM_TOKEN_MS / 1000, j.diagnostico()));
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
                // v157: sem tarefa (fila) a busca é o único jeito de achar o carro: liga mesmo com carro_procurar_perto = 0
                let procurar = self.cfg.perto || task == 0;
                let perto_ok = procurar && agora >= self.me_desde.unwrap_or(u64::MAX).saturating_add(PERTO_DEPOIS_DO_LOAD_MS) && agora >= desde + if task == 0 { 300 } else { 1000 };
                if achado.is_none() && procurar && !perto_ok && !self.perto_adiado {
                    self.perto_adiado = true;
                    self.l(format!(
                        "carro: GET_CLOSEST_VEHICLE adiado: so {} s depois do personagem existir (Kerosene viu crash logo depois do load); ate la so a tarefa",
                        PERTO_DEPOIS_DO_LOAD_MS / 1000
                    ));
                }
                if achado.is_none() && perto_ok {
                    let (c0, c1) = (f32b(pos[0]) | (f32b(pos[1]) << 32), f32b(pos[2]));
                    // v175: com o modelo no filtro o jogo devolvia sempre 0 (medido v174c: o kamacho estava a 4 m); busca qualquer
                    // carro e confere o modelo abaixo
                    // mesmos flags da busca que ja achou carro no jogo (veiculo.rs): 70, depois 0
                    let mut e = (0, 0);
                    for fl in [70u64, 0] {
                        let r = j.chamar(g::GET_CLOSEST_VEHICLE, &[c0, c1, f32b(8.0), 0, fl]);
                        e = (r[0], r[1]);
                        if existe(j, e) && modelo_de(j, e) == t.model {
                            break;
                        }
                    }
                    let usando = j.chamar(g::GET_VEHICLE_PED_IS_USING, &[me.0, me.1, 0]);
                    let ja = (usando[0], usando[1]) == e
                        || self.meu.is_some_and(|(m, _)| m == e)
                        || self.remotos.values().any(|r| r.ent == Some(e))
                        || self.jogadores.values().any(|r| r.ent == Some(e));
                    if !ja && existe(j, e) && modelo_de(j, e) == t.model {
                        achado = Some((e, "GET_CLOSEST_VEHICLE"));
                    } else if agora >= self.perto_diag {
                        // v174: diagnostico (a cada 3 s enquanto espera): o que a busca devolveu quando nao achou
                        self.perto_diag = agora + 3000;
                        let ex = existe(j, e);
                        self.l(format!(
                            "carro: busca em {:.1} {:.1} {:.1} (8 m, modelo {:#x}) devolveu {:#x}:{:#x} existe {ex} modelo {:#x} ja_usado {ja}",
                            pos[0], pos[1], pos[2], t.model, e.0, e.1, if ex { modelo_de(j, e) } else { 0 }
                        ));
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
                        if self.cfg.pendentes != 0 {
                            self.frescos.push((e, agora));
                        }
                        if !matches!(t.dono, Dono::Jogador(_)) && (self.cfg.sem_chave || self.cfg.sem_rastreador) {
                            self.destravar.retain(|(d, _, _)| *d != e);
                            self.destravar.push((e, agora, 0));
                        }
                        match t.dono {
                            Dono::Meu => {
                                self.meu = Some((e, t.model));
                                if self.sentar_meu {
                                    self.sentar = Some((e, agora + 100, 0));
                                }
                                if let Some(n) = self.cfg.trancar {
                                    self.fila.push(Pedido::Trancar(n));
                                }
                            }
                            Dono::Remoto(id) => {
                                if let Some(r) = self.remotos.get_mut(&id) {
                                    r.ent = Some(e);
                                }
                                self.sentar_alvo_tick(agora);
                                if let Some(ate) = self.sentar_servidor_ate {
                                    let p = vec_de(&j.chamar(g::GET_ENTITY_COORDS, &[me.0, me.1, 1]));
                                    let d = distancia(p, pos);
                                    if agora > ate {
                                        self.sentar_servidor_ate = None;
                                    } else if d <= SENTAR_SERVIDOR_DIST && self.sentar.is_none() {
                                        self.sentar_servidor_ate = None;
                                        self.sentar = Some((e, agora + 100, 0));
                                        self.l(format!("carro: carro do servidor #{id} a {d:.1} m depois do /car: pondo o jogador no banco do motorista"));
                                    }
                                }
                            }
                            Dono::Jogador(id) => match self.jogadores.get_mut(&id) {
                                Some(jc) => {
                                    jc.ent = Some(e);
                                    jc.dono = true;
                                }
                                None => self.fila_apagar_remoto.push(e),
                            },
                        }
                        return;
                    }
                    // v172: a busca so liga 10 s depois do personagem existir; os 12 s contam a partir dai (antes
                    // o carro do servidor criado logo depois do nascer ficava solto: so ~2 s para achar, visto no jogo)
                    None if agora > (if procurar { desde.max(self.me_desde.map_or(0, |m| m.saturating_add(PERTO_DEPOIS_DO_LOAD_MS))) } else { desde }) + ESPERA_MS => {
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

    /// True enquanto um carro espera um script que deixe criar (tentar em todo tick de script).
    pub fn quer_todo_tick(&self) -> bool {
        self.trabalho.as_ref().is_some_and(|t| matches!(t.fase, Fase::Criar { .. }))
    }

    pub fn resumo(&self) -> String {
        format!(
            "meu carro {}, {} veiculo(s) do servidor ({} no jogo), {} jogador(es) em carro ({} sentado(s)), {} tirado(s) da tabela de pendentes",
            self.meu.map_or("nenhum".to_string(), |(e, m)| format!("{} {:#x}:{:#x}", nome_do_modelo(m), e.0, e.1)),
            self.remotos.len(),
            self.remotos.values().filter(|r| r.ent.is_some()).count(),
            self.jogadores.len(),
            self.jogadores.values().filter(|r| r.sentado.is_some()).count(),
            self.pend_tirados
        )
    }
}

/// v189: os veículos do servidor do último snapshot (id, posição, rumo em graus, modelo), para o
/// `DoesEntityExist`/`GetEntityCoords` dos scripts (o handle do FiveM é o id da entidade do servidor).
static VISTOS_SERVIDOR: std::sync::Mutex<Vec<VeiculoServidor>> = std::sync::Mutex::new(Vec::new());

pub fn guardar_servidor(lista: &[VeiculoServidor]) {
    if let Ok(mut g) = VISTOS_SERVIDOR.lock() {
        g.clear();
        g.extend(lista.iter().take(256).cloned());
    }
}

pub fn veiculo_do_servidor(id: u16) -> Option<VeiculoServidor> {
    VISTOS_SERVIDOR.lock().ok().and_then(|g| g.iter().find(|v| v.id == id).cloned())
}

/// v189: fora do Windows (testes) não há jogo: os pedidos dos scripts respondem "carros parado".
#[cfg(not(windows))]
pub mod vivo {
    use super::Pedido;
    pub fn pronto() -> bool {
        false
    }
    pub fn pedir(_p: Pedido) -> String {
        "carros parado".into()
    }
    pub fn pedir_sentar(_servidor: Option<u16>, _assento: i32) -> String {
        "carros parado".into()
    }
    pub fn gta5() -> bool {
        false
    }
    pub fn servidor(lista: &[super::VeiculoServidor]) {
        super::guardar_servidor(lista);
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
    /// v140: bytes conferidos do remove da tabela de pendentes e da busca objeto-da-referência / aparência.
    static REMOVE_OK: AtomicBool = AtomicBool::new(false);
    static OBJETO_OK: AtomicBool = AtomicBool::new(false);
    /// v157: submit da fila de veículos (0x04ABE250) com os bytes medidos e `carro_fila = 1`.
    static FILA_OK: AtomicBool = AtomicBool::new(false);
    static APARENCIA_OK: AtomicBool = AtomicBool::new(false);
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
            if FILA_OK.load(Ordering::Acquire) {
                // SAFETY: bytes do submit conferidos em `iniciar`; thread de script do jogo (gancho ou nosso thread).
                return unsafe { criar_fila(self.base, model, pos, heading_rad) };
            }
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
        fn diagnostico(&mut self) -> String {
            crate::spawn::survey_tipo(crate::game::spawn::VEHICLE_TASK_TYPE_HASH)
        }
        fn frente(&mut self) -> Option<[f32; 2]> {
            let ped = crate::game::local_ped(&SelfMem, self.base)?;
            let d = crate::game::read_heading_deg(&SelfMem, self.base, &ped)?.to_radians();
            Some([d.cos(), d.sin()])
        }
        fn bonecos(&mut self) -> Vec<(u16, Entidade)> {
            crate::puppet::entidades()
        }
        fn boneco_no_carro(&mut self, id: u16, sim: bool) {
            crate::puppet::set_in_vehicle(id, sim);
        }
        fn pendentes(&mut self) -> Option<(u32, u32)> {
            let m = SelfMem;
            let mgr = m.u64(self.base + g::PENDENTES_GERENTE as u64)?;
            if !crate::game::ptr_ok(mgr) {
                return None;
            }
            g::tabela(&m.bytes(mgr + g::PENDENTES_VEICULOS, 8)?)
        }
        fn tirar_pendente(&mut self, e: Entidade, so_ver: bool) -> Tirar {
            if !REMOVE_OK.load(Ordering::Acquire) {
                return Tirar::NaoLido;
            }
            let m = SelfMem;
            let Some(mgr) = m.u64(self.base + g::PENDENTES_GERENTE as u64).filter(|p| crate::game::ptr_ok(*p)) else { return Tirar::NaoLido };
            let Some((obj, id)) = self.objeto(e) else { return Tirar::NaoLido };
            let lista = |m: &SelfMem| -> Option<Vec<u32>> {
                let (_, n) = g::tabela(&m.bytes(mgr + g::PENDENTES_VEICULOS, 8)?)?;
                let b = m.bytes(mgr + g::PENDENTES_VEICULOS + 8, n as usize * 4)?;
                Some(b.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
            };
            let Some(ids) = lista(&m) else { return Tirar::NaoLido };
            if !ids.contains(&id) {
                return Tirar::NaoListado;
            }
            if so_ver {
                return Tirar::Visto(id);
            }
            // SAFETY: 0x03F30D40 com os 22 primeiros bytes conferidos em `iniciar`; (gerente, objeto do veículo) é o que
            // a pós-criação do jogo passa (0x00EE2D80..8A: rcx = [0x99AAD30], rdx = o veículo). Thread de script.
            let remove: unsafe extern "system" fn(u64, u64) = unsafe { std::mem::transmute((self.base + g::PENDENTE_REMOVE as u64) as usize) };
            unsafe { remove(mgr, obj) };
            let depois = lista(&m).unwrap_or_default();
            Tirar::Tirado { id, ainda: depois.contains(&id), restam: depois.len() as u32 }
        }
        fn preset(&mut self, e: Entidade) -> Option<u32> {
            if !APARENCIA_OK.load(Ordering::Acquire) {
                return None;
            }
            let (_, id) = self.objeto(e)?;
            // SAFETY: 0x04E68150 com os bytes conferidos; puro (u32 id -> componente ou 0, sem trava).
            let aparencia: unsafe extern "system" fn(u32) -> u64 = unsafe { std::mem::transmute((self.base + g::APARENCIA_DE_ID as u64) as usize) };
            let comp = unsafe { aparencia(id) };
            if comp < 0x1_0000 {
                return None;
            }
            SelfMem.u32(comp + g::PRESET_OFF)
        }
    }

    /// v157: pede o carro direto na fila de criação do jogo (0x04ABE250), sem token nem tarefa de script — o que o
    /// `VISE::_CREATE_VEHICLE` faz (VISE, MIT). [file] o submit não lê TLS nem o programa do script: funciona no nosso
    /// thread (`thread_proprio`), onde o caminho antigo nunca acha token ("0 programa(s) de script vistos").
    ///
    /// # Safety
    /// Thread de script do jogo; build com os bytes de `FILA_SUBMIT_CABECA`/`FILA_SUBMIT_MEIO` conferidos.
    unsafe fn criar_fila(base: u64, model: u64, pos: [f32; 3], heading_rad: f32) -> Criacao {
        if model == 0 || !crate::spawn::position_ok(pos) || !heading_rad.is_finite() {
            return Criacao::Recusado("modelo ou posicao invalida".into());
        }
        #[repr(C, align(16))]
        struct Pedido([u8; g::FILA_PEDIDO_TAM]);
        #[repr(C, align(16))]
        struct Callbacks([u64; g::FILA_CALLBACKS_TAM / 8]);
        let mut p = Pedido(super::pedido_fila(model, pos, heading_rad));
        // +0x68 = ponteiro para as peças dentro do próprio pedido (+0x70), como a VISE.
        let pecas = p.0.as_ptr() as u64 + 0x70;
        p.0[0x68..0x70].copy_from_slice(&pecas.to_le_bytes());
        let cb = Callbacks([0; g::FILA_CALLBACKS_TAM / 8]);
        let mut status: i32 = 0;
        let submit: unsafe extern "system" fn(*mut u8, *const u64, *mut i32) -> u32 =
            unsafe { std::mem::transmute((base + g::FILA_SUBMIT as u64) as usize) };
        let id = unsafe { submit(p.0.as_mut_ptr(), cb.0.as_ptr(), &mut status) };
        if status == g::FILA_TOMADO && id != u32::MAX {
            Criacao::Fila { id }
        } else {
            Criacao::Tentar(format!("status {status} ({}), id {id:#x}", g::fila_status(status)))
        }
    }

    impl Real {
        /// (objeto, id) de um veículo pela referência de script; None se não for veículo agora.
        fn objeto(&self, e: Entidade) -> Option<(u64, u32)> {
            if !OBJETO_OK.load(Ordering::Acquire) || e == (0, 0) {
                return None;
            }
            #[repr(C, align(16))]
            struct Ref([u64; 2]);
            let r = Ref([e.0, e.1]);
            // SAFETY: 0x00C51680 com os bytes conferidos; lê os 16 bytes de `r` (nulo -> 0) e confere o tipo.
            let objeto_de: unsafe extern "system" fn(*const u64) -> u64 = unsafe { std::mem::transmute((self.base + g::OBJETO_DE_REF as u64) as usize) };
            let obj = unsafe { objeto_de(r.0.as_ptr()) };
            if !crate::game::ptr_ok(obj) {
                return None;
            }
            let id = SelfMem.u32(obj + crate::game::ENTITY_HANDLE_OFF)?;
            (id & g::ID_TIPO_MASCARA == g::ID_TIPO_VEICULO).then_some((obj, id))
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
        // v140: funções chamadas direto (não natives): só com os bytes medidos no exe e95020b2… (game::carro).
        let cabeca = |rva: u32, esperado: &[u8]| mem.bytes(base + rva as u64, esperado.len()).is_some_and(|b| b == esperado);
        let objeto = cabeca(g::OBJETO_DE_REF, &g::OBJETO_DE_REF_CABECA);
        let remove = cabeca(g::PENDENTE_REMOVE, &g::PENDENTE_REMOVE_CABECA);
        let aparencia = cabeca(g::APARENCIA_DE_ID, &g::APARENCIA_DE_ID_CABECA);
        let fila = cabeca(g::FILA_SUBMIT, &g::FILA_SUBMIT_CABECA) && cabeca(g::FILA_SUBMIT + g::FILA_SUBMIT_MEIO_OFF, &g::FILA_SUBMIT_MEIO);
        FILA_OK.store(fila && cfg.fila, Ordering::Release);
        linhas.push(match (cfg.fila, fila) {
            (false, _) => "carro: fila: DESLIGADA (carro_fila = 0): so o caminho antigo (token do script + tarefa)".into(),
            (true, false) => "carro: fila: 0x04ABE250 NAO tem os bytes medidos: so o caminho antigo (token do script + tarefa)".into(),
            (true, true) => "carro: fila: ligada (0x04ABE250, sem token/tarefa, como o VISE::_CREATE_VEHICLE); o carro e achado por GET_CLOSEST_VEHICLE".into(),
        });
        OBJETO_OK.store(objeto, Ordering::Release);
        REMOVE_OK.store(objeto && remove && cfg.pendentes != 0, Ordering::Release);
        APARENCIA_OK.store(objeto && aparencia, Ordering::Release);
        linhas.push(match (cfg.pendentes, objeto && remove) {
            (0, _) => "carro: pendentes: DESLIGADO (carro_pendentes = 0)".into(),
            (_, false) => format!(
                "carro: pendentes: so a contagem (nao criamos com {}+); o remove 0x03F30D40 / a busca 0x00C51680 nao tem os bytes medidos: NAO tiramos",
                g::PENDENTES_MAX
            ),
            (2, true) => format!("carro: pendentes: ligado em modo ver (nao criamos com {}+; carros nossos na tabela so vao no log)", g::PENDENTES_MAX),
            _ => format!(
                "carro: pendentes: ligado (nao criamos com {}+ na tabela; os nossos saem 3 s depois de aparecer e antes de apagar; a pos-criacao 0x00EE2BF0 NAO e chamada: precisa dos params do spawner do jogo)",
                g::PENDENTES_MAX
            ),
        });
        if let Some(cab) = mem.u64(base + g::PENDENTES_GERENTE as u64).filter(|p| crate::game::ptr_ok(*p)).and_then(|m| mem.bytes(m + g::PENDENTES_VEICULOS, 8)) {
            linhas.push(format!("carro: pendentes: tabela agora {}", g::tabela(&cab).map_or("com outro formato (nao e a deste build)".into(), |(c, n)| format!("{n} de {c}"))));
        }
        if !aparencia {
            linhas.push("carro: estado: preset desligado (0x04E68150 nao tem os bytes medidos); portas/pneus/saude seguem".into());
        }
        match ESTADO.lock() {
            Ok(mut e) => *e = Some((Carros::novo(cfg.clone()), Instant::now())),
            Err(_) => return (false, linhas),
        }
        (true, linhas)
    }

    pub fn ligar(sim: bool) {
        LIGADO.store(sim, Ordering::Release);
    }

    /// v157: chamado quando o jogador manda texto no chat; `/car` arma o "sentar no próximo carro do servidor".
    pub fn chat_enviado(texto: &str) {
        if !super::e_comando_car(texto) {
            return;
        }
        if let Ok(mut e) = ESTADO.lock() {
            if let Some((c, inicio)) = e.as_mut() {
                let agora = inicio.elapsed().as_millis() as u64 + INTERVALO_MS;
                c.pediu_car(agora);
            }
        }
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
        super::guardar_servidor(lista);
        if let Ok(mut e) = ESTADO.lock() {
            if let Some((c, _)) = e.as_mut() {
                c.servidor(lista);
            }
        }
    }

    /// v189: `carros_gta5` ligado (troca nome do GTA V por carro do GTA VI).
    pub fn gta5() -> bool {
        ESTADO.lock().ok().is_some_and(|e| e.as_ref().is_some_and(|(c, _)| c.cfg.gta5))
    }

    /// v189: `TaskWarpPedIntoVehicle`/`SetPedIntoVehicle` dos scripts (ver `Carros::pedir_sentar`).
    pub fn pedir_sentar(servidor: Option<u16>, assento: i32) -> String {
        match ESTADO.lock() {
            Ok(mut e) => match e.as_mut() {
                Some((c, inicio)) => {
                    let agora = inicio.elapsed().as_millis() as u64 + INTERVALO_MS;
                    c.pedir_sentar(servidor, assento, agora)
                }
                None => "carros parado".into(),
            },
            Err(_) => "trava".into(),
        }
    }

    /// Worker: jogadores do snapshot com a extensão deles.
    pub fn jogadores(lista: &[(u16, Option<Ext>)]) {
        if let Ok(mut e) = ESTADO.lock() {
            if let Some((c, inicio)) = e.as_mut() {
                let agora = inicio.elapsed().as_millis() as u64 + INTERVALO_MS;
                c.jogadores(lista, agora);
            }
        }
    }

    /// Worker: o que mandar ao servidor junto com a posição.
    pub fn ext_local() -> Option<Ext> {
        ESTADO.try_lock().ok().and_then(|e| e.as_ref().map(|(c, _)| c.ext_local))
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
        // Na fase de criar tenta em TODO tick: o primeiro thread depois de 50 ms costuma ser sempre o
        // mesmo, e o programa dele pode não ter o tipo "veículo" (v44 no jogo: 15 s sem token).
        if agora < ultimo + INTERVALO_MS && !c.quer_todo_tick() {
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
        // v140: padrões ligados; `ver` só olha
        let d = Config::default();
        assert!(d.pendentes == 1 && d.sem_chave && d.sem_rastreador && d.perto && d.estado);
        assert!(c.set("carro_pendentes", "ver") && c.pendentes == 2);
        assert!(c.set("carro_pendentes", "0") && c.pendentes == 0);
        assert!(c.set("carro_sem_chave", "0") && !c.sem_chave);
        assert!(c.set("carro_procurar_perto", "0") && !c.perto);
        assert!(c.descrever().contains("carro_pendentes=0 carro_sem_chave=0"));
        assert!(d.fila && d.sentar_servidor);
        assert!(c.set("carro_fila", "0") && !c.fila);
        assert!(c.set("carro_sentar_servidor", "0") && !c.sentar_servidor);
        assert!(c.descrever().contains("carro_fila=0 carro_sentar_servidor=0"));
    }

    const ME: Entidade = (0xAAAA, 0x1);
    const CARRO: Entidade = (0xCCCC, 0x2);
    const OUTRO: Entidade = (0xDDDD, 0x3);

    #[derive(Default)]
    struct Falso {
        carregado: bool,
        token: bool,
        criado: bool,
        dentro: bool,
        /// v74c: jogador num veiculo que nao e o nosso (moto da rua); `sair` = o warp tira.
        outro: bool,
        sair: bool,
        existe: bool,
        apagou: u32,
        chamadas: Vec<u32>,
        model: u64,
        pos_criada: Option<[f32; 3]>,
        bonecos: Vec<(u16, Entidade)>,
        no_carro: Vec<u16>,
        boneco_dentro: Option<u64>,
        movido: Vec<[f32; 3]>,
        pulou: u32,
        ped_local: [bool; 4],
        /// v140
        pend: Option<(u32, u32)>,
        listado: bool,
        tirados: Vec<(Entidade, bool)>,
        tarefa_nunca: bool,
        perto: u32,
        preset: Option<u32>,
        /// saúde da lataria (0..1) que o jogo devolve
        lataria: f32,
        pneus_furados: u8,
        /// v157: criar pela fila (sem tarefa); quantas vezes ainda responde "ocupado"; DELETE não apaga.
        fila: bool,
        fila_ocupada: u32,
        nao_apaga: bool,
        invisivel: bool,
        /// v189: modelos que o jogo não reconhece (IS_MODEL_A_VEHICLE = 0)
        nao_veiculo: Vec<u64>,
    }
    impl Jogo for Falso {
        fn chamar(&mut self, n: Nat, cel: &[u64]) -> [u64; 4] {
            self.chamadas.push(n.0);
            match n {
                g::PLAYER_PED_ID => [ME.0, ME.1, 0, 0],
                g::IS_MODEL_A_VEHICLE => [(!self.nao_veiculo.contains(&cel[0])) as u64, 0, 0, 0],
                g::HAS_MODEL_LOADED => [self.carregado as u64, 0, 0, 0],
                g::GET_ENTITY_COORDS => [10.0f32.to_bits() as u64 | (20.0f32.to_bits() as u64) << 32, 5.0f32.to_bits() as u64, 0, 0],
                g::GET_ENTITY_HEADING => [0, 0, 0, 0],
                g::DOES_ENTITY_EXIST => [((cel[0], cel[1]) == CARRO && self.existe) as u64, 0, 0, 0],
                g::GET_ENTITY_MODEL => [if (cel[0], cel[1]) == CARRO { self.model } else { 0 }, 0, 0, 0],
                g::GET_VEHICLE_PED_IS_USING if (cel[0], cel[1]) == BONECO => {
                    if self.boneco_dentro.is_some() { [CARRO.0, CARRO.1, 0, 0] } else { [0; 4] }
                }
                g::GET_VEHICLE_PED_IS_USING if self.outro => [OUTRO.0, OUTRO.1, 0, 0],
                g::GET_VEHICLE_PED_IS_USING => if self.dentro { [CARRO.0, CARRO.1, 0, 0] } else { [0; 4] },
                g::WARP_PED_OUT_OF_VEHICLE if self.outro => {
                    if self.sair {
                        self.outro = false;
                    }
                    [0; 4]
                }
                g::SET_PED_INTO_VEHICLE if (cel[0], cel[1]) == BONECO => {
                    assert_eq!(&cel[2..4], &[CARRO.0, CARRO.1]);
                    self.boneco_dentro = Some(cel[4]);
                    [0; 4]
                }
                g::WARP_PED_OUT_OF_VEHICLE if (cel[0], cel[1]) == BONECO => {
                    self.boneco_dentro = None;
                    [0; 4]
                }
                g::SET_ENTITY_VISIBLE => {
                    self.invisivel = cel[2] == 0;
                    [0; 4]
                }
                g::SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED => {
                    self.movido.push([f32::from_bits(cel[2] as u32), f32::from_bits((cel[2] >> 32) as u32), f32::from_bits(cel[3] as u32)]);
                    [0; 4]
                }
                g::TASK_JUMP => {
                    assert_eq!((cel[0], cel[1]), BONECO);
                    self.pulou += 1;
                    [0; 4]
                }
                g::IS_PED_JUMPING => [self.ped_local[0] as u64, 0, 0, 0],
                g::IS_PED_FALLING => [self.ped_local[1] as u64, 0, 0, 0],
                g::IS_PED_RAGDOLL => [self.ped_local[2] as u64, 0, 0, 0],
                g::IS_PLAYER_FREE_AIMING => [self.ped_local[3] as u64, 0, 0, 0],
                g::GET_ENTITY_ROTATION => [0.5f32.to_bits() as u64, 0, 0, 0],
                g::SET_PED_INTO_VEHICLE => {
                    assert_eq!(&cel[..4], &[ME.0, ME.1, CARRO.0, CARRO.1]);
                    assert_eq!(cel[4], (-1i32) as u32 as u64);
                    self.dentro = true;
                    [0; 4]
                }
                g::GET_DRIVER_SEAT_INDEX => [(-1i64) as u64, 0, 0, 0],
                g::GET_CLOSEST_VEHICLE => {
                    self.perto += 1;
                    if self.criado { [CARRO.0, CARRO.1, 0, 0] } else { [0; 4] }
                }
                g::GET_VEHICLE_BODY_HEALTH => [self.lataria.to_bits() as u64, 0, 0, 0],
                g::GET_VEHICLE_ENGINE_HEALTH => [1.0f32.to_bits() as u64, 0, 0, 0],
                g::IS_VEHICLE_TYRE_BURST => [((self.pneus_furados >> cel[2]) & 1) as u64, 0, 0, 0],
                g::IS_VEHICLE_WINDOW_INTACT => [1, 0, 0, 0],
                g::SET_VEHICLE_TYRE_BURST => {
                    self.pneus_furados |= 1 << cel[2];
                    [0; 4]
                }
                g::APPLY_VEHICLE_PRESET_BY_HASH => {
                    self.preset = Some(cel[2] as u32);
                    [0; 4]
                }
                g::GET_SEAT_PED_IS_USING => [(-1i64) as u64, 0, 0, 0],
                g::WARP_PED_OUT_OF_VEHICLE => {
                    self.dentro = false;
                    [0; 4]
                }
                _ => [0; 4],
            }
        }
        fn criar(&mut self, model: u64, pos: [f32; 3], _h: f32) -> Criacao {
            if self.fila {
                if self.fila_ocupada > 0 {
                    self.fila_ocupada -= 1;
                    return Criacao::Tentar("status 1 (fila ocupada (0x04AB85F0)), id 0xffffffff".into());
                }
                self.model = model;
                self.criado = true;
                self.existe = true;
                self.pos_criada = Some(pos);
                return Criacao::Fila { id: 7 };
            }
            if !self.token {
                return Criacao::SemToken;
            }
            self.model = model;
            self.criado = true;
            self.existe = true;
            self.pos_criada = Some(pos);
            Criacao::Pedido(0x5000)
        }
        fn tarefa(&mut self, t: u64) -> Option<(u8, u64, Entidade)> {
            if t == 0 {
                return None; // fila: sem tarefa
            }
            Some(if self.criado && !self.tarefa_nunca { (5, 0, CARRO) } else { (1, 0, (0, 0)) })
        }
        fn pendentes(&mut self) -> Option<(u32, u32)> {
            self.pend
        }
        fn tirar_pendente(&mut self, e: Entidade, so_ver: bool) -> Tirar {
            if !self.listado {
                return Tirar::NaoListado;
            }
            self.tirados.push((e, so_ver));
            if so_ver {
                return Tirar::Visto(0x40007);
            }
            self.listado = false;
            Tirar::Tirado { id: 0x40007, ainda: false, restam: 0 }
        }
        fn preset(&mut self, _e: Entidade) -> Option<u32> {
            self.preset
        }
        fn apagar(&mut self, e: Entidade) {
            assert_eq!(e, CARRO);
            assert!(!self.listado || self.pend.is_none(), "apagado ainda na tabela de pendentes");
            self.apagou += 1;
            if !self.dentro && !self.nao_apaga {
                self.existe = false;
            }
        }
        fn frente(&mut self) -> Option<[f32; 2]> {
            Some([1.0, 0.0])
        }
        fn bonecos(&mut self) -> Vec<(u16, Entidade)> {
            self.bonecos.clone()
        }
        fn boneco_no_carro(&mut self, id: u16, sim: bool) {
            self.no_carro.retain(|x| *x != id);
            if sim {
                self.no_carro.push(id);
            }
        }
    }

    const BONECO: Entidade = (0xBBBB, 0x3);

    fn rodar(c: &mut Carros, j: &mut Falso, de: u64, ate: u64) {
        let mut t = de;
        while t <= ate {
            c.tick(j, t);
            t += 50;
        }
    }

    #[test]
    fn cria_poe_dentro_e_apaga() {
        let mut c = Carros::novo(Config { ligado: true, ..Default::default() });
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
    fn ja_num_veiculo_tira_antes_ou_nao_senta() {
        for sair in [true, false] {
            let mut c = Carros::novo(Config { ligado: true, ..Default::default() });
            let mut j = Falso { carregado: true, token: true, outro: true, sair, ..Default::default() };
            c.pedir(Pedido::Criar { model: model_hash("akane") });
            rodar(&mut c, &mut j, 0, 6000);
            assert!(j.criado);
            let p = j.pos_criada.unwrap();
            assert!((p[0] - 10.0).hypot(p[1] - 20.0) > 8.0, "longe do veiculo atual: {p:?}");
            assert!(c.log.iter().any(|l| l.contains("_WARP_PED_OUT_OF_VEHICLE antes de sentar")), "{:?}", c.log);
            if sair {
                assert!(j.dentro, "saiu e sentou: {:?}", c.log);
            } else {
                assert!(!j.dentro);
                assert!(!j.chamadas.contains(&g::SET_PED_INTO_VEHICLE.0), "nunca senta estando em outro veiculo");
                assert!(c.log.iter().any(|l| l.contains("NAO sentei")));
            }
        }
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
    fn pedido_da_fila_como_a_vise() {
        let p = pedido_fila(0x1122_3344_5566_7788, [1.5, -2.0, 30.0], 0.75);
        assert_eq!(p.len(), 0xC0);
        assert_eq!(&p[0..8], &0x1122_3344_5566_7788u64.to_le_bytes());
        assert_eq!(&p[0x1C..0x20], &(-1i32).to_le_bytes());
        assert_eq!(f32::from_le_bytes(p[0x20..0x24].try_into().unwrap()), 1.5);
        assert_eq!(f32::from_le_bytes(p[0x24..0x28].try_into().unwrap()), -2.0);
        assert_eq!(f32::from_le_bytes(p[0x28..0x2C].try_into().unwrap()), 30.0);
        assert_eq!(&p[0x2C..0x30], &[0; 4], "w = 0");
        assert_eq!(f32::from_le_bytes(p[0x30..0x34].try_into().unwrap()), 0.75);
        assert_eq!((p[0x3A], p[0x45]), (1, 1));
        let flags_set = p[0x38..0x50].iter().filter(|b| **b != 0).count();
        assert_eq!(flags_set, 2, "só +0x3A e +0x45 nos bytes de 0x38..0x50");
        assert_eq!(f32::from_le_bytes(p[0x54..0x58].try_into().unwrap()), 3.0);
        assert_eq!(u32::from_le_bytes(p[0x60..0x64].try_into().unwrap()), 9);
        assert_eq!(u32::from_le_bytes(p[0x64..0x68].try_into().unwrap()), 0, "nenhuma peça");
        assert_eq!(&p[0x68..0x70], &[0; 8], "ponteiro das peças só no endereço final");
        assert_eq!(&p[0xB4..0xB8], &(-1i32).to_le_bytes());
        assert_eq!(&p[0xB0..0xB4], &[0; 4], "sem hash de script");
        assert_eq!(g::fila_status(5), "tomado");
        assert!(g::fila_status(1).contains("ocupada"));
    }

    #[test]
    fn comando_car() {
        for t in ["/car", "/car sultan", "  /CAR adder", "/car\tbanshee"] {
            assert!(e_comando_car(t), "{t}");
        }
        for t in ["/cars", "/carro", "car sultan", "/dv", "", "/ca"] {
            assert!(!e_comando_car(t), "{t}");
        }
    }

    #[test]
    fn fila_cria_acha_por_perto_senta_e_esconde_o_que_nao_apaga() {
        let mut c = Carros::novo(Config { ligado: true, perto: false, ..Default::default() });
        let mut j = Falso { carregado: true, fila: true, fila_ocupada: 3, nao_apaga: true, ..Default::default() };
        c.pedir(Pedido::Criar { model: model_hash("sultan") });
        rodar(&mut c, &mut j, 0, 3000);
        assert!(j.criado, "ocupado 3x e depois tomou: {:?}", c.log);
        assert!(c.log.iter().any(|l| l.contains("nao tomou agora: status 1")), "{:?}", c.log);
        assert!(c.log.iter().any(|l| l.contains("fila 0x04ABE250 tomou o pedido")), "{:?}", c.log);
        assert_eq!(j.perto, 0, "GET_CLOSEST_VEHICLE só 10 s depois do personagem existir");
        rodar(&mut c, &mut j, 3050, 12_000);
        assert!(j.perto > 0, "sem tarefa procura mesmo com carro_procurar_perto = 0");
        assert!(c.log.iter().any(|l| l.contains("GET_CLOSEST_VEHICLE, ")), "{:?}", c.log);
        assert!(j.dentro, "{:?}", c.log);
        c.pedir(Pedido::Apagar);
        rodar(&mut c, &mut j, 12_050, 15_000);
        assert_eq!(j.apagou, 1);
        assert!(j.existe && j.invisivel, "o DELETE não tirou: invisível");
        assert!(j.movido.last().is_some_and(|p| p[2] < -100.0), "{:?}", j.movido);
        assert!(c.log.iter().any(|l| l.contains("escondido e esquecido")), "{:?}", c.log);
        assert!(c.meu.is_none(), "esquecido: o próximo /car não fica preso");
    }

    #[test]
    fn fila_desiste_com_o_ultimo_status() {
        let mut c = Carros::novo(Config { ligado: true, ..Default::default() });
        let mut j = Falso { carregado: true, fila: true, fila_ocupada: u32::MAX, ..Default::default() };
        c.pedir(Pedido::Criar { model: 7 });
        rodar(&mut c, &mut j, 0, 20_000);
        assert!(c.log.iter().any(|l| l.contains("nao tomou o pedido em 15 s (ultimo: status 1")), "{:?}", c.log);
        assert_eq!(c.log.iter().filter(|l| l.contains("nao tomou agora")).count(), 1, "mesmo motivo: uma linha só");
        assert!(c.trabalho.is_none());
    }

    #[test]
    fn carro_do_servidor_depois_do_car_recebe_o_jogador() {
        let mut c = Carros::novo(Config { remotos: true, ..Default::default() });
        let mut j = Falso { carregado: true, fila: true, ..Default::default() };
        rodar(&mut c, &mut j, 0, 10_000);
        c.pediu_car(10_000);
        let v = VeiculoServidor { id: 1024, modelo: "sultan".into(), pos: [14.0, 20.0, 5.0], heading_deg: 0.0 };
        c.servidor(std::slice::from_ref(&v));
        rodar(&mut c, &mut j, 10_050, 14_000);
        assert!(c.remotos[&1024].ent == Some(CARRO), "{:?}", c.log);
        assert!(j.dentro, "{:?}", c.log);
        assert!(c.log.iter().any(|l| l.contains("depois do /car")), "{:?}", c.log);
        // sem /car: um carro do servidor perto NÃO puxa o jogador
        let mut c = Carros::novo(Config { remotos: true, ..Default::default() });
        let mut j = Falso { carregado: true, fila: true, ..Default::default() };
        rodar(&mut c, &mut j, 0, 10_000);
        c.servidor(std::slice::from_ref(&v));
        rodar(&mut c, &mut j, 10_050, 14_000);
        assert!(c.remotos[&1024].ent == Some(CARRO));
        assert!(!j.dentro);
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
    fn gta5_para_gta6_por_nome_classe_e_hash() {
        let c = |n: &str| candidatos(n).join(",");
        // nome do GTA VI conhecido: sozinho
        assert_eq!(c("kamacho"), "kamacho");
        assert_eq!(c("sanchez"), "sanchez");
        assert_eq!(c("Akane"), "akane");
        // nome que existe nos dois jogos (os 327 do GTA VI): fica
        assert_eq!(c("sultan"), "sultan");
        assert_eq!(c("maverick"), "maverick");
        assert_eq!(c("seashark"), "seashark");
        // GTA V que o GTA VI não tem: o parecido do GTA VI, depois o kamacho (nunca o nome do GTA V, que o jogo recusa)
        assert_eq!(c("ADDER"), "italirsx,kamacho");
        assert_eq!(c("bati"), "sfb1000,kamacho");
        assert_eq!(c("baller"), "baller2,kamacho");
        assert_eq!(c("police"), "buffalo6,kamacho");
        assert_eq!(c("frogger"), "maverick,kamacho");
        // addon de servidor (ZTK): o próprio nome (pode existir), a classe pelo nome, o kamacho
        assert_eq!(c("x5custom"), "x5custom,kamacho");
        assert_eq!(c("cybrtrk"), "cybrtrk,kamacho");
        assert_eq!(c("lambo_huracan"), "lambo_huracan,sultan,kamacho");
        assert_eq!(c("hayabusa2"), "hayabusa2,sfb1000,kamacho");
        assert_eq!(c("barco_lancha"), "barco_lancha,squalo,kamacho");
        assert_eq!(c("NECTARPURO32T"), "nectarpuro32t,kamacho");
        // nome que o jogo não aceita (com '+'): só a reserva
        assert_eq!(c("NECTARFLAMENGO+hi"), "kamacho");
        assert_eq!(c(""), "kamacho");
        // hash joaat do FiveM (com e sem sinal): nome da tabela do GTA V
        let h = crate::cru::joaat("adder");
        assert_eq!(c(&(h as i32).to_string()), "italirsx,kamacho");
        assert_eq!(c(&h.to_string()), "italirsx,kamacho");
        assert_eq!(c(&(crate::cru::joaat("banshee") as i32).to_string()), "banshee");
        assert_eq!(c(&(crate::cru::joaat("kamacho") as i32).to_string()), "kamacho");
        // hash sem nome conhecido: kamacho
        assert_eq!(c("-12345"), "kamacho");
        // nome que um script passou por GetHashKey (ZTK: GetHashKey(data.spawn) no cliente, joaat no servidor)
        lembrar_nome("ZTKlegoTeste9");
        assert_eq!(c(&(crate::cru::joaat("ztklegoteste9") as i32).to_string()), "ztklegoteste9,kamacho");
        lembrar_nome("nome ruim;");
        assert!(nome_por_joaat(crate::cru::joaat("nome ruim;")).is_none());
        // tabelas geradas: ordenadas (busca binária), destino sempre um dos 327, chave nunca um dos 327
        assert!(GTA6_MODELOS.windows(2).all(|w| w[0] < w[1]));
        assert!(GTA5_PARA_GTA6.windows(2).all(|w| w[0].0 < w[1].0));
        for (g5, vi) in GTA5_PARA_GTA6 {
            assert!(existe_no_gta6(vi), "{g5} -> {vi}");
            assert!(!existe_no_gta6(g5), "{g5} já é do GTA VI: não precisa da tabela");
            assert!(modelo(vi).is_some());
        }
        // o que a pesquisa achou: annihilator/jetmax não estão nos arquivos do jogo; o kamacho (visto no jogo) está
        assert!(!existe_no_gta6("annihilator") && !existe_no_gta6("jetmax") && existe_no_gta6(PADRAO_GTA5));
        assert!(GTA5_PARA_GTA6.len() > 700 && GTA6_MODELOS.len() == 327);
        assert_eq!(nome_do_modelo(model_hash("kamacho")), "kamacho");
        assert_eq!(nome_do_modelo(model_hash("italirsx")), "italirsx");
    }

    #[test]
    fn carro_do_servidor_com_hash_do_gta5_cai_no_parecido_e_depois_no_kamacho() {
        // carros_gta5 = 0 (padrão): o nome vai como veio, sem troca
        let mut c = Carros::novo(Config { remotos: true, ..Default::default() });
        c.servidor(&[VeiculoServidor { id: 1031, modelo: "adder".into(), pos: [0.0; 3], heading_deg: 0.0 }]);
        assert_eq!(c.remotos[&1031].model, model_hash("adder"));
        assert!(c.remotos[&1031].reserva.is_empty());
        assert!(Config::default().set("carros_gta5", "1"));
        assert!(crate::servidor_cfg::do_servidor("carros_gta5"));
        let mut c = Carros::novo(Config { remotos: true, gta5: true, ..Default::default() });
        // o jogo não reconhece o italirsx (por exemplo): vai para o kamacho
        let mut j = Falso { carregado: true, fila: true, nao_veiculo: vec![model_hash("italirsx")], ..Default::default() };
        rodar(&mut c, &mut j, 0, 10_000);
        let h = crate::cru::joaat("adder") as i32;
        let v = VeiculoServidor { id: 1030, modelo: h.to_string(), pos: [14.0, 20.0, 5.0], heading_deg: 0.0 };
        c.servidor(std::slice::from_ref(&v));
        assert_eq!(c.remotos[&1030].model, model_hash("italirsx"));
        assert!(c.log.iter().any(|l| l.contains("-> tentar italirsx, kamacho")), "{:?}", c.log);
        rodar(&mut c, &mut j, 10_050, 14_000);
        assert!(c.log.iter().any(|l| l.contains("tentando kamacho")), "{:?}", c.log);
        assert_eq!(c.remotos[&1030].model, model_hash("kamacho"));
        assert_eq!(j.model, model_hash("kamacho"), "{:?}", c.log);
        assert!(c.remotos[&1030].ent == Some(CARRO), "{:?}", c.log);
        assert!(!j.dentro, "sem TaskWarpPedIntoVehicle não senta");
        // TaskWarpPedIntoVehicle(ped, 1030, -1) do servidor: senta no carro já existente
        assert!(c.pedir_sentar(Some(1030), -1, 14_050).contains("#1030"));
        assert_eq!(c.pedir_sentar(Some(1030), -1, 14_100), "pedido repetido (ignorado)");
        rodar(&mut c, &mut j, 14_050, 16_000);
        assert!(j.dentro, "{:?}", c.log);
        assert!(c.log.iter().any(|l| l.contains("carro do servidor #1030 no jogo")), "{:?}", c.log);
    }

    #[test]
    fn sentar_pedido_antes_do_carro_do_servidor_aparecer() {
        let mut c = Carros::novo(Config { remotos: true, ..Default::default() });
        let mut j = Falso { carregado: true, fila: true, ..Default::default() };
        rodar(&mut c, &mut j, 0, 10_000);
        // o evento do servidor chega antes do snapshot com o carro
        c.pedir_sentar(Some(1040), 0, 10_000);
        assert!(c.log.iter().any(|l| l.contains("assento 0 pedido")), "{:?}", c.log);
        let v = VeiculoServidor { id: 1040, modelo: "x5custom".into(), pos: [14.0, 20.0, 5.0], heading_deg: 0.0 };
        c.servidor(std::slice::from_ref(&v));
        rodar(&mut c, &mut j, 10_050, 14_000);
        assert!(j.dentro, "{:?}", c.log);
        // pedido para um carro que nunca aparece expira
        let mut c = Carros::novo(Config { remotos: true, ..Default::default() });
        c.pedir_sentar(Some(1050), -1, 0);
        rodar(&mut c, &mut j, 0, SENTAR_SERVIDOR_MS + 500);
        assert!(c.sentar_alvo.is_none());
        assert!(c.log.iter().any(|l| l.contains("#1050 nao apareceu")), "{:?}", c.log);
        // carros_remotos = 0: nada
        let mut c = Carros::novo(Config::default());
        assert!(c.pedir_sentar(Some(1060), -1, 0).contains("carros_remotos = 0"));
    }

    #[test]
    fn create_vehicle_do_script_nao_senta_ate_o_warp() {
        let mut c = Carros::novo(Config { ligado: true, ..Default::default() });
        let mut j = Falso { carregado: true, fila: true, nao_veiculo: vec![model_hash("cybrtrk")], ..Default::default() };
        rodar(&mut c, &mut j, 0, 10_000);
        let modelos: Vec<u64> = candidatos("cybrtrk").iter().filter_map(|n| modelo(n)).collect();
        assert!(c.pedir(Pedido::CriarEm { modelos, pos: [30.0, 40.0, 5.0], heading_rad: 1.0 }).starts_with("pedido: CreateVehicle"));
        rodar(&mut c, &mut j, 10_050, 14_000);
        assert!(c.log.iter().any(|l| l.contains("recusado pelo jogo; usando kamacho")), "{:?}", c.log);
        assert_eq!(j.pos_criada, Some([30.0, 40.0, 5.0]), "no ponto pedido, não na frente do jogador");
        assert!(c.meu.is_some(), "{:?}", c.log);
        assert!(!j.dentro, "CreateVehicle sozinho não põe o jogador dentro");
        c.pedir_sentar(None, -1, 14_050);
        rodar(&mut c, &mut j, 14_050, 16_000);
        assert!(j.dentro, "{:?}", c.log);
        // warp pedido enquanto o carro ainda nasce: senta quando aparecer
        let mut c = Carros::novo(Config { ligado: true, ..Default::default() });
        let mut j = Falso { carregado: true, fila: true, ..Default::default() };
        rodar(&mut c, &mut j, 0, 10_000);
        c.pedir(Pedido::CriarEm { modelos: vec![model_hash("kamacho")], pos: [1.0, 2.0, 3.0], heading_rad: 0.0 });
        rodar(&mut c, &mut j, 10_050, 10_200);
        assert_eq!(c.pedir_sentar(None, -1, 10_200), "sentar no carro do script");
        rodar(&mut c, &mut j, 10_250, 15_000);
        assert!(j.dentro, "{:?}", c.log);
        // nenhum modelo aceito: nada criado
        let mut c = Carros::novo(Config { ligado: true, ..Default::default() });
        let mut j = Falso { carregado: true, fila: true, nao_veiculo: vec![7, 8], ..Default::default() };
        c.pedir(Pedido::CriarEm { modelos: vec![7, 8], pos: [0.0; 3], heading_rad: 0.0 });
        rodar(&mut c, &mut j, 0, 2000);
        assert!(c.log.iter().any(|l| l.contains("nenhum destes e veiculo")), "{:?}", c.log);
        assert!(c.trabalho.is_none() && !j.criado);
    }

    #[test]
    fn veiculo_do_servidor_nasce_e_some() {
        let mut c = Carros::novo(Config { remotos: true, ..Default::default() });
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

    fn ext_carro(x: f32, motorista: bool, assento: i8) -> Option<Ext> {
        Some(Ext {
            corpo: 0,
            carro: Some(estado::Carro { modelo: model_hash("akane"), assento, motorista, pos: [x, 0.0, 1.0], rot: [0.0, 0.0, 0.3], vel: [10.0, 0.0, 0.0], estado: None }),
        })
    }

    #[test]
    fn jogador_remoto_no_carro_senta_anda_e_desce() {
        let mut c = Carros::novo(Config { jogadores: true, ..Default::default() });
        let mut j = Falso { carregado: true, token: true, bonecos: vec![(7, BONECO)], ..Default::default() };
        let mut t = 0;
        let mut x = 0.0;
        while t <= 3000 {
            if t % 100 == 0 {
                c.jogadores(&[(7, ext_carro(x, true, -1))], t);
                x += 1.0;
            }
            c.tick(&mut j, t);
            t += 50;
        }
        assert_eq!(j.pos_criada, Some([0.0, 0.0, 1.0]), "{:?}", c.log);
        assert_eq!(j.boneco_dentro, Some((-1i32) as u32 as u64), "motorista = _GET_DRIVER_SEAT_INDEX; {:?}", c.log);
        assert_eq!(j.no_carro, vec![7]);
        assert!(c.log.iter().any(|l| l.contains("sentado")));
        // o carro anda suave atrás das amostras (150 ms de atraso, 10 m/s)
        let ultimo = *j.movido.last().unwrap();
        assert!((ultimo[0] - (x - 1.0 - 1.5)).abs() < 1.2, "{ultimo:?} x={x}");
        assert!(j.movido.windows(2).all(|w| w[1][0] >= w[0][0] - 1e-3), "sem voltar para trás");
        assert!(j.chamadas.contains(&g::SET_ENTITY_ROTATION.0) && j.chamadas.contains(&g::SET_ENTITY_VELOCITY.0));
        // sai do carro: boneco desce, carro apagado
        c.jogadores(&[(7, Some(Ext::default()))], t);
        c.tick(&mut j, t + 50);
        c.tick(&mut j, t + 100);
        assert_eq!(j.boneco_dentro, None);
        assert!(j.no_carro.is_empty());
        assert_eq!(j.apagou, 1);
        assert!(c.resumo().contains("0 jogador(es) em carro"));
    }

    #[test]
    fn passageiro_usa_o_carro_do_motorista() {
        let mut c = Carros::novo(Config { jogadores: true, ..Default::default() });
        let mut j = Falso { carregado: true, token: true, ..Default::default() };
        let mut t = 0;
        while t <= 2000 {
            c.jogadores(&[(7, ext_carro(0.0, true, -1)), (8, ext_carro(0.5, false, 0))], t);
            c.tick(&mut j, t);
            t += 50;
        }
        assert_eq!(c.jogadores[&7].ent, Some(CARRO));
        assert_eq!(c.jogadores[&8].ent, Some(CARRO));
        assert!(c.jogadores[&7].dono && !c.jogadores[&8].dono);
        assert!(c.log.iter().any(|l| l.contains("mesmo carro")));
        // motorista sai: o passageiro vira dono e o carro fica
        c.jogadores(&[(8, ext_carro(0.5, false, 0))], t);
        c.tick(&mut j, t + 50);
        assert!(c.jogadores[&8].dono);
        assert_eq!(j.apagou, 0);
    }

    #[test]
    fn manda_o_proprio_carro_e_o_corpo() {
        let mut c = Carros::novo(Config { jogadores: true, corpo: true, ..Default::default() });
        let mut j = Falso { dentro: true, existe: true, model: 77, ped_local: [true, false, false, true], ..Default::default() };
        c.tick(&mut j, 0);
        let e = c.ext_local;
        assert_eq!(e.corpo, estado::CORPO_PULO | estado::CORPO_MIRA);
        let carro = e.carro.unwrap();
        assert_eq!((carro.modelo, carro.assento, carro.motorista), (77, -1, true));
        assert_eq!(carro.pos, [10.0, 20.0, 5.0]);
        assert_eq!(carro.rot[0], 0.5);
        assert!(c.log.iter().any(|l| l.contains("mandando: num")));
        j.dentro = false;
        c.tick(&mut j, 50);
        assert!(c.ext_local.carro.is_none());
    }

    #[test]
    fn pulo_remoto_vira_task_jump() {
        let mut c = Carros::novo(Config { pulo: true, ..Default::default() });
        let mut j = Falso { bonecos: vec![(7, BONECO)], ..Default::default() };
        let pulo = Some(Ext { corpo: estado::CORPO_PULO, carro: None });
        c.jogadores(&[(7, None)], 0);
        c.jogadores(&[(7, pulo)], 50);
        c.jogadores(&[(7, pulo)], 100);
        c.tick(&mut j, 100);
        c.tick(&mut j, 150);
        assert_eq!(j.pulou, 1, "uma vez por pulo");
    }

    #[test]
    fn pendentes_espera_com_60_e_tira_o_nosso() {
        assert_eq!(g::tabela(&[100, 0, 0, 0, 59, 0, 0, 0]), Some((100, 59)));
        assert_eq!(g::tabela(&[100, 0, 0, 0, 0xFF, 0, 0, 0]), Some((100, 100)), "passou da capacidade = cheia");
        assert_eq!(g::tabela(&[99, 0, 0, 0, 1, 0, 0, 0]), None, "outro formato");
        assert_eq!(g::tabela(&[100, 0, 0]), None);
        assert!(g::ha_espaco(None) && g::ha_espaco(Some((100, 59))) && !g::ha_espaco(Some((100, 60))));

        let mut c = Carros::novo(Config { ligado: true, ..Default::default() });
        let mut j = Falso { carregado: true, token: true, pend: Some((100, 60)), ..Default::default() };
        c.pedir(Pedido::Criar { model: model_hash("akane") });
        rodar(&mut c, &mut j, 0, 30_000);
        assert!(!j.criado, "com 60 na tabela nao cria (nem desiste)");
        assert!(c.trabalho.is_some());
        let esperas = c.log.iter().filter(|l| l.contains("pendentes: 60 veiculos")).count();
        assert!((5..=8).contains(&esperas), "log a cada 5 s: {esperas}");
        j.pend = Some((100, 12));
        j.listado = true;
        rodar(&mut c, &mut j, 30_050, 33_000);
        assert!(j.criado && c.log.iter().any(|l| l.contains("espaco de novo")));
        assert!(j.tirados.is_empty(), "antes de 3 s nao mexe");
        rodar(&mut c, &mut j, 33_050, 34_500);
        assert_eq!(j.tirados, vec![(CARRO, false)], "{:?}", c.log);
        assert!(c.log.iter().any(|l| l.contains("3 s depois de aparecer: tirado")));
        // apagar: tira antes (o Falso confere no apagar)
        j.listado = true;
        c.pedir(Pedido::Apagar);
        rodar(&mut c, &mut j, 34_550, 37_000);
        assert_eq!(j.apagou, 1);
        assert_eq!(j.tirados.len(), 2);
        assert!(c.resumo().contains("2 tirado(s)"));
    }

    #[test]
    fn pendentes_ver_e_desligado() {
        let mut c = Carros::novo(Config { ligado: true, pendentes: 2, ..Default::default() });
        let mut j = Falso { carregado: true, token: true, pend: Some((100, 1)), listado: true, ..Default::default() };
        c.pedir(Pedido::Criar { model: 9 });
        rodar(&mut c, &mut j, 0, 5000);
        assert_eq!(j.tirados, vec![(CARRO, true)]);
        assert!(c.log.iter().any(|l| l.contains("ver: deixado")));
        let mut c = Carros::novo(Config { ligado: true, pendentes: 0, ..Default::default() });
        let mut j = Falso { carregado: true, token: true, pend: Some((100, 99)), listado: true, ..Default::default() };
        c.pedir(Pedido::Criar { model: 9 });
        rodar(&mut c, &mut j, 0, 5000);
        assert!(j.criado && j.tirados.is_empty(), "desligado: cria e nao olha");
    }

    #[test]
    fn sem_chave_e_sem_rastreador_em_0_1_e_4_s() {
        let mut c = Carros::novo(Config { ligado: true, ..Default::default() });
        let mut j = Falso { carregado: true, token: true, ..Default::default() };
        c.pedir(Pedido::Criar { model: 9 });
        rodar(&mut c, &mut j, 0, 8000);
        let n = |j: &Falso, x: Nat| j.chamadas.iter().filter(|r| **r == x.0).count();
        assert_eq!(n(&j, g::SET_VEHICLE_NEEDS_KEYS), 3);
        assert_eq!(n(&j, g::SET_VEHICLE_NEVER_UNLOCKS), 3);
        assert_eq!(n(&j, g::SET_VEHICLE_DOORS_LOCKED), 3, "destrancado (1) junto");
        assert_eq!(n(&j, g::REMOVE_MOD_ITEM_FROM_VEHICLE), 2 * g::RASTREADORES.len(), "0 s e 4 s");
        assert!(c.log.iter().any(|l| l.contains("sem chave") && l.contains("sem rastreador")), "{:?}", c.log);
        // com carro_trancar escolhido: nao destranca por cima
        let mut c = Carros::novo(Config { ligado: true, trancar: Some(2), sem_rastreador: false, ..Default::default() });
        let mut j = Falso { carregado: true, token: true, ..Default::default() };
        c.pedir(Pedido::Criar { model: 9 });
        rodar(&mut c, &mut j, 0, 8000);
        assert_eq!(n(&j, g::SET_VEHICLE_DOORS_LOCKED), 1, "so o pedido do carro_trancar");
        assert_eq!(n(&j, g::REMOVE_MOD_ITEM_FROM_VEHICLE), 0);
        assert_eq!(n(&j, g::SET_VEHICLE_NEEDS_KEYS), 3);
    }

    #[test]
    fn get_closest_vehicle_so_10_s_depois_do_load() {
        let mut c = Carros::novo(Config { ligado: true, ..Default::default() });
        let mut j = Falso { carregado: true, token: true, tarefa_nunca: true, ..Default::default() };
        c.pedir(Pedido::Criar { model: 9 });
        rodar(&mut c, &mut j, 0, 9_900);
        assert!(j.criado);
        assert_eq!(j.perto, 0, "nada de GET_CLOSEST_VEHICLE antes de 10 s");
        assert!(c.log.iter().any(|l| l.contains("GET_CLOSEST_VEHICLE adiado")));
        rodar(&mut c, &mut j, 9_950, 11_000);
        assert!(j.perto >= 1 && c.meu.is_some(), "{:?}", c.log);
        // personagem sumiu (load) e voltou: espera de novo
        let mut c = Carros::novo(Config { ligado: true, perto: false, ..Default::default() });
        let mut j = Falso { carregado: true, token: true, tarefa_nunca: true, ..Default::default() };
        c.pedir(Pedido::Criar { model: 9 });
        rodar(&mut c, &mut j, 20_000, 40_000);
        assert_eq!(j.perto, 0, "carro_procurar_perto = 0: nunca");
        assert!(c.log.iter().any(|l| l.contains("nao apareceu")));
    }

    #[test]
    fn estado_do_carro_vai_e_e_aplicado() {
        // motorista: lê e manda
        let mut c = Carros::novo(Config { jogadores: true, ..Default::default() });
        let mut j = Falso { dentro: true, existe: true, model: 77, lataria: 0.6, pneus_furados: 0b10, preset: Some(0x25A2_17E7), ..Default::default() };
        c.tick(&mut j, 0);
        let st = c.ext_local.carro.unwrap().estado.unwrap();
        assert_eq!((st.lataria, st.motor, st.pneus, st.janelas, st.preset), (150, 250, 0b10, 0, 0x25A2_17E7));
        assert!(c.log.iter().any(|l| l.contains("estado do carro que dirigimos")));
        let antes = j.chamadas.len();
        c.tick(&mut j, 100);
        assert!(j.chamadas.len() - antes < 20, "estado so a cada 500 ms");
        // cópia do carro de outro: preset uma vez, pneu furado e lataria
        let mut c = Carros::novo(Config { jogadores: true, ..Default::default() });
        let mut j = Falso { carregado: true, token: true, bonecos: vec![(7, BONECO)], lataria: 1.0, ..Default::default() };
        let quer = EstadoCarro { pneus: 0b1, lataria: 100, preset: 0x1234, ..Default::default() };
        let mut t = 0;
        while t <= 3000 {
            let mut e = ext_carro(0.0, true, -1);
            e.as_mut().unwrap().carro.as_mut().unwrap().estado = Some(quer);
            c.jogadores(&[(7, e)], t);
            c.tick(&mut j, t);
            t += 50;
        }
        let n = |x: Nat| j.chamadas.iter().filter(|r| **r == x.0).count();
        assert_eq!(n(g::APPLY_VEHICLE_PRESET_BY_HASH), 1);
        assert_eq!(j.preset, Some(0x1234));
        assert_eq!(n(g::SET_VEHICLE_TYRE_BURST), 1, "uma vez (depois ja esta posto)");
        assert_eq!(n(g::SET_VEHICLE_BODY_HEALTH), 1);
        assert_eq!(j.pneus_furados, 0b1);
        assert!(c.log.iter().any(|l| l.contains("estado do carro do jogador 7")), "{:?}", c.log);
        // carro_estado = 0: nada
        let mut c = Carros::novo(Config { jogadores: true, estado: false, ..Default::default() });
        let mut j = Falso { dentro: true, existe: true, model: 77, ..Default::default() };
        c.tick(&mut j, 0);
        assert!(c.ext_local.carro.unwrap().estado.is_none());
    }
}
