//! Câmera de script para a entrada no servidor: câmera de cinema na tela de personagem e a descida
//! "estilo troca de personagem do GTA V" quando o personagem nasce. DESLIGADO por padrão (`camera = 0`).
//! Estado 2026-12-17: medido NO ARQUIVO, NADA rodou no jogo.
//!
//! Quem pede é o client_script (Lua, `scripts.rs`): `SixmCameraCinematic`, `SixmCameraSwitchDown`,
//! `SixmCameraStop`. Os pedidos chegam aqui pela fila (`vivo::pedir`) e rodam no gancho de scripts.
//! Se qualquer coisa faltar (hash não bate, nenhum script com handler, tipo de câmera recusado), o
//! módulo só escreve no log e NÃO mexe na câmera: o jogo segue com a câmera normal.
//!
//! [file] Medido no exe (SHA-256 e95020b2...8993, capstone, 17/12; scripts em /home/claude/re-cam).
//! Cada handler abaixo tem `movabs rcx, <hash>` (conferido na imagem viva por `iniciar`). "cel" = 8 bytes;
//! Vector3 = 16 bytes = 2 células (x | y<<32, z), lido com `vmovups xmm, [args+N]`.
//! - CREATE_CAMERA_WITH_PARAMS 0x03CCFEE0: (u32 tipo @0, Vector3 pos @8, Vector3 rot @0x18, f32 fov @0x28,
//!   BOOL ativar @0x30, i32 ordem @0x38) -> int (cdqe). Caminho 0x03CE9850 -> 0x05A73370: monta o recurso de
//!   script tipo 0x12 e chama 0x00A54D90 (HANDLER do script atual) e 0x00D3B910(handler, recurso), que faz
//!   `mov rax,[rcx]` SEM testar nulo = crash com handler nulo. Por isso só é chamada no mesmo tick em que
//!   `handler_atual() != 0` (a mesma trava do blip.rs). Tipo desconhecido: 0x05A734C0 -> fábrica 0x01AB00B0
//!   -> metadados 0x011C5EA0 devolve 0 -> handle -1 (sem crash). Os tipos válidos estão nos DADOS do jogo:
//!   DESCONHECIDOS; tentamos uma lista (`camera_tipo`) e ficamos com o primeiro que devolve handle válido.
//!   Rotação em radianos (VISE), mandamos 0 e apontamos com POINT_CAM_AT_COORD.
//! - SET_CAM_ACTIVE 0x03CD64A0 (int @0, BOOL @8): 0x01DD2290 só confere se a câmera está na lista do diretor
//!   de câmeras de script (não confere o script dono). Não usada (CREATE com ativar=1 já ativa: 0x05A73410).
//! - RENDER_SCRIPT_CAMS 0x03CD5EE0: (BOOL ligar @0, BOOL suave @8, i32 ms @0x10, BOOL @0x18, BOOL @0x20,
//!   i32 @0x28). 0x05B7EB50: ms = suave ? max(ms,0) : 0; @0x28 vai para [diretor+0x2C4]; ligar -> vtable+0x20,
//!   desligar -> vtable+0x28 (com @0x20 = 0). Mandamos (1|0, suave, ms, 1, 0, 0) como no GTA V.
//! - SET_CAM_COORD 0x03CD6540 (int @0, Vector3 @8, BOOL @0x18). Mandamos 0 no BOOL.
//! - POINT_CAM_AT_COORD 0x03CD5500 (int @0, Vector3 @8). Só age em câmera camScriptedCamera (VISE).
//! - SET_CAM_FOV 0x03CD6640 (int @0, f32 @8).
//! - DOES_CAM_EXIST 0x03CD0250 (int @0) -> BOOL (movzx). Só lê o pool.
//! - DESTROY_CAM 0x03CD00E0 (int @0, BOOL @8). Com BOOL != 0 vai para 0x00BD3130 (procura em todos os
//!   handlers, testa nulo): NÃO passa pelo handler do script atual. Mandamos sempre 1.
//! - GET_FINAL_RENDERED_CAM_COORD 0x03CD2F10 () -> Vector3 (16 bytes no resultado). Usada só para provar no
//!   log que a câmera de script está mesmo na tela.
//! - SET_FOCUS_POS_AND_VEL 0x0446A220 (Vector3 pos @0, Vector3 vel @0x10): foco de streaming (carrega o mapa
//!   em volta do ponto). Bloqueada pelo jogo durante uma troca de personagem (0x051ED070).
//! - CLEAR_FOCUS 0x0445C750 (): foco volta para o jogador.
//! - PLAYER_PED_ID / GET_ENTITY_COORDS: as do jogo já chamadas no jogo ([runtime] em game.rs).
//! Nenhuma das acima (fora a CREATE) chega em 0x00A54D90 / 0x04F61E80 (busca de 4 níveis, tree.py).
//! NÃO usadas: DO_SCREEN_FADE_* não existem nesta versão (só _INITIATE/_REVOKE_SCREEN_FADE_OUT, ligadas ao
//! thread que chama); PLAYER_ID derruba o jogo; SET_PLAYER_CONTROL / FREEZE / VISIBLE não são tocadas (nada
//! para devolver depois).

/// Uma nativa (nome, hash do catálogo VISE 1.0.2.1, rva do handler).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nat {
    pub nome: &'static str,
    pub hash: u64,
    pub rva: u32,
}

pub const CREATE_CAMERA_WITH_PARAMS: Nat = Nat { nome: "CREATE_CAMERA_WITH_PARAMS", hash: 0xD81D_29F4_6746_6460, rva: 0x03CC_FEE0 };
pub const DESTROY_CAM: Nat = Nat { nome: "DESTROY_CAM", hash: 0x2802_AEBA_B198_1F49, rva: 0x03CD_00E0 };
pub const DOES_CAM_EXIST: Nat = Nat { nome: "DOES_CAM_EXIST", hash: 0x89B0_28FB_EAC5_2BA8, rva: 0x03CD_0250 };
pub const RENDER_SCRIPT_CAMS: Nat = Nat { nome: "RENDER_SCRIPT_CAMS", hash: 0x1B6B_D1B0_CCD7_EE98, rva: 0x03CD_5EE0 };
pub const SET_CAM_COORD: Nat = Nat { nome: "SET_CAM_COORD", hash: 0x611B_6219_0611_82BE, rva: 0x03CD_6540 };
pub const POINT_CAM_AT_COORD: Nat = Nat { nome: "POINT_CAM_AT_COORD", hash: 0xE3C5_BF3D_6B74_C6CB, rva: 0x03CD_5500 };
pub const SET_CAM_FOV: Nat = Nat { nome: "SET_CAM_FOV", hash: 0x7726_2BD6_D899_91A6, rva: 0x03CD_6640 };
pub const GET_FINAL_RENDERED_CAM_COORD: Nat = Nat { nome: "GET_FINAL_RENDERED_CAM_COORD", hash: 0x13D4_BE90_ACAD_1FDA, rva: 0x03CD_2F10 };
pub const SET_FOCUS_POS_AND_VEL: Nat = Nat { nome: "SET_FOCUS_POS_AND_VEL", hash: 0x99BA_BF1D_DA09_1077, rva: 0x0446_A220 };
pub const CLEAR_FOCUS: Nat = Nat { nome: "CLEAR_FOCUS", hash: 0x1B6C_1041_7933_5083, rva: 0x0445_C750 };
pub const PLAYER_PED_ID: Nat = Nat { nome: "PLAYER_PED_ID", hash: 0x6471_F11F_F69D_8A77, rva: 0x0450_4480 };
pub const GET_ENTITY_COORDS: Nat = Nat { nome: "GET_ENTITY_COORDS", hash: 0x6C66_0BB2_5792_A0F9, rva: 0x03C0_9D00 };

/// v133: opcional (conferida à parte; sem ela a câmera funciona como antes, só sem a conferência da volta). Catálogo VISE
/// (profiles/natives.1.0.2.1.json): CAMERA::IS_GAMEPLAY_CAM_RENDERING 0xB7CB1BED799F158E -> 0x03CD4260, sem argumentos -> bool.
pub const IS_GAMEPLAY_CAM_RENDERING: Nat = Nat { nome: "IS_GAMEPLAY_CAM_RENDERING", hash: 0xB7CB_1BED_799F_158E, rva: 0x03CD_4260 };

/// v154: câmera congelada com tela do 6M com foco (`Pedido::Fixa`). Conferidas à parte (sem elas só a congelada fica desligada).
/// Catálogos: VISE profiles/natives.1.0.2.1.json E ViceHook NativeDB (mesmo hash e rva nos dois); docs/re-deep/cam-hud-streaming
/// da VISE: rotação em RADIANOS nos getters e em CREATE_CAMERA_WITH_PARAMS (passamos de volta exatamente o que foi lido, mesma
/// ordem 2), FOV em graus [1..130]. [file] capstone 18/12 (re-cam/d.py):
/// - GET_FINAL_RENDERED_CAM_ROT 0x03CD3090: `mov edx, [args+0]` (i32 ordem) -> call 0x03CE1A50 -> `vmovups [ret], xmm0` (Vector3 16 B).
/// - GET_FINAL_RENDERED_CAM_FOV 0x03CD2FD0: () -> call 0x03CE1A90 -> `mov qword [ret], 0; vmovss [ret], xmm0` (f32 na célula 0).
/// - IS_ENTITY_DEAD 0x03C0DDB0 (ped 2 células) -> BOOL: a mesma do vida.rs/zerado.rs. Nenhuma passa pelo handler do script atual.
pub const GET_FINAL_RENDERED_CAM_ROT: Nat = Nat { nome: "GET_FINAL_RENDERED_CAM_ROT", hash: 0x7A22_D935_9FD9_7A42, rva: 0x03CD_3090 };
pub const GET_FINAL_RENDERED_CAM_FOV: Nat = Nat { nome: "GET_FINAL_RENDERED_CAM_FOV", hash: 0xE1AF_7095_FB50_8868, rva: 0x03CD_2FD0 };
pub const IS_ENTITY_DEAD: Nat = Nat { nome: "IS_ENTITY_DEAD", hash: 0x18AF_B445_82A4_E077, rva: 0x03C0_DDB0 };
pub const FIXA: [Nat; 3] = [GET_FINAL_RENDERED_CAM_ROT, GET_FINAL_RENDERED_CAM_FOV, IS_ENTITY_DEAD];
/// Ordem de rotação usada na leitura e na criação (2 = YXZ, caminho rápido nos dois lados segundo a VISE).
pub const ORDEM_ROT: u64 = 2;

pub const TODAS: [Nat; 12] = [
    CREATE_CAMERA_WITH_PARAMS,
    DESTROY_CAM,
    DOES_CAM_EXIST,
    RENDER_SCRIPT_CAMS,
    SET_CAM_COORD,
    POINT_CAM_AT_COORD,
    SET_CAM_FOV,
    GET_FINAL_RENDERED_CAM_COORD,
    SET_FOCUS_POS_AND_VEL,
    CLEAR_FOCUS,
    PLAYER_PED_ID,
    GET_ENTITY_COORDS,
];

/// Tipos de câmera tentados por padrão, na ordem (joaat dos nomes das câmeras de script do GTA V / RDR2).
/// NÃO confirmados nesta versão (estão nos dados do jogo, não no exe). DEFAULT_ANIMATED_CAMERA 0x397ED48C é o
/// único que aparece no exe (VISE, `cmp ebp, 0x397ED48C` em 0x04A1DEAF), mas é de animação: fica por último.
pub const TIPOS_PADRAO: [&str; 4] = ["DEFAULT_SCRIPTED_CAMERA", "DEFAULT_SCRIPTED_FLY_CAMERA", "DEFAULT_SPLINE_CAMERA", "DEFAULT_ANIMATED_CAMERA"];

pub type V3 = [f32; 3];

use std::sync::atomic::{AtomicBool, Ordering};

pub fn joaat(s: &str) -> u32 {
    crate::cru::joaat(s)
}

pub fn nome_tipo(h: u32) -> &'static str {
    TIPOS_PADRAO.iter().copied().find(|n| joaat(n) == h).unwrap_or("?")
}

/// Vector3 -> 2 células (x | y<<32, z).
pub fn celulas(v: V3) -> [u64; 2] {
    [v[0].to_bits() as u64 | ((v[1].to_bits() as u64) << 32), v[2].to_bits() as u64]
}

/// 2 células -> Vector3.
pub fn vetor(c0: u64, c1: u64) -> V3 {
    [f32::from_bits(c0 as u32), f32::from_bits((c0 >> 32) as u32), f32::from_bits(c1 as u32)]
}

fn finito(v: V3) -> bool {
    v.iter().all(|x| x.is_finite() && x.abs() < 100_000.0)
}

fn dist(a: V3, b: V3) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

// ------------------------------------------------------------------------------------------- pedidos

/// Câmera de cinema: gira devagar em volta de `centro`, olhando para ele.
#[derive(Clone, Debug, PartialEq)]
pub struct Orbita {
    pub centro: V3,
    /// Distância horizontal até o centro (m).
    pub raio: f32,
    /// Altura acima do centro (m).
    pub altura: f32,
    pub fov: f32,
    /// Giro em graus por segundo (0 = parada; negativo = outro sentido).
    pub giro: f32,
    /// Ângulo inicial em graus (0 = câmera a leste do centro).
    pub angulo: f32,
}

impl Default for Orbita {
    fn default() -> Self {
        Orbita { centro: [0.0; 3], raio: 320.0, altura: 180.0, fov: 45.0, giro: 1.2, angulo: 225.0 }
    }
}

/// Descida do céu até o personagem (troca de personagem do GTA V): cortes secos de cima para baixo, olhando
/// quase reto para baixo, cada um aproximando um pouco; no fim a câmera do jogo volta com transição suave.
#[derive(Clone, Debug, PartialEq)]
pub struct Descida {
    /// None = posição do jogador lida no jogo no primeiro tick.
    pub alvo: Option<V3>,
    /// Alturas acima do alvo (m), da primeira (mais alta) até a última.
    pub alturas: Vec<f32>,
    /// Quanto o primeiro plano fica na tela (ms).
    pub primeiro_ms: u32,
    /// Quanto cada plano seguinte fica (ms).
    pub passo_ms: u32,
    /// Transição de volta para a câmera do jogo (ms).
    pub suave_ms: u32,
    pub fov: f32,
}

