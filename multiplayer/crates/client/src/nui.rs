//! Telas dos scripts (a "NUI" do 6M, sem HTML). Um script manda a tela como uma
//! tabela Lua (que chega aqui como JSON, ver `scripts.rs`); aqui ela vira uma
//! árvore de elementos, ganha posição (layout em pixels de uma tela 1080p),
//! é desenhada com `tela.rs` e responde a mouse e teclado. Nada aqui depende do
//! Windows nem do jogo: tudo tem teste. API para quem escreve scripts:
//! `docs/scripts-nui.md`.

use crate::tela::{Canvas, Face, Fonts, Rgba};
use serde_json::{Map, Value};
use std::collections::HashMap;

const MAX_DEPTH: usize = 24;
const MAX_NODES: usize = 6000;
const MAX_TEXT: usize = 2000;
const MAX_ITEMS: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Column,
    Row,
    Text,
    Button,
    Input,
    List,
    Space,
    /// v156: `camada`: os filhos ficam um por cima do outro, cada um posto por `posicao`/`x`/`y` dentro da caixa
    Layer,
    /// v156: `arco`: velocímetro (nui_vetor::desenhar_arco)
    Gauge,
    /// v156: `icone`: ícone vetorial nosso (nui_vetor::NOMES)
    Icon,
    /// v156: `imagem`: imagem embutida no cliente (só 'logo' = logotipo multiSIX)
    Image,
    /// v156: `diagonal`: traço de uma ponta à outra da caixa
    Diagonal,
    /// v158b: `rolagem`: coluna de altura fixa que rola com a roda do mouse (suave), arrastando a barrinha de ouro ou com
    /// as setas (o cartão com foco aparece); recorta o conteúdo e esmaece as beiradas
    Scroll,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

/// Um elemento da tela, já conferido.
#[derive(Clone, Debug)]
pub struct Node {
    pub kind: Kind,
    pub children: Vec<Node>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub bg: Option<Rgba>,
    pub radius: f32,
    pub padding: f32,
    pub gap: f32,
    pub align: Align,
    pub text: String,
    pub size: f32,
    pub color: Option<Rgba>,
    /// fonte: "titulo" (Barlow Condensed), "display" (Archivo Black Italic), "forte" (Archivo 700); padrão Archivo 500
    pub face: Face,
    pub action: String,
    pub data: Value,
    pub id: String,
    pub value: Option<String>,
    pub hint: String,
    pub max: usize,
    pub items: Vec<(String, Value)>,
    pub selected: Option<usize>,
    pub rows: usize,
    pub disabled: bool,
    /// v122c: `estica = true` (só espaço): fica com a sobra da linha/coluna (empurra o resto para a ponta)
    pub grow: bool,
    /// v122c: `sombra = true` (texto): sombra escura embaixo, para ler por cima do jogo sem painel
    pub shadow: bool,
    /// v156: `borda = '#rrggbbaa'`: contorno fino (por dentro) de linha/coluna/espaço/botão/entrada
    pub border: Option<Rgba>,
    /// v156: `borda_foco`: cor da borda com foco ou mouse em cima (cartão, entrada, botão); no lugar da faixa de ouro
    pub border_focus: Option<Rgba>,
    /// v156: `borda_largura` (padrão 1)
    pub border_w: f32,
    /// v156: `brilho = px`: halo da cor do fundo em volta (barras do HUD), ou atrás do ícone
    pub glow: f32,
    /// v156: `fundo_fim`: degradê do `fundo` até esta cor (`gradiente = 'vertical'`, padrão horizontal); só canto reto
    pub bg_end: Option<Rgba>,
    pub grad_vertical: bool,
    /// v156: `espacamento = px` entre as letras (texto/botão; texto com espaçamento não quebra linha)
    pub spacing: f32,
    /// v156: `contorno = px`: o texto vira só o contorno das letras
    pub outline: f32,
    /// v156: `rotulo` (entrada): rótulo pequeno em cima do valor, dentro da caixa (cartão de campo)
    pub label: String,
    /// v156: filho de `camada`: onde fica dentro dela (`posicao`, `x`, `y`)
    pub place: Anchor,
    /// v156: `icone`/`imagem`: o nome
    pub name: String,
    /// v156: `arco`: valor, máximo, passo dos números, pontas
    pub gauge: (f32, f32, f32, f32, f32),
    /// v156: `diagonal`: `de = 'baixo-esquerda'` (padrão: de baixo à esquerda até em cima à direita) ou 'topo-esquerda'; `grossura`
    pub diag_down: bool,
    pub thickness: f32,
}

/// Onde a raiz fica na tela.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    /// 0 = esquerda/topo, 0.5 = centro, 1 = direita/baixo
    pub ax: f32,
    pub ay: f32,
    pub dx: f32,
    pub dy: f32,
}

/// `#rrggbb` ou `#rrggbbaa` (também sem `#`).
pub fn parse_color(s: &str) -> Option<Rgba> {
    let h = s.trim().trim_start_matches('#');
    if !(h.len() == 6 || h.len() == 8) || !h.is_ascii() {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    let a = if h.len() == 8 { f32::from(b(6)?) / 255.0 } else { 1.0 };
    Some(Rgba(b(0)?, b(2)?, b(4)?, a))
}

fn num(o: &Map<String, Value>, k: &str) -> Option<f32> {
    o.get(k).and_then(Value::as_f64).map(|v| v as f32).filter(|v| v.is_finite())
}

fn text_of(v: Option<&Value>) -> String {
    let s = match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    };
    s.chars().take(MAX_TEXT).collect()
}

/// Os filhos de uma tabela: a parte de lista (chaves "1", "2", ... depois da
/// conversão de `scripts.rs`) ou o campo `filhos`.
fn children_of(o: &Map<String, Value>) -> Vec<&Value> {
    if let Some(Value::Array(a)) = o.get("filhos") {
        return a.iter().collect();
    }
    let mut n: Vec<(usize, &Value)> = o.iter().filter_map(|(k, v)| k.parse::<usize>().ok().map(|i| (i, v))).collect();
    n.sort_by_key(|(i, _)| *i);
    n.into_iter().map(|(_, v)| v).collect()
}

/// Converte a tabela do script. Erros viram texto para o log do script.
pub fn parse(v: &Value) -> Result<(Node, Anchor, String), String> {
    let o = v.as_object().ok_or("a tela precisa ser uma tabela com campos (tipo = 'coluna', ...)")?;
    let mut count = 0;
    let node = parse_node(v, 0, &mut count)?;
    let anchor = anchor_from(o, "centro")?;
    Ok((node, anchor, text_of(o.get("esc"))))
}

/// v156: brilho máximo (px de 1080p); fica dentro da folga de `px_rect` (24), então o redesenho por pedaços continua certo.
pub const MAX_BRILHO: f32 = 16.0;

/// Filho de camada: padrão topo-esquerda.
fn anchor_of(o: &Map<String, Value>) -> Result<Anchor, String> {
    anchor_from(o, "topo-esquerda")
}

fn anchor_from(o: &Map<String, Value>, padrao: &str) -> Result<Anchor, String> {
    let (ax, ay) = match o.get("posicao").and_then(Value::as_str).unwrap_or(padrao) {
        "centro" => (0.5, 0.5),
        "esquerda" => (0.0, 0.5),
        "direita" => (1.0, 0.5),
        "topo" => (0.5, 0.0),
        "baixo" => (0.5, 1.0),
        "topo-esquerda" => (0.0, 0.0),
        "topo-direita" => (1.0, 0.0),
        "baixo-esquerda" => (0.0, 1.0),
        "baixo-direita" => (1.0, 1.0),
        p => return Err(format!("posicao '{p}' desconhecida")),
    };
    Ok(Anchor { ax, ay, dx: num(o, "x").unwrap_or(0.0), dy: num(o, "y").unwrap_or(0.0) })
}

fn parse_node(v: &Value, depth: usize, count: &mut usize) -> Result<Node, String> {
    if depth > MAX_DEPTH {
        return Err("tela com níveis demais".into());
    }
    *count += 1;
    if *count > MAX_NODES {
        return Err(format!("tela com mais de {MAX_NODES} elementos"));
    }
    let o = v.as_object().ok_or("cada elemento precisa ser uma tabela")?;
    let tipo = o.get("tipo").and_then(Value::as_str).unwrap_or("coluna");
    let kind = match tipo {
        "coluna" => Kind::Column,
        "linha" => Kind::Row,
        "texto" => Kind::Text,
        "botao" | "botão" => Kind::Button,
        "entrada" => Kind::Input,
        "lista" => Kind::List,
        "espaco" | "espaço" => Kind::Space,
        "camada" => Kind::Layer,
        "arco" => Kind::Gauge,
        "icone" | "ícone" => Kind::Icon,
        "imagem" => Kind::Image,
        "diagonal" => Kind::Diagonal,
        "rolagem" => Kind::Scroll,
        t => return Err(format!("tipo '{t}' desconhecido")),
    };
    let mut children = Vec::new();
    if matches!(kind, Kind::Column | Kind::Row | Kind::Layer | Kind::Scroll) {
        for c in children_of(o) {
            if c.get("visivel") == Some(&Value::Bool(false)) {
                continue;
            }
            children.push(parse_node(c, depth + 1, count)?);
        }
    }
    let color = |k: &str| -> Result<Option<Rgba>, String> {
        match o.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => parse_color(s).map(Some).ok_or_else(|| format!("cor '{s}' inválida (use '#rrggbb' ou '#rrggbbaa')")),
            Some(_) => Err(format!("{k} precisa ser texto '#rrggbb'")),
        }
    };
    let align = match o.get("alinhar").and_then(Value::as_str) {
        Some("centro") => Align::Center,
        Some("direita") => Align::End,
        _ => Align::Start,
    };
    let mut items = Vec::new();
    if let Some(list) = o.get("itens") {
        let list: Vec<&Value> = match list {
            Value::Array(a) => a.iter().collect(),
            Value::Object(m) => children_of(m),
            _ => Vec::new(),
        };
        for it in list.into_iter().take(MAX_ITEMS) {
            match it {
                Value::Object(m) => items.push((text_of(m.get("texto")), m.get("dados").cloned().unwrap_or(Value::Null))),
                other => items.push((text_of(Some(other)), Value::Null)),
            }
        }
    }
    let pos = |k: &str| num(o, k).map(|v| v.clamp(0.0, 8000.0));
    Ok(Node {
        kind,
        children,
        width: pos("largura"),
        height: pos("altura"),
        bg: color("fundo")?,
        radius: pos("raio").unwrap_or(0.0),
        padding: pos("padding").unwrap_or(0.0),
        gap: pos("espaco").unwrap_or(0.0),
        align,
        text: text_of(o.get("texto")),
        size: num(o, "tamanho").unwrap_or(20.0).clamp(6.0, 320.0),
        color: color("cor")?,
        face: match o.get("fonte").and_then(Value::as_str) {
            Some("titulo") => Face::Cond,
            Some("display") => Face::Display,
            Some("forte") => Face::Bold,
            _ => Face::Medium,
        },
        action: text_of(o.get("acao")),
        data: o.get("dados").cloned().unwrap_or(Value::Null),
        id: text_of(o.get("id")),
        value: o.get("valor").map(|v| text_of(Some(v))),
        hint: text_of(o.get("dica")),
        max: num(o, "max").map_or(200, |m| m.clamp(1.0, 2000.0) as usize),
        items,
        selected: num(o, "selecionado").filter(|v| *v >= 1.0).map(|v| v as usize - 1),
        rows: num(o, "linhas").map_or(6, |v| v.clamp(1.0, 40.0) as usize),
        disabled: o.get("desligado").and_then(Value::as_bool).unwrap_or(false),
        grow: kind == Kind::Space && o.get("estica").and_then(Value::as_bool).unwrap_or(false),
        shadow: o.get("sombra").and_then(Value::as_bool).unwrap_or(false),
        border: color("borda")?,
        border_focus: color("borda_foco")?,
        border_w: num(o, "borda_largura").map_or(1.0, |v| v.clamp(0.5, 12.0)),
        glow: num(o, "brilho").map_or(0.0, |v| v.clamp(0.0, MAX_BRILHO)),
        bg_end: color("fundo_fim")?,
        grad_vertical: o.get("gradiente").and_then(Value::as_str) == Some("vertical"),
        spacing: num(o, "espacamento").map_or(0.0, |v| v.clamp(-4.0, 80.0)),
        outline: num(o, "contorno").map_or(0.0, |v| v.clamp(0.0, 8.0)),
        label: text_of(o.get("rotulo")),
        place: anchor_of(o)?,
        name: {
            let n = text_of(o.get(if kind == Kind::Image { "imagem" } else { "icone" }));
            match kind {
                Kind::Icon if crate::nui_vetor::icone(&n).is_none() => return Err(format!("icone '{n}' desconhecido (use um de {:?})", crate::nui_vetor::NOMES)),
                Kind::Image if n != "logo" && !n.strip_prefix("rosto:").is_some_and(crate::rostos::id_ok) => {
                    return Err(format!("imagem '{n}' desconhecida (só 'logo' ou 'rosto:<id do catalogo>')"));
                }
                _ => n,
            }
        },
        gauge: (
            num(o, "valor").unwrap_or(0.0).max(0.0),
            num(o, "maximo").map_or(200.0, |v| v.clamp(1.0, 100_000.0)),
            num(o, "marcas").map_or(20.0, |v| v.clamp(1.0, 100_000.0)),
            num(o, "inicio").map_or(-140.0, |v| v.clamp(-360.0, 360.0)),
            num(o, "fim").map_or(140.0, |v| v.clamp(-360.0, 360.0)),
        ),
        diag_down: o.get("de").and_then(Value::as_str) == Some("topo-esquerda"),
        thickness: num(o, "grossura").map_or(2.0, |v| v.clamp(0.5, 40.0)),
    })
}

// ---------------------------------------------------------------- layout

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

/// Um pedaço já posicionado (em pixels 1080p).
#[derive(Clone, Debug)]
pub struct Placed {
    pub rect: Rect,
    /// Caminho do elemento na árvore (índices dos filhos).
    pub path: Vec<usize>,
    pub kind: Kind,
    /// Texto quebrado em linhas (texto/botão).
    pub lines: Vec<String>,
}

pub const INPUT_H: f32 = 44.0;
/// v158b: rolagem: altura padrão, largura reservada para a barrinha, quanto anda por passo da roda, esmaecido das beiradas,
/// e o tempo (ms) que a rolagem suave leva para chegar ~63% do caminho
pub const ROLAGEM_ALTURA: f32 = 400.0;
pub const ROLAGEM_BARRA: f32 = 12.0;
pub const ROLAGEM_PASSO: f32 = 96.0;
pub const ROLAGEM_BEIRA: f32 = 28.0;
pub const ROLAGEM_TAU_MS: f32 = 70.0;
/// v158b: a esta distância do fim (1080p), a rolagem com `acao` pede mais conteúdo
pub const ROLAGEM_FIM: f32 = 360.0;
/// v156: entrada com `rotulo` (cartão de campo das telas de personagem)
pub const INPUT_ROTULO_H: f32 = 78.0;
pub const ROW_H: f32 = 40.0;
const BUTTON_PAD_X: f32 = 18.0;
const BUTTON_H: f32 = 44.0;

fn line_h(size: f32) -> f32 {
    (size * 1.3).round()
}

/// Altura da linha do texto: a fonte display (títulos grandes) é bem justa, como no design (line-height .9 a 1).
fn line_h_de(n: &Node) -> f32 {
    if n.face == Face::Display { (n.size * 1.04).round() } else { line_h(n.size) }
}

fn face(n: &Node) -> Face {
    n.face
}

