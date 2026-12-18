//! v157: corpo "OTHER" da tela de personagem: qualquer ped comum do jogo (catálogo `npc_catalogo.rs`) como corpo do
//! personagem, em vez do Jason/Lucia.
//!
//! Duas coisas, com a mesma máquina (`Plano`, testável sem o jogo):
//! - PRÉVIA no palco (`SixmStagePed(id)`): cria um ped do modelo escolhido onde o jogador está (o palco segura o jogador
//!   lá), parado, sem colisão, de frente como o jogador; o jogador fica invisível enquanto a prévia aparece. Escolher
//!   outro modelo esconde o anterior (fica guardado: voltar a ele não cria de novo). `SixmStagePed(nil)` mostra o
//!   jogador de novo. NADA de troca de jogador na prévia (a troca de verdade tem limite por sessão).
//! - TROCA (`SixmSetPlayerModel(id)`, ao entrar no jogo): o ped da prévia daquele modelo (ou um novo, criado do lado
//!   do jogador) vira o jogador com CHANGE_PLAYER_PED, o mesmo caminho e os mesmos argumentos do protagonista.rs; o
//!   ped antigo fica escondido e parado em (4000, 4000, 2500), como o jogo faz com o protagonista de folga.
//!
//! Nativas (todas com hash conferido na imagem viva em `iniciar`; RVA/hash do catálogo VISE e do NativeDB do ViceHook,
//! as mesmas que o protagonista.rs/modelo.rs/spawn.rs já usam):
//! - CHANGE_PLAYER_PED 0x044FCEA0 (u8 jogador 0, Ped 2 células, BOOL, BOOL, BOOL): VISE player-swap §1.2 diz que serve
//!   para QUALQUER CPed (NPC também); ViceHook mediu no jogo com o protagonista. Com NPC: NÃO MEDIDO por nós.
//! - IS_MODEL_VALID 0x0445F9B0, IS_MODEL_A_PED 0x044604E0, HAS_MODEL_LOADED 0x044695E0, REQUEST_MODEL 0x04461060,
//!   GET_ENTITY_MODEL 0x03C0A460, GET_CLOSEST_PED 0x04BCA8C0 (modelo.rs/puppet.rs; células do VISE wardrobe §1.1).
//! - Criar: `spawn::create` (_CREATE_PED_OUTFIT_VARIANT com o token do programa; o caminho dos bonecos, visto
//!   funcionando no jogo). Achar o ped criado: GET_CLOSEST_PED perto do ponto, do modelo pedido, visto duas vezes.
//! - Esconder/mostrar: SET_ENTITY_VISIBLE / SET_ENTITY_COLLISION / FREEZE_ENTITY_POSITION; mover:
//!   _SET_ENTITY_COORDS_NO_OFFSET_DEFERRED; rumo: GET_/SET_ENTITY_HEADING (o par que o protagonista.rs usa).
//!
//! Guarda contra crash (igual à do protagonista.rs, arquivos próprios): `sixm-npc-guarda.txt` é gravado ANTES da primeira
//! chamada que cria ped ou troca o jogador e apagado 30 s depois do fim; se sobrar ao abrir, conta uma queda suspeita
//! da versão em `sixm-npc-caiu.txt`; com 2, o corpo OTHER fica desligado nesta versão (o Lua recebe false).

use crate::hud::Nat;
use crate::protagonista::{
    CHANGE_PLAYER_PED, FREEZE_ENTITY_POSITION, GET_ENTITY_COORDS, GET_ENTITY_HEADING, IS_ENTITY_DEAD, IS_PED_IN_ANY_VEHICLE, PLAYER_PED_ID,
    SET_ENTITY_COLLISION, SET_ENTITY_HEADING, SET_ENTITY_VISIBLE,
};
use std::sync::atomic::{AtomicU64, Ordering};

pub const IS_MODEL_VALID: Nat = Nat { nome: "IS_MODEL_VALID", hash: 0xF848_F103_C6D3_7271, rva: 0x0445_F9B0 };
pub const IS_MODEL_A_PED: Nat = Nat { nome: "IS_MODEL_A_PED", hash: 0x292E_8225_3C0F_6216, rva: 0x0446_04E0 };
pub const HAS_MODEL_LOADED: Nat = Nat { nome: "HAS_MODEL_LOADED", hash: 0x622A_2E49_ED7C_4747, rva: 0x0446_95E0 };
pub const REQUEST_MODEL: Nat = Nat { nome: "REQUEST_MODEL", hash: 0x9DB9_03CF_05D7_01C5, rva: 0x0446_1060 };
pub const GET_ENTITY_MODEL: Nat = Nat { nome: "GET_ENTITY_MODEL", hash: 0x6DEF_2C9A_2589_560C, rva: 0x03C0_A460 };
pub const GET_CLOSEST_PED: Nat = Nat { nome: "GET_CLOSEST_PED", hash: 0x5880_7E9B_3CC5_4789, rva: 0x04BC_A8C0 };
pub const SET_COORDS: Nat = Nat { nome: "_SET_ENTITY_COORDS_NO_OFFSET_DEFERRED", hash: 0x8A3B_B2FC_B350_7760, rva: 0x03CD_7220 };
/// v159b: onde está a cabeça do ped da prévia (foto do rosto centrada). VISE natives.1.0.2.1 + ViceHook NativeDB
/// (corroborated): (Entity 2 células, int osso, Vector3 deslocamento 2 células) -> Vector3. Hash conferido em `iniciar`;
/// sem ele, a foto usa a altura medida (`CABECA_ALTURA`).
pub const GET_PED_BONE_COORDS: Nat = Nat { nome: "GET_PED_BONE_COORDS", hash: 0xBF17_94B1_E83F_8039, rva: 0x04BC_BF70 };
/// Osso da cabeça: SKEL_Head do GTA V (31086). NÃO MEDIDO no VI: o resultado só vale se cair onde uma cabeça pode estar
/// (`cabeca_plausivel`); senão, a altura medida.
pub const OSSO_CABECA: u64 = 31086;
/// A cabeça fica tanto acima das coordenadas do ped (a altura que a câmera do rosto usava no v157).
pub const CABECA_ALTURA: f32 = 0.62;
/// As nativas da cabeça e da câmera final (para a foto); conferidas à parte: sem elas o corpo OTHER segue.
/// As mesmas do camera.rs (hash/RVA do VISE; células medidas lá: COORD/ROT devolvem Vector3, FOV f32 na célula 0).
pub const CAM_COORD: Nat = Nat { nome: "GET_FINAL_RENDERED_CAM_COORD", hash: 0x13D4_BE90_ACAD_1FDA, rva: 0x03CD_2F10 };
pub const CAM_ROT: Nat = Nat { nome: "GET_FINAL_RENDERED_CAM_ROT", hash: 0x7A22_D935_9FD9_7A42, rva: 0x03CD_3090 };
pub const CAM_FOV: Nat = Nat { nome: "GET_FINAL_RENDERED_CAM_FOV", hash: 0xE1AF_7095_FB50_8868, rva: 0x03CD_2FD0 };
pub const CABECA_NATIVAS: [Nat; 4] = [GET_PED_BONE_COORDS, CAM_COORD, CAM_ROT, CAM_FOV];
/// v161b: o ped da prévia quieto (VISE + ViceHook NativeDB, corroborated; células: Entity = 2, BOOL = 1). Mesmo hash/RVA do
/// historia_save.rs (CLEAR_PED_TASKS_IMMEDIATELY, 4 células).
pub const CLEAR_PED_TASKS_IMMEDIATELY: Nat = Nat { nome: "CLEAR_PED_TASKS_IMMEDIATELY", hash: 0x834C_DF67_555C_B075, rva: 0x044B_D5C0 };
pub const SET_BLOCKING_OF_NON_TEMPORARY_EVENTS: Nat = Nat { nome: "SET_BLOCKING_OF_NON_TEMPORARY_EVENTS", hash: 0x9268_240B_6075_56B2, rva: 0x04BD_5CB0 };
pub const TASK_CLEAR_LOOK_AT: Nat = Nat { nome: "TASK_CLEAR_LOOK_AT", hash: 0x4E64_6976_F07F_B0E2, rva: 0x044B_D2A0 };
pub const QUIETO_NATIVAS: [Nat; 3] = [CLEAR_PED_TASKS_IMMEDIATELY, SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, TASK_CLEAR_LOOK_AT];

/// Uma leitura da câmera que está na tela: (relógio ms, posição, rotação em graus (ordem 2), fov vertical em graus).
pub type Amostra = (u64, [f32; 3], [f32; 3], f32);
pub const AMOSTRAS: usize = 8;

/// O osso da cabeça (`v`) é de uma cabeça de verdade em relação às coordenadas do ped (`c`)?
pub fn cabeca_plausivel(c: [f32; 3], v: [f32; 3]) -> bool {
    v.iter().all(|x| x.is_finite()) && (0.35..=1.1).contains(&(v[2] - c[2])) && ((v[0] - c[0]).powi(2) + (v[1] - c[1]).powi(2)).sqrt() < 0.45
}