impl Default for Descida {
    fn default() -> Self {
        Descida { alvo: None, alturas: vec![900.0, 320.0, 110.0, 35.0], primeiro_ms: 1200, passo_ms: 700, suave_ms: 1100, fov: 50.0 }
    }
}

/// v154: a vista da câmera na tela num instante (rotação nas unidades do jogo: radianos, ordem ORDEM_ROT).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vista {
    pub pos: V3,
    pub rot: V3,
    pub fov: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Cinematica(Orbita),
    Descida(Descida),
    /// Solta a câmera (transição de volta em `suave_ms`; 0 = corte seco).
    Parar { suave_ms: u32 },
    /// v154 (win.rs, tela do 6M com foco): congela a vista numa câmera NOSSA parada exatamente onde a câmera do jogo está (None = lê
    /// a tela na hora de criar; Some = recria com a vista guardada). Assim a câmera de AFK (idle) do jogo não aparece. Só com o
    /// plano livre: nunca por cima da cinemática / descida / devolução.
    Fixa(Option<Vista>),
    /// v154: a tela soltou o teclado/mouse: solta a congelada (só ela; as outras câmeras seguem).
    Desfixa,
}

fn num(v: &serde_json::Value, k: &str) -> Option<f32> {
    v.get(k).and_then(serde_json::Value::as_f64).map(|x| x as f32).filter(|x| x.is_finite())
}

fn ms(v: &serde_json::Value, k: &str, padrao: u32, max: u32) -> u32 {
    num(v, k).map_or(padrao, |x| x.clamp(0.0, max as f32) as u32)
}

fn ponto(v: &serde_json::Value) -> Option<V3> {
    let p = [num(v, "x")?, num(v, "y")?, num(v, "z")?];
    finito(p).then_some(p)
}

impl Pedido {
    /// Pedido vindo do Lua (`__cam(tipo, tabela)`). Erro em texto claro para o log do recurso.
    pub fn do_lua(tipo: &str, t: &serde_json::Value) -> Result<Pedido, String> {
        match tipo {
            "cinematica" => {
                let centro = ponto(t).ok_or("SixmCameraCinematic(x, y, z, opcoes): x, y, z precisam ser números")?;
                let p = Orbita::default();
                Ok(Pedido::Cinematica(Orbita {
                    centro,
                    raio: num(t, "raio").map_or(p.raio, |v| v.clamp(0.0, 3000.0)),
                    altura: num(t, "altura").map_or(p.altura, |v| v.clamp(-50.0, 2500.0)),
                    fov: num(t, "fov").map_or(p.fov, |v| v.clamp(5.0, 120.0)),
                    giro: num(t, "giro").map_or(p.giro, |v| v.clamp(-30.0, 30.0)),
                    angulo: num(t, "angulo").map_or(p.angulo, |v| v.rem_euclid(360.0)),
                }))
            }
            "descida" => {
                let p = Descida::default();
                let alvo = match (t.get("x"), t.get("y"), t.get("z")) {
                    (None, None, None) => None,
                    _ => Some(ponto(t).ok_or("SixmCameraSwitchDown(x, y, z, opcoes): x, y, z precisam ser números (ou nada = posição do jogador)")?),
                };
                let alturas = match t.get("alturas").and_then(serde_json::Value::as_array) {
                    Some(a) => {
                        let v: Vec<f32> = a.iter().filter_map(serde_json::Value::as_f64).map(|x| x as f32).filter(|x| x.is_finite() && *x > 1.0 && *x <= 3000.0).take(8).collect();
                        if v.is_empty() {
                            return Err("SixmCameraSwitchDown: alturas precisa de números entre 1 e 3000".into());
                        }
                        v
                    }
                    None => p.alturas,
                };
                Ok(Pedido::Descida(Descida {
                    alvo,
                    alturas,
                    primeiro_ms: ms(t, "primeiro", p.primeiro_ms, 10_000),
                    passo_ms: ms(t, "passo", p.passo_ms, 10_000),
                    suave_ms: ms(t, "suave", p.suave_ms, 10_000),
                    fov: num(t, "fov").map_or(p.fov, |v| v.clamp(5.0, 120.0)),
                }))
            }
            "parar" => Ok(Pedido::Parar { suave_ms: ms(t, "suave", 0, 10_000) }),
            _ => Err(format!("câmera: pedido desconhecido {tipo:?}")),
        }
    }

    pub fn descrever(&self) -> String {
        let v = |p: V3| format!("({:.1}, {:.1}, {:.1})", p[0], p[1], p[2]);
        match self {
            Pedido::Cinematica(o) => format!(
                "cinematica centro {} raio {:.0} altura {:.0} fov {:.0} giro {:.2} graus/s",
                v(o.centro),
                o.raio,
                o.altura,
                o.fov,
                o.giro
            ),
            Pedido::Descida(d) => format!(
                "descida alvo {} alturas {:?} primeiro {} ms passo {} ms suave {} ms",
                d.alvo.map_or("(posicao do jogador)".into(), v),
                d.alturas,
                d.primeiro_ms,
                d.passo_ms,
                d.suave_ms
            ),
            Pedido::Parar { suave_ms } => format!("parar (suave {suave_ms} ms)"),
            Pedido::Fixa(None) => "congelar a vista atual (tela com foco)".into(),
            Pedido::Fixa(Some(x)) => format!("congelar em {} fov {:.1}", v(x.pos), x.fov),
            Pedido::Desfixa => "soltar a vista congelada".into(),
        }
    }
}

// ------------------------------------------------------------------------------------------- caminhos

/// Onde a câmera está e para onde olha num instante.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quadro {
    pub pos: V3,
    pub olha: V3,
}

pub fn orbita_em(o: &Orbita, t_ms: u64) -> Quadro {
    let a = (o.angulo + o.giro * t_ms as f32 / 1000.0).to_radians();
    Quadro { pos: [o.centro[0] + o.raio * a.cos(), o.centro[1] + o.raio * a.sin(), o.centro[2] + o.altura], olha: o.centro }
}

/// Fração de cada plano em que a câmera desce (aproxima) devagar: termina em 82% da altura do começo.
pub const APROXIMA: f32 = 0.82;
/// Afasta a câmera do eixo vertical (fração da altura) para POINT_CAM_AT_COORD não olhar exatamente para
/// baixo (vetor paralelo ao "para cima" do mundo).
pub const AFASTA: f32 = 0.08;

/// (índice do plano, ms dentro do plano). None = a descida acabou.
pub fn plano_da_descida(d: &Descida, t_ms: u64) -> Option<(usize, u64, u64)> {
    let mut ini = 0u64;
    for i in 0..d.alturas.len() {
        let dur = if i == 0 { d.primeiro_ms } else { d.passo_ms } as u64;
        if t_ms < ini + dur {
            return Some((i, t_ms - ini, dur.max(1)));
        }
        ini += dur;
    }
    None
}

pub fn duracao_descida(d: &Descida) -> u64 {
    d.alturas.iter().enumerate().map(|(i, _)| if i == 0 { d.primeiro_ms } else { d.passo_ms } as u64).sum()
}

pub fn descida_em(d: &Descida, alvo: V3, t_ms: u64) -> Option<(usize, Quadro)> {
    let (i, dentro, dur) = plano_da_descida(d, t_ms)?;
    let f = dentro as f32 / dur as f32;
    // desacelera no fim do plano (ease-out): o corte seguinte acontece com a câmera quase parada
    let f = 1.0 - (1.0 - f) * (1.0 - f);
    let h0 = d.alturas[i];
    let h = h0 + (h0 * APROXIMA - h0) * f;
    let off = (h * AFASTA).max(0.5);
    Some((i, Quadro { pos: [alvo[0], alvo[1] - off, alvo[2] + h], olha: alvo }))
}

// ------------------------------------------------------------------------------------------- config

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// `camera = 0|1`. Com 0 nada é chamado e os pedidos dos scripts só viram uma linha de log.
    pub ligado: bool,
    /// `camera_tipo = NOME | 0xHASH, ...`: tipos de câmera tentados em CREATE_CAMERA_WITH_PARAMS, na ordem.
    pub tipos: Vec<u32>,
}

impl Default for Config {
    fn default() -> Self {
        Config { ligado: false, tipos: TIPOS_PADRAO.iter().map(|n| joaat(n)).collect() }
    }
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        match k {
            "camera" => self.ligado = v.trim() == "1",
            "camera_tipo" => {
                let t: Vec<u32> = v.split(',').filter_map(crate::clima::hash_de).take(8).collect();
                self.tipos = if t.is_empty() { Config::default().tipos } else { t };
            }
            _ => return false,
        }
        true
    }
    pub fn descrever(&self) -> String {
        let t: Vec<String> = self.tipos.iter().map(|h| format!("{h:#010x} ({})", nome_tipo(*h))).collect();
        format!("camera={} camera_tipo=[{}]", self.ligado as u8, t.join(", "))
    }
}

// ------------------------------------------------------------------------------------------- plano