/// Coluna/linha com `acao`: um cartão inteiro que se clica, recebe foco (Tab, setas) e confirma com Enter.
fn cartao(n: &Node) -> bool {
    matches!(n.kind, Kind::Column | Kind::Row) && !n.action.is_empty() && !n.disabled
}

fn px(size: f32) -> u16 {
    size.round().clamp(6.0, 640.0) as u16
}

/// Tamanho do elemento. `avail` = largura que o pai oferece; `stretch` = ocupar toda.
fn measure(n: &Node, avail: f32, stretch: bool, f: &mut Fonts) -> (f32, f32) {
    let fixed_w = n.width.map(|w| w.min(avail.max(0.0)));
    match n.kind {
        Kind::Space | Kind::Diagonal => (n.width.unwrap_or(0.0), n.height.unwrap_or(0.0)),
        Kind::Icon => {
            let l = n.width.or(n.height).unwrap_or(16.0);
            (n.width.unwrap_or(l), n.height.unwrap_or(l))
        }
        Kind::Gauge => {
            let w = n.width.unwrap_or(260.0);
            (w, n.height.unwrap_or(w))
        }
        Kind::Image => {
            // v157: 'rosto:<id>' = foto quadrada do cache (rostos.rs)
            let (iw, ih) = if n.name.starts_with("rosto:") { (1.0, 1.0) } else { crate::nui_vetor::logo().map_or((4.0, 1.0), |l| (l.0 as f32, l.1 as f32)) };
            match (n.width, n.height) {
                (Some(w), Some(h)) => (w, h),
                (Some(w), None) => (w, w * ih / iw),
                (None, Some(h)) => (h * iw / ih, h),
                (None, None) => (iw, ih),
            }
        }
        Kind::Layer => {
            let inner = fixed_w.unwrap_or(avail) - n.padding * 2.0;
            let (mut w, mut h): (f32, f32) = (0.0, 0.0);
            for c in &n.children {
                let (cw, ch) = measure(c, inner.max(0.0), false, f);
                w = w.max(cw + c.place.dx.max(0.0));
                h = h.max(ch + c.place.dy.max(0.0));
            }
            (fixed_w.unwrap_or((w + n.padding * 2.0).min(avail)), n.height.unwrap_or(h + n.padding * 2.0))
        }
        Kind::Text if n.spacing != 0.0 || n.outline > 0.0 => {
            let tw = f.width_esp(face(n), px(n.size), &n.text, n.spacing);
            (fixed_w.unwrap_or(if stretch { avail } else { tw.min(avail) }), n.height.unwrap_or(line_h_de(n)))
        }
        Kind::Text => {
            let max = fixed_w.unwrap_or(avail);
            let lines = f.wrap(face(n), px(n.size), &n.text, max + 1.0, 0.0); // +1: mesma folga do place()
            let w = fixed_w.unwrap_or_else(|| if stretch { avail } else { lines.iter().map(|l| f.width(face(n), px(n.size), l)).fold(0.0, f32::max).min(avail) });
            (w, n.height.unwrap_or(lines.len() as f32 * line_h_de(n)))
        }
        Kind::Button => {
            let tw = f.width_esp(face(n), px(n.size), &n.text, n.spacing) + BUTTON_PAD_X * 2.0;
            let w = fixed_w.unwrap_or(if stretch { avail } else { tw.min(avail) });
            (w, n.height.unwrap_or(BUTTON_H.max(line_h(n.size) + 12.0)))
        }
        Kind::Input => (
            fixed_w.unwrap_or(if stretch { avail } else { 260.0_f32.min(avail) }),
            n.height.unwrap_or(if n.label.is_empty() { INPUT_H } else { INPUT_ROTULO_H }),
        ),
        Kind::List => {
            let rows = n.rows.min(n.items.len().max(1));
            (fixed_w.unwrap_or(if stretch { avail } else { 320.0_f32.min(avail) }), n.height.unwrap_or(rows as f32 * ROW_H))
        }
        Kind::Scroll => {
            let (w, _) = measure(&Node { kind: Kind::Column, height: None, ..n.clone() }, avail, stretch, f);
            (w, n.height.unwrap_or(ROLAGEM_ALTURA))
        }
        Kind::Column => {
            let inner = fixed_w.unwrap_or(avail) - n.padding * 2.0;
            let mut w: f32 = 0.0;
            let mut h = 0.0;
            for (i, c) in n.children.iter().enumerate() {
                let (cw, ch) = measure(c, inner.max(0.0), false, f);
                w = w.max(cw);
                h += ch + if i > 0 { n.gap } else { 0.0 };
            }
            let w = fixed_w.unwrap_or(if stretch { avail } else { (w + n.padding * 2.0).min(avail) });
            (w, n.height.unwrap_or(h + n.padding * 2.0))
        }
        Kind::Row => {
            let mut left = fixed_w.unwrap_or(avail) - n.padding * 2.0;
            let mut w = 0.0;
            let mut h: f32 = 0.0;
            for (i, c) in n.children.iter().enumerate() {
                let g = if i > 0 { n.gap } else { 0.0 };
                let (cw, ch) = measure(c, (left - g).max(0.0), false, f);
                w += cw + g;
                left -= cw + g;
                h = h.max(ch);
            }
            let w = fixed_w.unwrap_or(if stretch { avail } else { (w + n.padding * 2.0).min(avail) });
            (w, n.height.unwrap_or(h + n.padding * 2.0))
        }
    }
}

fn place(n: &Node, x: f32, y: f32, w: f32, h: f32, path: &mut Vec<usize>, out: &mut Vec<Placed>, f: &mut Fonts) {
    let lines = match n.kind {
        Kind::Text if n.spacing != 0.0 || n.outline > 0.0 => vec![n.text.clone()],
        // +1: a largura medida é exatamente a do texto; sem folga o arredondamento quebrava "24 ANOS" em duas linhas
        Kind::Text => f.wrap(face(n), px(n.size), &n.text, w + 1.0, 0.0),
        Kind::Button => vec![n.text.clone()],
        _ => Vec::new(),
    };
    out.push(Placed { rect: Rect { x, y, w, h }, path: path.clone(), kind: n.kind, lines });
    let inner_w = (w - n.padding * 2.0).max(0.0);
    match n.kind {
        // v158b: o conteúdo fica na posição de rolagem 0; o deslocamento entra no desenho e no clique (sem refazer o layout)
        Kind::Scroll => {
            let mut cy = y + n.padding;
            for (i, c) in n.children.iter().enumerate() {
                let stretch = c.width.is_none() && c.kind != Kind::Space;
                let (cw, ch) = measure(c, (inner_w - ROLAGEM_BARRA).max(0.0), stretch, f);
                path.push(i);
                place(c, x + n.padding, cy, cw, ch, path, out, f);
                path.pop();
                cy += ch + n.gap;
            }
        }
        Kind::Column => {
            let mut cy = y + n.padding;
            // espaços que esticam dividem a sobra da altura
            let sobra = {
                let n_grow = n.children.iter().filter(|c| c.grow).count();
                if n_grow == 0 {
                    0.0
                } else {
                    let usado: f32 = n.children.iter().map(|c| measure(c, inner_w, false, f).1).sum::<f32>()
                        + n.gap * n.children.len().saturating_sub(1) as f32;
                    ((h - n.padding * 2.0) - usado).max(0.0) / n_grow as f32
                }
            };
            for (i, c) in n.children.iter().enumerate() {
                // na coluna, quem não tem largura ocupa a largura toda (menos texto com alinhamento)
                let stretch = c.width.is_none() && !(c.kind == Kind::Text && n.align != Align::Start) && c.kind != Kind::Space;
                let (cw, mut ch) = measure(c, inner_w, stretch, f);
                if c.grow {
                    ch += sobra;
                }
                let cx = match n.align {
                    Align::Start => x + n.padding,
                    Align::Center => x + n.padding + (inner_w - cw) / 2.0,
                    Align::End => x + n.padding + inner_w - cw,
                };
                path.push(i);
                place(c, cx, cy, cw, ch, path, out, f);
                path.pop();
                cy += ch + n.gap;
            }
        }
        Kind::Row => {
            let mut cx = x + n.padding;
            let inner_h = (h - n.padding * 2.0).max(0.0);
            let sobra = {
                let n_grow = n.children.iter().filter(|c| c.grow).count();
                if n_grow == 0 {
                    0.0
                } else {
                    let mut left = inner_w;
                    let mut usado = 0.0;
                    for (i, c) in n.children.iter().enumerate() {
                        let g = if i > 0 { n.gap } else { 0.0 };
                        let cw = measure(c, (left - g).max(0.0), false, f).0;
                        usado += cw + g;
                        left -= cw + g;
                    }
                    (inner_w - usado).max(0.0) / n_grow as f32
                }
            };
            for (i, c) in n.children.iter().enumerate() {
                let left = (x + w - n.padding - cx).max(0.0);
                let (mut cw, ch) = measure(c, left, false, f);
                if c.grow {
                    cw += sobra;
                }
                let cy = y + n.padding + (inner_h - ch) / 2.0;
                path.push(i);
                place(c, cx, cy, cw, ch, path, out, f);
                path.pop();
                cx += cw + n.gap;
            }
        }
        Kind::Layer => {
            let inner_h = (h - n.padding * 2.0).max(0.0);
            for (i, c) in n.children.iter().enumerate() {
                let (cw, ch) = measure(c, inner_w, false, f);
                let a = c.place;
                let cx = x + n.padding + (inner_w - cw) * a.ax + a.dx;
                let cy = y + n.padding + (inner_h - ch) * a.ay + a.dy;
                path.push(i);
                place(c, cx, cy, cw, ch, path, out, f);
                path.pop();
            }
        }
        _ => {}
    }
}

/// Posiciona a tela inteira numa área de `vw` x 1080.
pub fn layout(root: &Node, anchor: Anchor, vw: f32, f: &mut Fonts) -> Vec<Placed> {
    let (w, h) = measure(root, vw, false, f);
    let x = (vw - w) * anchor.ax + anchor.dx;
    let y = (1080.0 - h) * anchor.ay + anchor.dy;
    let mut out = Vec::new();
    place(root, x, y, w, h, &mut Vec::new(), &mut out, f);
    out
}

pub fn node_at<'a>(root: &'a Node, path: &[usize]) -> Option<&'a Node> {
    let mut n = root;
    for &i in path {
        n = n.children.get(i)?;
    }
    Some(n)
}

// ---------------------------------------------------------------- estado e entrada

/// Tecla para uma tela com foco.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiKey {
    Char(char),
    Backspace,
    Enter,
    Escape,
    Tab,
    Up,
    Down,
}

/// Uma ação para o script: `RegisterNuiCallback(acao, fn)` recebe `data`.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub action: String,
    pub data: Value,
}

/// Uma tela de um recurso, com o que o jogador já mexeu nela.
pub struct Screen {
    pub root: Node,
    pub anchor: Anchor,
    pub esc: String,
    placed: Vec<Placed>,
    placed_vw: f32,
    /// texto das entradas por id
    pub values: HashMap<String, String>,
    /// último `valor` que o script mandou para cada id (para saber quando trocar)
    given: HashMap<String, String>,
    /// item selecionado e primeira linha visível de cada lista (pelo caminho)
    pub lists: HashMap<Vec<usize>, (Option<usize>, usize)>,
    pub focus: Option<Vec<usize>>,
    pub hover: Option<Vec<usize>>,
    /// v147: impressão da árvore e da posição (feita uma vez por SetUi, não a cada quadro)
    base: u64,
    /// v158b: rolagens: caminho -> (alvo, atual) em 1080p (a atual anda suave até o alvo em `Screens::damage`)
    pub rolagens: HashMap<Vec<usize>, (f32, f32)>,
    /// v158b: arrastando a barrinha de uma rolagem (caminho, deslocamento do clique dentro do polegar)
    arrastando: Option<(Vec<usize>, f32)>,
    /// v158b: rolagem com `acao` (carregar mais): o máximo em que já avisou (avisa de novo só com o conteúdo maior)
    fim_avisado: HashMap<Vec<usize>, f32>,
    /// v158b: `id` de cada rolagem na última árvore
    rol_ids: HashMap<Vec<usize>, String>,
    /// v158b: ações que nasceram sem clique/tecla (chegou perto do fim de uma rolagem com `acao`)
    pub pendentes: Vec<Action>,
    /// v156b: animação da tela inteira (raiz `anima = 'subir'` ou `'sumir'`, `anima_ms`, `anima_y`): (ms, deslocamento em y de
    /// 1080p, entra animando?). 'subir' entra subindo e aparecendo e sai descendo e sumindo; 'sumir' aparece na hora e sai
    /// sumindo (véu da tela de personagem). Telas animadas são enfeite: nunca recebem teclado nem clique.
    pub anim: Option<(u32, f32, bool)>,
    /// v156b: animação em curso: (começo no relógio de `Screens`, entrando?)
    pub mov: Option<(u64, bool)>,
    /// v156b: a tela parada desenhada numa imagem só dela (para a animação só colar, sem redesenhar o velocímetro a cada quadro):
    /// (impressão, escala, x, y em pixels, imagem)
    cache: Option<(u64, u32, i32, i32, Canvas)>,
}

/// v156b: `anima = 'subir' | 'sumir'` na raiz: (duração ms, quanto sobe ao entrar em 1080p, entra animando?).
fn anim_de(v: &Value) -> Option<(u32, f32, bool)> {
    let o = v.as_object()?;
    let entra = match o.get("anima").and_then(Value::as_str)? {
        "subir" => true,
        "sumir" => false,
        _ => return None,
    };
    let ms = num(o, "anima_ms").map_or(300.0, |m| m.clamp(50.0, 3000.0)) as u32;
    let dy = if entra { num(o, "anima_y").map_or(40.0, |y| y.clamp(-400.0, 400.0)) } else { 0.0 };
    Some((ms, dy, entra))
}

/// (deslocamento y em 1080p, opacidade) da animação no instante `t`; None = parada (ou acabou).
pub fn anim_em(anim: (u32, f32, bool), mov: (u64, bool), t: u64) -> Option<(f32, f32)> {
    let p = (t.saturating_sub(mov.0) as f32 / anim.0.max(1) as f32).clamp(0.0, 1.0);
    if p >= 1.0 {
        return None;
    }
    if mov.1 {
        let e = 1.0 - (1.0 - p).powi(3); // entra: rápido e freia (ease-out)
        Some((anim.1 * (1.0 - e), e))
    } else {
        let e = p * p * p; // sai: começa devagar e acelera (ease-in)
        Some((anim.1 * e, 1.0 - e))
    }
}

fn impressao_base(root: &Node, anchor: &Anchor) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{root:?}|{anchor:?}").hash(&mut h);
    h.finish()
}

impl Screen {
    pub fn new(v: &Value) -> Result<Screen, String> {
        let (root, anchor, esc) = parse(v)?;
        let base = impressao_base(&root, &anchor);
        let mut s = Screen {
            anim: anim_de(v),
            mov: None,
            rolagens: HashMap::new(),
            arrastando: None,
            fim_avisado: HashMap::new(),
            rol_ids: HashMap::new(),
            pendentes: Vec::new(),
            cache: None,
            base,
            root,
            anchor,
            esc,
            placed: Vec::new(),
            placed_vw: 0.0,
            values: HashMap::new(),
            given: HashMap::new(),
            lists: HashMap::new(),
            focus: None,
            hover: None,
        };
        s.sync_inputs();
        Ok(s)
    }