fn vetor(r: [u64; 4]) -> [f32; 3] {
    [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)]
}

pub const TODAS: [Nat; 17] = [
    CHANGE_PLAYER_PED,
    PLAYER_PED_ID,
    GET_ENTITY_COORDS,
    GET_ENTITY_HEADING,
    SET_ENTITY_HEADING,
    IS_ENTITY_DEAD,
    IS_PED_IN_ANY_VEHICLE,
    SET_ENTITY_VISIBLE,
    FREEZE_ENTITY_POSITION,
    SET_ENTITY_COLLISION,
    IS_MODEL_VALID,
    IS_MODEL_A_PED,
    HAS_MODEL_LOADED,
    REQUEST_MODEL,
    GET_ENTITY_MODEL,
    GET_CLOSEST_PED,
    SET_COORDS,
];

pub const GUARDA_ARQUIVO: &str = "sixm-npc-guarda.txt";
pub const CAIU_ARQUIVO: &str = "sixm-npc-caiu.txt";

pub type Ped = [u64; 2];

/// Onde o jogo deixa o protagonista de folga (ViceHook `docs/research/player-model.md`, medido por eles).
pub const ESCONDERIJO: [f32; 3] = [4000.0, 4000.0, 2500.0];
/// O ped novo nasce a tanto do jogador (x), para o GET_CLOSEST_PED achar ele e não o jogador (modelo.rs).
pub const AFASTAR_M: f32 = 1.5;
pub const PROCURA_RAIO: f32 = 3.0;
pub const PASSO_MS: u64 = 150;
pub const SEGURA_MS: u64 = 400;
pub const CARREGAR_MS: u64 = 20_000;
pub const CRIAR_MS: u64 = 15_000;
pub const PROCURAR_MS: u64 = 10_000;
pub const ESPERA_TROCA_MS: u64 = 2_000;
pub const ACABAMENTO_MS: u64 = 3_000;
pub const DEVOLVER_M: f32 = 3.0;
/// Peds criados por sessão (os segura-tarefa do spawn.rs são 96 no total, divididos com bonecos e carros).
pub const CRIADOS_MAX: u32 = 24;
/// v163: com `mods\sixm-modo-fotos.txt` a sessão é só para tirar fotos: 80 peds, sobram 16 segura-tarefa
/// (de 96) para carros e outros jogadores.
pub const CRIADOS_MAX_FOTOS: u32 = 80;
pub const MODO_FOTOS_ARQUIVO: &str = "sixm-modo-fotos.txt";
pub const PEDIDOS_TROCA_MAX: u8 = 2;
pub const TROCAS_SESSAO_MAX: u8 = 2;

/// O modelo que é o corpo do jogador agora (0 = nenhum: protagonista). Para a loja de roupas e o Lua.
static ATIVO: AtomicU64 = AtomicU64::new(0);
pub fn ativo() -> Option<u64> {
    match ATIVO.load(Ordering::Acquire) {
        0 => None,
        m => Some(m),
    }
}
#[cfg_attr(not(windows), allow(dead_code))]
fn anotar_ativo(m: Option<u64>) {
    ATIVO.store(m.unwrap_or(0), Ordering::Release);
}

pub trait Jogo {
    fn handler_atual(&mut self) -> u64;
    fn trocando(&mut self) -> bool;
    fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4];
    fn mover(&mut self, ped: Ped, p: [f32; 3]);
    /// `spawn::create`: Ok(true) = o jogo aceitou (o ped chega uns quadros depois); Ok(false) = este script não tem o
    /// token (tenta no próximo tick); Err = recusado.
    fn criar(&mut self, modelo: u64, pos: [f32; 3]) -> Result<bool, String>;
    /// GET_CLOSEST_PED (o mais perto de `pos` em `raio`).
    fn mais_perto(&mut self, pos: [f32; 3], raio: f32) -> Option<Ped>;
    fn guarda(&mut self, texto: &str) -> bool;
}

fn vazio(p: Ped) -> bool {
    p[0] == 0 && p[1] == 0
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn coords(j: &mut dyn Jogo, p: Ped) -> Option<[f32; 3]> {
    let r = j.chamar(GET_ENTITY_COORDS, &[p[0], p[1], 1]);
    let v = [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)];
    (v.iter().all(|c| c.is_finite()) && (v[0].abs() > 2.0 || v[1].abs() > 2.0)).then_some(v)
}

fn rumo(j: &mut dyn Jogo, p: Ped) -> f32 {
    let h = f32::from_bits(j.chamar(GET_ENTITY_HEADING, &[p[0], p[1]])[0] as u32);
    if h.is_finite() { h } else { 0.0 }
}

fn modelo_de(j: &mut dyn Jogo, p: Ped) -> u64 {
    j.chamar(GET_ENTITY_MODEL, &[p[0], p[1]])[0]
}

/// visível + colisão + solto (`mostrar`) ou o contrário.
fn mostrar(j: &mut dyn Jogo, p: Ped, sim: bool, colisao: bool) {
    j.chamar(SET_ENTITY_VISIBLE, &[p[0], p[1], sim as u64]);
    j.chamar(SET_ENTITY_COLLISION, &[p[0], p[1], colisao as u64, 0, 0]);
    j.chamar(FREEZE_ENTITY_POSITION, &[p[0], p[1], (!sim || !colisao) as u64]);
}