/// O jogo visto pelo plano (falso nos testes).
pub trait Jogo {
    /// Resultado de 0x00A54D90 neste tick (0 = o script deste tick não tem handler: CREATE proibida).
    fn handler_atual(&mut self) -> u64;
    fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4];
    /// v147: a troca Jason/Lucia pedida pelo script ainda não apareceu (protagonista.rs): a descida segura o último plano.
    fn troca_de_protagonista(&mut self) -> bool {
        crate::protagonista::segura_camera() || crate::npc::segura_camera()
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Modo {
    Orbita(Orbita),
    /// `corte`: t (ms) do último corte de plano (tremor); `solta`: t em que solta a câmera (depois do flash subir).
    Descida { d: Descida, alvo: V3, plano: usize, corte: u64, solta: Option<u64> },
    /// v154: parada na vista da hora em que a tela pegou o foco.
    Fixa(Vista),
}

#[derive(Clone, Debug, PartialEq)]
enum Estado {
    Livre,
    /// Esperando um tick com handler para criar.
    Criando { pedido: Pedido, desde: u64, esperas: u64 },
    /// `visto`: última conferência da tela (0 = nunca); `falhas`: conferências seguidas em que a tela NÃO mostrava a nossa câmera.
    Rodando { cam: i32, tipo: u32, modo: Modo, inicio: u64, visto: u64, falhas: u8, ultima_existe: u64 },
    /// RENDER_SCRIPT_CAMS(0, suave) mandado; DESTROY_CAM quando a transição acabar.
    /// `devolve`: depois confere a volta da câmera do jogo (Devolvendo). A congelada não (sem toque de S/W).
    Soltando { cam: i32, ate: u64, devolve: bool },
    /// v133: câmera solta; confere se a câmera do JOGO voltou para a tela. MEDIDO no v132c: um script da história deixou uma
    /// câmera dele ligada (a tela ficou nela durante a órbita, em (57,-1895)) e, quando a nossa saiu, a tela voltou para a dela,
    /// parada, até o jogador mexer. RENDER_SCRIPT_CAMS vale para o script que chama: aqui ele é chamado a cada tick (cada tick
    /// roda num script diferente) até IS_GAMEPLAY_CAM_RENDERING dizer que a câmera do jogo voltou, ou DEVOLVE_MS.
    Devolvendo { desde: u64, ultima: u64, vezes: u32 },
}

/// Sem um script com handler em tanto tempo: desiste (o jogo segue com a câmera normal).
pub const ESPERA_MAX_MS: u64 = 8_000;
/// Descida nunca passa disto, aconteça o que acontecer.
pub const DESCIDA_MAX_MS: u64 = 30_000;
/// De quanto em quanto tempo confere se a câmera ainda existe.
pub const CONFERE_MS: u64 = 1_000;
/// v130: no fim da descida o personagem tem que estar a até SEGURA_DIST m do alvo; senão segura o último plano até SEGURA_MS.
pub const SEGURA_DIST: f32 = 30.0;
pub const SEGURA_MS: u64 = 6_000;
/// v131: tremor quando a descida bate num plano novo: dura TREMOR_MS e some com e^(-t/85 ms). Mexe só no ponto para onde a
/// câmera olha (balança o ângulo ~0,35° no começo em qualquer altura: deslocamento = 0,6% da altura do plano).
pub const TREMOR_MS: u64 = 350;
pub fn tremor(dt_ms: u64, altura: f32) -> V3 {
    if dt_ms >= TREMOR_MS {
        return [0.0; 3];
    }
    let t = dt_ms as f32 / 1000.0;
    // v133: o dono achou forte o de 0,6%: um terço (0,2% da altura, ~0,12 grau) e some mais rápido
    let a = (altura * 0.002).clamp(0.02, 2.0) * (-(dt_ms as f32) / 70.0).exp();
    let w = std::f32::consts::TAU;
    [a * (w * 21.0 * t).sin(), a * 0.6 * (w * 29.0 * t + 1.3).sin(), a * 0.8 * (w * 24.5 * t + 0.4).cos()]
}
/// v131: flash na troca para a câmera do personagem: a câmera solta FLASH_PICO_MS depois do flash começar (no pico do branco),
/// com no máximo FLASH_SUAVE_MS de transição.
pub const FLASH_PICO_MS: u64 = 90;
pub const FLASH_SUAVE_MS: u32 = 300;
/// Brilho do flash (0..1) t ms depois de começar: sobe rápido (75 ms, suave), cai em curva (~400 ms). 0 depois de FLASH_MS.
pub const FLASH_MS: u64 = 2_100;
/// v133: o branco fica no pico por FLASH_SEGURA_MS antes de cair (o dono achou o de 0,5 s curto).
pub const FLASH_SEGURA_MS: u64 = 250; // v136: 150 -> 250 (pedido do dono: mais longo)
pub fn flash_alfa(t_ms: u64) -> f32 {
    const PICO: f32 = 0.9;
    let t = t_ms as f32;
    if t_ms >= FLASH_MS {
        0.0
    } else if t < FLASH_PICO_MS as f32 {
        let x = t / FLASH_PICO_MS as f32;
        PICO * x * x * (3.0 - 2.0 * x)
    } else if t_ms < FLASH_PICO_MS + FLASH_SEGURA_MS {
        PICO
    } else {
        // v134: um pouco mais longo que o v133 (pedido do dono): segura 150 ms e cai com 330 ms
        PICO * (-(t - (FLASH_PICO_MS + FLASH_SEGURA_MS) as f32) / 460.0).exp() // v136: cai com 460 ms (antes 330)
    }
}
/// v131: hora em que o flash começou (o win.rs desenha na camada por cima do jogo).
pub static FLASH_DESDE: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// v133: conferência da volta da câmera do jogo: a cada DEVOLVE_PASSO_MS, por no máximo DEVOLVE_MS.
pub const DEVOLVE_PASSO_MS: u64 = 30;
pub const DEVOLVE_MS: u64 = 4_000;
/// Scripts diferentes tentados para criar a câmera antes de desistir.
pub const SCRIPTS_MAX: usize = 6;
/// Recriações por pedido de cinema (depois só religa o render).
pub const RECRIAR_MAX: u8 = 2;
/// v137: vezes que a cinemática renasce depois de sumir (o script dono acabou).
pub const RENASCER_MAX: u8 = 4;
/// Conferências seguidas com a tela fora da nossa câmera (órbita) antes de recriar a câmera.
pub const FALHAS_MAX: u8 = 3;
/// v154: a tela tem que ficar com o foco tanto tempo antes de congelar (chat aberto e fechado rápido não cria câmera). A câmera de
/// AFK do jogo leva bem mais que isto para começar; congelar é sem corte visível (mesma posição, rotação e FOV).
pub const FIXA_ESPERA_MS: u64 = 700;
/// v154: transição de volta para a câmera do jogo quando a tela solta (curta: a câmera do jogo ficou parada no mesmo lugar).
pub const FIXA_SOLTA_MS: u32 = 150;
/// v154: a congelada confere a tela/morte a cada tanto.
pub const FIXA_CONFERE_MS: u64 = 500;

/// v154: decide quando pedir Fixa/Desfixa a partir do "tela quer teclado/mouse" (win.rs), com a espera de FIXA_ESPERA_MS.
#[derive(Debug, Default)]
pub struct Gatilho {
    desde: Option<u64>,
    pedida: bool,
}

impl Gatilho {
    pub fn passo(&mut self, quer_input: bool, agora_ms: u64) -> Option<Pedido> {
        if quer_input {
            let desde = *self.desde.get_or_insert(agora_ms);
            if !self.pedida && agora_ms.saturating_sub(desde) >= FIXA_ESPERA_MS {
                self.pedida = true;
                return Some(Pedido::Fixa(None));
            }
            None
        } else {
            self.desde = None;
            std::mem::take(&mut self.pedida).then_some(Pedido::Desfixa)
        }
    }
}

/// v130: a última conferência viu a NOSSA câmera na tela (GET_FINAL_RENDERED_CAM_COORD perto da pedida). Zera ao soltar/limpar.
/// Os scripts leem com `SixmCameraOnScreen()` (a tela de personagem só fica transparente com isto) e a tela de carregamento espera isto.
pub static NA_TELA: AtomicBool = AtomicBool::new(false);
/// v161b: o ponto para onde a nossa câmera está apontada (POINT_CAM_AT_COORD); a foto do rosto projeta a cabeça com ele
/// (sem depender da unidade/ordem do GET_FINAL_RENDERED_CAM_ROT, que o v161c mostrou não ser a que supusemos).
pub static OLHANDO: std::sync::Mutex<Option<V3>> = std::sync::Mutex::new(None);
/// v130: a cutscene da abertura da história ainda roda (win.rs liga no começo com primeira_vez_auto e desliga quando ela sai).
/// A câmera de cinema só é criada depois: criada antes, a abertura tirava a tela dela.
pub static ESPERAR_ABERTURA: AtomicBool = AtomicBool::new(false);
/// v135: pedido ao win.rs de um toque curto de S e W no teclado. MEDIDO no v134c: depois da descida a tela fica na câmera
/// parada do "cinematográfico de estacionamento" do save da história ((57,-1895), onde a Lucia nasce) até o jogador mexer;
/// RENDER_SCRIPT_CAMS(0) não tira (39 tentativas). O ReVIved-MP anotou o mesmo (docs/game-facts.md: o save sai do
/// cinematográfico com toques breves de W/S).
pub static CUTUCAR: AtomicBool = AtomicBool::new(false);
/// v130: o último pedido dos scripts é a câmera de cinema (tela de personagem). Descida/parar desligam.
pub static CINEMA_PEDIDA: AtomicBool = AtomicBool::new(false);

#[derive(Debug)]
pub struct Plano {
    cfg: Config,
    estado: Estado,
    fila: Vec<Pedido>,
    /// Tipos já recusados nesta sessão (não tenta de novo).
    recusados: Vec<u32>,
    /// Tipo que funcionou (tenta primeiro).
    aceito: Option<u32>,
    foco: bool,
    /// Já disse no log que espera a abertura (uma vez).
    esperou_abertura: bool,
    /// Câmeras recriadas porque a tela não mostrava a nossa (zera a cada pedido novo).
    recriadas: u8,
    /// Scripts (handlers) em que nenhum tipo de câmera foi aceito: não tenta de novo neles.
    handlers_ruins: Vec<u64>,
    /// v137: script onde a câmera atual nasceu (se ela some porque o script acabou, a próxima nasce em outro).
    script_cam: u64,
    /// v137: quantas vezes a cinemática foi recriada depois de sumir.
    renasceu: u8,
    /// Pedido de flash (lido e zerado por `tomar_flash`).
    flash: bool,
    /// IS_GAMEPLAY_CAM_RENDERING conferida na imagem (liga a conferência da volta da câmera do jogo).
    pub tem_gameplay: bool,
    /// v154: as nativas de FIXA conferidas na imagem (sem elas Fixa só vira log).
    pub tem_fixa: bool,
    /// Só testes: no lugar de ESPERAR_ABERTURA (estático, os testes rodam em paralelo).
    #[cfg(test)]
    espera_teste: Option<bool>,
}

impl Plano {
    pub fn novo(cfg: Config) -> Plano {
        Plano { cfg, estado: Estado::Livre, fila: Vec::new(), recusados: Vec::new(), aceito: None, foco: false, esperou_abertura: false, recriadas: 0, handlers_ruins: Vec::new(), script_cam: 0, renasceu: 0, flash: false, tem_gameplay: false, tem_fixa: false,
            #[cfg(test)]
            espera_teste: None,
        }
    }

    pub fn ocupado(&self) -> bool {
        !matches!(self.estado, Estado::Livre) || !self.fila.is_empty()
    }

    pub fn estado_txt(&self) -> &'static str {
        Self::txt(&self.estado)
    }

    pub fn pedir(&mut self, p: Pedido) -> String {
        if matches!(p, Pedido::Fixa(_)) && !self.tem_fixa {
            return "camera: congelar ignorado (GET_FINAL_RENDERED_CAM_ROT/FOV ou IS_ENTITY_DEAD nao conferidas na imagem)".into();
        }
        if matches!(p, Pedido::Cinematica(_) | Pedido::Fixa(None)) && !matches!(self.estado, Estado::Rodando { .. }) {
            self.renasceu = 0;
        }
        if !matches!(p, Pedido::Cinematica(_) | Pedido::Fixa(_) | Pedido::Desfixa) {
            self.recriadas = 0;
        }
        // a mesma órbita de novo (a tela de personagem se redesenha): nada muda
        if let (Pedido::Cinematica(o), Estado::Rodando { modo: Modo::Orbita(a), .. }) = (&p, &self.estado) {
            if o == a {
                return "camera: cinematica igual a atual; nada muda".into();
            }
        }
        let l = format!("camera: pedido {}", p.descrever());
        if self.fila.len() >= 8 {
            self.fila.remove(0);
        }
        self.fila.push(p);
        l
    }

    fn foco(&mut self, j: &mut dyn Jogo, centro: V3, log: &mut Vec<String>) {
        let p = celulas(centro);
        j.chamar(SET_FOCUS_POS_AND_VEL, &[p[0], p[1], 0, 0]);
        self.foco = true;
        log.push(format!("camera: foco de streaming em ({:.1}, {:.1}, {:.1})", centro[0], centro[1], centro[2]));
    }

    fn soltar(&mut self, j: &mut dyn Jogo, cam: i32, suave_ms: u32, agora: u64, log: &mut Vec<String>) {
        self.soltar_com(j, cam, suave_ms, agora, true, log)
    }

    fn soltar_com(&mut self, j: &mut dyn Jogo, cam: i32, suave_ms: u32, agora: u64, devolve: bool, log: &mut Vec<String>) {
        NA_TELA.store(false, Ordering::Release);
        if let Ok(mut o) = OLHANDO.lock() {
            *o = None;
        }
        let suave = suave_ms > 0;
        j.chamar(RENDER_SCRIPT_CAMS, &[0, suave as u64, suave_ms as u64, 1, 0, 0]);
        log.push(format!("camera: RENDER_SCRIPT_CAMS desligado ({}); volta para a camera do jogo", if suave { format!("transicao {suave_ms} ms") } else { "corte seco".into() }));
        self.estado = Estado::Soltando { cam, ate: agora + suave_ms as u64 + 100, devolve };
    }

    fn limpar(&mut self, j: &mut dyn Jogo, cam: Option<i32>, log: &mut Vec<String>) {
        NA_TELA.store(false, Ordering::Release);
        if let Ok(mut o) = OLHANDO.lock() {
            *o = None;
        }
        if let Some(c) = cam {
            j.chamar(DESTROY_CAM, &[c as u32 as u64, 1]);
        }
        if self.foco {
            j.chamar(CLEAR_FOCUS, &[]);
            self.foco = false;
        }
        log.push(format!("camera: solta ({}CLEAR_FOCUS); camera do jogo de volta", cam.map_or(String::new(), |c| format!("DESTROY_CAM {c:#x}, "))));
        self.estado = Estado::Livre;
    }

    fn posicao_do_jogador(j: &mut dyn Jogo) -> Option<V3> {
        let me = j.chamar(PLAYER_PED_ID, &[]);
        if (me[0], me[1]) == (0, 0) {
            return None;
        }
        let p = j.chamar(GET_ENTITY_COORDS, &[me[0], me[1], 1]);
        let v = vetor(p[0], p[1]);
        (finito(v) && v != [0.0; 3]).then_some(v)
    }

    /// v154: o jogador está morto (a câmera da morte é do jogo: a congelada não briga com ela). Sem ped lido = não.
    fn jogador_morto(j: &mut dyn Jogo) -> bool {
        let me = j.chamar(PLAYER_PED_ID, &[]);
        (me[0], me[1]) != (0, 0) && j.chamar(IS_ENTITY_DEAD, &[me[0], me[1]])[0] & 0xFF != 0
    }

    /// v154: a vista que está na tela agora (posição, rotação, FOV). None = algum valor absurdo.
    fn vista_atual(j: &mut dyn Jogo) -> Option<Vista> {
        let c = j.chamar(GET_FINAL_RENDERED_CAM_COORD, &[]);
        let r = j.chamar(GET_FINAL_RENDERED_CAM_ROT, &[ORDEM_ROT]);
        let f = f32::from_bits(j.chamar(GET_FINAL_RENDERED_CAM_FOV, &[])[0] as u32);
        let v = Vista { pos: vetor(c[0], c[1]), rot: vetor(r[0], r[1]), fov: f };
        (finito(v.pos) && v.pos != [0.0; 3] && v.rot.iter().all(|x| x.is_finite() && x.abs() < 1000.0) && f.is_finite() && (1.0..=130.0).contains(&f)).then_some(v)
    }

    /// Primeiro quadro e modo de um pedido de câmera. None = não dá (sem alvo).
    fn modo_de(p: &Pedido, j: &mut dyn Jogo) -> Option<(Modo, Quadro, f32, V3)> {
        match p {
            Pedido::Cinematica(o) => Some((Modo::Orbita(o.clone()), orbita_em(o, 0), o.fov, o.centro)),
            Pedido::Descida(d) => {
                let alvo = d.alvo.or_else(|| Self::posicao_do_jogador(j))?;
                let (_, q) = descida_em(d, alvo, 0)?;
                Some((Modo::Descida { d: d.clone(), alvo, plano: usize::MAX, corte: 0, solta: None }, q, d.fov, alvo))
            }
            Pedido::Fixa(v) => {
                let v = v.or_else(|| Self::vista_atual(j))?;
                Some((Modo::Fixa(v), Quadro { pos: v.pos, olha: v.pos }, v.fov, v.pos))
            }
            Pedido::Parar { .. } | Pedido::Desfixa => None,
        }
    }

    fn mover(j: &mut dyn Jogo, cam: i32, q: Quadro) {
        if let Ok(mut o) = OLHANDO.lock() {
            *o = Some(q.olha);
        }
        let p = celulas(q.pos);
        j.chamar(SET_CAM_COORD, &[cam as u32 as u64, p[0], p[1], 0]);
        let o = celulas(q.olha);
        j.chamar(POINT_CAM_AT_COORD, &[cam as u32 as u64, o[0], o[1]]);
    }

    /// Um passo. Chamado do gancho de scripts (~1 vez por quadro).
    pub fn tick(&mut self, agora: u64, j: &mut dyn Jogo) -> Vec<String> {
        let mut log = Vec::new();
        // pedidos novos
        while !self.fila.is_empty() {
            let p = self.fila.remove(0);
            let estado = std::mem::replace(&mut self.estado, Estado::Livre);
            match (p, estado) {
                // v154: a congelada só nasce com o plano livre (ou trocando uma congelada que está soltando)
                (p @ Pedido::Fixa(_), Estado::Livre) => self.estado = Estado::Criando { pedido: p, desde: agora, esperas: 0 },
                (p @ Pedido::Fixa(_), Estado::Soltando { cam, devolve: false, .. }) => {
                    j.chamar(DESTROY_CAM, &[cam as u32 as u64, 1]);
                    self.estado = Estado::Criando { pedido: p, desde: agora, esperas: 0 };
                }
                (Pedido::Fixa(_), e) => {
                    log.push(format!("camera: tela com foco, mas a camera do 6M esta em uso ({}); nao congelo", Self::txt(&e)));
                    self.estado = e;
                }
                (Pedido::Desfixa, Estado::Rodando { cam, modo: Modo::Fixa(_), .. }) => {
                    log.push("camera: tela soltou o foco; solto a vista congelada".into());
                    self.soltar_com(j, cam, FIXA_SOLTA_MS, agora, false, &mut log);
                }
                (Pedido::Desfixa, Estado::Criando { pedido: Pedido::Fixa(_), .. }) => log.push("camera: tela soltou o foco antes de congelar; pedido cancelado".into()),
                (Pedido::Desfixa, e) => self.estado = e,
                (Pedido::Parar { suave_ms }, Estado::Rodando { cam, modo: Modo::Fixa(_), .. }) => self.soltar_com(j, cam, suave_ms, agora, false, &mut log),
                (Pedido::Parar { suave_ms }, Estado::Rodando { cam, .. }) => self.soltar(j, cam, suave_ms, agora, &mut log),
                (Pedido::Parar { .. }, e @ Estado::Soltando { .. }) => self.estado = e,
                (Pedido::Parar { .. }, Estado::Criando { .. }) => log.push("camera: parar antes de criar: pedido cancelado".into()),
                (p, Estado::Criando { desde, esperas, .. }) => self.estado = Estado::Criando { pedido: p, desde, esperas },
                (Pedido::Parar { .. }, _) => log.push("camera: parar sem camera ativa; nada a fazer".into()),
                (p, Estado::Rodando { cam, tipo, .. }) => match Self::modo_de(&p, j) {
                    // já tem câmera: corta direto para o novo movimento
                    Some((modo, q, fov, centro)) => {
                        j.chamar(SET_CAM_FOV, &[cam as u32 as u64, fov.to_bits() as u64]);
                        Self::mover(j, cam, q);
                        self.foco(j, centro, &mut log);
                        log.push(format!("camera: {} na mesma camera {cam:#x}", self.descr_modo(&modo)));
                        self.estado = Estado::Rodando { cam, tipo, modo, inicio: agora, visto: agora, falhas: 0, ultima_existe: agora };
                    }
                    None => {
                        log.push("camera: descida sem alvo (posicao do jogador nao lida); camera solta".into());
                        self.soltar(j, cam, 0, agora, &mut log);
                    }
                },
                (p, Estado::Soltando { cam, .. }) => {
                    // ainda voltando: destrói a antiga agora e cria outra
                    j.chamar(DESTROY_CAM, &[cam as u32 as u64, 1]);
                    self.estado = Estado::Criando { pedido: p, desde: agora, esperas: 0 };
                }
                (p, _) => self.estado = Estado::Criando { pedido: p, desde: agora, esperas: 0 },
            }
        }
        let estado = std::mem::replace(&mut self.estado, Estado::Livre);
        self.estado = match estado {
            Estado::Livre => Estado::Livre,
            Estado::Criando { pedido, desde, esperas } if matches!(pedido, Pedido::Cinematica(_)) && self.esperar_abertura() => {
                if !self.esperou_abertura {
                    self.esperou_abertura = true;
                    log.push("camera: cinematica pedida; espero a cutscene da abertura sair para criar (criada antes, a abertura tirava a tela dela)".into());
                }
                let _ = desde;
                Estado::Criando { pedido, desde: agora, esperas }
            }
            Estado::Criando { pedido, desde, esperas } => {
                if agora.saturating_sub(desde) > ESPERA_MAX_MS {
                    log.push(format!("camera: DESISTI: {esperas} ticks sem um script com handler em {} s; o jogo segue com a camera normal", ESPERA_MAX_MS / 1000));
                    Estado::Livre
                } else {
                    let h = j.handler_atual();
                    // v130: um script onde nenhum tipo foi aceito não é tentado de novo (pode ser o que está saindo)
                    if h == 0 || self.handlers_ruins.contains(&h) {
                        if esperas == 0 {
                            log.push("camera: esperando um script com handler para criar a camera".into());
                        }
                        Estado::Criando { pedido, desde, esperas: esperas + 1 }
                    } else {
                        log.push(format!("camera: script com handler {h:#x} depois de {esperas} ticks; criando"));
                        self.criar(pedido, agora, h, j, &mut log)
                    }
                }
            }
            Estado::Rodando { cam, tipo, modo, inicio, visto, falhas, ultima_existe } => self.rodar(cam, tipo, modo, inicio, visto, falhas, ultima_existe, agora, j, &mut log),
            Estado::Soltando { cam, ate, devolve } => {
                if agora >= ate {
                    self.limpar(j, Some(cam), &mut log);
                    if !devolve {
                        if self.tem_gameplay {
                            let ok = j.chamar(IS_GAMEPLAY_CAM_RENDERING, &[])[0] & 0xFF != 0;
                            log.push(format!("camera: vista congelada solta; camera do jogo na tela: {}", if ok { "sim" } else { "NAO (outra camera do jogo, ex.: AFK, ate o jogador mexer)" }));
                        }
                        Estado::Livre
                    } else if self.tem_gameplay {
                        Estado::Devolvendo { desde: agora, ultima: 0, vezes: 0 }
                    } else {
                        Estado::Livre
                    }
                } else {
                    Estado::Soltando { cam, ate, devolve }
                }
            }
            Estado::Devolvendo { desde, ultima, vezes } => {
                if agora.saturating_sub(ultima) < DEVOLVE_PASSO_MS {
                    Estado::Devolvendo { desde, ultima, vezes }
                } else if j.chamar(IS_GAMEPLAY_CAM_RENDERING, &[])[0] & 0xFF != 0 {
                    log.push(if vezes == 0 {
                        "camera: conferido: a camera do jogo voltou para a tela".to_string()
                    } else {
                        format!("camera: conferido: a camera do jogo voltou depois de {vezes} RENDER_SCRIPT_CAMS(0) em outros scripts")
                    });
                    Estado::Livre
                } else if agora.saturating_sub(desde) > DEVOLVE_MS {
                    log.push(format!("camera: a camera do jogo NAO voltou em {} ms ({vezes} tentativas); outra camera de script segue na tela", DEVOLVE_MS));
                    Estado::Livre
                } else {
                    if vezes == 0 {
                        log.push("camera: a camera do jogo nao voltou (outra camera de script na tela); desligo o render de script em cada script ate ela voltar".into());
                    }
                    // v135: depois de ~150 ms sem voltar, e de novo depois de ~1,2 s: um toque de S/W (sai do cinematográfico do save)
                    if vezes == 5 || vezes == 40 {
                        CUTUCAR.store(true, Ordering::Release);
                        log.push("camera: pedi um toque curto de S e W (o save da historia so sai do cinematografico com o jogador mexendo)".into());
                    }
                    j.chamar(RENDER_SCRIPT_CAMS, &[0, 0, 0, 1, 0, 0]);
                    Estado::Devolvendo { desde, ultima: agora, vezes: vezes + 1 }
                }
            }
        };
        log
    }

    /// O flash da troca de câmera foi pedido neste tick (zera).
    pub fn tomar_flash(&mut self) -> bool {
        std::mem::take(&mut self.flash)
    }

    fn esperar_abertura(&self) -> bool {
        #[cfg(test)]
        if let Some(v) = self.espera_teste {
            return v;
        }
        ESPERAR_ABERTURA.load(Ordering::Acquire)
    }

    fn txt(e: &Estado) -> &'static str {
        match e {
            Estado::Livre => "livre",
            Estado::Criando { .. } => "criando",
            Estado::Rodando { modo: Modo::Orbita(_), .. } => "cinematica",
            Estado::Rodando { modo: Modo::Descida { .. }, .. } => "descida",
            Estado::Rodando { modo: Modo::Fixa(_), .. } => "fixa",
            Estado::Soltando { .. } => "soltando",
            Estado::Devolvendo { .. } => "devolvendo",
        }
    }

    fn descr_modo(&self, m: &Modo) -> String {
        match m {
            Modo::Fixa(v) => format!(
                "vista congelada em ({:.1}, {:.1}, {:.1}) rot ({:.3}, {:.3}, {:.3}) fov {:.1}",
                v.pos[0], v.pos[1], v.pos[2], v.rot[0], v.rot[1], v.rot[2], v.fov
            ),
            Modo::Orbita(o) => format!("cinematica em volta de ({:.1}, {:.1}, {:.1})", o.centro[0], o.centro[1], o.centro[2]),
            Modo::Descida { d, alvo, .. } => {
                format!("descida sobre ({:.1}, {:.1}, {:.1}) em {} planos, {} ms", alvo[0], alvo[1], alvo[2], d.alturas.len(), duracao_descida(d))
            }
        }
    }

    fn criar(&mut self, pedido: Pedido, agora: u64, h: u64, j: &mut dyn Jogo, log: &mut Vec<String>) -> Estado {
        let fixa = matches!(pedido, Pedido::Fixa(_));
        if fixa && Self::jogador_morto(j) {
            log.push("camera: jogador morto (camera da morte do jogo); nao congelo".into());
            return Estado::Livre;
        }
        let Some((modo, q, fov, centro)) = Self::modo_de(&pedido, j) else {
            log.push(if fixa { "camera: vista da tela nao lida (valores absurdos); nao congelo" } else { "camera: descida sem alvo (posicao do jogador nao lida); nada feito" }.into());
            return Estado::Livre;
        };
        let rot = match &modo {
            Modo::Fixa(v) => celulas(v.rot),
            _ => [0, 0],
        };
        let mut tipos: Vec<u32> = self.aceito.into_iter().collect();
        tipos.extend(self.cfg.tipos.iter().copied().filter(|t| Some(*t) != self.aceito && !self.recusados.contains(t)));
        if tipos.is_empty() {
            log.push("camera: todos os tipos de camera ja foram recusados nesta sessao; nada feito (ver camera_tipo)".into());
            return Estado::Livre;
        }
        let p = celulas(q.pos);
        let mut falhos = Vec::new();
        for tipo in tipos {
            // (tipo, pos, rot (0 fora da congelada), fov, ativar 1, ordem 2)
            let r = j.chamar(CREATE_CAMERA_WITH_PARAMS, &[tipo as u64, p[0], p[1], rot[0], rot[1], fov.to_bits() as u64, 1, ORDEM_ROT]);
            let cam = r[0] as u32 as i32;
            let existe = cam >= 0 && j.chamar(DOES_CAM_EXIST, &[cam as u32 as u64])[0] & 0xFF != 0;
            if !existe {
                log.push(format!("camera: tipo {tipo:#010x} ({}) recusado (CREATE_CAMERA_WITH_PARAMS devolveu {cam})", nome_tipo(tipo)));
                falhos.push(tipo);
                continue;
            }
            // só é recusa do TIPO quando outro tipo deu certo no mesmo script
            self.recusados.extend(falhos);
            self.handlers_ruins.clear();
            self.script_cam = h;
            self.aceito = Some(tipo);
            if !fixa {
                let o = celulas(q.olha);
                j.chamar(POINT_CAM_AT_COORD, &[cam as u32 as u64, o[0], o[1]]);
            }
            j.chamar(RENDER_SCRIPT_CAMS, &[1, 0, 0, 1, 0, 0]);
            log.push(format!("camera: criada {cam:#x} tipo {tipo:#010x} ({}); RENDER_SCRIPT_CAMS ligado; {}", nome_tipo(tipo), self.descr_modo(&modo)));
            if !fixa {
                self.foco(j, centro, log);
            }
            return Estado::Rodando { cam, tipo, modo, inicio: agora, visto: 0, falhas: 0, ultima_existe: agora };
        }
        // v130: MEDIDO no v130c: logo depois da abertura sair, o script do tick recusou os 4 tipos (-1); antes do v130 os mesmos tipos
        // davam certo em outro script. Então nenhum aceito = o SCRIPT não serve: tenta em outro (até SCRIPTS_MAX) antes de desistir.
        self.handlers_ruins.push(h);
        if self.handlers_ruins.len() < SCRIPTS_MAX {
            log.push(format!("camera: nenhum tipo aceito no script {h:#x}; tento em outro script ({}/{SCRIPTS_MAX})", self.handlers_ruins.len()));
            return Estado::Criando { pedido, desde: agora, esperas: 0 };
        }
        self.handlers_ruins.clear();
        log.push("camera: NENHUM tipo de camera aceito em nenhum script; sem camera (o jogo segue normal). Tente camera_tipo = 0xHASH no sixm.ini".into());
        Estado::Livre
    }

    #[allow(clippy::too_many_arguments)]
    fn rodar(&mut self, cam: i32, tipo: u32, modo: Modo, inicio: u64, mut visto: u64, mut falhas: u8, mut ultima_existe: u64, agora: u64, j: &mut dyn Jogo, log: &mut Vec<String>) -> Estado {
        let t = agora.saturating_sub(inicio);
        if agora.saturating_sub(ultima_existe) >= CONFERE_MS {
            ultima_existe = agora;
            if j.chamar(DOES_CAM_EXIST, &[cam as u32 as u64])[0] & 0xFF == 0 {
                // v137 (medido no v136c: a câmera de fundo nasceu num script que acabou 0,5 s depois e a tela de
                // personagem ficou com a vista da história): a cinemática renasce em OUTRO script (até RENASCER_MAX).
                if let Modo::Fixa(v) = &modo {
                    if self.renasceu < RENASCER_MAX {
                        self.renasceu += 1;
                        if self.script_cam != 0 && !self.handlers_ruins.contains(&self.script_cam) {
                            self.handlers_ruins.push(self.script_cam);
                        }
                        log.push(format!("camera: congelada {cam:#x} sumiu (o script dono acabou); renasce na mesma vista em outro script ({}/{RENASCER_MAX})", self.renasceu));
                        return Estado::Criando { pedido: Pedido::Fixa(Some(*v)), desde: agora, esperas: 0 };
                    }
                }
                if let Modo::Orbita(o) = &modo {
                    if self.renasceu < RENASCER_MAX {
                        self.renasceu += 1;
                        if self.script_cam != 0 && !self.handlers_ruins.contains(&self.script_cam) {
                            self.handlers_ruins.push(self.script_cam);
                        }
                        log.push(format!("camera: {cam:#x} sumiu (o script dono acabou); a cinematica renasce em outro script ({}/{RENASCER_MAX})", self.renasceu));
                        return Estado::Criando { pedido: Pedido::Cinematica(o.clone()), desde: agora, esperas: 0 };
                    }
                }
                log.push(format!("camera: {cam:#x} sumiu (o script dono acabou?); limpando"));
                j.chamar(RENDER_SCRIPT_CAMS, &[0, 0, 0, 1, 0, 0]);
                self.limpar(j, None, log);
                return Estado::Livre;
            }
        }
        if let Modo::Fixa(v) = modo {
            return self.rodar_fixa(cam, tipo, v, inicio, visto, falhas, ultima_existe, agora, j, log);
        }
        let (q, modo) = match modo {
            Modo::Fixa(_) => unreachable!(),
            Modo::Orbita(o) => (orbita_em(&o, t), Modo::Orbita(o)),
            Modo::Descida { d, alvo, plano, corte, solta } => {
                let fim = duracao_descida(&d);
                let ultimo = || descida_em(&d, alvo, fim.saturating_sub(1)).map(|(_, q)| q).unwrap_or(Quadro { pos: [alvo[0], alvo[1] - 20.0, alvo[2] + 35.0], olha: alvo });
                match (solta, descida_em(&d, alvo, t)) {
                    // v131: flash subindo; a câmera solta no pico (o corte para a câmera do jogo fica embaixo do branco)
                    (Some(s), _) => {
                        if t >= s {
                            log.push(format!("camera: flash no pico; solto a camera ({} ms de transicao)", d.suave_ms.min(FLASH_SUAVE_MS)));
                            self.soltar(j, cam, d.suave_ms.min(FLASH_SUAVE_MS), agora, log);
                            return std::mem::replace(&mut self.estado, Estado::Livre);
                        }
                        (ultimo(), Modo::Descida { d, alvo, plano, corte, solta })
                    }
                    (None, Some((i, mut q))) if t < DESCIDA_MAX_MS => {
                        let mut corte = corte;
                        if i != plano {
                            corte = t;
                            log.push(format!("camera: descida plano {}/{} altura {:.0} m (t {} ms); tremor", i + 1, d.alturas.len(), d.alturas[i], t));
                        }
                        let tr = tremor(t.saturating_sub(corte), d.alturas[i]);
                        q.olha = [q.olha[0] + tr[0], q.olha[1] + tr[1], q.olha[2] + tr[2]];
                        (q, Modo::Descida { d, alvo, plano: i, corte, solta: None })
                    }
                    (None, _) => {
                        // v130: só desce até o personagem com ele de fato no alvo (o teleporte do servidor pode chegar depois do
                        // fim dos planos). Fora (> SEGURA_DIST m ou sem posição): segura o último plano até SEGURA_MS a mais.
                        let longe = Self::posicao_do_jogador(j).is_none_or(|p| dist(p, alvo) > SEGURA_DIST);
                        // v147: e só com a troca Jason/Lucia já feita (o jogador nunca vê o protagonista errado na chegada)
                        let trocando = j.troca_de_protagonista();
                        if (longe || trocando) && t < fim + SEGURA_MS {
                            if plano != usize::MAX {
                                let porque = if longe { "o personagem ainda nao esta no alvo" } else { "a troca de protagonista ainda nao apareceu" };
                                log.push(format!("camera: descida no fim, mas {porque}; seguro o ultimo plano (ate {} ms)", SEGURA_MS));
                            }
                            (ultimo(), Modo::Descida { d, alvo, plano: usize::MAX, corte, solta: None })
                        } else {
                            log.push(format!(
                                "camera: descida terminou ({} ms); {}; flash",
                                t,
                                if longe {
                                    "o personagem NAO chegou no alvo no limite; solto mesmo assim"
                                } else if trocando {
                                    "a troca de protagonista NAO apareceu no limite; solto mesmo assim"
                                } else {
                                    "personagem conferido no alvo; chegando nele"
                                }
                            ));
                            self.flash = true;
                            (ultimo(), Modo::Descida { d, alvo, plano, corte, solta: Some(t + FLASH_PICO_MS) })
                        }
                    }
                }
            }
        };
        Self::mover(j, cam, q);
        // v130: a tela é conferida a cada CONFERE_MS (antes só uma vez, 500 ms depois de criar). MEDIDO no v129c: a câmera nasce
        // embaixo da tela de carregamento e a abertura da história / os scripts dela podem tirar a tela da nossa câmera depois;
        // a tela de personagem aparecia em cima da câmera do jogo (a história). Na órbita: religa RENDER_SCRIPT_CAMS e, depois de
        // FALHAS_MAX seguidas, recria a câmera. Na descida (cortes de plano) só a primeira conferência, como antes.
        let orbita = matches!(modo, Modo::Orbita(_));
        if t >= 500 && (visto == 0 || (orbita && agora.saturating_sub(visto) >= CONFERE_MS)) {
            let primeira = visto == 0;
            visto = agora;
            let r = j.chamar(GET_FINAL_RENDERED_CAM_COORD, &[]);
            let v = vetor(r[0], r[1]);
            let bate = finito(v) && dist(v, q.pos) < 25.0;
            NA_TELA.store(bate, Ordering::Release);
            if primeira {
                log.push(format!(
                    "camera: conferencia: camera na tela em ({:.1}, {:.1}, {:.1}), pedida ({:.1}, {:.1}, {:.1}): {}",
                    v[0], v[1], v[2], q.pos[0], q.pos[1], q.pos[2],
                    if bate { "BATE (camera de script na tela)" } else { "NAO bate (a tela nao esta mostrando a nossa camera)" }
                ));
            }
            if bate {
                if falhas > 0 {
                    log.push(format!("camera: a tela voltou para a nossa camera depois de {falhas} conferencia(s) fora"));
                }
                falhas = 0;
            } else if orbita {
                falhas = falhas.saturating_add(1);
                if falhas >= FALHAS_MAX && self.recriadas >= RECRIAR_MAX {
                    if falhas == FALHAS_MAX {
                        log.push(format!("camera: a tela segue fora da nossa camera depois de {RECRIAR_MAX} recriacao(oes); paro de recriar (so religo o render)"));
                    }
                } else if falhas >= FALHAS_MAX {
                    self.recriadas += 1;
                    log.push(format!("camera: a tela continua fora da nossa camera ({falhas} conferencias; na tela ({:.1}, {:.1}, {:.1})); RECRIANDO a camera", v[0], v[1], v[2]));
                    j.chamar(DESTROY_CAM, &[cam as u32 as u64, 1]);
                    let Modo::Orbita(o) = modo else { unreachable!() };
                    return Estado::Criando { pedido: Pedido::Cinematica(o), desde: agora, esperas: 0 };
                }
                if !primeira {
                    log.push(format!("camera: a tela saiu da nossa camera (na tela ({:.1}, {:.1}, {:.1})); religando RENDER_SCRIPT_CAMS ({falhas}/{FALHAS_MAX})", v[0], v[1], v[2]));
                }
                j.chamar(RENDER_SCRIPT_CAMS, &[1, 0, 0, 1, 0, 0]);
            }
        }
        Estado::Rodando { cam, tipo, modo, inicio, visto, falhas, ultima_existe }
    }
}