    /// Troca a árvore mantendo o que o jogador digitou/escolheu.
    pub fn update(&mut self, v: &Value) -> Result<(), String> {
        let (root, anchor, esc) = parse(v)?;
        self.base = impressao_base(&root, &anchor);
        self.anim = anim_de(v);
        self.root = root;
        self.anchor = anchor;
        self.esc = esc;
        self.placed_vw = 0.0;
        self.sync_inputs();
        if self.focus.as_ref().is_some_and(|p| node_at(&self.root, p).is_none_or(|n| !(matches!(n.kind, Kind::Input | Kind::List) || cartao(n)))) {
            self.focus = None;
        }
        Ok(())
    }

    fn sync_inputs(&mut self) {
        let mut inputs = Vec::new();
        let mut lists = Vec::new();
        walk(&self.root, &mut Vec::new(), &mut |n, p| match n.kind {
            Kind::Input if !n.id.is_empty() => inputs.push((n.id.clone(), n.value.clone().unwrap_or_default())),
            Kind::List => lists.push((p.to_vec(), n.selected, n.items.len())),
            _ => {}
        });
        for (id, given) in inputs {
            if self.given.get(&id) != Some(&given) || !self.values.contains_key(&id) {
                self.values.insert(id.clone(), given.clone());
                self.given.insert(id, given);
            }
        }
        let mut keep = HashMap::new();
        for (p, sel, len) in lists {
            let (old_sel, top) = self.lists.get(&p).copied().unwrap_or((None, 0));
            let s = sel.or(old_sel).filter(|i| *i < len);
            keep.insert(p, (s, top.min(len.saturating_sub(1))));
        }
        self.lists = keep;
        // v158b: rolagens que continuam na árvore mantêm a posição (a tela se redesenha sem voltar ao topo)
        // (`id` da rolagem diferente = outra lista, ex.: outra categoria: volta ao topo)
        let mut rol = Vec::new();
        let mut ids = HashMap::new();
        walk(&self.root, &mut Vec::new(), &mut |n, p| {
            if n.kind == Kind::Scroll {
                rol.push(p.to_vec());
                ids.insert(p.to_vec(), n.id.clone());
            }
        });
        let antes = std::mem::replace(&mut self.rol_ids, ids);
        let rol_ids = &self.rol_ids;
        self.rolagens.retain(|k, _| rol.contains(k) && antes.get(k).is_none_or(|i| rol_ids.get(k) == Some(i)));
        self.fim_avisado.clear();
        if self.arrastando.as_ref().is_some_and(|(k, _)| !rol.contains(k)) {
            self.arrastando = None;
        }
    }

    /// v158b: quanto o elemento em `path` está deslocado para cima pelas rolagens em volta dele (1080p).
    pub fn desloc(&self, path: &[usize]) -> f32 {
        let mut d = 0.0;
        for k in 0..path.len() {
            if let Some((_, atual)) = self.rolagens.get(&path[..k]) {
                d += atual;
            }
        }
        d
    }

    /// v158b: o retângulo na tela de um elemento já posicionado (com o deslocamento das rolagens).
    fn rect_na_tela(&self, p: &Placed) -> Rect {
        Rect { y: p.rect.y - self.desloc(&p.path), ..p.rect }
    }

    /// v158b: (x, y) cai dentro de todas as rolagens em volta de `path`? (o que rolou para fora não se clica)
    fn visivel(&self, path: &[usize], x: f32, y: f32) -> bool {
        (0..path.len()).all(|k| {
            let anc = &path[..k];
            match node_at(&self.root, anc) {
                Some(n) if n.kind == Kind::Scroll => self.placed.iter().find(|q| q.path == anc).is_some_and(|q| self.rect_na_tela(q).contains(x, y)),
                _ => true,
            }
        })
    }

    /// v158b: quanto a rolagem em `path` pode descer (altura do conteúdo - altura da caixa), 1080p.
    pub fn max_rolagem(&self, path: &[usize]) -> f32 {
        let Some(caixa) = self.placed.iter().find(|q| q.path == path) else { return 0.0 };
        let pad = node_at(&self.root, path).map_or(0.0, |n| n.padding);
        let fundo = self
            .placed
            .iter()
            .filter(|q| q.path.len() == path.len() + 1 && q.path.starts_with(path))
            .map(|q| q.rect.y + q.rect.h)
            .fold(caixa.rect.y, f32::max);
        (fundo + pad - (caixa.rect.y + caixa.rect.h)).max(0.0)
    }

    /// v158b: muda o alvo de uma rolagem (preso entre 0 e o máximo). true se mudou. Perto do fim de uma rolagem com
    /// `acao` (lista que carrega aos poucos: roupas, peds), a ação vai para `pendentes` uma vez por tamanho de conteúdo.
    fn rolar_para(&mut self, path: &[usize], alvo: f32) -> bool {
        let max = self.max_rolagem(path);
        let e = self.rolagens.entry(path.to_vec()).or_insert((0.0, 0.0));
        let a = alvo.clamp(0.0, max);
        let mudou = (a - e.0).abs() > 0.01;
        e.0 = a;
        if a >= max - ROLAGEM_FIM && max > 0.0 && self.fim_avisado.get(path).is_none_or(|m| *m < max) {
            if let Some(n) = node_at(&self.root, path).filter(|n| !n.action.is_empty()) {
                let (acao, dados) = (n.action.clone(), n.data.clone());
                self.fim_avisado.insert(path.to_vec(), max);
                if let Some(x) = self.action(&acao, dados, None) {
                    self.pendentes.push(x);
                }
            }
        }
        mudou
    }

    /// v158b: a barrinha (polegar) de uma rolagem: (trilho y, trilho h, polegar y, polegar h) em 1080p; None = cabe tudo.
    fn polegar(&self, path: &[usize]) -> Option<(f32, f32, f32, f32)> {
        let caixa = self.placed.iter().find(|q| q.path == path)?;
        let r = self.rect_na_tela(caixa);
        let max = self.max_rolagem(path);
        if max <= 0.5 {
            return None;
        }
        let atual = self.rolagens.get(path).map_or(0.0, |v| v.1);
        let th = (r.h * r.h / (r.h + max)).max(28.0).min(r.h);
        Some((r.y, r.h, r.y + (r.h - th) * (atual / max).clamp(0.0, 1.0), th))
    }

    /// v158b: a rolagem (a mais de dentro) em (x, y).
    fn rolagem_em(&self, x: f32, y: f32) -> Option<Vec<usize>> {
        self.placed.iter().rev().find(|p| p.kind == Kind::Scroll && self.rect_na_tela(p).contains(x, y) && self.visivel(&p.path, x, y)).map(|p| p.path.clone())
    }

    /// v158b: faz o elemento em `path` aparecer inteiro nas rolagens em volta dele (setas / Tab).
    fn mostrar_foco(&mut self, path: &[usize]) {
        for k in (0..path.len()).rev() {
            let anc = path[..k].to_vec();
            if node_at(&self.root, &anc).is_none_or(|n| n.kind != Kind::Scroll) {
                continue;
            }
            let (Some(caixa), Some(el)) = (self.placed.iter().find(|q| q.path == anc).map(|q| q.rect), self.placed.iter().find(|q| q.path == path).map(|q| q.rect)) else { continue };
            let atual = self.rolagens.get(&anc).map_or(0.0, |v| v.0);
            let topo = el.y - caixa.y; // posição do elemento no conteúdo
            let alvo = if topo < atual { topo - 8.0 } else if topo + el.h > atual + caixa.h { topo + el.h - caixa.h + 8.0 } else { atual };
            self.rolar_para(&anc, alvo);
        }
    }

    pub fn placed(&mut self, vw: f32, f: &mut Fonts) -> &[Placed] {
        if self.placed_vw != vw {
            self.placed = layout(&self.root, self.anchor, vw, f);
            self.placed_vw = vw;
        }
        &self.placed
    }

    /// O elemento clicável em (x, y) (pixels 1080p) e, numa lista, a linha.
    pub fn hit(&mut self, x: f32, y: f32, vw: f32, f: &mut Fonts) -> Option<(Vec<usize>, Option<usize>)> {
        self.placed(vw, f);
        for p in self.placed.iter().rev() {
            let r = self.rect_na_tela(p);
            if !r.contains(x, y) || !self.visivel(&p.path, x, y) {
                continue;
            }
            let n = node_at(&self.root, &p.path)?;
            match p.kind {
                Kind::Button if !n.disabled => return Some((p.path.clone(), None)),
                Kind::Input => return Some((p.path.clone(), None)),
                Kind::Column | Kind::Row if cartao(n) => return Some((p.path.clone(), None)),
                Kind::List => {
                    let top = self.lists.get(&p.path).map_or(0, |l| l.1);
                    let row = top + ((y - r.y) / ROW_H) as usize;
                    return Some((p.path.clone(), (row < n.items.len()).then_some(row)));
                }
                _ => {}
            }
        }
        None
    }

    /// v158b: arrastando a barrinha: o polegar segue o mouse. true se mudou.
    pub fn arrastar(&mut self, y: f32) -> bool {
        let Some((rp, pega)) = self.arrastando.clone() else { return false };
        let Some((ty, th, _, ph)) = self.polegar(&rp) else { return false };
        let max = self.max_rolagem(&rp);
        self.rolar_para(&rp, ((y - pega - ty) / (th - ph).max(1.0)) * max)
    }

    /// v158b: soltou o botão do mouse.
    pub fn soltar_mouse(&mut self) {
        self.arrastando = None;
    }

    /// O mouse passou para (x, y). Devolve true se precisa redesenhar.
    pub fn mouse_move(&mut self, x: f32, y: f32, vw: f32, f: &mut Fonts) -> bool {
        let h = self.hit(x, y, vw, f).map(|(p, _)| p);
        let changed = h != self.hover;
        self.hover = h;
        changed
    }

    /// Clique esquerdo em (x, y). Pode virar uma ação.
    pub fn click(&mut self, x: f32, y: f32, vw: f32, f: &mut Fonts) -> Option<Action> {
        // v158b: clique na barrinha de uma rolagem: pega o polegar (arrasta) ou pula para o ponto do trilho
        self.placed(vw, f);
        if let Some(rp) = self.rolagem_em(x, y) {
            let caixa = self.placed.iter().find(|q| q.path == rp).map(|q| self.rect_na_tela(q));
            if let (Some(c), Some((ty, th, py, ph))) = (caixa, self.polegar(&rp)) {
                if x >= c.x + c.w - ROLAGEM_BARRA {
                    let pega = if (py..py + ph).contains(&y) { y - py } else { ph / 2.0 };
                    let max = self.max_rolagem(&rp);
                    let alvo = ((y - pega - ty) / (th - ph).max(1.0)) * max;
                    self.rolar_para(&rp, alvo);
                    self.arrastando = Some((rp, pega));
                    return None;
                }
            }
        }
        let (path, row) = self.hit(x, y, vw, f)?;
        let n = node_at(&self.root, &path)?.clone();
        match n.kind {
            Kind::Button => self.action(&n.action, n.data.clone(), None),
            Kind::Column | Kind::Row if cartao(&n) => {
                self.focus = Some(path);
                self.action(&n.action, n.data.clone(), None)
            }
            Kind::Input => {
                self.focus = Some(path);
                None
            }
            Kind::List => {
                let row = row?;
                let e = self.lists.entry(path.clone()).or_insert((None, 0));
                e.0 = Some(row);
                self.focus = Some(path);
                self.action(&n.action, n.items[row].1.clone(), Some(row))
            }
            _ => None,
        }
    }

    /// Roda do mouse sobre uma lista.
    pub fn wheel(&mut self, x: f32, y: f32, steps: i32, vw: f32, f: &mut Fonts) -> bool {
        self.placed(vw, f);
        // v158b: lista nativa embaixo do mouse rola ela; senão, a rolagem mais de dentro
        let lista = self.hit(x, y, vw, f).filter(|(p, _)| node_at(&self.root, p).is_some_and(|n| n.kind == Kind::List));
        if lista.is_none() {
            if let Some(rp) = self.rolagem_em(x, y) {
                let alvo = self.rolagens.get(&rp).map_or(0.0, |v| v.0) - steps as f32 * ROLAGEM_PASSO;
                return self.rolar_para(&rp, alvo);
            }
        }
        let Some((path, _)) = self.hit(x, y, vw, f) else { return false };
        let Some(n) = node_at(&self.root, &path) else { return false };
        if n.kind != Kind::List {
            return false;
        }
        let max_top = n.items.len().saturating_sub(n.rows);
        let e = self.lists.entry(path).or_insert((None, 0));
        let top = (e.1 as i32 - steps).clamp(0, max_top as i32) as usize;
        let changed = top != e.1;
        e.1 = top;
        changed
    }

    fn focusables(&self) -> Vec<Vec<usize>> {
        let mut v = Vec::new();
        walk(&self.root, &mut Vec::new(), &mut |n, p| {
            if matches!(n.kind, Kind::Input | Kind::List) || cartao(n) {
                v.push(p.to_vec())
            }
        });
        v
    }

    /// Uma tecla com esta tela na frente.
    pub fn key(&mut self, k: UiKey) -> Option<Action> {
        let antes = self.focus.clone();
        let r = self.key_interno(k);
        // v158b: o foco mudou para algo dentro de uma rolagem: rola até ele aparecer
        if self.focus != antes {
            if let Some(p) = self.focus.clone() {
                self.mostrar_foco(&p);
            }
        }
        r
    }

    fn key_interno(&mut self, k: UiKey) -> Option<Action> {
        if self.focus.is_none() && matches!(k, UiKey::Char(_) | UiKey::Tab | UiKey::Up | UiKey::Down | UiKey::Enter) {
            self.focus = self.focusables().into_iter().next();
            if k == UiKey::Tab {
                return None;
            }
        }
        if k == UiKey::Escape {
            return if self.esc.is_empty() { None } else { self.action(&self.esc.clone(), Value::Null, None) };
        }
        if k == UiKey::Tab {
            let all = self.focusables();
            let i = all.iter().position(|p| Some(p) == self.focus.as_ref()).map_or(0, |i| (i + 1) % all.len().max(1));
            self.focus = all.get(i).cloned();
            return None;
        }
        let path = self.focus.clone()?;
        let n = node_at(&self.root, &path)?.clone();
        match (n.kind, k) {
            (Kind::Input, UiKey::Char(c)) if !c.is_control() => {
                let v = self.values.entry(n.id.clone()).or_default();
                if v.chars().count() < n.max {
                    v.push(c);
                }
                None
            }
            (Kind::Input, UiKey::Backspace) => {
                self.values.entry(n.id.clone()).or_default().pop();
                None
            }
            (Kind::Input, UiKey::Enter) if !n.action.is_empty() => self.action(&n.action, n.data.clone(), None),
            (Kind::List, UiKey::Up | UiKey::Down) if !n.items.is_empty() => {
                let e = self.lists.entry(path).or_insert((None, 0));
                let cur = e.0;
                let next = match (k, cur) {
                    (UiKey::Up, Some(i)) => i.saturating_sub(1),
                    (UiKey::Down, Some(i)) => (i + 1).min(n.items.len() - 1),
                    _ => 0,
                };
                e.0 = Some(next);
                // a linha escolhida sempre visível
                if next < e.1 {
                    e.1 = next;
                } else if next >= e.1 + n.rows {
                    e.1 = next + 1 - n.rows;
                }
                None
            }
            (Kind::List, UiKey::Enter) => {
                let sel = self.lists.get(&path).and_then(|l| l.0)?;
                self.action(&n.action, n.items.get(sel)?.1.clone(), Some(sel))
            }
            // v159b: `teclado = true`: Enter (o Lua sabe que não foi um clique solto)
            (Kind::Column | Kind::Row, UiKey::Enter) if cartao(&n) => self.action(&n.action, n.data.clone(), None).map(|mut a| {
                a.data["teclado"] = Value::Bool(true);
                a
            }),
            (Kind::Column | Kind::Row, UiKey::Up | UiKey::Down) if cartao(&n) => {
                // setas andam entre os cartões (pulando entradas e listas)
                let cartoes: Vec<Vec<usize>> = self.focusables().into_iter().filter(|q| node_at(&self.root, q).is_some_and(cartao)).collect();
                let i = cartoes.iter().position(|q| *q == path).unwrap_or(0);
                let j = if k == UiKey::Up { i.saturating_sub(1) } else { (i + 1).min(cartoes.len().saturating_sub(1)) };
                self.focus = cartoes.get(j).cloned();
                None
            }
            _ => None,
        }
    }