pub fn nome(m: u64) -> String {
    crate::npc_catalogo::MODELOS.iter().find(|x| x.1 == m).map_or_else(|| format!("{m:#018x}"), |x| x.0.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fase {
    Validar,
    Carregar { ate: u64 },
    Criar { pos: [f32; 3], ate: u64 },
    Procurar { pos: [f32; 3], visto: Option<Ped>, ate: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Troca {
    Preparar,
    Conferir { ped: Ped, desde: u64 },
    Acabar { ped: Ped, desde: u64 },
}

/// Estado da prévia para o Lua.
#[derive(Clone, Debug, PartialEq)]
pub enum Estado {
    Nenhum,
    Carregando,
    Pronto,
    Falhou(String),
}

#[derive(Default)]
pub struct Plano {
    /// Modelo pedido para a prévia (None = o jogador).
    previa: Option<u64>,
    /// Modelo pedido para virar o jogador.
    troca: Option<u64>,
    /// Peds criados por nós (modelo, ped).
    peds: Vec<(u64, Ped)>,
    /// O que aparece no palco agora.
    mostrado: Option<(u64, Ped)>,
    criando: Option<(u64, Fase)>,
    troca_fase: Option<Troca>,
    falhou: Option<(u64, String)>,
    criados: u32,
    /// limite de `criados` nesta sessão (0 = CRIADOS_MAX)
    pub limite: u32,
    pedidos_troca: u8,
    trocas: u8,
    antigo: Option<Ped>,
    onde: Option<([f32; 3], f32)>,
    ultimo: u64,
    segura: u64,
    jogador_escondido: bool,
    guarda_gravada: bool,
    pub terminou_mexendo: bool,
    pub ativo: Option<u64>,
    pub log: Vec<String>,
    /// v159b: nativas da cabeça/câmera conferidas (foto centrada)
    pub ler_cabeca: bool,
    /// v159b: a cabeça do ped da prévia (true = do osso; false = altura medida)
    pub cabeca: Option<([f32; 3], bool)>,
    /// v159b: últimas leituras da câmera na tela, com a prévia aparecendo
    pub camera: Vec<Amostra>,
    /// v159b: guardar todos os peds da prévia longe (fim do palco)
    guardar: bool,
    /// v161b: o ped da prévia está no lugar do jogador (palco), parado
    pub no_lugar: bool,
    /// v161b: nativas para deixar o ped quieto conferidas; o ped que já foi acalmado
    pub ler_quieto: bool,
    quieto: Option<Ped>,
}

/// v161b: o que a foto do rosto precisa saber do palco.
#[derive(Clone, Debug, PartialEq)]
pub struct Cena {
    pub cabeca: [f32; 3],
    pub modelo: u64,
    pub no_lugar: bool,
    pub camera: Vec<Amostra>,
}

impl Plano {
    pub fn pedir_previa(&mut self, m: Option<u64>) {
        if self.previa != m {
            self.log.push(format!("npc: previa {}", m.map_or("do jogador".into(), nome)));
        }
        self.previa = m;
        if self.falhou.as_ref().is_some_and(|(f, _)| Some(*f) != m) {
            self.falhou = None;
        }
    }

    pub fn pedir_troca(&mut self, m: u64) {
        self.log.push(format!("npc: pedido para virar {}", nome(m)));
        self.troca = Some(m);
        self.troca_fase = None;
        self.pedidos_troca = 0;
    }

    /// v159b: o palco acabou (soltou, ou nunca ligou): nada de prévia. Esconde e guarda longe os peds da prévia e mostra o
    /// jogador de novo, mesmo que o Lua não tenha pedido `SixmStagePed(nil)` (v159c: o último ped das fotos ficou no palco
    /// e o jogador invisível entrou no jogo com ele atrás). Não mexe numa troca em andamento.
    pub fn sem_palco(&mut self) {
        if self.troca.is_some() {
            return;
        }
        if self.previa.is_some() || self.mostrado.is_some() || self.jogador_escondido || self.criando.is_some() {
            self.log.push("npc: palco acabou: previa apagada, jogador visivel".into());
            self.previa = None;
            self.criando = None;
            self.guardar = true;
        }
    }

    /// v159b: a cabeça do ped que aparece no palco (para a câmera e o recorte da foto).
    pub fn cabeca_agora(&self) -> Option<([f32; 3], u64)> {
        let m = self.mostrado?.0;
        self.cabeca.map(|c| (c.0, m))
    }

    /// v161b: a cena para a foto (None sem ped da prévia aparecendo).
    pub fn cena(&self) -> Option<Cena> {
        let (cabeca, modelo) = self.cabeca_agora()?;
        Some(Cena { cabeca, modelo, no_lugar: self.no_lugar, camera: self.camera.clone() })
    }

    pub fn ocupado(&self) -> bool {
        self.troca.is_some() || self.criando.is_some()
    }

    /// A câmera de descida segura o último plano enquanto a troca não aparece (como o protagonista).
    pub fn segura_camera(&self) -> bool {
        self.troca.is_some() && !matches!(self.troca_fase, Some(Troca::Acabar { .. }))
    }

    pub fn estado(&self, m: u64) -> Estado {
        if let Some((f, w)) = &self.falhou {
            if *f == m {
                return Estado::Falhou(w.clone());
            }
        }
        if self.mostrado.is_some_and(|(x, _)| x == m) {
            return Estado::Pronto;
        }
        if self.previa == Some(m) || self.criando.is_some_and(|(x, _)| x == m) {
            return Estado::Carregando;
        }
        Estado::Nenhum
    }

    fn gravar_guarda(&mut self, j: &mut dyn Jogo, o_que: &str) -> bool {
        if self.guarda_gravada {
            return true;
        }
        if j.guarda(o_que) {
            self.guarda_gravada = true;
            true
        } else {
            self.log.push("npc: RECUSADO: nao deu para gravar o arquivo de guarda contra crash".into());
            false
        }
    }

    /// Acabou de mexer no jogo: a guarda sai `GUARDA_SEGUNDOS` depois (se o jogo seguir vivo).
    fn mexeu(&mut self) {
        if self.guarda_gravada {
            self.guarda_gravada = false;
            self.terminou_mexendo = true;
        }
    }

    fn falhar(&mut self, m: u64, why: String) {
        self.log.push(format!("npc: {} nao serviu: {why}", nome(m)));
        self.falhou = Some((m, why));
        self.criando = None;
        self.mexeu();
        if self.previa == Some(m) {
            self.previa = None;
        }
        if self.troca == Some(m) {
            self.troca = None;
            self.troca_fase = None;
        }
    }

    pub fn tick(&mut self, agora: u64, j: &mut dyn Jogo) {
        if self.previa.is_none() && self.troca.is_none() && self.mostrado.is_none() && self.criando.is_none() && !self.jogador_escondido && !self.guardar {
            return;
        }
        if agora < self.ultimo + PASSO_MS && !matches!(self.criando, Some((_, Fase::Criar { .. }))) {
            return;
        }
        if j.handler_atual() == 0 || j.trocando() {
            return;
        }
        let eu = j.chamar(PLAYER_PED_ID, &[]);
        let eu: Ped = [eu[0], eu[1]];
        if vazio(eu) {
            return;
        }
        self.ultimo = agora;
        if self.troca.is_some() {
            self.tick_troca(agora, j, eu);
            return;
        }
        // Prévia: o que aparece mudou?
        if self.mostrado.map(|(m, _)| m) != self.previa {
            if let Some((m, p)) = self.mostrado.take() {
                self.no_lugar = false;
                self.cabeca = None;
                mostrar(j, p, false, false);
                self.log.push(format!("npc: previa de {} escondida", nome(m)));
            }
            match self.previa {
                None => {
                    self.cabeca = None;
                    self.no_lugar = false;
                    self.camera.clear();
                    if self.jogador_escondido {
                        j.chamar(SET_ENTITY_VISIBLE, &[eu[0], eu[1], 1]);
                        self.jogador_escondido = false;
                        self.log.push("npc: o jogador aparece de novo no palco".into());
                    }
                    self.criando = None;
                }
                Some(m) => {
                    if let Some(p) = self.peds.iter().find(|x| x.0 == m).map(|x| x.1) {
                        self.mostrado = Some((m, p));
                        self.segura = 0;
                        self.log.push(format!("npc: previa de {} (ja criado)", nome(m)));
                    } else if self.criando.map(|(x, _)| x) != Some(m) {
                        self.criando = Some((m, Fase::Validar));
                    }
                }
            }
        }
        if std::mem::take(&mut self.guardar) {
            for (_, p) in self.peds.clone() {
                mostrar(j, p, false, false);
                j.mover(p, ESCONDERIJO);
            }
            j.chamar(SET_ENTITY_VISIBLE, &[eu[0], eu[1], 1]);
            self.jogador_escondido = false;
        }
        if let Some((m, _)) = self.criando {
            if let Some(p) = self.tick_criar(agora, j, eu) {
                self.peds.push((m, p));
                self.mexeu();
                if self.previa == Some(m) {
                    self.mostrado = Some((m, p));
                    self.segura = 0;
                    self.log.push(format!("npc: previa de {} pronta no palco", nome(m)));
                } else {
                    mostrar(j, p, false, false);
                }
            }
        }
        // Segura a prévia no lugar do jogador; o jogador invisível.
        if let Some((_, p)) = self.mostrado {
            if agora >= self.segura + SEGURA_MS {
                self.segura = agora;
                j.chamar(SET_ENTITY_VISIBLE, &[eu[0], eu[1], 0]);
                self.jogador_escondido = true;
                // v161b: MEDIDO no v161c: o ped ficava a 1,5 m do palco (onde nasceu): descongelado, movido (deferred) e
                // congelado de novo no MESMO tick, o movimento nunca acontecia. Agora: solto até chegar (confere no
                // próximo passo) e só congela no lugar.
                let mut no_lugar = false;
                if let Some(c) = coords(j, eu) {
                    if coords(j, p).is_none_or(|q| dist(q, c) > 0.3) {
                        j.chamar(FREEZE_ENTITY_POSITION, &[p[0], p[1], 0]);
                        j.mover(p, c);
                        self.segura = agora.saturating_sub(SEGURA_MS) + PASSO_MS;
                    } else {
                        no_lugar = true;
                    }
                    let h = rumo(j, eu);
                    j.chamar(SET_ENTITY_HEADING, &[p[0], p[1], h.to_bits() as u64]);
                }
                j.chamar(SET_ENTITY_VISIBLE, &[p[0], p[1], 1]);
                j.chamar(SET_ENTITY_COLLISION, &[p[0], p[1], 0, 0, 0]);
                if no_lugar {
                    j.chamar(FREEZE_ENTITY_POSITION, &[p[0], p[1], 1]);
                }
                self.no_lugar = no_lugar;
                // v161b: parado e olhando para a frente (a câmera do rosto fica na frente dele): sem tarefas, sem reagir,
                // sem virar a cabeça (foto 5 do v161c olhava para o lado)
                if self.ler_quieto {
                    if self.quieto != Some(p) {
                        self.quieto = Some(p);
                        j.chamar(CLEAR_PED_TASKS_IMMEDIATELY, &[p[0], p[1], 0, 0]);
                        j.chamar(SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &[p[0], p[1], 1]);
                    }
                    j.chamar(TASK_CLEAR_LOOK_AT, &[p[0], p[1]]);
                }
                // v159b: onde a cabeça está (a câmera do rosto mira nela; a foto recorta em volta dela)
                if let Some(c) = coords(j, p) {
                    let osso = if self.ler_cabeca { Some(vetor(j.chamar(GET_PED_BONE_COORDS, &[p[0], p[1], OSSO_CABECA, 0, 0]))) } else { None };
                    let novo = match osso.filter(|v| cabeca_plausivel(c, *v)) {
                        Some(v) => (v, true),
                        None => ([c[0], c[1], c[2] + CABECA_ALTURA], false),
                    };
                    if self.cabeca.is_none_or(|x| x.1 != novo.1) {
                        self.log.push(format!(
                            "npc: cabeca de {} em ({:.2}, {:.2}, {:.2}) {}",
                            self.mostrado.map_or(String::new(), |x| nome(x.0)),
                            novo.0[0], novo.0[1], novo.0[2],
                            if novo.1 { "pelo osso 31086 (SKEL_Head)".to_string() } else { format!("pela altura medida (+{CABECA_ALTURA} m; osso {osso:?} fora do lugar)") }
                        ));
                    }
                    self.cabeca = Some(novo);
                }
            }
        }
        // v159b: a câmera na tela, a cada passo, com a prévia aparecendo (a foto espera ela parar)
        if self.ler_cabeca && self.mostrado.is_some() {
            let pos = vetor(j.chamar(CAM_COORD, &[]));
            let rot = vetor(j.chamar(CAM_ROT, &[2]));
            let fov = f32::from_bits(j.chamar(CAM_FOV, &[])[0] as u32);
            if pos.iter().chain(rot.iter()).all(|x| x.is_finite()) && fov.is_finite() {
                self.camera.push((agora, pos, rot, fov));
                if self.camera.len() > AMOSTRAS {
                    self.camera.remove(0);
                }
            }
        }
    }

    /// Um passo da criação do modelo em `self.criando`. Devolve o ped quando achado.
    pub fn limite_criados(&self) -> u32 {
        if self.limite == 0 { CRIADOS_MAX } else { self.limite.min(CRIADOS_MAX_FOTOS) }
    }

    fn tick_criar(&mut self, agora: u64, j: &mut dyn Jogo, eu: Ped) -> Option<Ped> {
        let (m, fase) = self.criando?;
        match fase {
            Fase::Validar => {
                if crate::npc_catalogo::MODELOS.iter().all(|x| x.1 != m) {
                    self.falhar(m, "not in the catalogue".into());
                    return None;
                }
                let lim = self.limite_criados();
                if self.criados >= lim {
                    self.falhar(m, format!("limit of {lim} new bodies in this session (restart the game)"));
                    return None;
                }
                let valido = j.chamar(IS_MODEL_VALID, &[m])[0] & 1 != 0;
                let ped = j.chamar(IS_MODEL_A_PED, &[m])[0] & 1 != 0;
                if !valido || !ped {
                    self.falhar(m, format!("this game build does not have it (IS_MODEL_VALID {valido}, IS_MODEL_A_PED {ped})"));
                    return None;
                }
                j.chamar(REQUEST_MODEL, &[m]);
                self.log.push(format!("npc: {} valido; carregando", nome(m)));
                self.criando = Some((m, Fase::Carregar { ate: agora + CARREGAR_MS }));
            }
            Fase::Carregar { ate } => {
                if j.chamar(HAS_MODEL_LOADED, &[m])[0] & 1 != 0 {
                    let Some(c) = coords(j, eu) else { return None };
                    if !self.gravar_guarda(j, &format!("criando {}", nome(m))) {
                        self.falhar(m, "crash guard file".into());
                        return None;
                    }
                    let pos = [c[0] + AFASTAR_M, c[1], c[2]];
                    self.criando = Some((m, Fase::Criar { pos, ate: agora + CRIAR_MS }));
                } else if agora > ate {
                    self.falhar(m, format!("the model did not load in {} s", CARREGAR_MS / 1000));
                } else {
                    j.chamar(REQUEST_MODEL, &[m]);
                }
            }
            Fase::Criar { pos, ate } => {
                if agora > ate {
                    self.falhar(m, format!("no game script created the ped in {} s", CRIAR_MS / 1000));
                    return None;
                }
                match j.criar(m, pos) {
                    Ok(true) => {
                        self.criados += 1;
                        self.log.push(format!("npc: o jogo aceitou criar {} ({}/{} nesta sessao)", nome(m), self.criados, self.limite_criados()));
                        self.criando = Some((m, Fase::Procurar { pos, visto: None, ate: agora + PROCURAR_MS }));
                    }
                    Ok(false) => {}
                    Err(w) => self.falhar(m, format!("creation refused: {w}")),
                }
            }
            Fase::Procurar { pos, visto, ate } => {
                if agora > ate {
                    self.falhar(m, format!("the new ped did not appear in {} s", PROCURAR_MS / 1000));
                    return None;
                }
                let conhecidos: Vec<Ped> = self.peds.iter().map(|x| x.1).collect();
                let achado = j.mais_perto(pos, PROCURA_RAIO).filter(|p| *p != eu && !conhecidos.contains(p) && !vazio(*p));
                let achado = achado.filter(|p| modelo_de(j, *p) == m);
                if achado.is_some() && achado == visto {
                    let p = achado.unwrap();
                    self.criando = None;
                    return Some(p);
                }
                self.criando = Some((m, Fase::Procurar { pos, visto: achado, ate }));
            }
        }
        None
    }

    fn fim_troca(&mut self, l: String) {
        self.log.push(l);
        self.troca = None;
        self.troca_fase = None;
        self.mexeu();
    }

    fn tick_troca(&mut self, agora: u64, j: &mut dyn Jogo, eu: Ped) {
        let Some(m) = self.troca else { return };
        match self.troca_fase {
            Some(Troca::Conferir { ped, desde }) => {
                let agora_eu = j.chamar(PLAYER_PED_ID, &[]);
                if [agora_eu[0], agora_eu[1]] == ped {
                    self.log.push(format!("npc: CHANGE_PLAYER_PED feito: o jogador agora e {} ({} ms)", nome(m), agora.saturating_sub(desde)));
                    self.troca_fase = Some(Troca::Acabar { ped, desde: agora });
                    self.peds.retain(|x| x.1 != ped);
                    self.mostrado = None;
                    self.previa = None;
                    self.jogador_escondido = false;
                } else if agora >= desde + ESPERA_TROCA_MS {
                    if self.pedidos_troca >= PEDIDOS_TROCA_MAX {
                        mostrar(j, ped, false, false);
                        j.chamar(SET_ENTITY_VISIBLE, &[eu[0], eu[1], 1]);
                        // v159b: o Lua vê 'failed' na hora (antes esperava 30 s) e a prévia não volta por cima do jogador
                        self.falhou = Some((m, "the game did not switch the player to this body".into()));
                        self.jogador_escondido = false;
                        self.mostrado = None;
                        self.previa = None;
                        self.fim_troca(format!("npc: o jogo nao trocou o jogador para {} depois de {} pedido(s); segue o corpo de antes", nome(m), self.pedidos_troca));
                    } else {
                        self.troca_fase = Some(Troca::Preparar);
                    }
                }
                return;
            }
            Some(Troca::Acabar { ped, desde }) => {
                mostrar(j, eu, true, true);
                if let Some(old) = self.antigo.filter(|o| *o != eu) {
                    mostrar(j, old, false, false);
                    j.mover(old, ESCONDERIJO);
                }
                if let Some((p, h)) = self.onde {
                    if coords(j, eu).is_some_and(|c| dist(c, p) > DEVOLVER_M) {
                        j.mover(eu, p);
                        j.chamar(SET_ENTITY_HEADING, &[eu[0], eu[1], h.to_bits() as u64]);
                    }
                }
                if agora >= desde + ACABAMENTO_MS {
                    let _ = ped;
                    // só agora (o Lua espera isto para soltar o palco: antes, o "devolver" acima brigaria com ele)
                    self.ativo = Some(m);
                    // v159b: os outros peds da prévia (escondidos no palco) vão para longe
                    self.guardar = true;
                    self.fim_troca(format!("npc: pronto: o corpo do jogador e {}", nome(m)));
                }
                return;
            }
            _ => {}
        }
        if self.ativo == Some(m) && modelo_de(j, eu) == m {
            self.fim_troca(format!("npc: ja e {} (nada a trocar)", nome(m)));
            return;
        }
        if self.trocas >= TROCAS_SESSAO_MAX {
            let l = format!("npc: limite de {TROCAS_SESSAO_MAX} trocas de corpo nesta sessao; {} recusado", nome(m));
            self.falhou = Some((m, "limit of body changes in this session".into()));
            self.fim_troca(l);
            return;
        }
        // morto / no carro: espera
        if j.chamar(IS_ENTITY_DEAD, &[eu[0], eu[1]])[0] as u8 != 0 || j.chamar(IS_PED_IN_ANY_VEHICLE, &[eu[0], eu[1], 0, 0, 0])[0] & 1 != 0 {
            return;
        }
        // o ped do modelo: o da prévia (ou um que criamos antes), senão cria um do lado
        let ped = self.peds.iter().find(|x| x.0 == m).map(|x| x.1).filter(|p| modelo_de(j, *p) == m);
        let Some(ped) = ped else {
            if self.criando.map(|(x, _)| x) != Some(m) {
                self.criando = Some((m, Fase::Validar));
            }
            if let Some(p) = self.tick_criar(agora, j, eu) {
                self.peds.push((m, p));
                mostrar(j, p, false, false);
            }
            return;
        };
        if self.onde.is_none() || self.antigo != Some(eu) {
            if let Some(c) = coords(j, eu) {
                self.onde = Some((c, rumo(j, eu)));
            }
            self.antigo = Some(eu);
        }
        if !self.gravar_guarda(j, &format!("CHANGE_PLAYER_PED -> {}", nome(m))) {
            self.falhou = Some((m, "crash guard file".into()));
            self.fim_troca("npc: troca recusada (guarda)".into());
            return;
        }
        mostrar(j, ped, true, true);
        if let Some((p, h)) = self.onde {
            j.mover(ped, p);
            j.chamar(SET_ENTITY_HEADING, &[ped[0], ped[1], h.to_bits() as u64]);
        }
        // Argumentos do próprio jogo (ViceHook: programa 0x96db713f), os mesmos do protagonista.rs.
        let r = j.chamar(CHANGE_PLAYER_PED, &[0, ped[0], ped[1], 0, 1, 0]);
        self.pedidos_troca += 1;
        self.trocas += 1;
        self.troca_fase = Some(Troca::Conferir { ped, desde: agora });
        self.log.push(format!("npc: CHANGE_PLAYER_PED -> {} ({}/{PEDIDOS_TROCA_MAX}, resposta {})", nome(m), self.pedidos_troca, r[0] as u8));
    }

    /// A cada tanto (sem pedido): o corpo do jogador ainda é o NPC? (o protagonista.rs pode trocar de volta)
    pub fn conferir_ativo(&mut self, j: &mut dyn Jogo) {
        let Some(m) = self.ativo else { return };
        if self.troca.is_some() || j.handler_atual() == 0 || j.trocando() {
            return;
        }
        let eu = j.chamar(PLAYER_PED_ID, &[]);
        if vazio([eu[0], eu[1]]) {
            return;
        }
        let agora = modelo_de(j, [eu[0], eu[1]]);
        if agora != 0 && agora != m {
            self.log.push(format!("npc: o corpo do jogador nao e mais {} ({agora:#x}); corpo OTHER desligado", nome(m)));
            self.ativo = None;
        }
    }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    static PRONTO: AtomicBool = AtomicBool::new(false);
    static SEGURA: AtomicBool = AtomicBool::new(false);
    static ESTADO: Mutex<Option<(Plano, Instant)>> = Mutex::new(None);
    static GUARDA: Mutex<Option<(PathBuf, PathBuf)>> = Mutex::new(None);
    static SOLTAR: Mutex<Option<Instant>> = Mutex::new(None);
    static CONFERE: Mutex<Option<Instant>> = Mutex::new(None);
    /// v159b: (cabeça do ped da prévia, câmeras lidas, modelo que aparece) para a foto do rosto
    static CABECA: Mutex<Option<Cena>> = Mutex::new(None);

    pub fn cabeca() -> Option<Cena> {
        CABECA.lock().ok().and_then(|c| c.clone())
    }

    struct Real {
        base: u64,
        thread: u64,
    }
    impl Jogo for Real {
        fn handler_atual(&mut self) -> u64 {
            // SAFETY: a função conferida pelo blip.rs/camera.rs (bytes de 0x00A54D90).
            let f: unsafe extern "system" fn() -> u64 = unsafe { std::mem::transmute((self.base + crate::blip::HANDLER_ATUAL as u64) as usize) };
            unsafe { f() }
        }
        fn trocando(&mut self) -> bool {
            // SAFETY: byte global do exe (game::modelo::SWITCH_IN_PROGRESS), só leitura.
            unsafe { std::ptr::read_volatile((self.base + crate::protagonista::TROCA_EM_ANDAMENTO as u64) as *const u8) != 0 }
        }
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            // SAFETY: hashes conferidos em `iniciar`; células como VISE/ViceHook; tick de script de verdade.
            unsafe { hook::call_native(self.base, n.rva, c) }
        }
        fn mover(&mut self, ped: Ped, p: [f32; 3]) {
            let c0 = p[0].to_bits() as u64 | (p[1].to_bits() as u64) << 32;
            let args = [ped[0], ped[1], c0, p[2].to_bits() as u64, 0, 1, 1, (-1.0f32).to_bits() as u64];
            unsafe { hook::call_native(self.base, SET_COORDS.rva, &args) };
        }
        fn criar(&mut self, modelo: u64, pos: [f32; 3]) -> Result<bool, String> {
            // SAFETY: gancho do interpretador, thread de script do jogo (o mesmo caminho do modelo.rs/puppet.rs).
            match unsafe { crate::spawn::create(self.base, self.thread, modelo, pos, 0.0) } {
                crate::spawn::Outcome::Queued { .. } => Ok(true),
                crate::spawn::Outcome::NoToken => Ok(false),
                crate::spawn::Outcome::Refused(w) => Err(w.to_string()),
            }
        }
        fn mais_perto(&mut self, pos: [f32; 3], raio: f32) -> Option<Ped> {
            let mut out = [0u64; 4];
            let c0 = pos[0].to_bits() as u64 | (pos[1].to_bits() as u64) << 32;
            let cells = [c0, pos[2].to_bits() as u64, raio.to_bits() as u64, 1, 1, out.as_mut_ptr() as u64, 0, 0, 0, 0];
            // SAFETY: células do modelo.rs (VISE wardrobe §1.1); `out` tem 32 bytes (o jogo escreve 16).
            let ok = unsafe { hook::call_native(self.base, GET_CLOSEST_PED.rva, &cells) }[0] & 1 != 0;
            (ok && !vazio([out[0], out[1]])).then_some([out[0], out[1]])
        }
        fn guarda(&mut self, texto: &str) -> bool {
            let Some(p) = GUARDA.lock().ok().and_then(|g| g.as_ref().map(|(g, _)| g.clone())) else { return false };
            std::fs::write(&p, format!("{texto}\n")).is_ok()
        }
    }

    pub fn iniciar(mem: &dyn crate::mem::Mem, base: u64, dir: &std::path::Path) -> Vec<String> {
        PRONTO.store(false, Ordering::Release);
        let mut log = Vec::new();
        let guarda = dir.join(GUARDA_ARQUIVO);
        let caiu = dir.join(CAIU_ARQUIVO);
        let versao = option_env!("SIXM_BUILD_TAG").unwrap_or("untagged");
        let g = std::fs::read_to_string(&guarda).ok();
        let c = std::fs::read_to_string(&caiu).ok();
        let (ligado, novo, linha) = crate::protagonista::decidir_guarda(g.as_deref(), c.as_deref(), versao);
        let _ = std::fs::remove_file(&guarda);
        match novo {
            Some(t) => {
                let _ = std::fs::write(&caiu, format!("{t}\n"));
            }
            None => {
                let _ = std::fs::remove_file(&caiu);
            }
        }
        log.extend(linha.map(|l| l.replace("protagonista:", "npc:").replace(crate::protagonista::CAIU_ARQUIVO, CAIU_ARQUIVO).replace("a troca", "o corpo OTHER")));
        if let Ok(mut e) = GUARDA.lock() {
            *e = Some((guarda, caiu));
        }
        if !ligado {
            log.push("npc: corpo OTHER desligado nesta versao (quedas suspeitas); SixmStagePed/SixmSetPlayerModel devolvem false".into());
            return log;
        }
        if let Some(n) = TODAS.iter().find(|n| !crate::cru::conferir_hash(mem, base, n.rva, n.hash)) {
            log.push(format!("npc: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome));
            return log;
        }
        if !crate::blip::conferir_handler_atual(mem, base) || !crate::spawn::pin_helper_matches(base) {
            log.push("npc: PARADO: handler do script ou o segura-tarefa do spawn nao batem".into());
            return log;
        }
        let ler_cabeca = CABECA_NATIVAS.iter().all(|n| crate::cru::conferir_hash(mem, base, n.rva, n.hash));
        if !ler_cabeca {
            log.push("npc: nativas da cabeca/camera final sem o hash esperado; foto do rosto recorta o meio da tela".into());
        }
        let ler_quieto = QUIETO_NATIVAS.iter().all(|n| crate::cru::conferir_hash(mem, base, n.rva, n.hash));
        if !ler_quieto {
            log.push("npc: nativas para deixar o ped da previa quieto sem o hash esperado; ele fica como o jogo deixar".into());
        }
        if let Ok(mut e) = ESTADO.lock() {
            let fotos = dir.join(MODO_FOTOS_ARQUIVO).exists();
            if fotos {
                log.push(format!("npc: modo fotos ({MODO_FOTOS_ARQUIVO}): ate {CRIADOS_MAX_FOTOS} corpos novos nesta sessao"));
            }
            let limite = if fotos { CRIADOS_MAX_FOTOS } else { CRIADOS_MAX };
            *e = Some((Plano { ler_cabeca, ler_quieto, limite, ..Plano::default() }, Instant::now()));
        }
        PRONTO.store(true, Ordering::Release);
        log.push(format!("npc: nativas conferidas; corpo OTHER ligado ({} modelos no catalogo; guarda {GUARDA_ARQUIVO})", crate::npc_catalogo::MODELOS.len()));
        log
    }

    fn com<R>(f: impl FnOnce(&mut Plano) -> R) -> Option<R> {
        if !PRONTO.load(Ordering::Acquire) {
            return None;
        }
        let mut g = ESTADO.lock().ok()?;
        g.as_mut().map(|(p, _)| f(p))
    }

    pub fn previa(m: Option<u64>) -> bool {
        com(|p| p.pedir_previa(m)).is_some()
    }

    pub fn trocar(m: u64) -> bool {
        let ok = com(|p| p.pedir_troca(m)).is_some();
        if ok {
            SEGURA.store(true, Ordering::Release);
        }
        ok
    }

    pub fn estado(m: u64) -> Estado {
        com(|p| p.estado(m)).unwrap_or(Estado::Falhou("the OTHER body is off in this client (see sixm-client.log, 'npc:')".into()))
    }

    pub fn segura_camera() -> bool {
        SEGURA.load(Ordering::Acquire)
    }

    pub fn drenar() -> Vec<String> {
        let mut v = ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|(p, _)| std::mem::take(&mut p.log))).unwrap_or_default();
        if let Ok(mut s) = SOLTAR.try_lock() {
            if s.is_some_and(|t| t.elapsed().as_secs() >= crate::protagonista::GUARDA_SEGUNDOS) {
                *s = None;
                if let Some((g, c)) = GUARDA.lock().ok().and_then(|g| g.clone()) {
                    let _ = std::fs::remove_file(g);
                    let _ = std::fs::remove_file(c);
                }
                v.push(format!("npc: o jogo seguiu {} s depois de mexer no corpo; guarda apagada", crate::protagonista::GUARDA_SEGUNDOS));
            }
        }
        v
    }

    pub fn script_tick(base: u64, thread: u64) {
        if !PRONTO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some((p, inicio)) = g.as_mut() else { return };
        let agora = inicio.elapsed().as_millis() as u64 + PASSO_MS;
        let mut j = Real { base, thread };
        // v159b: sem palco, sem prévia (rede de segurança do Lua)
        if !crate::palco::ativo_agora() {
            p.sem_palco();
        }
        p.tick(agora, &mut j);
        if let Ok(mut c) = CABECA.try_lock() {
            *c = p.cena();
        }
        if p.ativo.is_some() && !p.ocupado() {
            if let Ok(mut c) = CONFERE.try_lock() {
                if c.is_none_or(|t| t.elapsed() >= Duration::from_secs(2)) {
                    *c = Some(Instant::now());
                    p.conferir_ativo(&mut j);
                }
            }
        }
        anotar_ativo(p.ativo);
        if std::mem::take(&mut p.terminou_mexendo) {
            if let Ok(mut s) = SOLTAR.try_lock() {
                *s = Some(Instant::now());
            }
        }
        SEGURA.store(p.segura_camera(), Ordering::Release);
    }
}

#[cfg(windows)]
pub fn previa(m: Option<u64>) -> bool {
    vivo::previa(m)
}
#[cfg(not(windows))]
pub fn previa(_: Option<u64>) -> bool {
    false
}
#[cfg(windows)]
pub fn trocar(m: u64) -> bool {
    vivo::trocar(m)
}
#[cfg(not(windows))]
pub fn trocar(_: u64) -> bool {
    false
}
#[cfg(windows)]
pub fn estado(m: u64) -> Estado {
    vivo::estado(m)
}
#[cfg(not(windows))]
pub fn estado(_: u64) -> Estado {
    Estado::Falhou("no game here".into())
}

/// v159b: a cabeça do ped da prévia e as últimas leituras da câmera (None sem prévia na tela).
#[cfg(windows)]
pub fn cabeca() -> Option<Cena> {
    vivo::cabeca()
}
#[cfg(not(windows))]
pub fn cabeca() -> Option<Cena> {
    None
}

#[cfg(windows)]
pub fn segura_camera() -> bool {
    vivo::segura_camera()
}
#[cfg(not(windows))]
pub fn segura_camera() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const EU: Ped = [7, 8];
    const NOVO: Ped = [0x51, 0x52];
    const OUTRO: Ped = [0x61, 0x62];

    struct Falso {
        handler: u64,
        modelo_eu: u64,
        jogador: Ped,
        valido: bool,
        carregado: bool,
        token: bool,
        criados: Vec<(u64, [f32; 3])>,
        /// os peds que existem no mundo (ped, modelo)
        mundo: Vec<(Ped, u64)>,
        troca_funciona: bool,
        guardas: Vec<String>,
        chamadas: Vec<(&'static str, Vec<u64>)>,
        movidos: Vec<(Ped, [f32; 3])>,
        osso: Option<[f32; 3]>,
    }
    impl Falso {
        fn novo() -> Falso {
            Falso {
                handler: 5,
                modelo_eu: 0xAAAA,
                jogador: EU,
                valido: true,
                carregado: true,
                token: true,
                criados: vec![],
                mundo: vec![],
                troca_funciona: true,
                guardas: vec![],
                chamadas: vec![],
                movidos: vec![],
                osso: None,
            }
        }
        fn conta(&self, n: &str) -> usize {
            self.chamadas.iter().filter(|c| c.0 == n).count()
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
            self.chamadas.push((n.nome, c.to_vec()));
            let pos = |x: f32, y: f32, z: f32| [(x.to_bits() as u64) | (y.to_bits() as u64) << 32, z.to_bits() as u64, 0, 0];
            match n.nome {
                "PLAYER_PED_ID" => [self.jogador[0], self.jogador[1], 0, 0],
                "IS_MODEL_VALID" | "IS_MODEL_A_PED" => [self.valido as u64, 0, 0, 0],
                "HAS_MODEL_LOADED" => [self.carregado as u64, 0, 0, 0],
                "GET_ENTITY_MODEL" if [c[0], c[1]] == EU => [self.modelo_eu, 0, 0, 0],
                "GET_ENTITY_MODEL" => [self.mundo.iter().find(|x| x.0 == [c[0], c[1]]).map_or(0, |x| x.1), 0, 0, 0],
                "GET_ENTITY_COORDS" if [c[0], c[1]] == self.jogador => pos(100.0, 200.0, 30.0),
                // o ped está onde foi movido por último (o "deferred" já aconteceu), senão onde nasceu (x + 1,5)
                "GET_ENTITY_COORDS" => match self.movidos.iter().rev().find(|m| m.0 == [c[0], c[1]]) {
                    Some(m) => pos(m.1[0], m.1[1], m.1[2]),
                    None => pos(101.5, 200.0, 30.0),
                },
                "GET_ENTITY_HEADING" => [90.0f32.to_bits() as u64, 0, 0, 0],
                "GET_PED_BONE_COORDS" => self.osso.map_or([0; 4], |o| pos(o[0], o[1], o[2])),
                "GET_FINAL_RENDERED_CAM_COORD" => pos(102.0, 200.0, 30.6),
                "GET_FINAL_RENDERED_CAM_ROT" => pos(0.0, 0.0, 90.0),
                "GET_FINAL_RENDERED_CAM_FOV" => [28.0f32.to_bits() as u64, 0, 0, 0],
                "CHANGE_PLAYER_PED" => {
                    assert!(!self.guardas.is_empty(), "guarda antes da troca");
                    assert_eq!(&c[3..], &[0, 1, 0], "argumentos do proprio jogo");
                    if self.troca_funciona {
                        self.jogador = [c[1], c[2]];
                    }
                    [self.troca_funciona as u64, 0, 0, 0]
                }
                _ => [0; 4],
            }
        }
        fn mover(&mut self, p: Ped, v: [f32; 3]) {
            self.movidos.push((p, v));
        }
        fn criar(&mut self, m: u64, pos: [f32; 3]) -> Result<bool, String> {
            if !self.token {
                return Ok(false);
            }
            assert!(!self.guardas.is_empty(), "guarda antes de criar");
            self.criados.push((m, pos));
            let p = if self.mundo.iter().any(|x| x.0 == NOVO) { OUTRO } else { NOVO };
            self.mundo.push((p, m));
            Ok(true)
        }
        fn mais_perto(&mut self, _: [f32; 3], _: f32) -> Option<Ped> {
            self.mundo.last().map(|x| x.0)
        }
        fn guarda(&mut self, t: &str) -> bool {
            self.guardas.push(t.into());
            true
        }
    }

    fn rodar(p: &mut Plano, j: &mut Falso, de: u64, ate: u64) -> u64 {
        let mut t = de;
        while t < ate {
            p.tick(t, j);
            t += 50;
        }
        t
    }

    fn m(i: usize) -> u64 {
        crate::npc_catalogo::MODELOS[i].1
    }

    #[test]
    fn previa_cria_mostra_no_lugar_do_jogador_e_reusa() {
        let mut p = Plano::default();
        let mut j = Falso::novo();
        p.pedir_previa(Some(m(0)));
        assert_eq!(p.estado(m(0)), Estado::Carregando);
        let t = rodar(&mut p, &mut j, 1000, 4000);
        assert_eq!(p.estado(m(0)), Estado::Pronto, "{:?}", p.log);
        assert_eq!(j.criados, vec![(m(0), [101.5, 200.0, 30.0])], "criado do lado (x + 1.5)");
        assert!(j.movidos.contains(&(NOVO, [100.0, 200.0, 30.0])), "levado ao lugar do jogador");
        assert!(j.chamadas.iter().any(|c| c.0 == "SET_ENTITY_VISIBLE" && c.1 == vec![EU[0], EU[1], 0]), "jogador escondido");
        assert_eq!(j.conta("CHANGE_PLAYER_PED"), 0, "previa nunca troca o jogador");
        assert!(p.terminou_mexendo);
        // outro modelo e volta: o primeiro nao e criado de novo
        p.pedir_previa(Some(m(1)));
        let t = rodar(&mut p, &mut j, t, t + 3000);
        assert_eq!(p.estado(m(1)), Estado::Pronto);
        p.pedir_previa(Some(m(0)));
        let t = rodar(&mut p, &mut j, t, t + 1000);
        assert_eq!(p.estado(m(0)), Estado::Pronto);
        assert_eq!(j.criados.len(), 2);
        // de volta ao jogador
        p.pedir_previa(None);
        rodar(&mut p, &mut j, t, t + 1000);
        assert!(j.chamadas.iter().rev().any(|c| c.0 == "SET_ENTITY_VISIBLE" && c.1 == vec![EU[0], EU[1], 1]));
        assert_eq!(p.estado(m(0)), Estado::Nenhum);
    }

    #[test]
    fn modelo_que_nao_existe_falha_com_motivo() {
        let mut p = Plano::default();
        let mut j = Falso { valido: false, ..Falso::novo() };
        p.pedir_previa(Some(m(3)));
        rodar(&mut p, &mut j, 1000, 2000);
        assert!(matches!(p.estado(m(3)), Estado::Falhou(w) if w.contains("does not have it")));
        assert!(j.criados.is_empty() && j.guardas.is_empty());
        // fora do catalogo
        p.pedir_previa(Some(0x1234));
        rodar(&mut p, &mut j, 2000, 3000);
        assert!(matches!(p.estado(0x1234), Estado::Falhou(w) if w.contains("catalogue")));
        // sem token: espera, depois passa do tempo
        let mut p = Plano::default();
        let mut j = Falso { token: false, ..Falso::novo() };
        p.pedir_previa(Some(m(2)));
        rodar(&mut p, &mut j, 1000, 1000 + CRIAR_MS + 1000);
        assert!(matches!(p.estado(m(2)), Estado::Falhou(w) if w.contains("no game script")));
    }

    #[test]
    fn troca_usa_o_ped_da_previa_e_esconde_o_antigo() {
        let mut p = Plano::default();
        let mut j = Falso::novo();
        p.pedir_previa(Some(m(0)));
        let t = rodar(&mut p, &mut j, 1000, 4000);
        p.pedir_troca(m(0));
        assert!(p.segura_camera());
        let t = rodar(&mut p, &mut j, t, t + 6000);
        assert_eq!(j.conta("CHANGE_PLAYER_PED"), 1);
        assert_eq!(j.criados.len(), 1, "o ped da previa virou o jogador");
        assert_eq!(j.jogador, NOVO);
        assert_eq!(p.ativo, Some(m(0)));
        assert!(j.movidos.contains(&(EU, ESCONDERIJO)), "antigo escondido");
        assert!(!p.ocupado() && !p.segura_camera(), "{:?}", p.log);
        assert!(p.log.iter().any(|l| l.contains("pronto: o corpo do jogador")));
        // o corpo mudou por fora: desliga
        j.mundo.iter_mut().for_each(|x| x.1 = 0xBBBB);
        p.conferir_ativo(&mut j);
        assert_eq!(p.ativo, None);
        let _ = t;
    }

    #[test]
    fn troca_sem_previa_cria_e_limite_de_trocas() {
        let mut p = Plano::default();
        let mut j = Falso::novo();
        p.pedir_troca(m(5));
        rodar(&mut p, &mut j, 1000, 10_000);
        assert_eq!(j.criados.len(), 1);
        assert_eq!(j.conta("CHANGE_PLAYER_PED"), 1);
        assert_eq!(p.ativo, Some(m(5)));
        // o jogo nao troca: no maximo 2 pedidos e o jogador volta a aparecer
        let mut p = Plano::default();
        let mut j = Falso { troca_funciona: false, ..Falso::novo() };
        p.pedir_troca(m(5));
        rodar(&mut p, &mut j, 1000, 20_000);
        assert_eq!(j.conta("CHANGE_PLAYER_PED"), PEDIDOS_TROCA_MAX as usize);
        assert!(p.log.iter().any(|l| l.contains("nao trocou")));
        assert!(!p.ocupado());
        // limite por sessao
        p.pedir_troca(m(6));
        rodar(&mut p, &mut j, 20_000, 40_000);
        assert_eq!(j.conta("CHANGE_PLAYER_PED"), TROCAS_SESSAO_MAX as usize);
        assert!(matches!(p.estado(m(6)), Estado::Falhou(w) if w.contains("limit")));
        // sem script de verdade: nada
        let mut p = Plano::default();
        let mut j = Falso { handler: 0, ..Falso::novo() };
        p.pedir_troca(m(5));
        rodar(&mut p, &mut j, 1000, 5000);
        assert!(j.chamadas.is_empty());
        assert!(TODAS.iter().all(|n| n.rva != 0x022D_3120), "nunca PLAYER_ID");
    }

    fn visivel(j: &Falso, p: Ped) -> Option<bool> {
        j.chamadas.iter().rev().find(|c| c.0 == "SET_ENTITY_VISIBLE" && c.1[..2] == p[..]).map(|c| c.1[2] == 1)
    }

    /// v159c: previa OTHER, BACK pelo caminho errado (o Lua não pediu nil) e o palco acabou: o ped sai, o jogador aparece
    #[test]
    fn fim_do_palco_apaga_a_previa_e_mostra_o_jogador() {
        let mut p = Plano::default();
        let mut j = Falso::novo();
        p.pedir_previa(Some(m(0)));
        let t = rodar(&mut p, &mut j, 1000, 4000);
        assert_eq!(visivel(&j, EU), Some(false), "jogador escondido durante a previa");
        assert_eq!(visivel(&j, NOVO), Some(true));
        p.sem_palco();
        let t = rodar(&mut p, &mut j, t, t + 1000);
        assert_eq!(visivel(&j, EU), Some(true), "jogador visivel de novo");
        assert_eq!(visivel(&j, NOVO), Some(false), "ped da previa escondido");
        assert_eq!(j.movidos.last(), Some(&(NOVO, ESCONDERIJO)), "e guardado longe (nao fica atras do jogador)");
        assert_eq!(p.estado(m(0)), Estado::Nenhum);
        assert!(p.cabeca_agora().is_none());
        // nada mais acontece depois (sem segurar o jogador invisivel)
        let n = j.chamadas.len();
        rodar(&mut p, &mut j, t, t + 3000);
        assert_eq!(j.chamadas.len(), n);
        // a mesma previa de novo: o ped guardado volta ao lugar do jogador (sem criar outro)
        p.pedir_previa(Some(m(0)));
        rodar(&mut p, &mut j, t + 3000, t + 5000);
        assert_eq!(j.criados.len(), 1);
        assert_eq!(j.movidos.last(), Some(&(NOVO, [100.0, 200.0, 30.0])));
        // com troca andando, o fim do palco não mexe (a troca termina sozinha)
        p.pedir_troca(m(0));
        p.sem_palco();
        assert!(p.ocupado());
    }

    /// v159b: entrar com OTHER: o jogador VIRA o ped (nunca "jogador invisível + ped parado"); os outros peds vão para longe
    #[test]
    fn entrar_com_other_vira_o_ped_e_nao_sobra_ninguem() {
        let mut p = Plano::default();
        let mut j = Falso::novo();
        p.pedir_previa(Some(m(1)));
        let t = rodar(&mut p, &mut j, 1000, 4000);
        p.pedir_previa(Some(m(0)));
        let t = rodar(&mut p, &mut j, t, t + 4000);
        assert_eq!(j.criados.len(), 2);
        let ped0 = p.peds.iter().find(|x| x.0 == m(0)).unwrap().1;
        let ped1 = p.peds.iter().find(|x| x.0 == m(1)).unwrap().1;
        p.pedir_troca(m(0));
        let t = rodar(&mut p, &mut j, t, t + 8000);
        assert_eq!(j.jogador, ped0, "o jogador e o ped");
        assert_eq!(j.mundo.iter().find(|x| x.0 == j.jogador).map(|x| x.1), Some(m(0)), "modelo do jogador = modelo do NPC");
        assert_eq!(p.ativo, Some(m(0)));
        assert_eq!(visivel(&j, ped0), Some(true));
        rodar(&mut p, &mut j, t, t + 1000);
        assert_eq!(visivel(&j, ped1), Some(false));
        assert!(j.movidos.contains(&(ped1, ESCONDERIJO)), "o outro ped da previa nao fica no palco");
        assert!(j.movidos.contains(&(EU, ESCONDERIJO)), "o corpo antigo vai para longe");
        assert!(p.cabeca_agora().is_none() && p.estado(m(0)) == Estado::Nenhum);
    }

    /// v159b: a troca falhou: 'failed' na hora para o Lua, o ped some e o jogador aparece (o Lua cai para Jason/Lucia)
    #[test]
    fn troca_que_falha_devolve_o_jogador() {
        let mut p = Plano::default();
        let mut j = Falso { troca_funciona: false, ..Falso::novo() };
        p.pedir_previa(Some(m(0)));
        let t = rodar(&mut p, &mut j, 1000, 4000);
        p.pedir_troca(m(0));
        let t = rodar(&mut p, &mut j, t, t + 10_000);
        assert!(matches!(p.estado(m(0)), Estado::Falhou(w) if w.contains("did not switch")), "{:?}", p.log);
        rodar(&mut p, &mut j, t, t + 2000);
        assert_eq!(visivel(&j, EU), Some(true));
        assert_eq!(visivel(&j, NOVO), Some(false), "a previa nao volta por cima do jogador");
        assert_eq!(j.jogador, EU);
    }

    /// v159b: cabeça do ped da prévia: o osso quando cai num lugar de cabeça, senão a altura medida; câmera lida
    #[test]
    fn cabeca_da_previa_pelo_osso_ou_pela_altura() {
        assert!(cabeca_plausivel([0.0, 0.0, 30.0], [0.05, 0.0, 30.65]));
        assert!(!cabeca_plausivel([0.0, 0.0, 30.0], [0.0, 0.0, 0.0]) && !cabeca_plausivel([0.0, 0.0, 30.0], [1.0, 0.0, 30.6]));
        assert!(!cabeca_plausivel([0.0, 0.0, 30.0], [0.0, f32::NAN, 30.6]));
        // sem as nativas conferidas: altura medida, sem câmera
        let mut p = Plano::default();
        // (o ped vai para o lugar do jogador: x = 100)
        let mut j = Falso { osso: Some([100.0, 200.0, 30.7]), ..Falso::novo() };
        p.pedir_previa(Some(m(0)));
        rodar(&mut p, &mut j, 1000, 4000);
        assert_eq!(p.cabeca_agora(), Some(([100.0, 200.0, 30.0 + CABECA_ALTURA], m(0))));
        assert!(p.camera.is_empty() && j.conta("GET_PED_BONE_COORDS") == 0);
        // conferidas: o osso (no lugar do ped) e a câmera a cada passo
        let mut p = Plano { ler_cabeca: true, ..Plano::default() };
        let mut j = Falso { osso: Some([100.0, 200.0, 30.7]), ..Falso::novo() };
        p.pedir_previa(Some(m(0)));
        rodar(&mut p, &mut j, 1000, 4000);
        assert_eq!(p.cabeca_agora(), Some(([100.0, 200.0, 30.7], m(0))));
        assert!(p.log.iter().any(|l| l.contains("pelo osso")));
        assert!(p.camera.len() >= 3 && p.camera.len() <= AMOSTRAS);
        assert_eq!((p.camera[0].1, p.camera[0].3), ([102.0, 200.0, 30.6], 28.0));
        assert!(crate::rostos::assentada(&p.camera));
        let c = j.chamadas.iter().find(|c| c.0 == "GET_PED_BONE_COORDS").unwrap();
        assert_eq!(c.1, vec![NOVO[0], NOVO[1], OSSO_CABECA, 0, 0], "Entity, osso, Vector3 zero (2 celulas)");
        // osso fora do lugar (id de osso que não existe no VI): altura medida
        let mut p = Plano { ler_cabeca: true, ..Plano::default() };
        let mut j = Falso { osso: Some([0.0, 0.0, 0.0]), ..Falso::novo() };
        p.pedir_previa(Some(m(0)));
        rodar(&mut p, &mut j, 1000, 4000);
        assert_eq!(p.cabeca_agora().unwrap().0, [100.0, 200.0, 30.0 + CABECA_ALTURA]);
        assert!(p.log.iter().any(|l| l.contains("altura medida")));
        assert!(CABECA_NATIVAS.iter().all(|n| n.rva != 0x022D_3120));
        for (a, b) in [(CAM_COORD, crate::camera::GET_FINAL_RENDERED_CAM_COORD), (CAM_ROT, crate::camera::GET_FINAL_RENDERED_CAM_ROT), (CAM_FOV, crate::camera::GET_FINAL_RENDERED_CAM_FOV)] {
            assert_eq!((a.hash, a.rva, a.nome), (b.hash, b.rva, b.nome));
        }
    }

    /// v161b (MEDIDO no v161c: o ped da prévia ficou a 1,5 m do palco, onde nasceu): solto até chegar ao lugar do
    /// jogador, só então congelado; quieto (sem tarefas, sem olhar para os lados); a foto só com ele no lugar.
    #[test]
    fn previa_chega_ao_lugar_antes_de_congelar_e_fica_quieta() {
        let mut p = Plano { ler_quieto: true, ..Plano::default() };
        let mut j = Falso::novo();
        p.pedir_previa(Some(m(0)));
        // até achar o ped criado
        let (mut t, mut n) = (1000, 0);
        while p.mostrado.is_none() && t < 5000 {
            n = j.chamadas.len();
            p.tick(t, &mut j);
            t += 50;
        }
        // o passo em que ele apareceu: estava longe (x + 1,5): movido e NÃO congelado no mesmo passo
        let agora: Vec<_> = j.chamadas[n..].to_vec();
        assert!(agora.iter().any(|c| c.0 == "FREEZE_ENTITY_POSITION" && c.1 == vec![NOVO[0], NOVO[1], 0]));
        assert!(!agora.iter().any(|c| c.0 == "FREEZE_ENTITY_POSITION" && c.1 == vec![NOVO[0], NOVO[1], 1]), "congelar agora prendia o ped longe");
        assert!(!p.no_lugar && p.cena().is_some_and(|c| !c.no_lugar));
        // no próximo passo (logo depois, não 400 ms) ele já está no lugar: congela
        p.tick(t - 50 + PASSO_MS, &mut j);
        assert!(p.no_lugar && p.cena().unwrap().no_lugar);
        assert_eq!(j.chamadas.iter().rev().find(|c| c.0 == "FREEZE_ENTITY_POSITION").unwrap().1, vec![NOVO[0], NOVO[1], 1]);
        assert_eq!(p.cena().unwrap().cabeca, [100.0, 200.0, 30.0 + CABECA_ALTURA], "cabeça no lugar do palco");
        // quieto: tarefas limpas uma vez, sem reagir, sem virar a cabeça
        assert_eq!(j.conta("CLEAR_PED_TASKS_IMMEDIATELY"), 1);
        assert!(j.chamadas.iter().any(|c| c.0 == "CLEAR_PED_TASKS_IMMEDIATELY" && c.1 == vec![NOVO[0], NOVO[1], 0, 0]));
        assert!(j.chamadas.iter().any(|c| c.0 == "SET_BLOCKING_OF_NON_TEMPORARY_EVENTS" && c.1 == vec![NOVO[0], NOVO[1], 1]));
        assert!(j.conta("TASK_CLEAR_LOOK_AT") >= 2);
        // outro modelo: a cena começa de novo (não fica "no lugar" com o ped velho)
        p.pedir_previa(Some(m(1)));
        p.tick(t + 2 * PASSO_MS, &mut j);
        assert!(!p.no_lugar);
        assert!(QUIETO_NATIVAS.iter().all(|n| n.rva != 0x022D_3120));
        assert_eq!((CLEAR_PED_TASKS_IMMEDIATELY.hash, CLEAR_PED_TASKS_IMMEDIATELY.rva), (crate::historia_save::CLEAR_PED_TASKS_IMMEDIATELY.hash, crate::historia_save::CLEAR_PED_TASKS_IMMEDIATELY.rva));
    }

#[cfg(test)]
mod testes_modo_fotos {
    use super::*;
    #[test]
    fn limite_normal_e_modo_fotos() {
        let mut p = Plano::default();
        assert_eq!(p.limite_criados(), CRIADOS_MAX);
        p.limite = CRIADOS_MAX_FOTOS;
        assert_eq!(p.limite_criados(), 80);
        p.limite = 500;
        assert_eq!(p.limite_criados(), CRIADOS_MAX_FOTOS, "nunca passa de 80: 16 segura-tarefa ficam livres");
    }
}

}