impl Plano {
    /// v154: a congelada não anda. A cada FIXA_CONFERE_MS: jogador morto -> solta (a câmera da morte é do jogo); a tela não mostra
    /// a nossa -> religa RENDER_SCRIPT_CAMS (sem recriar; NA_TELA não é tocado: é só da cinemática).
    #[allow(clippy::too_many_arguments)]
    fn rodar_fixa(&mut self, cam: i32, tipo: u32, v: Vista, inicio: u64, mut visto: u64, mut falhas: u8, ultima_existe: u64, agora: u64, j: &mut dyn Jogo, log: &mut Vec<String>) -> Estado {
        let t = agora.saturating_sub(inicio);
        if t >= 200 && (visto == 0 || agora.saturating_sub(visto) >= FIXA_CONFERE_MS) {
            let primeira = visto == 0;
            visto = agora;
            if Self::jogador_morto(j) {
                log.push("camera: jogador morreu com a tela aberta; solto a vista congelada (camera da morte do jogo)".into());
                self.soltar_com(j, cam, 0, agora, false, log);
                return std::mem::replace(&mut self.estado, Estado::Livre);
            }
            let r = j.chamar(GET_FINAL_RENDERED_CAM_COORD, &[]);
            let na = vetor(r[0], r[1]);
            let bate = finito(na) && dist(na, v.pos) < 1.0;
            if primeira {
                log.push(format!(
                    "camera: conferencia da congelada: na tela ({:.1}, {:.1}, {:.1}), pedida ({:.1}, {:.1}, {:.1}): {}",
                    na[0], na[1], na[2], v.pos[0], v.pos[1], v.pos[2],
                    if bate { "BATE (vista parada; AFK do jogo escondida)" } else { "NAO bate" }
                ));
            }
            if bate {
                if falhas > 0 && !primeira {
                    log.push(format!("camera: a tela voltou para a vista congelada depois de {falhas} conferencia(s) fora"));
                }
                falhas = 0;
            } else {
                falhas = falhas.saturating_add(1);
                if falhas == 1 && !primeira {
                    log.push(format!("camera: a tela saiu da vista congelada (na tela ({:.1}, {:.1}, {:.1})); religando RENDER_SCRIPT_CAMS", na[0], na[1], na[2]));
                }
                j.chamar(RENDER_SCRIPT_CAMS, &[1, 0, 0, 1, 0, 0]);
            }
        }
        Estado::Rodando { cam, tipo, modo: Modo::Fixa(v), inicio, visto, falhas, ultima_existe }
    }
}