    fn action(&self, action: &str, data: Value, index: Option<usize>) -> Option<Action> {
        if action.is_empty() {
            return None;
        }
        let mut d = Map::new();
        d.insert("acao".into(), Value::String(action.into()));
        d.insert("dados".into(), data);
        if let Some(i) = index {
            d.insert("indice".into(), Value::from(i + 1));
        }
        let vals: Map<String, Value> = self.values.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect();
        d.insert("valores".into(), Value::Object(vals));
        Some(Action { action: action.into(), data: Value::Object(d) })
    }

    /// O retângulo (pixels 1080p) que a tela ocupa.
    pub fn bounds(&mut self, vw: f32, f: &mut Fonts) -> Rect {
        self.placed(vw, f).first().map(|p| p.rect).unwrap_or_default()
    }

    /// Desenha em `cv`. `s` = escala (altura / 1080).
    pub fn draw(&mut self, cv: &mut Canvas, f: &mut Fonts) {
        let s = cv.h as f32 / 1080.0;
        let vw = cv.w as f32 / s;
        self.desenhar(cv, f, s, vw, 0.0, 0.0);
    }

    /// Desenha com escala `s` numa tela de `vw` de largura (1080p), tirando (ox, oy) pixels (imagem só desta tela).
    fn desenhar(&mut self, cv: &mut Canvas, f: &mut Fonts, s: f32, vw: f32, ox: f32, oy: f32) {
        self.placed(vw, f);
        // v147: sem cópia das posições a cada quadro (antes: to_vec com todos os textos)
        self.draw_placed(&self.placed, cv, f, s, ox, oy);
    }

    /// v156b: desenha a tela no meio da animação: a imagem dela parada (feita uma vez por conteúdo), colada deslocada e
    /// com a opacidade da animação.
    fn draw_animado(&mut self, cv: &mut Canvas, f: &mut Fonts, dy: f32, alfa: f32) {
        let s = cv.h as f32 / 1080.0;
        let vw = cv.w as f32 / s;
        let b = self.bounds(vw, f);
        let m = (MAX_BRILHO + 8.0) * s;
        let (x0, y0) = ((b.x * s - m).floor() as i32, (b.y * s - m).floor() as i32);
        let (w, h) = ((b.w * s + 2.0 * m).ceil().max(1.0) as u32, (b.h * s + 2.0 * m).ceil().max(1.0) as u32);
        let chave = self.base;
        let ok = matches!(&self.cache, Some((k, sb, cx, cy, c)) if *k == chave && *sb == s.to_bits() && *cx == x0 && *cy == y0 && c.w == w && c.h == h);
        if !ok {
            let mut img = Canvas::new(w, h);
            self.desenhar(&mut img, f, s, vw, x0 as f32, y0 as f32);
            self.cache = Some((chave, s.to_bits(), x0, y0, img));
        }
        if let Some((_, _, _, _, img)) = &self.cache {
            cv.colar(img, x0, y0 + (dy * s).round() as i32, alfa);
        }
    }

    fn draw_placed(&self, placed: &[Placed], cv: &mut Canvas, f: &mut Fonts, s: f32, ox: f32, oy: f32) {
        // v158b: rolagens abertas (caminho, recorte de antes, caixa em pixels): os filhos são recortados pela caixa
        let mut pilha: Vec<Aberta> = Vec::new();
        for p in placed {
            while pilha.last().is_some_and(|t| !(p.path.len() > t.path.len() && p.path.starts_with(&t.path))) {
                let t = pilha.pop().unwrap();
                self.fechar_rolagem(cv, &t, s);
                cv.clip = t.clip_antes;
            }
            let Some(n) = node_at(&self.root, &p.path) else { continue };
            let r = self.rect_na_tela(p);
            let (x, y, w, h) = (r.x * s - ox, r.y * s - oy, r.w * s, r.h * s);
            'desenho: {
            // v147: com recorte (só um pedaço muda: botão com o mouse em cima, seta), pula o que fica longe dele.
            // Folga igual à de px_rect (letras passam um pouco da caixa).
            if !cv.toca(x, y, w, h, (24.0 * s).max(n.size * s * 0.6) + 2.0) {
                break 'desenho;
            }
            let hovered = self.hover.as_ref() == Some(&p.path);
            let focused = self.focus.as_ref() == Some(&p.path);
            let size = px(n.size * s);
            let fc = face(n);
            match n.kind {
                Kind::Column | Kind::Row | Kind::Space | Kind::Layer | Kind::Scroll => {
                    let ativo = cartao(n) && (hovered || focused);
                    if let (Some(bg), true) = (n.bg, n.glow > 0.0) {
                        cv.brilho(x, y, w, h, n.radius * s, n.glow * s, bg);
                    }
                    match (n.bg, n.bg_end) {
                        (Some(bg), Some(fim)) => cv.rect_degrade(x, y, w, h, bg, fim, n.grad_vertical),
                        (Some(bg), None) if ativo && n.border_focus.is_none() => cv.rect(x, y, w, h, n.radius * s, lighten(bg)),
                        (Some(bg), None) => cv.rect(x, y, w, h, n.radius * s, bg),
                        (None, _) if ativo => cv.rect(x, y, w, h, n.radius * s, Rgba(255, 255, 255, 0.05)),
                        (None, _) => {}
                    }
                    borda(cv, n, x, y, w, h, s, ativo);
                    if cartao(n) && focused && n.border_focus.is_none() {
                        // cartão escolhido: faixa de ouro na esquerda (como a linha escolhida da lista)
                        cv.rect(x, y, (4.0 * s).max(2.0), h, 0.0, ACCENT);
                    }
                }
                Kind::Text => {
                    if let Some(bg) = n.bg {
                        cv.rect(x, y, w, h, n.radius * s, bg);
                    }
                    let c = n.color.unwrap_or(TEXT);
                    let mut ty = y;
                    for l in &p.lines {
                        let lw = f.width_esp(fc, size, l, n.spacing * s);
                        let tx = match n.align {
                            Align::Start => x,
                            Align::Center => x + (w - lw) / 2.0,
                            Align::End => x + w - lw,
                        };
                        f.draw_esp(cv, fc, size, tx, ty, l, c, n.shadow, n.spacing * s, n.outline * s);
                        ty += line_h_de(n) * s;
                    }
                }
                Kind::Icon => {
                    if let Some(ops) = crate::nui_vetor::icone(&n.name) {
                        let l = w.min(h);
                        crate::nui_vetor::desenhar_icone(cv, ops, x + (w - l) / 2.0, y + (h - l) / 2.0, l, n.color.unwrap_or(TEXT), n.glow * s);
                    }
                }
                Kind::Gauge => {
                    let (valor, max, marcas, inicio, fim) = n.gauge;
                    let a = crate::nui_vetor::Arco { valor, max, marcas, inicio, fim, cor: n.color.unwrap_or(ACCENT) };
                    crate::nui_vetor::desenhar_arco(cv, f, &a, x, y, w, s);
                }
                Kind::Image => {
                    let a = n.color.map_or(1.0, |c| c.3);
                    if let Some(id) = n.name.strip_prefix("rosto:") {
                        // v157: foto do rosto (rostos.rs); sem o arquivo, nada (o Lua só pede as que existem)
                        if let Some(img) = crate::rostos::imagem(id) {
                            cv.imagem(x, y, w, h, img.0, img.1, &img.2, a);
                        }
                    } else if let Some((iw, ih, px)) = crate::nui_vetor::logo() {
                        cv.imagem(x, y, w, h, *iw, *ih, px, a);
                    }
                }
                Kind::Diagonal => {
                    let c = n.color.unwrap_or(ACCENT);
                    let t = n.thickness * s;
                    if n.diag_down {
                        cv.traco(x, y, x + w, y + h, t, c);
                    } else {
                        cv.traco(x, y + h, x + w, y, t, c);
                    }
                }
                Kind::Button => {
                    let mut bg = n.bg.unwrap_or(BUTTON);
                    if n.disabled {
                        bg.3 *= 0.45;
                    } else if hovered {
                        bg = lighten(bg);
                    }
                    if n.glow > 0.0 && !n.disabled {
                        cv.brilho(x, y, w, h, n.radius * s, n.glow * s, bg);
                    }
                    cv.rect(x, y, w, h, n.radius * s, bg);
                    borda(cv, n, x, y, w, h, s, hovered && !n.disabled);
                    let mut c = n.color.unwrap_or(TEXT);
                    if n.disabled {
                        c.3 *= 0.5;
                    }
                    let tw = f.width_esp(fc, size, &n.text, n.spacing * s);
                    let ty = y + (h - f32::from(size) * 1.15) / 2.0;
                    f.draw_esp(cv, fc, size, x + (w - tw) / 2.0, ty, &n.text, c, false, n.spacing * s, 0.0);
                }
                Kind::Input => {
                    cv.rect(x, y, w, h, n.radius * s, n.bg.unwrap_or(FIELD));
                    borda(cv, n, x, y, w, h, s, focused || hovered);
                    if focused && n.border_focus.is_none() {
                        cv.rect(x, y, (3.0 * s).max(2.0), h, 1.5 * s, ACCENT);
                    }
                    let pad = if n.label.is_empty() { 12.0 } else { 18.0 } * s;
                    let ty = if n.label.is_empty() {
                        y + (h - f32::from(size) * 1.15) / 2.0
                    } else {
                        let lt = px(14.0 * s);
                        f.draw(cv, Face::Medium, lt, x + pad, y + 16.0 * s, &n.label, DIM, false);
                        y + 38.0 * s
                    };
                    let value = self.values.get(&n.id).cloned().unwrap_or_default();
                    let mut shown: &str = &value;
                    while f.width(fc, size, shown) > w - pad * 2.0 - 4.0 * s && !shown.is_empty() {
                        let mut it = shown.chars();
                        it.next();
                        shown = it.as_str();
                    }
                    let end = if shown.is_empty() {
                        f.draw(cv, fc, size, x + pad, ty, &n.hint, DIM, false);
                        x + pad
                    } else {
                        f.draw(cv, fc, size, x + pad, ty, shown, n.color.unwrap_or(TEXT), false)
                    };
                    if focused {
                        cv.rect(end + 1.0, ty, (2.0 * s).max(1.0), f32::from(size) * 1.1, 0.0, ACCENT);
                    }
                }
                Kind::List => {
                    if let Some(bg) = n.bg {
                        cv.rect(x, y, w, h, n.radius * s, bg);
                    }
                    let (sel, top) = self.lists.get(&p.path).copied().unwrap_or((None, 0));
                    let rh = ROW_H * s;
                    for (k, (text, _)) in n.items.iter().enumerate().skip(top).take(n.rows) {
                        let ry = y + (k - top) as f32 * rh;
                        if ry + rh > y + h + 0.5 {
                            break;
                        }
                        if sel == Some(k) {
                            cv.rect(x, ry, w, rh, 0.0, if focused { ROW_SEL } else { ROW_SEL_DIM });
                            cv.rect(x, ry, (3.0 * s).max(2.0), rh, 1.5 * s, ACCENT);
                        }
                        let ty = ry + (rh - f32::from(size) * 1.15) / 2.0;
                        f.draw(cv, fc, size, x + 12.0 * s, ty, text, n.color.unwrap_or(TEXT), false);
                    }
                    if n.items.len() > n.rows {
                        // barrinha de rolagem
                        let frac = n.rows as f32 / n.items.len() as f32;
                        let bh = (h * frac).max(12.0 * s);
                        let by = y + (h - bh) * (top as f32 / (n.items.len() - n.rows) as f32);
                        cv.rect(x + w - 4.0 * s, by, 3.0 * s, bh, 1.5 * s, DIM);
                    }
                }
            }
            }
            if n.kind == Kind::Scroll {
                // recorte = caixa da rolagem (dentro do recorte que já havia)
                let antes = cv.clip;
                let (bx0, by0, bx1, by1) = (x.floor() as i32, y.floor() as i32, (x + w).ceil() as i32, (y + h).ceil() as i32);
                cv.clip = Some(match antes {
                    Some((a0, b0, a1, b1)) => (a0.max(bx0), b0.max(by0), a1.min(bx1), b1.min(by1)),
                    None => (bx0, by0, bx1, by1),
                });
                // beiradas: guarda o que há embaixo agora (o fundo), para o conteúdo sumir nele (`fechar_rolagem`)
                let beira = (ROLAGEM_BEIRA * s).min(h / 3.0);
                let cima = cv.copiar_faixa(x, y, x + w, y + beira);
                let baixo = cv.copiar_faixa(x, y + h - beira, x + w, y + h);
                pilha.push(Aberta { path: p.path.clone(), clip_antes: antes, caixa: (x, y, w, h), cima, baixo });
            }
        }
        while let Some(t) = pilha.pop() {
            self.fechar_rolagem(cv, &t, s);
            cv.clip = t.clip_antes;
        }
    }

    /// v158b: fim de uma rolagem no desenho (ainda com o recorte dela): beiradas esmaecidas (sem `fundo`: o conteúdo some
    /// no transparente) e a barrinha de ouro.
    fn fechar_rolagem(&self, cv: &mut Canvas, ab: &Aberta, s: f32) {
        let path = &ab.path[..];
        let (x, y, w, h) = ab.caixa;
        let max = self.max_rolagem(path);
        if max <= 0.5 {
            return;
        }
        let atual = self.rolagens.get(path).map_or(0.0, |v| v.1);
        let beira = (ROLAGEM_BEIRA * s).min(h / 3.0);
        if atual > 0.5 {
            cv.esmaecer_para(ab.cima.0, &ab.cima.1, y, y + beira, true);
        }
        if atual < max - 0.5 {
            cv.esmaecer_para(ab.baixo.0, &ab.baixo.1, y + h - beira, y + h, false);
        }
        if let Some((_, _, py, ph)) = self.polegar(path) {
            let oy = y - (path_y_1080(self, path) * s); // o mesmo deslocamento do desenho (imagem só da tela)
            let bw = (3.0 * s).max(2.0);
            let bx = x + w - bw - 2.0 * s;
            cv.rect(bx, y, bw, h, bw / 2.0, Rgba(255, 255, 255, 0.10));
            cv.rect(bx, py * s + oy, bw, ph * s, bw / 2.0, ACCENT);
        }
    }
}

/// v158b: uma rolagem aberta no desenho: recorte de antes, caixa em pixels e as faixas das beiradas antes do conteúdo.
struct Aberta {
    path: Vec<usize>,
    clip_antes: Option<(i32, i32, i32, i32)>,
    caixa: (f32, f32, f32, f32),
    cima: ((i32, i32, i32, i32), Vec<u8>),
    baixo: ((i32, i32, i32, i32), Vec<u8>),
}

/// v158b: y (1080p, na tela) da caixa de uma rolagem.
fn path_y_1080(sc: &Screen, path: &[usize]) -> f32 {
    sc.placed.iter().find(|q| q.path == path).map_or(0.0, |q| sc.rect_na_tela(q).y)
}

fn walk(n: &Node, path: &mut Vec<usize>, f: &mut dyn FnMut(&Node, &[usize])) {
    f(n, path);
    for (i, c) in n.children.iter().enumerate() {
        path.push(i);
        walk(c, path, f);
        path.pop();
    }
}

/// v156: borda fina (`borda`; com foco/mouse `borda_foco`).
fn borda(cv: &mut Canvas, n: &Node, x: f32, y: f32, w: f32, h: f32, s: f32, ativo: bool) {
    let c = if ativo { n.border_focus.or(n.border) } else { n.border };
    if let Some(c) = c {
        cv.rect_borda(x, y, w, h, n.radius * s, (n.border_w * s).max(1.0), c);
    }
}

fn lighten(c: Rgba) -> Rgba {
    let l = |v: u8| (f32::from(v) + (255.0 - f32::from(v)) * 0.18) as u8;
    Rgba(l(c.0), l(c.1), l(c.2), (c.3 + 0.1).min(1.0))
}

const ACCENT: Rgba = crate::tela::ACCENT;
const TEXT: Rgba = Rgba(255, 255, 255, 1.0);
const DIM: Rgba = Rgba(201, 198, 191, 0.85);
const BUTTON: Rgba = Rgba(176, 127, 44, 0.96);
const FIELD: Rgba = Rgba(28, 27, 25, 0.92);
const ROW_SEL: Rgba = Rgba(195, 148, 67, 0.26);
const ROW_SEL_DIM: Rgba = Rgba(255, 255, 255, 0.12);

// ---------------------------------------------------------------- todas as telas

/// As telas abertas (de todos os recursos), em ordem: a última fica por cima.
#[derive(Default)]
pub struct Screens {
    list: Vec<((String, String), Screen)>,
    pub focus_keys: bool,
    pub focus_mouse: bool,
    pub cursor: Option<(f32, f32)>,
    /// Precisa redesenhar.
    pub dirty: bool,
    /// v120c: o que cada tela pintou na última entrega (chave, retângulo em pixels, impressão do estado) e o cursor.
    drawn: Vec<Desenho>,
    drawn_cursor: Option<(u32, u32, u32, u32)>,
    /// v156b: relógio das animações (ms; quem desenha atualiza a cada volta)
    pub tempo_ms: u64,
    /// v156b: telas que estavam animando na última entrega (a posição final ainda precisa ser desenhada)
    animaram: Vec<(String, String)>,
    /// v158b: `tempo_ms` do último passo das rolagens
    tempo_rolagem: u64,
}

/// Retângulo (x0, y0, x1, y1) em f32 -> (x, y, w, h) em pixels de uma imagem `cw` x `ch`, com folga: as letras
/// passam um pouco da caixa delas (medido: ~0,3 x o tamanho da fonte para baixo), então 24 unidades de 1080p.
fn px_rect(x0: f32, y0: f32, x1: f32, y1: f32, cw: u32, ch: u32) -> Option<(u32, u32, u32, u32)> {
    let m = 24.0 * ch as f32 / 1080.0;
    let x0 = (x0 - m).floor().clamp(0.0, cw as f32) as u32;
    let y0 = (y0 - m).floor().clamp(0.0, ch as f32) as u32;
    let x1 = (x1 + m).ceil().clamp(0.0, cw as f32) as u32;
    let y1 = (y1 + m).ceil().clamp(0.0, ch as f32) as u32;
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
}

/// v147: o que uma tela mostrava na última entrega, para achar o que mudou. A árvore e a posição vão numa impressão
/// (`base`); o resto (mouse por cima, foco, texto digitado, listas) fica separado: quando só isso muda, o pedaço a
/// redesenhar é só o elemento que mudou (antes: a tela inteira, 20 MB numa tela de 3440x1440 a cada botão com o
/// mouse em cima, ~200 ms com a loja de roupas aberta).
#[derive(Clone, Debug, PartialEq)]
struct Desenho {
    key: (String, String),
    rect: (u32, u32, u32, u32),
    base: u64,
    hover: Option<Vec<usize>>,
    focus: Option<Vec<usize>>,
    values: Vec<(String, String)>,
    lists: Vec<(Vec<usize>, (Option<usize>, usize))>,
    /// v158b: posição atual de cada rolagem (décimos de pixel 1080p)
    rolagens: Vec<(Vec<usize>, i32)>,
}

impl Desenho {
    fn de(key: &(String, String), sc: &Screen, rect: (u32, u32, u32, u32)) -> Desenho {
        let mut values: Vec<_> = sc.values.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        values.sort();
        let mut lists: Vec<_> = sc.lists.iter().map(|(k, v)| (k.clone(), *v)).collect();
        lists.sort();
        let mut rolagens: Vec<_> = sc.rolagens.iter().map(|(k, v)| (k.clone(), (v.1 * 10.0).round() as i32)).collect();
        rolagens.sort();
        Desenho { key: key.clone(), rect, base: sc.base, hover: sc.hover.clone(), focus: sc.focus.clone(), values, lists, rolagens }
    }
}

/// O retângulo (pixels de `cw` x `ch`, com a folga de px_rect) do elemento em `path`. None = não achou.
fn path_px(sc: &Screen, path: &[usize], cw: u32, ch: u32) -> Option<(u32, u32, u32, u32)> {
    let s = ch as f32 / 1080.0;
    let p = sc.placed.iter().find(|p| p.path == path)?;
    let r = sc.rect_na_tela(p);
    px_rect(r.x * s, r.y * s, (r.x + r.w) * s, (r.y + r.h) * s, cw, ch)
}

/// v147: o pedaço que mudou numa tela de mesma árvore e mesma posição (`a` = agora, `b` = antes). Só o elemento com o
/// mouse em cima (antes e agora), o com foco, as entradas cujo texto mudou e as listas que mexeram. None no `Err`:
/// não deu para dizer (redesenha a tela toda).
fn pedaco_local(sc: &Screen, a: &Desenho, b: &Desenho, cw: u32, ch: u32) -> Result<Option<(u32, u32, u32, u32)>, ()> {
    let mut d = None;
    let mut add = |p: Option<&Vec<usize>>| -> Result<(), ()> {
        if let Some(p) = p {
            d = crate::tela::union(d, Some(path_px(sc, p, cw, ch).ok_or(())?));
        }
        Ok(())
    };
    if a.hover != b.hover {
        add(a.hover.as_ref())?;
        add(b.hover.as_ref())?;
    }
    if a.focus != b.focus {
        add(a.focus.as_ref())?;
        add(b.focus.as_ref())?;
    }
    // v158b: rolagem que andou: só a caixa dela (o conteúdo fica recortado nela)
    if a.rolagens != b.rolagens {
        let de = |l: &[(Vec<usize>, i32)], p: &Vec<usize>| l.iter().find(|q| q.0 == *p).map(|q| q.1);
        for (p, _) in a.rolagens.iter().chain(&b.rolagens) {
            if de(&a.rolagens, p) != de(&b.rolagens, p) {
                add(Some(p))?;
            }
        }
    }
    if a.lists != b.lists {
        let de = |l: &[(Vec<usize>, (Option<usize>, usize))], p: &Vec<usize>| l.iter().find(|q| q.0 == *p).map(|q| q.1);
        for (p, _) in a.lists.iter().chain(&b.lists) {
            if de(&a.lists, p) != de(&b.lists, p) {
                add(Some(p))?;
            }
        }
    }
    if a.values != b.values {
        let mudou = |id: &str| a.values.iter().find(|v| v.0 == id) != b.values.iter().find(|v| v.0 == id);
        let mut achou = false;
        let mut ids: Vec<&str> = a.values.iter().chain(&b.values).map(|v| v.0.as_str()).filter(|id| mudou(id)).collect();
        ids.dedup();
        for p in &sc.placed {
            if p.kind == Kind::Input && node_at(&sc.root, &p.path).is_some_and(|n| ids.contains(&n.id.as_str())) {
                add(Some(&p.path))?;
                achou = true;
            }
        }
        if !achou && !ids.is_empty() {
            return Err(());
        }
    }
    Ok(d)
}

impl Screens {
    pub fn set(&mut self, res: &str, name: &str, v: &Value) -> Result<(), String> {
        self.dirty = true;
        let key = (res.to_string(), name.to_string());
        let t = self.tempo_ms;
        if let Some((_, s)) = self.list.iter_mut().find(|(k, _)| *k == key) {
            s.update(v)?;
            // estava saindo e voltou: entra de novo
            if let (Some(_), Some((_, false))) = (s.anim, s.mov) {
                s.cache = None;
                s.mov = (t > 0).then_some((t, true));
            }
            return Ok(());
        }
        let mut sc = Screen::new(v)?;
        if sc.anim.is_some_and(|a| a.2) {
            // v156b: tela animada (HUD) entra animando e fica POR BAIXO das outras. Sem relógio (tempo 0: testes) = sem animação.
            sc.mov = (t > 0).then_some((t, true));
            self.list.insert(0, (key, sc));
        } else {
            self.list.push((key, sc));
        }
        Ok(())
    }

    pub fn remove(&mut self, res: &str, name: &str) {
        let t = self.tempo_ms;
        let mut saindo = false;
        if let Some((_, s)) = self.list.iter_mut().find(|((r, n), _)| r == res && n == name) {
            if s.anim.is_some() && t > 0 {
                // v156b: sai animando; some de vez quando a animação acaba (em `damage`)
                if !matches!(s.mov, Some((_, false))) {
                    s.mov = Some((t, false));
                    self.dirty = true;
                }
                saindo = true;
            }
        }
        if saindo {
            return;
        }
        let before = self.list.len();
        self.list.retain(|((r, n), _)| !(r == res && n == name));
        self.dirty |= before != self.list.len();
    }

    /// Testes: a árvore da tela `name` (Debug), para procurar textos; None = tela fechada.
    #[cfg(test)]
    pub fn arvore(&self, name: &str) -> Option<String> {
        self.list.iter().find(|((_, n), s)| n == name && !matches!(s.mov, Some((_, false)))).map(|(_, s)| format!("{:?}", s.root))
    }

    /// v156b: alguma tela animando (quem desenha mantém o laço rápido e redesenha).
    pub fn animando(&self) -> bool {
        self.list.iter().any(|(_, s)| s.mov.is_some() || s.rolagens.values().any(|v| (v.0 - v.1).abs() > 0.05)) || !self.animaram.is_empty()
    }

    /// v158b: anda as rolagens suaves até o alvo (exponencial, ROLAGEM_TAU_MS). Sem relógio (tempo 0: testes) vai direto.
    fn passo_rolagens(&mut self) {
        let t = self.tempo_ms;
        let dt = t.saturating_sub(self.tempo_rolagem) as f32;
        self.tempo_rolagem = t;
        let k = if t == 0 || dt > 1000.0 { 1.0 } else { 1.0 - (-dt / ROLAGEM_TAU_MS).exp() };
        for (_, sc) in &mut self.list {
            for v in sc.rolagens.values_mut() {
                v.1 += (v.0 - v.1) * k;
                if (v.0 - v.1).abs() < 0.5 {
                    v.1 = v.0;
                }
            }
        }
    }

    /// v158b: botão do mouse solto (fim do arrasto da barrinha).
    pub fn mouse_up(&mut self) {
        for (_, s) in &mut self.list {
            s.soltar_mouse();
        }
    }

    /// v156b: o retângulo (1080p) que uma tela animada pode ocupar em toda a animação (parada e deslocada).
    fn faixa_anim(sc: &mut Screen, vw: f32, f: &mut Fonts) -> Rect {
        let b = sc.bounds(vw, f);
        let dy = sc.anim.map_or(0.0, |a| a.1);
        let m = MAX_BRILHO;
        Rect { x: b.x - m, y: b.y.min(b.y + dy) - m, w: b.w + 2.0 * m, h: b.h + dy.abs() + 2.0 * m }
    }

    /// Tudo de um recurso (parou ou o cliente desconectou).
    pub fn remove_resource(&mut self, res: &str) {
        let before = self.list.len();
        self.list.retain(|((r, _), _)| r != res);
        self.dirty |= before != self.list.len();
    }