/// Confere os handlers na imagem viva (`movabs rcx, <hash>`).
pub fn conferir(mem: &dyn crate::mem::Mem, base: u64, n: &Nat) -> bool {
    crate::cru::conferir_hash(mem, base, n.rva, n.hash)
}

/// True depois de um `iniciar` que deu certo (os scripts usam em `SixmCameraAvailable`).
static DISPONIVEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn disponivel() -> bool {
    DISPONIVEL.load(std::sync::atomic::Ordering::Acquire)
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    /// ~1 vez por quadro: o gancho é chamado por vários scripts em cada quadro.
    const INTERVALO_MS: u64 = 12;

    struct Vivo {
        plano: Plano,
        inicio: Instant,
        log: Vec<String>,
    }

    static LIGADO: AtomicBool = AtomicBool::new(false);
    static OCUPADO: AtomicBool = AtomicBool::new(false);
    static ULTIMO_MS: AtomicU64 = AtomicU64::new(0);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);

    struct Real {
        base: u64,
    }
    impl Jogo for Real {
        fn handler_atual(&mut self) -> u64 {
            // SAFETY: bytes de 0x00A54D90 conferidos por `iniciar`; sem argumentos, só lê o TLS e o mapa de threads.
            let fun: unsafe extern "system" fn() -> u64 = unsafe { std::mem::transmute((self.base + crate::blip::HANDLER_ATUAL as u64) as usize) };
            unsafe { fun() }
        }
        fn chamar(&mut self, n: Nat, celulas: &[u64]) -> [u64; 4] {
            // SAFETY: handler conferido por `iniciar`; células como lidas do handler no arquivo; thread de script.
            // CREATE_CAMERA_WITH_PARAMS só sai do plano com handler_atual() != 0 neste mesmo tick.
            unsafe { hook::call_native(self.base, n.rva, celulas) }
        }
    }

    pub fn iniciar(cfg: &Config, mem: &dyn crate::mem::Mem, base: u64) -> (bool, Vec<String>) {
        LIGADO.store(false, Ordering::Release);
        DISPONIVEL.store(false, Ordering::Release);
        let mut linhas = vec![format!("camera: {} (experimental, nunca rodou no jogo)", cfg.descrever())];
        if let Some(n) = TODAS.iter().find(|n| !conferir(mem, base, n)) {
            linhas.push(format!("camera: PARADO: o codigo em {:#010x} nao tem o hash de {}; sem camera de script", n.rva, n.nome));
            return (false, linhas);
        }
        if !crate::blip::conferir_handler_atual(mem, base) {
            linhas.push(format!("camera: PARADO: os bytes em {:#010x} (handler do script atual) nao sao os do arquivo", crate::blip::HANDLER_ATUAL));
            return (false, linhas);
        }
        let nomes: Vec<String> = TODAS.iter().map(|n| format!("{} {:#010x}", n.nome, n.rva)).collect();
        linhas.push(format!("camera: nativas conferidas: {}", nomes.join(", ")));
        let mut plano = Plano::novo(cfg.clone());
        plano.tem_gameplay = conferir(mem, base, &IS_GAMEPLAY_CAM_RENDERING);
        let faltam: Vec<&str> = FIXA.iter().filter(|n| !conferir(mem, base, n)).map(|n| n.nome).collect();
        plano.tem_fixa = faltam.is_empty();
        linhas.push(if plano.tem_fixa {
            let n: Vec<String> = FIXA.iter().map(|n| format!("{} {:#010x}", n.nome, n.rva)).collect();
            format!("camera: vista congelada com tela com foco LIGADA (conferidas: {})", n.join(", "))
        } else {
            format!("camera: vista congelada DESLIGADA: hash nao bate em {}", faltam.join(", "))
        });
        linhas.push(format!(
            "camera: {} {:#010x} {}",
            IS_GAMEPLAY_CAM_RENDERING.nome,
            IS_GAMEPLAY_CAM_RENDERING.rva,
            if plano.tem_gameplay { "conferida (confere a volta da camera do jogo)" } else { "NAO conferida (sem conferencia da volta)" }
        ));
        match ESTADO.lock() {
            Ok(mut e) => *e = Some(Vivo { plano, inicio: Instant::now(), log: Vec::new() }),
            Err(_) => return (false, linhas),
        }
        DISPONIVEL.store(true, Ordering::Release);
        (true, linhas)
    }

    pub fn ligar(sim: bool) {
        LIGADO.store(sim, Ordering::Release);
    }

    pub fn pronto() -> bool {
        ESTADO.lock().map(|e| e.is_some()).unwrap_or(false)
    }

    pub fn pedir(p: Pedido) {
        if !matches!(p, Pedido::Fixa(_) | Pedido::Desfixa) {
            super::CINEMA_PEDIDA.store(matches!(p, Pedido::Cinematica(_)), Ordering::Release);
        }
        if let Ok(mut e) = ESTADO.lock() {
            if let Some(v) = e.as_mut() {
                let l = v.plano.pedir(p);
                v.log.push(l);
                OCUPADO.store(true, Ordering::Release);
            }
        }
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|v| std::mem::take(&mut v.log))).unwrap_or_default()
    }

    /// Do gancho de scripts. Fora de uso (nenhum pedido, nenhuma câmera) sai só com dois atômicos.
    pub fn script_tick(base: u64) {
        if !LIGADO.load(Ordering::Acquire) || !OCUPADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(v) = g.as_mut() else { return };
        let agora = v.inicio.elapsed().as_millis() as u64 + INTERVALO_MS;
        let ult = ULTIMO_MS.load(Ordering::Relaxed);
        // em Criando o próximo tick é outro script (pode ter handler): sem esperar o intervalo
        let criando = v.plano.estado_txt() == "criando";
        if !criando && agora < ult + INTERVALO_MS {
            return;
        }
        ULTIMO_MS.store(agora, Ordering::Relaxed);
        let linhas = v.plano.tick(agora, &mut Real { base });
        if v.plano.tomar_flash() {
            if let Ok(mut f) = super::FLASH_DESDE.lock() {
                *f = Some(Instant::now());
            }
        }
        if v.log.len() < 512 {
            v.log.extend(linhas);
        }
        OCUPADO.store(v.plano.ocupado(), Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Falso {
        handler: u64,
        /// tipos que o "jogo" aceita
        aceitos: Vec<u32>,
        cams: Vec<i32>,
        render: bool,
        foco: bool,
        pos_cam: V3,
        jogador: Option<V3>,
        feitas: Vec<(&'static str, Vec<u64>)>,
        /// outro script prende a tela numa câmera dele (RENDER_SCRIPT_CAMS nosso não adianta)
        tela_presa: bool,
        /// câmera de outro script na tela depois de soltar: quantos RENDER_SCRIPT_CAMS(0) até a do jogo voltar
        outra_cam: u32,
        /// v147: troca de protagonista pendente
        trocando: bool,
        /// v154: a câmera do jogo (o que a tela mostra sem câmera de script)
        jogo_pos: V3,
        jogo_rot: V3,
        jogo_fov: f32,
        morto: bool,
    }
    impl Jogo for Falso {
        fn handler_atual(&mut self) -> u64 {
            self.handler
        }
        fn troca_de_protagonista(&mut self) -> bool {
            self.trocando
        }
        fn chamar(&mut self, n: Nat, c: &[u64]) -> [u64; 4] {
            self.feitas.push((n.nome, c.to_vec()));
            match n.nome {
                "CREATE_CAMERA_WITH_PARAMS" => {
                    assert_ne!(self.handler, 0, "CREATE sem handler = crash no jogo");
                    assert_eq!(c.len(), 8);
                    if self.aceitos.contains(&(c[0] as u32)) {
                        let h = 0x100 + self.cams.len() as i32;
                        self.cams.push(h);
                        self.pos_cam = vetor(c[1], c[2]);
                        [h as u64, 0, 0, 0]
                    } else {
                        [u64::MAX, 0, 0, 0]
                    }
                }
                "DOES_CAM_EXIST" => [self.cams.contains(&(c[0] as u32 as i32)) as u64, 0, 0, 0],
                "DESTROY_CAM" => {
                    assert_eq!(c[1], 1, "DESTROY_CAM sempre com 1 (não passa pelo handler)");
                    self.cams.retain(|x| *x != c[0] as u32 as i32);
                    [0; 4]
                }
                "RENDER_SCRIPT_CAMS" => {
                    self.render = c[0] == 1;
                    if c[0] == 0 && !self.cams.is_empty() {
                        // nada
                    } else if c[0] == 0 && self.cams.is_empty() {
                        self.outra_cam = self.outra_cam.saturating_sub(1);
                    }
                    [0; 4]
                }
                "IS_GAMEPLAY_CAM_RENDERING" => [(!self.render && self.outra_cam == 0) as u64, 0, 0, 0],
                "SET_CAM_COORD" => {
                    self.pos_cam = vetor(c[1], c[2]);
                    [0; 4]
                }
                "SET_FOCUS_POS_AND_VEL" => {
                    self.foco = true;
                    [0; 4]
                }
                "CLEAR_FOCUS" => {
                    self.foco = false;
                    [0; 4]
                }
                "GET_FINAL_RENDERED_CAM_COORD" => {
                    let p = celulas(if self.render && !self.tela_presa { self.pos_cam } else { self.jogo_pos });
                    [p[0], p[1], 0, 0]
                }
                "GET_FINAL_RENDERED_CAM_ROT" => {
                    assert_eq!(c, &[ORDEM_ROT]);
                    let p = celulas(self.jogo_rot);
                    [p[0], p[1], 0, 0]
                }
                "GET_FINAL_RENDERED_CAM_FOV" => [self.jogo_fov.to_bits() as u64, 0, 0, 0],
                "IS_ENTITY_DEAD" => {
                    assert_eq!(c, &[7, 0]);
                    [self.morto as u64, 0, 0, 0]
                }
                "PLAYER_PED_ID" => [if self.jogador.is_some() { 7 } else { 0 }, 0, 0, 0],
                "GET_ENTITY_COORDS" => {
                    let p = celulas(self.jogador.unwrap_or([0.0; 3]));
                    [p[0], p[1], 0, 0]
                }
                _ => [0; 4],
            }
        }
    }

    fn nomes(f: &Falso) -> Vec<&'static str> {
        f.feitas.iter().map(|x| x.0).collect()
    }

    fn lua(tipo: &str, j: &str) -> Pedido {
        Pedido::do_lua(tipo, &serde_json::from_str(j).unwrap()).unwrap()
    }

    #[test]
    fn tabela_sem_repeticao_e_sem_nativas_proibidas() {
        for n in TODAS {
            assert!(n.rva >= crate::game::BUILD.text_rva.0 && n.rva < crate::game::BUILD.text_rva.1, "{}", n.nome);
            assert_eq!(TODAS.iter().filter(|m| m.rva == n.rva || m.hash == n.hash).count(), 1, "{}", n.nome);
            assert_ne!(n.rva, 0x022D_3120, "PLAYER_ID derruba o jogo");
        }
        // bate com o catálogo/tabela medida onde ela já tem a nativa
        for n in TODAS {
            if let Some(t) = crate::natives_table::NATIVES.iter().find(|t| t.1 == n.hash) {
                assert_eq!(t.2, n.rva, "{}", n.nome);
            }
        }
        assert_eq!(PLAYER_PED_ID.rva, crate::game::native::PLAYER_PED_ID);
        assert_eq!(GET_ENTITY_COORDS.rva, crate::game::native::GET_ENTITY_COORDS);
        assert_eq!(joaat("DEFAULT_ANIMATED_CAMERA"), 0x397E_D48C, "joaat bate com o hash medido pela VISE");
    }

    #[test]
    fn nativas_da_congelada_conferidas_com_a_tabela() {
        for n in FIXA {
            assert!(n.rva >= crate::game::BUILD.text_rva.0 && n.rva < crate::game::BUILD.text_rva.1, "{}", n.nome);
            assert!(!TODAS.iter().any(|m| m.rva == n.rva || m.hash == n.hash), "{}", n.nome);
            assert_ne!(n.rva, 0x022D_3120, "PLAYER_ID derruba o jogo");
            if let Some(t) = crate::natives_table::NATIVES.iter().find(|t| t.1 == n.hash) {
                assert_eq!(t.2, n.rva, "{}", n.nome);
            }
        }
        assert_eq!(IS_ENTITY_DEAD.rva, crate::vida::IS_ENTITY_DEAD.rva);
        assert_eq!(IS_ENTITY_DEAD.hash, crate::vida::IS_ENTITY_DEAD.hash);
        assert_eq!(IS_ENTITY_DEAD.rva, crate::game::native::IS_ENTITY_DEAD);
    }

    fn falso_fixa() -> Falso {
        Falso {
            handler: 0xABC,
            aceitos: vec![joaat("DEFAULT_SCRIPTED_CAMERA")],
            jogador: Some([1.0, 2.0, 3.0]),
            jogo_pos: [100.0, -200.0, 30.0],
            jogo_rot: [-0.2, 0.0, 1.5],
            jogo_fov: 48.5,
            ..Default::default()
        }
    }

    fn plano_fixa() -> Plano {
        let mut p = plano();
        p.tem_fixa = true;
        p.tem_gameplay = true;
        p
    }

    #[test]
    fn gatilho_espera_o_foco_ficar_e_solta_na_hora() {
        let mut g = Gatilho::default();
        assert_eq!(g.passo(false, 0), None);
        // chat aberto e fechado rápido: nada
        assert_eq!(g.passo(true, 100), None);
        assert_eq!(g.passo(true, 100 + FIXA_ESPERA_MS - 1), None);
        assert_eq!(g.passo(false, 100 + FIXA_ESPERA_MS), None);
        // tela que fica: congela uma vez só
        assert_eq!(g.passo(true, 5000), None);
        assert_eq!(g.passo(true, 5000 + FIXA_ESPERA_MS), Some(Pedido::Fixa(None)));
        assert_eq!(g.passo(true, 9000), None);
        assert_eq!(g.passo(false, 9001), Some(Pedido::Desfixa));
        assert_eq!(g.passo(false, 9002), None);
    }

    #[test]
    fn congelada_cria_na_vista_do_jogo_sem_mexer_e_solta_curto() {
        let mut p = plano_fixa();
        let mut j = falso_fixa();
        p.pedir(Pedido::Fixa(None));
        let l = p.tick(0, &mut j);
        assert!(l.iter().any(|l| l.contains("vista congelada em (100.0, -200.0, 30.0)")), "{l:?}");
        assert_eq!(p.estado_txt(), "fixa");
        let (_, c) = j.feitas.iter().find(|f| f.0 == "CREATE_CAMERA_WITH_PARAMS").unwrap().clone();
        assert_eq!(c, vec![joaat("DEFAULT_SCRIPTED_CAMERA") as u64, celulas(j.jogo_pos)[0], celulas(j.jogo_pos)[1], celulas(j.jogo_rot)[0], celulas(j.jogo_rot)[1], 48.5f32.to_bits() as u64, 1, ORDEM_ROT]);
        assert!(j.render && !j.foco, "sem foco de streaming: a vista é a do jogador");
        assert!(!nomes(&j).contains(&"POINT_CAM_AT_COORD"));
        // a câmera do jogo anda (AFK): a nossa fica parada e a conferência bate
        j.jogo_pos = [500.0, 500.0, 500.0];
        let n0 = j.feitas.len();
        let l = p.tick(300, &mut j);
        assert!(l.iter().any(|l| l.contains("BATE")), "{l:?}");
        let l2: Vec<_> = (1..20).flat_map(|i| p.tick(300 + i * 100, &mut j)).collect();
        assert!(!j.feitas[n0..].iter().any(|f| f.0 == "SET_CAM_COORD" || f.0 == "SET_CAM_FOV" || f.0 == "CREATE_CAMERA_WITH_PARAMS"), "{l2:?}");
        assert_eq!(j.pos_cam, [100.0, -200.0, 30.0]);
        // soltou o foco: transição curta, destrói, sem toque de S/W
        p.pedir(Pedido::Desfixa);
        let l = p.tick(3000, &mut j);
        assert!(l.iter().any(|l| l.contains(&format!("transicao {FIXA_SOLTA_MS} ms"))), "{l:?}");
        let i = j.feitas.iter().rposition(|f| f.0 == "RENDER_SCRIPT_CAMS").unwrap();
        assert_eq!(j.feitas[i].1, vec![0, 1, FIXA_SOLTA_MS as u64, 1, 0, 0]);
        let l = p.tick(3000 + FIXA_SOLTA_MS as u64 + 100, &mut j);
        assert!(l.iter().any(|l| l.contains("vista congelada solta")), "{l:?}");
        assert!(j.cams.is_empty() && !p.ocupado());
        for t in 0..100 {
            p.tick(4000 + t * 40, &mut j);
        }
        assert_eq!(p.estado_txt(), "livre");
    }

    #[test]
    fn congelada_nao_briga_com_cinematica_descida_nem_morte() {
        // cinemática rodando (tela de personagem com foco): não congela, e Desfixa não para a cinemática
        let mut p = plano_fixa();
        let mut j = falso_fixa();
        p.pedir(lua("cinematica", r#"{"x":0,"y":0,"z":0}"#));
        p.tick(0, &mut j);
        assert_eq!(p.estado_txt(), "cinematica");
        p.pedir(Pedido::Fixa(None));
        let l = p.tick(100, &mut j);
        assert!(l.iter().any(|l| l.contains("nao congelo")), "{l:?}");
        assert_eq!(p.estado_txt(), "cinematica");
        p.pedir(Pedido::Desfixa);
        p.tick(200, &mut j);
        assert_eq!(p.estado_txt(), "cinematica");
        assert_eq!(j.cams.len(), 1);
        // esperando criar a cinemática: Fixa não toma o lugar
        let mut p = plano_fixa();
        let mut j = Falso { handler: 0, ..falso_fixa() };
        p.pedir(lua("cinematica", r#"{"x":0,"y":0,"z":0}"#));
        p.tick(0, &mut j);
        p.pedir(Pedido::Fixa(None));
        p.pedir(Pedido::Desfixa);
        p.tick(10, &mut j);
        j.handler = 0xABC;
        p.tick(20, &mut j);
        assert_eq!(p.estado_txt(), "cinematica");
        // congelada rodando e chega a descida: vira descida na mesma câmera
        let mut p = plano_fixa();
        let mut j = falso_fixa();
        p.pedir(Pedido::Fixa(None));
        p.tick(0, &mut j);
        p.pedir(lua("descida", r#"{"x":1,"y":2,"z":3}"#));
        p.tick(50, &mut j);
        assert_eq!(p.estado_txt(), "descida");
        // jogador morto: não congela
        let mut p = plano_fixa();
        let mut j = Falso { morto: true, ..falso_fixa() };
        p.pedir(Pedido::Fixa(None));
        let l = p.tick(0, &mut j);
        assert!(l.iter().any(|l| l.contains("jogador morto")), "{l:?}");
        assert!(j.cams.is_empty() && !p.ocupado());
        // morreu com a tela aberta: solta já (corte seco)
        let mut p = plano_fixa();
        let mut j = falso_fixa();
        p.pedir(Pedido::Fixa(None));
        p.tick(0, &mut j);
        p.tick(300, &mut j);
        j.morto = true;
        let l = p.tick(900, &mut j);
        assert!(l.iter().any(|l| l.contains("morreu")), "{l:?}");
        assert!(!j.render);
        p.tick(1100, &mut j);
        assert!(j.cams.is_empty() && !p.ocupado());
        // sem as nativas conferidas: só log
        let mut p = plano();
        assert!(p.pedir(Pedido::Fixa(None)).contains("ignorado"));
        assert!(!p.ocupado());
    }

    #[test]
    fn congelada_vista_absurda_nao_cria_e_some_renasce_na_mesma_vista() {
        let mut p = plano_fixa();
        let mut j = Falso { jogo_fov: f32::NAN, ..falso_fixa() };
        p.pedir(Pedido::Fixa(None));
        let l = p.tick(0, &mut j);
        assert!(l.iter().any(|l| l.contains("nao lida")), "{l:?}");
        assert!(!nomes(&j).contains(&"CREATE_CAMERA_WITH_PARAMS"));
        let mut p = plano_fixa();
        let mut j = falso_fixa();
        p.pedir(Pedido::Fixa(None));
        p.tick(0, &mut j);
        j.cams.clear(); // o script dono acabou
        j.jogo_pos = [9.0, 9.0, 9.0];
        let l = p.tick(CONFERE_MS + 10, &mut j);
        assert!(l.iter().any(|l| l.contains("renasce na mesma vista")), "{l:?}");
        j.handler = 0xDEF;
        p.tick(CONFERE_MS + 20, &mut j);
        assert_eq!(p.estado_txt(), "fixa");
        assert_eq!(j.pos_cam, [100.0, -200.0, 30.0]);
        // Desfixa antes de criar cancela
        let mut p = plano_fixa();
        let mut j = Falso { handler: 0, ..falso_fixa() };
        p.pedir(Pedido::Fixa(None));
        p.tick(0, &mut j);
        p.pedir(Pedido::Desfixa);
        let l = p.tick(10, &mut j);
        assert!(l.iter().any(|l| l.contains("cancelado")), "{l:?}");
        assert!(!p.ocupado());
    }

    #[test]
    fn vetor_ida_e_volta() {
        let v = [-59.35, -1873.96, 5.0];
        let c = celulas(v);
        assert_eq!(vetor(c[0], c[1]), v);
        assert_eq!(c[1] >> 32, 0);
    }

    #[test]
    fn orbita_gira_em_volta_do_centro() {
        let o = Orbita { centro: [100.0, 200.0, 10.0], raio: 300.0, altura: 150.0, fov: 45.0, giro: 90.0, angulo: 0.0 };
        let q0 = orbita_em(&o, 0);
        assert!((q0.pos[0] - 400.0).abs() < 0.01 && (q0.pos[1] - 200.0).abs() < 0.01 && q0.pos[2] == 160.0);
        assert_eq!(q0.olha, o.centro);
        let q1 = orbita_em(&o, 1000); // 90 graus depois
        assert!((q1.pos[0] - 100.0).abs() < 0.01 && (q1.pos[1] - 500.0).abs() < 0.01);
        for t in [0, 333, 5000, 120_000] {
            let q = orbita_em(&o, t);
            let r = ((q.pos[0] - 100.0).powi(2) + (q.pos[1] - 200.0).powi(2)).sqrt();
            assert!((r - 300.0).abs() < 0.05, "raio fica igual");
        }
    }

    #[test]
    fn descida_corta_de_cima_para_baixo_e_acaba() {
        let d = Descida { alvo: None, alturas: vec![900.0, 300.0, 90.0], primeiro_ms: 1000, passo_ms: 500, suave_ms: 800, fov: 50.0 };
        let alvo = [10.0, 20.0, 5.0];
        assert_eq!(duracao_descida(&d), 2000);
        let (i, q) = descida_em(&d, alvo, 0).unwrap();
        assert_eq!(i, 0);
        assert!((q.pos[2] - 905.0).abs() < 0.01);
        assert_eq!(q.olha, alvo);
        // dentro do plano desce devagar até 82%
        let (_, q) = descida_em(&d, alvo, 999).unwrap();
        assert!(q.pos[2] < 905.0 && q.pos[2] > 900.0 * APROXIMA + 5.0 - 1.0);
        // corte para o plano 2 e 3
        assert_eq!(descida_em(&d, alvo, 1000).unwrap().0, 1);
        assert!((descida_em(&d, alvo, 1000).unwrap().1.pos[2] - 305.0).abs() < 0.01);
        assert_eq!(descida_em(&d, alvo, 1500).unwrap().0, 2);
        assert!(descida_em(&d, alvo, 2000).is_none());
        // nunca olha reto para baixo (POINT_CAM_AT_COORD com vetor paralelo ao "para cima")
        for t in (0..2000).step_by(50) {
            let (_, q) = descida_em(&d, alvo, t).unwrap();
            assert!((q.pos[1] - alvo[1]).abs() >= 0.5);
            assert!(q.pos[2] > alvo[2]);
        }
        // as alturas sempre caem de um plano para o outro
        let mut ult = f32::MAX;
        for t in [0, 999, 1000, 1499, 1500, 1999] {
            let z = descida_em(&d, alvo, t).unwrap().1.pos[2];
            assert!(z <= ult);
            ult = z;
        }
    }

    #[test]
    fn pedidos_do_lua() {
        let p = lua("cinematica", r#"{"x":1,"y":2,"z":3,"raio":100,"giro":2.5}"#);
        assert_eq!(p, Pedido::Cinematica(Orbita { centro: [1.0, 2.0, 3.0], raio: 100.0, giro: 2.5, ..Orbita::default() }));
        let p = lua("descida", r#"{"x":1,"y":2,"z":3,"alturas":[500,100],"passo":400,"suave":0}"#);
        assert_eq!(p, Pedido::Descida(Descida { alvo: Some([1.0, 2.0, 3.0]), alturas: vec![500.0, 100.0], passo_ms: 400, suave_ms: 0, ..Descida::default() }));
        assert_eq!(lua("descida", "{}"), Pedido::Descida(Descida::default()));
        assert_eq!(lua("parar", r#"{"suave":700}"#), Pedido::Parar { suave_ms: 700 });
        assert_eq!(lua("parar", "{}"), Pedido::Parar { suave_ms: 0 });
        let e = |t: &str, j: &str| Pedido::do_lua(t, &serde_json::from_str(j).unwrap()).unwrap_err();
        assert!(e("cinematica", r#"{"x":1}"#).contains("x, y, z"));
        assert!(e("descida", r#"{"x":1}"#).contains("x, y, z"));
        assert!(e("descida", r#"{"alturas":[0,-5]}"#).contains("alturas"));
        assert!(e("voar", "{}").contains("desconhecido"));
        // valores absurdos são limitados
        let p = lua("cinematica", r#"{"x":0,"y":0,"z":0,"fov":999,"raio":1e9}"#);
        let Pedido::Cinematica(o) = p else { panic!() };
        assert_eq!((o.fov, o.raio), (120.0, 3000.0));
    }

    #[test]
    fn ini() {
        let mut c = Config::default();
        assert!(!c.ligado && c.tipos.len() == TIPOS_PADRAO.len());
        assert_eq!(c.tipos[0], joaat("DEFAULT_SCRIPTED_CAMERA"));
        assert!(c.set("camera", "1") && c.ligado);
        assert!(c.set("camera_tipo", "0x1234ABCD, default_scripted_camera"));
        assert_eq!(c.tipos, vec![0x1234_ABCD, joaat("DEFAULT_SCRIPTED_CAMERA")]);
        assert!(c.set("camera_tipo", ""));
        assert_eq!(c.tipos, Config::default().tipos);
        assert!(!c.set("cameras", "1"));
    }

    fn plano() -> Plano {
        let mut c = Config::default();
        c.ligado = true;
        Plano::novo(c)
    }

    #[test]
    fn sem_handler_nao_cria_e_desiste() {
        let mut p = plano();
        let mut j = Falso { aceitos: vec![joaat("DEFAULT_SCRIPTED_CAMERA")], ..Default::default() };
        p.pedir(lua("cinematica", r#"{"x":0,"y":0,"z":0}"#));
        let l = p.tick(0, &mut j);
        assert!(l.iter().any(|l| l.contains("esperando um script com handler")));
        for t in 1..100 {
            p.tick(t * 50, &mut j);
        }
        assert!(!nomes(&j).contains(&"CREATE_CAMERA_WITH_PARAMS"));
        let l = p.tick(ESPERA_MAX_MS + 10, &mut j);
        assert!(l.iter().any(|l| l.contains("DESISTI")), "{l:?}");
        assert!(!p.ocupado());
    }

    #[test]
    fn cinematica_cria_mexe_confere_e_solta() {
        let mut p = plano();
        let tipo_bom = joaat("DEFAULT_SCRIPTED_FLY_CAMERA");
        let mut j = Falso { handler: 0xABC, aceitos: vec![tipo_bom], ..Default::default() };
        p.pedir(lua("cinematica", r#"{"x":10,"y":20,"z":5,"raio":100,"altura":50}"#));
        let l = p.tick(0, &mut j);
        // o primeiro tipo é recusado, o segundo aceito
        assert!(l.iter().any(|l| l.contains("recusado")), "{l:?}");
        assert!(l.iter().any(|l| l.contains("camera: criada 0x100")), "{l:?}");
        assert!(j.render && j.foco && j.cams == vec![0x100]);
        assert_eq!(p.estado_txt(), "cinematica");
        // a mesma órbita de novo não recria
        assert!(p.pedir(lua("cinematica", r#"{"x":10,"y":20,"z":5,"raio":100,"altura":50}"#)).contains("igual"));
        let antes = j.pos_cam;
        let l = p.tick(600, &mut j);
        assert_ne!(j.pos_cam, antes, "a camera anda");
        assert!(l.iter().any(|l| l.contains("BATE")), "{l:?}");
        assert_eq!(nomes(&j).iter().filter(|n| **n == "CREATE_CAMERA_WITH_PARAMS").count(), 2);
        // parar com transição: desliga o render já, destrói depois
        p.pedir(Pedido::Parar { suave_ms: 500 });
        p.tick(700, &mut j);
        assert!(!j.render && j.cams == vec![0x100]);
        p.tick(1000, &mut j);
        assert_eq!(j.cams, vec![0x100]);
        let l = p.tick(1400, &mut j);
        assert!(j.cams.is_empty() && !j.foco, "{l:?}");
        assert!(!p.ocupado());
        // o tipo recusado não é tentado de novo; o aceito vai primeiro
        j.feitas.clear();
        p.pedir(lua("cinematica", r#"{"x":0,"y":0,"z":0}"#));
        p.tick(2000, &mut j);
        let creates: Vec<u64> = j.feitas.iter().filter(|f| f.0 == "CREATE_CAMERA_WITH_PARAMS").map(|f| f.1[0]).collect();
        assert_eq!(creates, vec![tipo_bom as u64]);
    }

    #[test]
    fn orbita_confere_a_tela_sempre_religa_e_recria() {
        let mut p = plano();
        let mut j = Falso { handler: 1, aceitos: vec![joaat("DEFAULT_SCRIPTED_CAMERA")], ..Default::default() };
        p.pedir(lua("cinematica", r#"{"x":0,"y":0,"z":0}"#));
        let mut log = Vec::new();
        let mut t = 0;
        while t < 1500 {
            log.extend(p.tick(t, &mut j));
            t += 16;
        }
        assert!(log.iter().any(|l| l.contains("BATE")), "{log:?}");
        // um script do jogo desliga o render: religa na conferencia seguinte e volta
        j.render = false;
        while t < 3200 {
            log.extend(p.tick(t, &mut j));
            t += 16;
        }
        assert!(log.iter().any(|l| l.contains("religando RENDER_SCRIPT_CAMS")), "{log:?}");
        assert!(log.iter().any(|l| l.contains("voltou para a nossa camera")), "{log:?}");
        assert!(j.render);
        // a tela fica presa em outra camera: depois de FALHAS_MAX conferencias recria
        j.tela_presa = true;
        while t < 3200 + (FALHAS_MAX as u64 + 2) * CONFERE_MS {
            log.extend(p.tick(t, &mut j));
            t += 16;
        }
        assert!(log.iter().any(|l| l.contains("RECRIANDO")), "{log:?}");
        assert!(nomes(&j).iter().filter(|n| **n == "CREATE_CAMERA_WITH_PARAMS").count() >= 2);
        // presa para sempre: recria no maximo RECRIAR_MAX vezes e para
        while t < 30_000 {
            log.extend(p.tick(t, &mut j));
            t += 16;
        }
        assert_eq!(nomes(&j).iter().filter(|n| **n == "CREATE_CAMERA_WITH_PARAMS").count(), 1 + RECRIAR_MAX as usize);
        assert!(log.iter().any(|l| l.contains("paro de recriar")), "{log:?}");
    }

    #[test]
    fn cinematica_espera_a_abertura_sair() {
        let mut p = plano();
        let mut j = Falso { handler: 1, aceitos: vec![joaat("DEFAULT_SCRIPTED_CAMERA")], ..Default::default() };
        p.espera_teste = Some(true);
        p.pedir(lua("cinematica", r#"{"x":0,"y":0,"z":0}"#));
        let mut log = Vec::new();
        for t in (0..ESPERA_MAX_MS * 2).step_by(100) {
            log.extend(p.tick(t, &mut j));
        }
        p.espera_teste = Some(false);
        assert!(!nomes(&j).contains(&"CREATE_CAMERA_WITH_PARAMS") && !log.iter().any(|l| l.contains("DESISTI")), "{log:?}");
        assert!(log.iter().filter(|l| l.contains("espero a cutscene")).count() == 1);
        log.extend(p.tick(ESPERA_MAX_MS * 2 + 100, &mut j));
        assert!(nomes(&j).contains(&"CREATE_CAMERA_WITH_PARAMS"), "{log:?}");
    }

    #[test]
    fn descida_segura_o_ultimo_plano_ate_a_troca_de_protagonista_aparecer() {
        let pedido = r#"{"x":500,"y":600,"z":4,"alturas":[800,40],"primeiro":500,"passo":500,"suave":0}"#;
        let mut p = plano();
        let mut j = Falso { handler: 1, aceitos: vec![joaat("DEFAULT_SCRIPTED_CAMERA")], jogador: Some([500.0, 600.0, 4.0]), trocando: true, ..Default::default() };
        p.pedir(lua("descida", pedido));
        let mut log = Vec::new();
        let mut t = 0;
        while t < 2500 {
            log.extend(p.tick(t, &mut j));
            t += 16;
        }
        assert!(log.iter().any(|l| l.contains("troca de protagonista ainda nao apareceu")) && !log.iter().any(|l| l.contains("descida terminou")), "{log:?}");
        j.trocando = false;
        while t < 3000 {
            log.extend(p.tick(t, &mut j));
            t += 16;
        }
        assert!(log.iter().any(|l| l.contains("personagem conferido no alvo")), "{log:?}");
        // a troca nunca aparece: solta no limite (SEGURA_MS), nunca prende a tela
        let mut p = plano();
        j.trocando = true;
        p.pedir(lua("descida", pedido));
        let mut log = Vec::new();
        let mut t = 0;
        while t < 1000 + SEGURA_MS + 500 {
            log.extend(p.tick(t, &mut j));
            t += 16;
        }
        assert!(log.iter().any(|l| l.contains("troca de protagonista NAO apareceu no limite")), "{log:?}");
    }

    #[test]
    fn descida_segura_o_ultimo_plano_ate_o_personagem_chegar() {
        let mut p = plano();
        let mut j = Falso { handler: 1, aceitos: vec![joaat("DEFAULT_SCRIPTED_CAMERA")], jogador: Some([0.0, 0.0, 0.0]), ..Default::default() };
        p.pedir(lua("descida", r#"{"x":500,"y":600,"z":4,"alturas":[800,40],"primeiro":500,"passo":500,"suave":0}"#));
        let mut log = Vec::new();
        let mut t = 0;
        while t < 2500 {
            log.extend(p.tick(t, &mut j));
            t += 16;
        }
        assert!(log.iter().any(|l| l.contains("seguro o ultimo plano")) && !log.iter().any(|l| l.contains("descida terminou")), "{log:?}");
        j.jogador = Some([500.0, 600.0, 4.0]);
        while t < 3000 {
            log.extend(p.tick(t, &mut j));
            t += 16;
        }
        assert!(log.iter().any(|l| l.contains("personagem conferido no alvo")), "{log:?}");
        // sem chegar nunca: solta no limite
        let mut p = plano();
        j.jogador = Some([0.0, 0.0, 0.0]);
        p.pedir(lua("descida", r#"{"x":500,"y":600,"z":4,"alturas":[800,40],"primeiro":500,"passo":500,"suave":0}"#));
        let mut log = Vec::new();
        let mut t = 0;
        while t < 1000 + SEGURA_MS + 500 {
            log.extend(p.tick(t, &mut j));
            t += 16;
        }
        assert!(log.iter().any(|l| l.contains("NAO chegou no alvo")), "{log:?}");
        assert!(!p.ocupado() || p.estado_txt() == "soltando");
    }

    #[test]
    fn da_cinematica_para_a_descida_na_mesma_camera_e_volta_ao_jogo() {
        let mut p = plano();
        let mut j = Falso { handler: 1, aceitos: vec![joaat("DEFAULT_SCRIPTED_CAMERA")], jogador: Some([50.0, 60.0, 4.0]), ..Default::default() };
        p.pedir(lua("cinematica", r#"{"x":0,"y":0,"z":0}"#));
        p.tick(0, &mut j);
        p.pedir(lua("descida", r#"{"x":50,"y":60,"z":4,"alturas":[800,200,40],"primeiro":1000,"passo":500,"suave":900}"#));
        let mut log = Vec::new();
        let mut t = 100;
        while t < 4000 {
            log.extend(p.tick(t, &mut j));
            t += 16;
        }
        let creates = nomes(&j).iter().filter(|n| **n == "CREATE_CAMERA_WITH_PARAMS").count();
        assert_eq!(creates, 1, "a descida usa a mesma camera");
        for n in 1..=3 {
            assert!(log.iter().any(|l| l.contains(&format!("descida plano {n}/3"))), "{log:?}");
        }
        assert!(log.iter().any(|l| l.contains("descida terminou")));
        assert!(log.iter().any(|l| l.contains("transicao 300 ms")), "embaixo do flash a transicao e curta: {log:?}");
        let i_flash = log.iter().position(|l| l.contains("; flash")).unwrap();
        let i_solta = log.iter().position(|l| l.contains("flash no pico")).unwrap();
        assert!(i_flash < i_solta);
        assert!(j.cams.is_empty() && !j.render && !j.foco, "tudo solto no fim: {log:?}");
        assert!(!p.ocupado());
    }

    #[test]
    fn descida_sem_alvo_usa_o_jogador_ou_nao_faz_nada() {
        let mut p = plano();
        let mut j = Falso { handler: 1, aceitos: vec![joaat("DEFAULT_SCRIPTED_CAMERA")], ..Default::default() };
        p.pedir(lua("descida", "{}"));
        let l = p.tick(0, &mut j);
        assert!(l.iter().any(|l| l.contains("sem alvo")) && !nomes(&j).contains(&"CREATE_CAMERA_WITH_PARAMS"));
        j.jogador = Some([5.0, 6.0, 7.0]);
        p.pedir(lua("descida", "{}"));
        p.tick(10, &mut j);
        assert_eq!(p.estado_txt(), "descida");
        assert!((j.pos_cam[2] - 907.0).abs() < 0.01 && j.pos_cam[0] == 5.0);
    }

    #[test]
    fn depois_de_soltar_confere_a_camera_do_jogo() {
        for (outra, voltou) in [(0u32, true), (3, true), (100_000, false)] {
            let mut p = plano();
            p.tem_gameplay = true;
            let mut j = Falso { handler: 1, aceitos: vec![joaat("DEFAULT_SCRIPTED_CAMERA")], ..Default::default() };
            p.pedir(lua("cinematica", r#"{"x":0,"y":0,"z":0}"#));
            p.tick(0, &mut j);
            j.outra_cam = outra;
            p.pedir(Pedido::Parar { suave_ms: 0 });
            let mut log = Vec::new();
            let mut t = 10;
            while t < 200 + DEVOLVE_MS + 500 && p.ocupado() {
                log.extend(p.tick(t, &mut j));
                t += 16;
            }
            assert!(!p.ocupado(), "{log:?}");
            let ok = log.iter().any(|l| l.contains("conferido: a camera do jogo voltou"));
            assert_eq!(ok, voltou, "{outra}: {log:?}");
            if outra > 0 {
                assert!(log.iter().any(|l| l.contains("desligo o render de script")));
            }
        }
    }

    #[test]
    fn tremor_pequeno_e_some() {
        let a0 = dist(tremor(10, 900.0), [0.0; 3]);
        assert!(a0 > 0.2 && a0 < 2.5, "{a0}");
        // ~0,12 grau na altura do plano
        assert!((tremor(5, 35.0)[0].abs() + tremor(5, 35.0)[2].abs()) / 35.0 < 0.006);
        assert!(dist(tremor(250, 900.0), [0.0; 3]) < 0.1);
        assert_eq!(tremor(TREMOR_MS, 900.0), [0.0; 3]);
        for dt in (0..TREMOR_MS).step_by(7) {
            assert!(tremor(dt, 320.0).iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn flash_sobe_rapido_e_cai_suave() {
        assert_eq!(flash_alfa(0), 0.0);
        assert!(flash_alfa(FLASH_PICO_MS) > 0.85);
        assert!(flash_alfa(40) < flash_alfa(FLASH_PICO_MS));
        assert_eq!(flash_alfa(FLASH_PICO_MS + FLASH_SEGURA_MS - 1), flash_alfa(FLASH_PICO_MS), "segura no pico");
        let mut ant = flash_alfa(FLASH_PICO_MS + FLASH_SEGURA_MS);
        for t in (FLASH_PICO_MS + FLASH_SEGURA_MS + 10..FLASH_MS).step_by(10) {
            let a = flash_alfa(t);
            assert!(a < ant && a >= 0.0);
            ant = a;
        }
        assert!(flash_alfa(600) > 0.15, "ainda visivel em 0,6 s");
        assert!(flash_alfa(FLASH_MS - 1) < 0.05 && flash_alfa(FLASH_MS) == 0.0);
    }

    #[test]
    fn descida_treme_a_cada_plano_e_pede_flash() {
        let mut p = plano();
        let mut j = Falso { handler: 1, aceitos: vec![joaat("DEFAULT_SCRIPTED_CAMERA")], jogador: Some([50.0, 60.0, 4.0]), ..Default::default() };
        p.pedir(lua("descida", r#"{"x":50,"y":60,"z":4,"alturas":[800,200],"primeiro":600,"passo":500,"suave":900}"#));
        let mut log = Vec::new();
        let mut flash = 0;
        let mut olhares = Vec::new();
        let mut t = 0;
        while t < 2500 {
            log.extend(p.tick(t, &mut j));
            flash += p.tomar_flash() as u32;
            if let Some(f) = j.feitas.iter().rev().find(|f| f.0 == "POINT_CAM_AT_COORD") {
                olhares.push(vetor(f.1[1], f.1[2]));
            }
            t += 16;
        }
        assert_eq!(log.iter().filter(|l| l.contains("tremor")).count(), 2, "{log:?}");
        assert!(olhares.iter().any(|o| dist(*o, [50.0, 60.0, 4.0]) > 0.5), "o olhar balanca no corte");
        assert_eq!(flash, 1);
    }

    #[test]
    fn nenhum_tipo_aceito_nao_trava() {
        let mut p = plano();
        let mut j = Falso { handler: 1, jogador: Some([0.0, 0.0, 0.0]), ..Default::default() };
        p.pedir(lua("descida", r#"{"x":0,"y":0,"z":0}"#));
        let mut l = Vec::new();
        for t in 0..SCRIPTS_MAX as u64 + 2 {
            j.handler = 1 + t; // outro script a cada tick
            l.extend(p.tick(t * 10, &mut j));
        }
        assert!(l.iter().any(|l| l.contains("tento em outro script")), "{l:?}");
        assert!(l.iter().any(|l| l.contains("NENHUM tipo")), "{l:?}");
        assert!(!j.render && !p.ocupado());
        // o mesmo script ruim nao e tentado de novo; um script bom cria
        let mut p = plano();
        j.handler = 50;
        p.pedir(lua("descida", r#"{"x":0,"y":0,"z":0}"#));
        let l = p.tick(0, &mut j);
        assert!(l.iter().any(|l| l.contains("tento em outro script")));
        let l = p.tick(10, &mut j);
        assert!(!l.iter().any(|l| l.contains("criando")), "mesmo handler: espera {l:?}");
        j.handler = 51;
        j.aceitos = vec![joaat("DEFAULT_SCRIPTED_CAMERA")];
        let l = p.tick(20, &mut j);
        assert!(l.iter().any(|l| l.contains("criada")), "{l:?}");
    }

    #[test]
    fn camera_que_some_e_limpa() {
        let mut p = plano();
        let mut j = Falso { handler: 1, aceitos: vec![joaat("DEFAULT_SCRIPTED_CAMERA")], ..Default::default() };
        p.pedir(lua("cinematica", r#"{"x":0,"y":0,"z":0}"#));
        p.tick(0, &mut j);
        // v137: a cinemática renasce em outro script até RENASCER_MAX; depois limpa
        let mut t = 0;
        for i in 0..RENASCER_MAX {
            j.cams.clear(); // o script dono acabou
            t += CONFERE_MS + 5;
            let l = p.tick(t, &mut j);
            assert!(l.iter().any(|l| l.contains("renasce")), "{l:?}");
            j.handler += 1; // outro script
            t += 5;
            let l = p.tick(t, &mut j);
            assert!(l.iter().any(|l| l.contains("criada")), "volta {i}: {l:?}");
        }
        j.cams.clear();
        let l = p.tick(t + CONFERE_MS + 5, &mut j);
        assert!(l.iter().any(|l| l.contains("limpando")), "{l:?}");
        assert!(!j.render && !j.foco && !p.ocupado());
    }

    #[test]
    fn parar_antes_de_criar_cancela() {
        let mut p = plano();
        let mut j = Falso { aceitos: vec![joaat("DEFAULT_SCRIPTED_CAMERA")], ..Default::default() };
        p.pedir(lua("cinematica", r#"{"x":0,"y":0,"z":0}"#));
        p.tick(0, &mut j);
        p.pedir(Pedido::Parar { suave_ms: 0 });
        // ainda criando: o parar cancela; nada é criado depois
        j.handler = 1;
        let l = p.tick(20, &mut j);
        assert!(l.iter().any(|l| l.contains("cancelado")), "{l:?}");
        p.tick(40, &mut j);
        assert!(!nomes(&j).contains(&"CREATE_CAMERA_WITH_PARAMS"));
        assert!(j.cams.is_empty() && !j.render && !p.ocupado());
    }
}