    pub fn clear(&mut self) {
        self.dirty |= !self.list.is_empty() || self.focused();
        self.list.clear();
        self.focus_keys = false;
        self.focus_mouse = false;
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn names(&self) -> Vec<(String, String)> {
        self.list.iter().map(|(k, _)| k.clone()).collect()
    }

    pub fn focused(&self) -> bool {
        self.focus_keys || self.focus_mouse
    }

    pub fn set_focus(&mut self, keys: bool, mouse: bool) {
        self.dirty |= keys != self.focus_keys || mouse != self.focus_mouse;
        self.focus_keys = keys;
        self.focus_mouse = mouse;
    }

    /// Tecla com foco: vai para a tela de cima. Devolve (recurso, ação).
    pub fn key(&mut self, k: UiKey) -> Option<(String, Action)> {
        if !self.focus_keys {
            return None;
        }
        self.dirty = true;
        // v156b: telas animadas (HUD, véu) são enfeite: o teclado vai para a última tela de verdade
        let ((res, _), s) = self.list.iter_mut().rev().find(|(_, s)| s.anim.is_none())?;
        s.key(k).map(|a| (res.clone(), a))
    }

    /// Cursor em pixels 1080p (já convertido pela escala da imagem).
    pub fn mouse_move(&mut self, x: f32, y: f32, vw: f32, f: &mut Fonts) {
        self.cursor = Some((x, y));
        if !self.focus_mouse {
            return;
        }
        // v158b: arrastando a barrinha de uma rolagem
        for (_, s) in self.list.iter_mut() {
            self.dirty |= s.arrastar(y);
        }
        let mut over = false;
        for (_, s) in self.list.iter_mut().rev().filter(|(_, s)| s.anim.is_none()) {
            if over {
                self.dirty |= s.hover.take().is_some();
                continue;
            }
            self.dirty |= s.mouse_move(x, y, vw, f);
            over = s.hover.is_some() || s.bounds(vw, f).contains(x, y);
        }
        self.dirty = true; // a seta mudou de lugar (só o pedacinho dela é redesenhado: damage())
    }

    pub fn click(&mut self, x: f32, y: f32, vw: f32, f: &mut Fonts) -> Option<(String, Action)> {
        if !self.focus_mouse {
            return None;
        }
        self.dirty = true;
        let n = self.list.len();
        for i in (0..n).rev() {
            if self.list[i].1.anim.is_some() {
                continue;
            }
            let inside = self.list[i].1.bounds(vw, f).contains(x, y);
            if !inside {
                continue;
            }
            // a tela clicada vem para cima (recebe o teclado)
            let item = self.list.remove(i);
            self.list.push(item);
            let ((res, _), s) = self.list.last_mut().unwrap();
            return s.click(x, y, vw, f).map(|a| (res.clone(), a));
        }
        None
    }

    /// v158b: as ações que as rolagens pediram (carregar mais), de todas as telas.
    pub fn tomar_pendentes(&mut self) -> Vec<(String, Action)> {
        let mut v = Vec::new();
        for ((res, _), s) in &mut self.list {
            for a in s.pendentes.drain(..) {
                v.push((res.clone(), a));
            }
        }
        v
    }

    pub fn wheel(&mut self, steps: i32, vw: f32, f: &mut Fonts) {
        let Some((x, y)) = self.cursor else { return };
        if !self.focus_mouse {
            return;
        }
        for (_, s) in self.list.iter_mut().rev().filter(|(_, s)| s.anim.is_none()) {
            if s.bounds(vw, f).contains(x, y) {
                self.dirty |= s.wheel(x, y, steps, vw, f);
                return;
            }
        }
    }

    /// A tela inteira mudou de tamanho: refaz as posições.
    pub fn invalidate(&mut self) {
        for (_, s) in &mut self.list {
            s.placed_vw = 0.0;
        }
        self.dirty = true;
    }

    /// Desenha todas as telas e o cursor (com o mouse no foco).
    pub fn draw(&mut self, cv: &mut Canvas, f: &mut Fonts) {
        self.dirty = false;
        let t = self.tempo_ms;
        for (_, s) in &mut self.list {
            match (s.anim, s.mov) {
                (Some(a), Some(mv)) => match anim_em(a, mv, t) {
                    Some((dy, alfa)) => s.draw_animado(cv, f, dy, alfa),
                    None if mv.1 => s.draw(cv, f),
                    None => {} // acabou de sair
                },
                _ => s.draw(cv, f),
            }
        }
        // v124c: a seta volta (o jogo esconde o cursor do Windows por cima da imagem); a de contorno escuro
        if self.focus_mouse {
            if let Some((x, y)) = self.cursor {
                let s = cv.h as f32 / 1080.0;
                cv.cursor(x * s, y * s, s.max(0.75));
            }
        }
    }

    /// v120c: o que mudou desde a última chamada (pixels de uma imagem `cw` x `ch`): telas novas, que saíram,
    /// que mexeram (conteúdo, digitação, lista, foco, mouse por cima) ou mudaram de ordem, e o cursor.
    /// None = nada mudou. Guarda o estado atual para a próxima comparação.
    pub fn damage(&mut self, cw: u32, ch: u32, f: &mut Fonts) -> Option<(u32, u32, u32, u32)> {
        if cw == 0 || ch == 0 {
            return None;
        }
        let s = ch as f32 / 1080.0;
        let vw = cw as f32 / s;
        // a seta (Canvas::cursor pinta de -2 a +15 em x e de -2 a +23 em y, em unidades de 1080p)
        let cursor = if self.focus_mouse {
            self.cursor.and_then(|(x, y)| px_rect(x * s - 2.0 * s, y * s - 2.0 * s, x * s + 15.0 * s, y * s + 23.0 * s, cw, ch))
        } else {
            None
        };
        let some = |r: (u32, u32, u32, u32)| (r.2 > 0 && r.3 > 0).then_some(r);
        let mut d: Option<(u32, u32, u32, u32)> = None;
        self.passo_rolagens();
        // v156b: telas animando (e as que acabaram de parar): a faixa toda, todo quadro
        let t = self.tempo_ms;
        let mut animando_agora = Vec::new();
        let mut acabou_de_sair = Vec::new();
        for (k, sc) in &mut self.list {
            let estava = self.animaram.contains(k);
            if let (Some(a), Some(mv)) = (sc.anim, sc.mov) {
                if anim_em(a, mv, t).is_none() {
                    sc.mov = None;
                    sc.cache = None;
                    if !mv.1 {
                        acabou_de_sair.push(k.clone());
                    }
                }
            }
            if sc.mov.is_some() || estava {
                let r = Self::faixa_anim(sc, vw, f);
                d = crate::tela::union(d, px_rect(r.x * s, r.y * s, (r.x + r.w) * s, (r.y + r.h) * s, cw, ch));
            }
            if sc.mov.is_some() {
                animando_agora.push(k.clone());
            }
        }
        self.list.retain(|(k, _)| !acabou_de_sair.contains(k));
        self.animaram = animando_agora;
        let mut now = Vec::with_capacity(self.list.len());
        for (k, sc) in &mut self.list {
            let b = sc.bounds(vw, f);
            let r = px_rect(b.x * s, b.y * s, (b.x + b.w) * s, (b.y + b.h) * s, cw, ch).unwrap_or((0, 0, 0, 0));
            now.push(Desenho::de(k, sc, r));
        }
        let mesma_ordem = now.len() == self.drawn.len() && now.iter().zip(&self.drawn).all(|(a, b)| a.key == b.key);
        if !mesma_ordem {
            // entrou, saiu ou trocou de ordem (por cima/por baixo): tudo que tinha e tem
            for x in self.drawn.iter().chain(now.iter()) {
                d = crate::tela::union(d, some(x.rect));
            }
        } else {
            for (i, (a, b)) in now.iter().zip(&self.drawn).enumerate() {
                if a == b {
                    continue;
                }
                let local = if a.rect == b.rect && a.base == b.base { pedaco_local(&self.list[i].1, a, b, cw, ch).ok() } else { None };
                d = match local {
                    Some(r) => crate::tela::union(d, r),
                    None => crate::tela::union(crate::tela::union(d, some(a.rect)), some(b.rect)),
                };
            }
        }
        if cursor != self.drawn_cursor {
            d = crate::tela::union(crate::tela::union(d, cursor), self.drawn_cursor);
        }
        self.drawn = now;
        self.drawn_cursor = cursor;
        d
    }

    /// v120c: o retângulo (pixels de uma imagem `cw` x `ch`) que as telas e o cursor ocupam agora; None = nada.
    /// Com folga de alguns pixels (borda suavizada). Serve para limpar e entregar só esse pedaço da camada.
    pub fn area(&mut self, cw: u32, ch: u32, f: &mut Fonts) -> Option<(u32, u32, u32, u32)> {
        if cw == 0 || ch == 0 {
            return None;
        }
        let s = ch as f32 / 1080.0;
        let vw = cw as f32 / s;
        let mut r: Option<(f32, f32, f32, f32)> = None;
        let mut add = |x0: f32, y0: f32, x1: f32, y1: f32| {
            r = Some(match r {
                None => (x0, y0, x1, y1),
                Some(a) => (a.0.min(x0), a.1.min(y0), a.2.max(x1), a.3.max(y1)),
            });
        };
        for (_, sc) in &mut self.list {
            let b = if sc.mov.is_some() { Self::faixa_anim(sc, vw, f) } else { sc.bounds(vw, f) };
            if b.w > 0.0 && b.h > 0.0 {
                add(b.x * s, b.y * s, (b.x + b.w) * s, (b.y + b.h) * s);
            }
        }
        if self.focus_mouse {
            if let Some((x, y)) = self.cursor {
                add(x * s - 2.0 * s, y * s - 2.0 * s, x * s + 15.0 * s, y * s + 23.0 * s);
            }
        }
        let (x0, y0, x1, y1) = r?;
        px_rect(x0, y0, x1, y1, cw, ch)
    }

    pub fn screen_mut(&mut self, res: &str, name: &str) -> Option<&mut Screen> {
        self.list.iter_mut().find(|((r, n), _)| r == res && n == name).map(|(_, s)| s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn menu() -> Value {
        json!({
            "tipo": "coluna", "posicao": "centro", "largura": 400, "padding": 20, "espaco": 10, "esc": "fechar",
            "1": {"tipo": "texto", "texto": "MENU", "tamanho": 30, "fonte": "titulo"},
            "2": {"tipo": "entrada", "id": "nome", "dica": "Nome", "acao": "enviar"},
            "3": {"tipo": "botao", "texto": "Enviar", "acao": "enviar", "dados": {"x": 1}},
            "4": {"tipo": "lista", "acao": "escolher", "linhas": 2, "itens": [
                {"texto": "A", "dados": "a"}, {"texto": "B", "dados": "b"}, {"texto": "C", "dados": "c"}]}
        })
    }

    #[test]
    fn colors() {
        assert_eq!(parse_color("#ff0000"), Some(Rgba(255, 0, 0, 1.0)));
        assert_eq!(parse_color("00ff0080").map(|c| c.1), Some(255));
        assert!((parse_color("#00000080").unwrap().3 - 0.502).abs() < 0.01);
        assert_eq!(parse_color("#fff"), None);
        assert_eq!(parse_color("#gg0000"), None);
    }

    #[test]
    fn parse_errors_are_readable() {
        assert!(parse(&json!({"tipo": "janela"})).unwrap_err().contains("janela"));
        assert!(parse(&json!({"posicao": "lua"})).unwrap_err().contains("lua"));
        assert!(parse(&json!({"fundo": "vermelho"})).unwrap_err().contains("vermelho"));
        assert!(parse(&json!([1, 2])).is_err());
        // profundidade
        let mut v = json!({"tipo": "texto"});
        for _ in 0..40 {
            v = json!({"tipo": "coluna", "1": v});
        }
        assert!(parse(&v).is_err());
    }

    #[test]
    fn children_in_order_and_hidden_skipped() {
        let (n, ..) = parse(&json!({"tipo": "linha", "2": {"tipo": "texto", "texto": "b"}, "1": {"tipo": "texto", "texto": "a"},
            "3": {"tipo": "texto", "texto": "c", "visivel": false}})).unwrap();
        let t: Vec<_> = n.children.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(t, ["a", "b"]);
        let (n, ..) = parse(&json!({"filhos": [{"tipo": "espaco"}]})).unwrap();
        assert_eq!(n.children.len(), 1);
    }

    #[test]
    fn column_layout_centered_and_stretched() {
        let mut f = Fonts::load();
        let (root, anchor, _) = parse(&menu()).unwrap();
        let p = layout(&root, anchor, 1920.0, &mut f);
        let r = p[0].rect;
        assert_eq!(r.w, 400.0);
        assert!((r.x - 760.0).abs() < 0.01, "centro x {}", r.x);
        assert!((r.y + r.h / 2.0 - 540.0).abs() < 0.01, "centro y");
        // filhos dentro, um embaixo do outro, entrada esticada
        let input = p.iter().find(|q| q.kind == Kind::Input).unwrap();
        assert_eq!(input.rect.w, 360.0);
        assert_eq!(input.rect.x, r.x + 20.0);
        let mut last = 0.0;
        for q in p.iter().skip(1) {
            assert!(q.rect.y >= last, "ordem");
            last = q.rect.y + q.rect.h;
            assert!(q.rect.x >= r.x && q.rect.x + q.rect.w <= r.x + r.w + 0.01);
        }
        assert!((last + 20.0 - (r.y + r.h)).abs() < 0.01, "padding de baixo");
        let list = p.iter().find(|q| q.kind == Kind::List).unwrap();
        assert_eq!(list.rect.h, 2.0 * ROW_H);
    }

    #[test]
    fn row_layout_and_anchors() {
        let mut f = Fonts::load();
        let v = json!({"tipo": "linha", "posicao": "baixo-direita", "x": -10, "y": -10, "espaco": 8,
            "1": {"tipo": "espaco", "largura": 50, "altura": 20}, "2": {"tipo": "espaco", "largura": 30, "altura": 40}});
        let (root, anchor, _) = parse(&v).unwrap();
        let p = layout(&root, anchor, 2560.0, &mut f);
        assert_eq!(p[0].rect, Rect { x: 2560.0 - 88.0 - 10.0, y: 1080.0 - 40.0 - 10.0, w: 88.0, h: 40.0 });
        assert_eq!(p[1].rect.x, p[0].rect.x);
        assert_eq!(p[2].rect.x, p[0].rect.x + 58.0);
        assert_eq!(p[1].rect.y, p[0].rect.y + 10.0, "centrado na altura da linha");
    }

    #[test]
    fn text_wraps_inside_fixed_width() {
        let mut f = Fonts::load();
        let v = json!({"tipo": "coluna", "largura": 200, "1": {"tipo": "texto", "texto": "palavra ".repeat(20)}});
        let (root, anchor, _) = parse(&v).unwrap();
        let p = layout(&root, anchor, 1920.0, &mut f);
        assert!(p[1].lines.len() > 3);
        assert_eq!(p[0].rect.h, p[1].lines.len() as f32 * line_h(20.0));
    }

    #[test]
    fn click_button_gives_action_with_values() {
        let mut f = Fonts::load();
        let mut s = Screen::new(&menu()).unwrap();
        let p = s.placed(1920.0, &mut f).to_vec();
        let input = p.iter().find(|q| q.kind == Kind::Input).unwrap().rect;
        assert_eq!(s.click(input.x + 5.0, input.y + 5.0, 1920.0, &mut f), None);
        for c in "Ian".chars() {
            s.key(UiKey::Char(c));
        }
        s.key(UiKey::Backspace);
        let b = p.iter().find(|q| q.kind == Kind::Button).unwrap().rect;
        let a = s.click(b.x + 1.0, b.y + 1.0, 1920.0, &mut f).unwrap();
        assert_eq!(a.action, "enviar");
        assert_eq!(a.data["valores"]["nome"], "Ia");
        assert_eq!(a.data["dados"]["x"], 1);
        // Enter na entrada também manda
        s.focus = Some(input_path(&s));
        assert_eq!(s.key(UiKey::Enter).unwrap().action, "enviar");
        // fora de tudo: nada
        assert_eq!(s.click(5.0, 5.0, 1920.0, &mut f), None);
    }

    fn input_path(s: &Screen) -> Vec<usize> {
        let mut out = None;
        walk(&s.root, &mut Vec::new(), &mut |n, p| {
            if n.kind == Kind::Input {
                out = Some(p.to_vec())
            }
        });
        out.unwrap()
    }

    #[test]
    fn list_keys_scroll_and_click() {
        let mut f = Fonts::load();
        let mut s = Screen::new(&menu()).unwrap();
        s.key(UiKey::Tab); // entrada
        s.key(UiKey::Tab); // lista
        s.key(UiKey::Down);
        s.key(UiKey::Down);
        s.key(UiKey::Down);
        let lp = s.focus.clone().unwrap();
        assert_eq!(s.lists[&lp], (Some(2), 1), "C escolhido e rolou");
        let a = s.key(UiKey::Enter).unwrap();
        assert_eq!((a.action.as_str(), &a.data["dados"], &a.data["indice"]), ("escolher", &json!("c"), &json!(3)));
        // clique na 1ª linha visível (B, porque rolou 1)
        let r = s.placed(1920.0, &mut f).iter().find(|q| q.kind == Kind::List).unwrap().rect;
        let a = s.click(r.x + 3.0, r.y + 3.0, 1920.0, &mut f).unwrap();
        assert_eq!(a.data["dados"], "b");
        assert!(s.wheel(r.x + 3.0, r.y + 3.0, 1, 1920.0, &mut f), "rola para cima");
        assert!(!s.wheel(r.x + 3.0, r.y + 3.0, 1, 1920.0, &mut f), "já no topo");
        assert_eq!(s.key(UiKey::Escape).unwrap().action, "fechar");
    }

    #[test]
    fn update_keeps_typed_text_unless_script_changes_it() {
        let mut s = Screen::new(&menu()).unwrap();
        s.key(UiKey::Char('x'));
        assert_eq!(s.values["nome"], "x");
        s.update(&menu()).unwrap();
        assert_eq!(s.values["nome"], "x", "mesma tela: mantém");
        let mut m = menu();
        m["2"]["valor"] = json!("novo");
        s.update(&m).unwrap();
        assert_eq!(s.values["nome"], "novo", "o script mandou outro valor");
    }

    #[test]
    fn screens_focus_order_and_removal() {
        let mut f = Fonts::load();
        let mut all = Screens::default();
        all.set("a", "menu", &menu()).unwrap();
        all.set("b", "hud", &json!({"tipo": "texto", "texto": "HUD", "posicao": "topo-esquerda"})).unwrap();
        assert!(all.key(UiKey::Escape).is_none(), "sem foco, nada");
        all.set_focus(true, true);
        // tecla vai para a de cima (b, sem esc)
        assert!(all.key(UiKey::Escape).is_none());
        // clicar no menu traz o menu para cima
        let p = all.screen_mut("a", "menu").unwrap().placed(1920.0, &mut f).to_vec();
        let b = p.iter().find(|q| q.kind == Kind::Button).unwrap().rect;
        let (res, act) = all.click(b.x + 2.0, b.y + 2.0, 1920.0, &mut f).unwrap();
        assert_eq!((res.as_str(), act.action.as_str()), ("a", "enviar"));
        assert_eq!(all.key(UiKey::Escape).unwrap().1.action, "fechar");
        all.remove_resource("a");
        assert_eq!(all.names(), vec![("b".to_string(), "hud".to_string())]);
        all.clear();
        assert!(all.is_empty() && !all.focused());
    }

    #[test]
    fn espaco_estica_e_cartoes() {
        let mut f = Fonts::load();
        // linha de 1000 com A, espaço que estica e B: B encosta na direita
        let v = json!({"tipo": "linha", "largura": 1000, "posicao": "topo-esquerda",
            "1": {"tipo": "texto", "texto": "A"}, "2": {"tipo": "espaco", "estica": true}, "3": {"tipo": "texto", "texto": "B"}});
        let mut sc = Screen::new(&v).unwrap();
        let p = sc.placed(1920.0, &mut f).to_vec();
        let b = p.iter().find(|q| q.path == vec![2]).unwrap().rect;
        assert!((b.x + b.w - 1000.0).abs() < 0.5, "{b:?}");
        // coluna de 1080 com espaço que estica: o último fica embaixo
        let v = json!({"tipo": "coluna", "altura": 1080, "posicao": "topo-esquerda",
            "1": {"tipo": "texto", "texto": "topo"}, "2": {"tipo": "espaco", "estica": true}, "3": {"tipo": "texto", "texto": "pe"}});
        let mut sc = Screen::new(&v).unwrap();
        let p = sc.placed(1920.0, &mut f).to_vec();
        let pe = p.iter().find(|q| q.path == vec![2]).unwrap().rect;
        assert!((pe.y + pe.h - 1080.0).abs() < 0.5, "{pe:?}");
        // cartões: setas andam entre eles, Enter confirma o escolhido; clique também
        let v = json!({"tipo": "coluna", "largura": 600,
            "1": {"tipo": "linha", "acao": "jogar", "dados": {"id": 1}, "padding": 10, "1": {"tipo": "texto", "texto": "Ian", "fonte": "display", "tamanho": 40}},
            "2": {"tipo": "linha", "acao": "jogar", "dados": {"id": 2}, "padding": 10, "1": {"tipo": "texto", "texto": "Lu"}},
            "3": {"tipo": "entrada", "id": "nome"}});
        let mut sc = Screen::new(&v).unwrap();
        assert!(sc.key(UiKey::Down).is_none(), "primeira seta só dá o foco ao primeiro cartão");
        sc.key(UiKey::Down);
        let a = sc.key(UiKey::Enter).unwrap();
        assert_eq!(a.data["dados"]["id"], 2);
        sc.key(UiKey::Tab);
        sc.key(UiKey::Char('x'));
        assert_eq!(sc.values["nome"], "x", "Tab chega na entrada depois dos cartões");
        let p = sc.placed(1920.0, &mut f).to_vec();
        let c1 = p.iter().find(|q| q.path == vec![0]).unwrap().rect;
        let a = sc.click(c1.x + 5.0, c1.y + 5.0, 1920.0, &mut f).unwrap();
        assert_eq!(a.data["dados"]["id"], 1);
    }

    #[test]
    fn area_cobre_tudo_que_e_desenhado() {
        // v120c: tudo que as telas (e o cursor) pintam fica dentro de area(); damage() diz só o que mudou e
        // redesenhar só esse pedaço (limpo e com recorte) dá a mesma imagem que redesenhar tudo
        let mut f = Fonts::load();
        let mut all = Screens::default();
        all.set("a", "hud", &json!({"tipo": "coluna", "posicao": "baixo-direita", "x": -28, "y": -28, "padding": 16, "fundo": "#080706c8",
            "1": {"tipo": "texto", "texto": "$ 1.500 carteira", "tamanho": 24}})).unwrap();
        all.set("a", "inv", &menu()).unwrap();
        all.set_focus(true, true);
        all.cursor = Some((300.0, 300.0));
        let (w, h) = (3440u32, 1440u32);
        let s = h as f32 / 1080.0;
        let mut cv = Canvas::new(w, h);
        all.draw(&mut cv, &mut f);
        let (ax, ay, aw, ah) = all.area(w, h, &mut f).unwrap();
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                if cv.px[i + 3] != 0 {
                    assert!(x >= ax && x < ax + aw && y >= ay && y < ay + ah, "pixel ({x},{y}) fora de area() {:?}", (ax, ay, aw, ah));
                }
            }
        }
        all.damage(w, h, &mut f);
        assert_eq!(all.damage(w, h, &mut f), None, "nada mudou");
        let parcial = |all: &mut Screens, cv: &mut Canvas, f: &mut Fonts| -> (u32, u32, u32, u32) {
            let r = all.damage(w, h, f).unwrap();
            cv.clear_rect(r);
            cv.set_clip(Some(r));
            all.draw(cv, f);
            cv.set_clip(None);
            r
        };
        // só o mouse mexeu: só o pedacinho da seta (antes e agora)
        all.cursor = Some((310.0, 306.0));
        let (_, _, dw, dh) = parcial(&mut all, &mut cv, &mut f);
        assert!(dw * dh < w * h / 50, "seta: {dw}x{dh}");
        // digitar no inventário: o HUD lá embaixo fica fora do pedaço
        all.key(UiKey::Char('x'));
        let (dx, dy, dw, dh) = parcial(&mut all, &mut cv, &mut f);
        let hud = all.list[0].1.bounds(w as f32 / s, &mut f);
        assert!(((hud.x * s) as u32) >= dx + dw || ((hud.y * s) as u32) >= dy + dh, "o HUD não entra no pedaço redesenhado");
        let mut cheio = Canvas::new(w, h);
        all.draw(&mut cheio, &mut f);
        assert!(cv.px == cheio.px, "redesenho por pedaços = desenho inteiro");
        let mut c2 = Canvas::new(8, 8);
        c2.px.fill(9);
        c2.clear_rect((2, 2, 3, 3));
        assert_eq!(c2.px[((3 * 8 + 3) * 4) as usize], 0);
        assert_eq!(c2.px[0], 9);
    }

    #[test]
    fn mouse_em_cima_redesenha_so_o_botao() {
        // v147: tela de fundo de tela cheia (como a loja de roupas): passar o mouse num botão redesenha só o botão
        // (antes: a tela inteira, 20 MB em 3440x1440); o resultado é igual ao desenho inteiro
        let mut f = Fonts::load();
        let mut all = Screens::default();
        let tela = json!({"tipo": "coluna", "posicao": "centro", "largura": 9000, "altura": 1080, "padding": 56, "fundo": "#060505d9",
            "1": {"tipo": "texto", "texto": "LOJA", "tamanho": 60, "fonte": "display"},
            "2": {"tipo": "botao", "texto": "VESTIR", "acao": "a", "largura": 150, "altura": 42},
            "3": {"tipo": "botao", "texto": "TIRAR", "acao": "b", "largura": 150, "altura": 42},
            "4": {"tipo": "entrada", "id": "busca", "dica": "Buscar", "largura": 220},
            "5": {"tipo": "lista", "linhas": 2, "itens": [{"texto": "A"}, {"texto": "B"}, {"texto": "C"}]}});
        all.set("r", "loja", &tela).unwrap();
        all.set_focus(true, true);
        let (w, h) = (3440u32, 1440u32);
        let s = h as f32 / 1080.0;
        let vw = w as f32 / s;
        let mut cv = Canvas::new(w, h);
        all.cursor = Some((5.0, 5.0));
        all.draw(&mut cv, &mut f);
        all.damage(w, h, &mut f);
        let placed = all.list[0].1.placed(vw, &mut f).to_vec();
        let centro = |path: Vec<usize>| {
            let r = placed.iter().find(|p| p.path == path).unwrap().rect;
            (r.x + r.w / 2.0, r.y + r.h / 2.0)
        };
        let parcial = |all: &mut Screens, cv: &mut Canvas, f: &mut Fonts| -> (u32, u32, u32, u32) {
            let r = all.damage(w, h, f).unwrap();
            cv.clear_rect(r);
            cv.set_clip(Some(r));
            all.draw(cv, f);
            cv.set_clip(None);
            r
        };
        let confere = |all: &mut Screens, cv: &Canvas, f: &mut Fonts, o_que: &str| {
            let mut cheio = Canvas::new(w, h);
            all.draw(&mut cheio, f);
            assert!(cv.px == cheio.px, "{o_que}: redesenho do pedaço = desenho inteiro");
        };
        let pequeno = |r: (u32, u32, u32, u32), o_que: &str| assert!(r.2 * r.3 < w * h / 40, "{o_que}: pedaço {r:?} grande demais");
        // mouse entra no VESTIR
        let (x, y) = centro(vec![1]);
        all.mouse_move(x, y, vw, &mut f);
        assert_eq!(all.list[0].1.hover, Some(vec![1]));
        let r = parcial(&mut all, &mut cv, &mut f);
        pequeno(r, "entrar no botão");
        confere(&mut all, &cv, &mut f, "entrar no botão");
        // passa para o TIRAR (os dois mudam)
        let (x, y) = centro(vec![2]);
        all.mouse_move(x, y, vw, &mut f);
        let r = parcial(&mut all, &mut cv, &mut f);
        pequeno(r, "trocar de botão");
        confere(&mut all, &cv, &mut f, "trocar de botão");
        // clica na entrada e digita: só a entrada
        let (x, y) = centro(vec![3]);
        all.mouse_move(x, y, vw, &mut f);
        all.click(x, y, vw, &mut f);
        parcial(&mut all, &mut cv, &mut f);
        all.key(UiKey::Char('j'));
        let r = parcial(&mut all, &mut cv, &mut f);
        pequeno(r, "digitar");
        confere(&mut all, &cv, &mut f, "digitar");
        // a tela trocou (SetUi novo): a tela inteira
        let mut t2 = tela.clone();
        t2["1"]["texto"] = json!("LOJA 2");
        all.set("r", "loja", &t2).unwrap();
        let r = parcial(&mut all, &mut cv, &mut f);
        assert!(r.2 * r.3 > w * h / 2, "SetUi novo: tudo ({r:?})");
        confere(&mut all, &cv, &mut f, "SetUi novo");
    }

    #[test]
    fn camada_poe_os_filhos_pela_posicao() {
        // v156: filhos de camada um por cima do outro, cada um na sua posição dentro da caixa
        let mut f = Fonts::load();
        let v = json!({"tipo": "camada", "posicao": "topo-esquerda", "largura": 400, "altura": 300,
            "1": {"tipo": "espaco", "largura": 50, "altura": 20},
            "2": {"tipo": "espaco", "largura": 50, "altura": 20, "posicao": "baixo-direita", "x": -10},
            "3": {"tipo": "texto", "texto": "61", "posicao": "topo", "y": 100}});
        let mut sc = Screen::new(&v).unwrap();
        let p = sc.placed(1920.0, &mut f).to_vec();
        assert_eq!(p[0].rect, Rect { x: 0.0, y: 0.0, w: 400.0, h: 300.0 });
        assert_eq!(p[1].rect, Rect { x: 0.0, y: 0.0, w: 50.0, h: 20.0 });
        assert_eq!(p[2].rect, Rect { x: 340.0, y: 280.0, w: 50.0, h: 20.0 });
        assert!((p[3].rect.x + p[3].rect.w / 2.0 - 200.0).abs() < 0.6 && p[3].rect.y == 100.0, "{:?}", p[3].rect);
        // camada sem tamanho: cobre os filhos (com o deslocamento)
        let (n, ..) = parse(&json!({"tipo": "camada", "1": {"tipo": "espaco", "largura": 30, "altura": 10, "x": 5, "y": 7}})).unwrap();
        assert_eq!(measure(&n, 1920.0, false, &mut f), (35.0, 17.0));
        // erros claros
        assert!(parse(&json!({"tipo": "icone", "icone": "dragao"})).unwrap_err().contains("dragao"));
        assert!(parse(&json!({"tipo": "imagem", "imagem": "foto"})).unwrap_err().contains("foto"));
        // v157: foto de rosto do cache (id do catálogo); id com caminho é recusado
        assert!(parse(&json!({"tipo": "imagem", "imagem": "rosto:a_m_x_aa_swampfolk_casual_mixed_low_00", "largura": 96})).is_ok());
        assert!(parse(&json!({"tipo": "imagem", "imagem": "rosto:../x"})).is_err());
        assert!(parse(&json!({"tipo": "camada", "1": {"tipo": "espaco", "posicao": "lua"}})).is_err());
    }

    #[test]
    fn espacamento_contorno_rotulo_e_borda() {
        let mut f = Fonts::load();
        let w = |v: Value, f: &mut Fonts| {
            let (n, ..) = parse(&v).unwrap();
            measure(&n, 1920.0, false, f)
        };
        let normal = w(json!({"tipo": "texto", "texto": "CONFIRMAR"}), &mut f).0;
        let esp = w(json!({"tipo": "texto", "texto": "CONFIRMAR", "espacamento": 10}), &mut f).0;
        assert!((esp - normal - 80.0).abs() < 0.6, "8 espaços entre 9 letras: {normal} -> {esp}");
        // texto com espaçamento/contorno não quebra linha (palavra gigante numa tela estreita)
        let (n, ..) = parse(&json!({"tipo": "texto", "texto": "PERSONAGEM", "tamanho": 250, "contorno": 2})).unwrap();
        assert_eq!(layout(&n, Anchor { ax: 0.0, ay: 0.0, dx: 0.0, dy: 0.0 }, 900.0, &mut f)[0].lines.len(), 1);
        // contorno pinta bem menos que a letra cheia, e a borda do cartão só a beirada
        let tinta = |v: Value, f: &mut Fonts| {
            let mut all = Screens::default();
            all.set("a", "t", &v).unwrap();
            let mut cv = Canvas::new(1920, 1080);
            all.draw(&mut cv, f);
            cv.px.chunks(4).map(|p| u64::from(p[3])).sum::<u64>()
        };
        let cheia = tinta(json!({"tipo": "texto", "texto": "PERSONAGEM", "tamanho": 200, "posicao": "topo-esquerda"}), &mut f);
        let contorno = tinta(json!({"tipo": "texto", "texto": "PERSONAGEM", "tamanho": 200, "contorno": 2, "posicao": "topo-esquerda"}), &mut f);
        assert!(contorno > 0 && contorno < cheia / 2, "{contorno} vs {cheia}");
        let caixa = tinta(json!({"tipo": "espaco", "largura": 400, "altura": 78, "fundo": "#ffffff"}), &mut f);
        let borda = tinta(json!({"tipo": "espaco", "largura": 400, "altura": 78, "borda": "#ffffff"}), &mut f);
        assert!(borda > 0 && borda < caixa / 20, "{borda} vs {caixa}");
        // entrada com rótulo: cartão de campo de 78
        assert_eq!(w(json!({"tipo": "entrada", "id": "n", "rotulo": "NOME"}), &mut f).1, INPUT_ROTULO_H);
        assert_eq!(w(json!({"tipo": "entrada", "id": "n"}), &mut f).1, INPUT_H);
    }

    #[test]
    fn foco_do_cartao_fica_depois_de_redesenhar_e_brilho_no_pedaco() {
        // v156: a tela de personagem redesenha a cada escolha; o cartão com foco continua com foco
        let mut f = Fonts::load();
        let tela = |sel: i64| json!({"tipo": "coluna", "largura": 500,
            "1": {"tipo": "coluna", "acao": "sel", "dados": {"id": 1}, "altura": 78, "borda": if sel == 1 {"#e2b95f"} else {"#ffffff38"}, "borda_foco": "#e2b95f"},
            "2": {"tipo": "coluna", "acao": "sel", "dados": {"id": 2}, "altura": 78, "borda": if sel == 2 {"#e2b95f"} else {"#ffffff38"}, "borda_foco": "#e2b95f"}});
        let mut sc = Screen::new(&tela(1)).unwrap();
        sc.key(UiKey::Down);
        sc.key(UiKey::Down);
        assert_eq!(sc.focus, Some(vec![1]));
        sc.update(&tela(2)).unwrap();
        assert_eq!(sc.focus, Some(vec![1]), "o foco do cartão ficou");
        assert_eq!(sc.key(UiKey::Enter).unwrap().data["dados"]["id"], 2);
        // barra com brilho (HUD): o redesenho por pedaços continua igual ao inteiro (o brilho cabe na folga)
        let mut all = Screens::default();
        let hud = |frac: f64| json!({"tipo": "linha", "posicao": "baixo-direita", "x": -30, "y": -50, "espaco": 6,
            "1": {"tipo": "linha", "largura": 44, "altura": 7, "raio": 3.5, "fundo": "#ffffff2b",
                "1": {"tipo": "espaco", "largura": 44.0 * frac, "altura": 7, "raio": 3.5, "fundo": "#ff2a43", "brilho": 16}},
            "2": {"tipo": "icone", "icone": "coracao", "largura": 17, "brilho": 5}});
        all.set("r", "hud", &hud(1.0)).unwrap();
        let (w, h) = (1920u32, 1080u32);
        let mut cv = Canvas::new(w, h);
        all.draw(&mut cv, &mut f);
        let (ax, ay, aw, ah) = all.area(w, h, &mut f).unwrap();
        for y in 0..h {
            for x in 0..w {
                if cv.px[((y * w + x) * 4 + 3) as usize] != 0 {
                    assert!(x >= ax && x < ax + aw && y >= ay && y < ay + ah, "brilho fora de area() em {x},{y}");
                }
            }
        }
        all.damage(w, h, &mut f);
        all.set("r", "hud", &hud(0.4)).unwrap();
        let r = all.damage(w, h, &mut f).unwrap();
        cv.clear_rect(r);
        cv.set_clip(Some(r));
        all.draw(&mut cv, &mut f);
        cv.set_clip(None);
        let mut cheio = Canvas::new(w, h);
        all.draw(&mut cheio, &mut f);
        assert!(cv.px == cheio.px, "pedaço = inteiro");
    }

    #[test]
    fn diagonal_arco_e_logo_desenham() {
        let mut f = Fonts::load();
        let mut all = Screens::default();
        all.set("r", "t", &json!({"tipo": "camada", "posicao": "topo-esquerda", "largura": 600, "altura": 400,
            "1": {"tipo": "diagonal", "largura": 100, "altura": 400, "cor": "#e2b95f"},
            "2": {"tipo": "arco", "largura": 260, "altura": 230, "valor": 61, "x": 120},
            "3": {"tipo": "imagem", "imagem": "logo", "largura": 200, "x": 390}})).unwrap();
        let mut cv = Canvas::new(1920, 1080);
        all.draw(&mut cv, &mut f);
        let a = |x: usize, y: usize| cv.px[(y * 1920 + x) * 4 + 3];
        assert!(a(1, 398) > 0 && a(98, 2) > 0 && a(98, 398) == 0, "diagonal de baixo-esquerda a cima-direita");
        assert!((0..1080).any(|y| (120..380).any(|x| a(x, y) > 0)), "arco");
        assert!((0..100).any(|y| (390..590).any(|x| a(x, y) == 255)), "logo");
    }

    #[test]
    fn tela_animada_entra_sai_e_redesenha_so_o_pedaco() {
        // v156b: o velocímetro ('subir') entra subindo e aparecendo, sai descendo e sumindo; cada quadro da animação
        // redesenha só a faixa dele e o resultado é igual ao desenho inteiro; parado, nada é redesenhado
        let mut f = Fonts::load();
        let mut all = Screens::default();
        let (w, h) = (1920u32, 1080u32);
        all.tempo_ms = 1000;
        all.set("r", "menu", &menu()).unwrap();
        all.set_focus(true, false);
        let velo = json!({"tipo": "camada", "posicao": "baixo-direita", "x": -33, "y": -99, "largura": 270, "altura": 236,
            "anima": "subir", "anima_ms": 300, "anima_y": 40,
            "1": {"tipo": "arco", "largura": 270, "altura": 236, "valor": 61},
            "2": {"tipo": "texto", "texto": "61", "tamanho": 50, "fonte": "display", "posicao": "topo", "y": 98}});
        all.set("r", "velo", &velo).unwrap();
        assert_eq!(all.names()[0].1, "velo", "tela animada fica por baixo");
        assert_eq!(all.key(UiKey::Escape).unwrap().1.action, "fechar", "o teclado continua no menu");
        assert!(all.animando());
        let mut cv = Canvas::new(w, h);
        all.draw(&mut cv, &mut f);
        all.damage(w, h, &mut f);
        let soma = |cv: &Canvas| cv.px.chunks(4).map(|p| u64::from(p[3])).sum::<u64>();
        let quadro = |all: &mut Screens, cv: &mut Canvas, f: &mut Fonts, t: u64| -> Option<(u32, u32, u32, u32)> {
            all.tempo_ms = t;
            let r = all.damage(w, h, f);
            if let Some(r) = r {
                cv.clear_rect(r);
                cv.set_clip(Some(r));
                all.draw(cv, f);
                cv.set_clip(None);
            }
            let mut cheio = Canvas::new(w, h);
            all.draw(&mut cheio, f);
            assert!(cv.px == cheio.px, "t={t}: pedaço = inteiro");
            r
        };
        let r = quadro(&mut all, &mut cv, &mut f, 1100).unwrap();
        assert!(r.2 * r.3 < w * h / 8, "só a faixa do velocímetro: {r:?}");
        let meio = soma(&cv);
        quadro(&mut all, &mut cv, &mut f, 1300);
        assert!(!all.animando() || all.animaram.len() == 1);
        quadro(&mut all, &mut cv, &mut f, 1310);
        assert!(!all.animando(), "parou");
        assert!(soma(&cv) > meio, "no meio estava mais transparente");
        assert_eq!(quadro(&mut all, &mut cv, &mut f, 1400), None, "parado: nada a redesenhar");
        // sai animando e depois some
        all.remove("r", "velo");
        assert!(all.names().iter().any(|n| n.1 == "velo") && all.animando());
        quadro(&mut all, &mut cv, &mut f, 1500);
        quadro(&mut all, &mut cv, &mut f, 1720);
        quadro(&mut all, &mut cv, &mut f, 1730);
        assert!(!all.names().iter().any(|n| n.1 == "velo"), "saiu");
        // relógio parado (0): sem animação nenhuma
        let mut b = Screens::default();
        b.set("r", "velo", &velo).unwrap();
        assert!(!b.animando());
        b.remove("r", "velo");
        assert!(b.is_empty());
        // 'sumir': aparece na hora, só a saída anima
        let mut c = Screens::default();
        c.tempo_ms = 5;
        c.set("r", "veu", &json!({"tipo": "espaco", "largura": 100, "altura": 100, "fundo": "#000000", "anima": "sumir", "anima_ms": 800})).unwrap();
        assert!(!c.animando());
        c.remove("r", "veu");
        assert!(c.animando());
        assert_eq!(anim_em((800, 0.0, false), (5, false), 405), Some((0.0, 0.875)));
    }

    #[test]
    fn rolagem_roda_recorta_clica_e_redesenha_so_a_caixa() {
        // v158b: 'rolagem' de 300 de altura com 10 cartões de 78 (+ 8 de espaço): rola com a roda, recorta o conteúdo,
        // o clique acha o cartão certo depois de rolar, a barrinha arrasta, as setas mostram o cartão com foco
        let mut f = Fonts::load();
        let mut filhos = serde_json::Map::new();
        for i in 1..=10 {
            filhos.insert(i.to_string(), json!({"tipo": "coluna", "acao": "sel", "dados": {"i": i}, "altura": 78, "fundo": "#ffffff20",
                "1": {"tipo": "texto", "texto": format!("ITEM {i}")}}));
        }
        let mut raiz = json!({"tipo": "rolagem", "posicao": "topo-esquerda", "x": 100, "y": 100, "largura": 400, "altura": 300, "espaco": 8});
        raiz.as_object_mut().unwrap().extend(filhos);
        let mut all = Screens::default();
        all.set("r", "lista", &raiz).unwrap();
        all.set_focus(true, true);
        let vw = 1920.0;
        let sc = &mut all.list[0].1;
        sc.placed(vw, &mut f);
        let max = sc.max_rolagem(&[]);
        assert!((max - (10.0 * 78.0 + 9.0 * 8.0 - 300.0)).abs() < 0.5, "conteúdo 852 - caixa 300: {max}");
        // antes de rolar: o 1º embaixo do mouse; o 5º (y 100+4*86=444) fica fora da caixa (100..400): não se clica
        assert_eq!(sc.click(150.0, 120.0, vw, &mut f).unwrap().data["dados"]["i"], 1);
        assert!(sc.click(150.0, 450.0, vw, &mut f).is_none(), "fora da caixa");
        // roda 2 passos para baixo (passo = 96): alvo 192; sem relógio vai direto
        assert!(sc.wheel(150.0, 200.0, -2, vw, &mut f));
        all.damage(1920, 1080, &mut f);
        let sc = &mut all.list[0].1;
        assert_eq!(sc.rolagens[&vec![]].1, 2.0 * ROLAGEM_PASSO);
        // y 120 na tela = 20 na caixa + 192 rolados = 212 no conteúdo -> 212/86 = 2,5 -> o 3º cartão
        assert_eq!(sc.click(150.0, 120.0, vw, &mut f).unwrap().data["dados"]["i"], 3);
        // não passa do fim
        sc.wheel(150.0, 200.0, -50, vw, &mut f);
        all.damage(1920, 1080, &mut f);
        let sc = &mut all.list[0].1;
        assert!((sc.rolagens[&vec![]].1 - max).abs() < 0.01);
        assert_eq!(sc.click(150.0, 390.0, vw, &mut f).unwrap().data["dados"]["i"], 10, "o último aparece no fim");
        // arrastar a barrinha para o topo
        let (ty, _, py, _) = sc.polegar(&[]).unwrap();
        assert!(sc.click(497.0, py + 2.0, vw, &mut f).is_none(), "clique na barrinha não é clique em cartão");
        sc.arrastar(ty);
        all.mouse_up();
        all.damage(1920, 1080, &mut f);
        assert!(all.list[0].1.rolagens[&vec![]].1 < 1.0, "arrastou para o topo");
        // setas: o foco vai descendo e a rolagem acompanha
        all.list[0].1.focus = None;
        for _ in 0..8 {
            all.key(UiKey::Down);
        }
        all.damage(1920, 1080, &mut f);
        let sc = &mut all.list[0].1;
        let foco = sc.focus.clone().unwrap();
        let el = sc.placed.iter().find(|q| q.path == foco).map(|q| sc.rect_na_tela(q)).unwrap();
        assert!(el.y >= 100.0 - 0.5 && el.y + el.h <= 400.5, "cartão com foco inteiro na caixa: {el:?}");
        // desenho: nada fora da caixa (recorte); redesenho de uma rolagem = só a caixa, igual ao desenho inteiro
        let (w, h) = (1920u32, 1080u32);
        let mut cv = Canvas::new(w, h);
        all.draw(&mut cv, &mut f);
        for y in 0..h {
            for x in 0..w {
                if cv.px[((y * w + x) * 4 + 3) as usize] != 0 {
                    assert!((99..=501).contains(&x) && (99..=401).contains(&y), "pintou fora da rolagem em {x},{y}");
                }
            }
        }
        all.damage(w, h, &mut f);
        let sc = &mut all.list[0].1;
        sc.wheel(150.0, 200.0, 1, vw, &mut f);
        all.tempo_ms = 0;
        let r = all.damage(w, h, &mut f).unwrap();
        assert!(r.2 <= 460 && r.3 <= 360, "só a caixa: {r:?}");
        cv.clear_rect(r);
        cv.set_clip(Some(r));
        all.draw(&mut cv, &mut f);
        cv.set_clip(None);
        let mut cheio = Canvas::new(w, h);
        all.draw(&mut cheio, &mut f);
        assert!(cv.px == cheio.px, "pedaço = inteiro");
        // rolagem suave: com relógio, anda aos poucos e para no alvo
        let mut b = Screens::default();
        b.set("r", "lista", &raiz).unwrap();
        b.tempo_ms = 1000;
        b.damage(w, h, &mut f);
        let sc = &mut b.list[0].1;
        sc.placed(vw, &mut f);
        sc.wheel(150.0, 200.0, -1, vw, &mut f);
        assert!(b.animando());
        b.tempo_ms = 1035;
        b.damage(w, h, &mut f);
        let meio = b.list[0].1.rolagens[&vec![]].1;
        assert!(meio > 10.0 && meio < ROLAGEM_PASSO - 10.0, "no meio do caminho: {meio}");
        b.tempo_ms = 2000;
        b.damage(w, h, &mut f);
        assert_eq!(b.list[0].1.rolagens[&vec![]].1, ROLAGEM_PASSO);
        assert!(!b.animando());
        // a mesma tela de novo (SetUi) não volta ao topo
        b.set("r", "lista", &raiz).unwrap();
        assert_eq!(b.list[0].1.rolagens[&vec![]].1, ROLAGEM_PASSO);        // `id` diferente (outra lista): volta ao topo
        let mut outra = raiz.clone();
        outra["id"] = json!("outra");
        b.set("r", "lista", &outra).unwrap();
        assert!(b.list[0].1.rolagens.get(&vec![]).is_none());
        // `acao`: perto do fim pede mais conteúdo, uma vez por tamanho
        let mut mais = raiz.clone();
        mais["acao"] = json!("mais");
        let mut c = Screens::default();
        c.set("r", "lista", &mais).unwrap();
        c.set_focus(true, true);
        c.cursor = Some((150.0, 200.0));
        c.list[0].1.placed(vw, &mut f);
        c.wheel(-1, vw, &mut f);
        assert!(c.tomar_pendentes().is_empty(), "longe do fim");
        c.wheel(-10, vw, &mut f);
        let p = c.tomar_pendentes();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].1.action, "mais");
        c.wheel(-10, vw, &mut f);
        assert!(c.tomar_pendentes().is_empty(), "uma vez por tamanho");
    }

    #[test]
    fn draws_inside_its_bounds() {
        let mut f = Fonts::load();
        let mut all = Screens::default();
        all.set("a", "menu", &menu()).unwrap();
        all.set_focus(true, false);
        let mut cv = Canvas::new(1920, 1080);
        all.draw(&mut cv, &mut f);
        let r = all.screen_mut("a", "menu").unwrap().bounds(1920.0, &mut f);
        let mut painted = 0;
        for y in 0..1080usize {
            for x in 0..1920usize {
                if cv.px[(y * 1920 + x) * 4 + 3] > 0 {
                    painted += 1;
                    assert!(r.contains(x as f32 + 0.5, y as f32 + 0.5) || (x as f32 >= r.x - 1.0 && x as f32 <= r.x + r.w + 1.0), "fora em {x},{y}");
                }
            }
        }
        assert!(painted > 5000, "{painted}");
        // 4K: escala 2
        let mut cv4 = Canvas::new(3840, 2160);
        all.invalidate();
        all.draw(&mut cv4, &mut f);
        assert!(cv4.px.chunks(4).filter(|p| p[3] > 0).count() > painted * 3);
    }
}
