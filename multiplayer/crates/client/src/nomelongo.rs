//! Nome de blip (ícone do mapa) de QUALQUER tamanho: `blip_nome_longo = 0|1` (padrão 0, desligado).
//! Estado 2026-12-16: layout medido NO ARQUIVO (exe SHA-256 e95020b2...8993, capstone). NADA rodou no jogo.
//!
//! Problema: o nome do blip é um hash de texto. O jogo acha o texto pela tabela de fontes de texto e devolve um
//! PONTEIRO para a string (UTF-8, NUL no fim). O `textohashtroca` antigo escrevia por cima do texto original e por isso
//! só aceitava texto que CABE no espaço do original. Aqui o texto original não é tocado: a entrada que o jogo lê é
//! apontada para um buffer NOSSO (alocado por nós, UTF-8, com NUL, nunca liberado); o original volta no `textohashvolta`.
//!
//! [MEDIDO NO ARQUIVO] (RVAs; `N textolayout` confere o mesmo em tempo de execução)
//! - Busca: `0x0375D280(ctx, hash, 1)` -> `0x037580D0` devolve um OBJETO (valor da entrada da tabela hash; `0x03758400` devolve
//!   o qword que `0x004FFE10` lê em `grupo + slot*16 + 0x18`), depois chama `[vtable+8](objeto, edx = idioma 0, r8 = saída)`,
//!   que grava o ponteiro do texto em `saída+0x18` (e `0x0375D280` devolve esse ponteiro). Quem consome (`0x00B85CF0`,
//!   `0x012B7D00`) usa o ponteiro como texto C (NUL).
//! - Classe SIMPLES (vtable RVA `0x06501A20`, objeto de 0x10 bytes `{vtable, texto*}`; ctor `0x05946C40`, destrutor
//!   `0x03756740` libera `[objeto+8]`): slot +8 = `0x03756770` faz `saída+0x18 = [objeto+8]`; devolve `[objeto+8] != 0`.
//!   => o ponteiro do texto fica em `objeto + 8`. NÃO há tamanho guardado: o consumidor lê até o NUL.
//! - Classe LOCAL (vtable RVA `0x06501A60`, objeto de 0x20 bytes; ctor `0x03756520`): `+0xC` u32 = número de entradas,
//!   `+0x10` = vetor de entradas de 0x20 bytes `{texto* @0, ..., bytes de idioma @8..0xA}`. Slot +8 = `0x037565C0`
//!   escolhe a entrada pelo idioma (`0x03756620`) e grava `[entrada]` em `saída+0x18`. => o ponteiro fica em `entrada+0`.
//! - Nenhuma das duas guarda o comprimento do texto.
//!
//! [ASSUMIDO / NÃO MEDIDO] Qual das duas classes (ou outra) o hash de um blip usa de verdade: é o que `N textolayout <hash>`
//! mede dentro do jogo. Se o consumidor da UI do mapa copia o nome para um buffer de tamanho fixo (não medido), um texto
//! grande poderia estourar esse buffer: por isso o limite abaixo e o `blip_nome_longo` desligado por padrão. Também NÃO
//! medido: o que o jogo faz se destruir o objeto enquanto o nosso ponteiro está nele (o destrutor da classe simples libera
//! `[objeto+8]`; um ponteiro nosso, da heap do Rust, não deve ir para o `free` do jogo). Por isso o `N reload` devolve o
//! ponteiro original (`restaurar`) e o texto novo só vale enquanto o 6M está carregado.
//!
//! Limite: [`LIMITE`] = 256 bytes UTF-8 (sem o NUL). Texto maior é CORTADO na última fronteira de caractere que cabe, e o
//! comando avisa o tamanho original e o cortado. Texto vazio ou com NUL dentro é recusado.
//! Segurança: só escreve se (1) os bytes do exe conferem, (2) a vtable do objeto é uma das duas medidas E o slot +8 dela é a
//! função medida, (3) o ponteiro devolvido pelo jogo está exatamente no campo esperado do objeto (e só lá), (4) tudo sob a
//! trava de texto do jogo. Depois de escrever, relê pelo MESMO caminho do jogo (`0x0375D280`) e desfaz se não voltar o texto.

use crate::mem::Mem;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

/// Maior texto aceito, em bytes UTF-8 (sem o NUL).
pub const LIMITE: usize = 256;
/// Maior linha de `textohashtroca` aceita pelo parser (texto acima de [`LIMITE`] chega e é cortado com aviso).
pub const LIMITE_COMANDO: usize = 1024;
/// Bloco fixo e alinhado por troca: LIMITE + NUL + folga de zeros (consumidor com strlen vetorizado lê um pouco além).
pub const TAM_BLOCO: usize = 288;
/// Trocas diferentes ao mesmo tempo (cada bloco fica vazado de propósito, ver `Estado`).
pub const MAX_BLOCOS: usize = 64;
/// Entradas que a classe LOCAL pode ter para aceitarmos o objeto (sanidade).
pub const MAX_ENTRADAS: u32 = 32;
/// Bytes lidos do objeto para o despejo e para a escolha do campo.
pub const OBJ_BYTES: usize = 0x80;

pub const VT_SIMPLES: u64 = 0x0650_1A20;
pub const VT_LOCAL: u64 = 0x0650_1A60;
pub const SLOT_SIMPLES: u64 = 0x0375_6770;
pub const SLOT_LOCAL: u64 = 0x0375_65C0;

/// Trechos do exe conferidos na imagem viva antes de qualquer chamada ou escrita: (rva, bytes em hex).
pub const CODIGO: [(u64, &str); 5] = [
    // DOES_TEXT_LABEL_EXIST: mostra a trava (0x0AB444B8, 0x4B40 / 0x04D9DAB0) e a chamada de 0x0375D280.
    (0x01CD_5270, "5657534883ec30488d3d3af2e60889ce4889f9e8b8f832fe48b800000000ffffffff488d4c242889f241b001488901e8dc7fa8014885c04889f90f95c3e8fe870c0389d84883c4305b5f5ec3"),
    // 0x0375D280: chama 0x037580D0 e depois [vtable+8](objeto, 0, saída); devolve saída+0x18.
    (0x0375_D280, "5657534883ec404531c931f6e83faeffff4885c07429488d5c24204889c74889d9e87a234efd488b074889f931d24989d831f6ff500884c07405488b7424384889f04883c4405b5f5ec3"),
    // 0x037580D0 (só o começo): prólogo e leitura do contexto.
    (0x0375_80D0, "4157415641554154565755534883ec78c5f97f7424604c89ce4489c589d34889cf4d85c974084889f1e8b2b025fd"),
    // classe SIMPLES, slot +8.
    (SLOT_SIMPLES, "488b4108c5f857c049894018c4c17811006641c74010000048837908000f95c0c3"),
    // classe LOCAL, slot +8.
    (SLOT_LOCAL, "564883ec208b410c4c89c64189d0488b511089c1e8470000004885c07425488b0848894e180fb7481b66894e10c5f810400bc5f81106488338000f95c04883c4205ec3"),
];

fn hex(s: &str) -> Vec<u8> {
    let s: Vec<u8> = s.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    (0..s.len() / 2).map(|i| u8::from_str_radix(std::str::from_utf8(&s[i * 2..i * 2 + 2]).unwrap_or("zz"), 16).unwrap_or(0)).collect()
}

/// Confere os trechos acima na imagem viva. `Err` diz o primeiro que não bate.
pub fn conferir(mem: &dyn Mem, base: u64) -> Result<(), String> {
    for (rva, h) in CODIGO {
        let want = hex(h);
        match mem.bytes(base + rva, want.len()) {
            Some(got) if got == want => {}
            _ => return Err(format!("codigo em {rva:#010x} nao bate com o do arquivo")),
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- lógica pura

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Classe {
    Simples,
    Local,
    Desconhecida,
}

/// A classe pelo RVA da vtable do objeto (`vtable - base`).
pub fn classificar(vt_rva: u64) -> Classe {
    match vt_rva {
        VT_SIMPLES => Classe::Simples,
        VT_LOCAL => Classe::Local,
        _ => Classe::Desconhecida,
    }
}

/// RVA que o slot +8 da vtable deve ter, por classe.
pub fn slot_esperado(c: Classe) -> Option<u64> {
    match c {
        Classe::Simples => Some(SLOT_SIMPLES),
        Classe::Local => Some(SLOT_LOCAL),
        Classe::Desconhecida => None,
    }
}

pub fn plausivel(p: u64) -> bool {
    (0x1_0000..0x7FFF_FFFF_0000).contains(&p)
}

fn q(b: &[u8], off: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(off..off + 8)?.try_into().ok()?))
}

/// Onde está o campo que guarda o ponteiro do texto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Campo {
    /// `objeto + deslocamento`.
    Direto(u64),
    /// `vetor + indice * 0x20` (classe LOCAL).
    Entrada { vetor: u64, indice: usize },
}

impl Campo {
    pub fn endereco(&self, obj: u64) -> u64 {
        match *self {
            Campo::Direto(o) => obj + o,
            Campo::Entrada { vetor, indice } => vetor + indice as u64 * 0x20,
        }
    }
}

/// Todos os deslocamentos (múltiplos de 8, a partir de 8) do objeto cujo qword é exatamente o ponteiro devolvido.
/// Serve para o despejo e para as classes ainda desconhecidas.
pub fn candidatos(obj: &[u8], p: u64) -> Vec<usize> {
    if p == 0 {
        return vec![];
    }
    (1..obj.len() / 8).filter(|i| q(obj, i * 8) == Some(p)).map(|i| i * 8).collect()
}

/// Classe LOCAL: (endereço do vetor, número de entradas) lidos do objeto, só se plausíveis.
pub fn vetor_local(obj: &[u8]) -> Result<(u64, usize), String> {
    let n = u32::from_le_bytes(obj.get(0xC..0x10).ok_or("objeto curto")?.try_into().unwrap());
    let v = q(obj, 0x10).ok_or("objeto curto")?;
    if n == 0 || n > MAX_ENTRADAS {
        return Err(format!("classe LOCAL com {n} entradas (aceito 1..={MAX_ENTRADAS}): layout nao bate com o medido"));
    }
    if !plausivel(v) {
        return Err(format!("classe LOCAL com vetor {v:#x} implausivel"));
    }
    Ok((v, n as usize))
}

/// Escolhe o campo a trocar. `p` = ponteiro que o jogo devolveu pelo caminho normal (nunca 0).
/// `entradas` = bytes do vetor (só classe LOCAL; `n * 0x20`).
/// Só devolve `Ok` quando o ponteiro está EXATAMENTE onde o layout medido manda e em nenhum outro lugar do objeto.
pub fn escolher_campo(classe: Classe, obj: &[u8], p: u64, entradas: &[u8]) -> Result<Campo, String> {
    if p == 0 || !plausivel(p) {
        return Err(format!("ponteiro do texto {p:#x} implausivel"));
    }
    match classe {
        Classe::Simples => {
            let c = candidatos(obj, p);
            if c == [8] {
                Ok(Campo::Direto(8))
            } else {
                Err(format!("classe SIMPLES: o ponteiro devia estar so em +8; candidatos {c:x?}: layout nao bate com o medido"))
            }
        }
        Classe::Local => {
            let (vetor, n) = vetor_local(obj)?;
            if entradas.len() < n * 0x20 {
                return Err("vetor da classe LOCAL ilegivel".into());
            }
            let achados: Vec<usize> = (0..n).filter(|i| q(entradas, i * 0x20) == Some(p)).collect();
            if achados.len() != 1 {
                return Err(format!("classe LOCAL: ponteiro em {} entradas (devia ser 1): layout nao bate com o medido", achados.len()));
            }
            // o ponteiro também não pode aparecer no cabeçalho do objeto (seria outro dono).
            if !candidatos(obj, p).is_empty() {
                return Err("classe LOCAL: o mesmo ponteiro aparece no objeto: layout nao bate com o medido".into());
            }
            Ok(Campo::Entrada { vetor, indice: achados[0] })
        }
        Classe::Desconhecida => Err(format!("classe desconhecida; candidatos no objeto {:x?} (mande o log do N textolayout)", candidatos(obj, p))),
    }
}

/// Bloco nosso: alinhado a 16, zerado, com o texto UTF-8 + NUL no começo.
#[repr(C, align(16))]
pub struct Bloco(pub [u8; TAM_BLOCO]);

pub struct Montado {
    pub bloco: Box<Bloco>,
    /// Bytes do texto gravado (sem o NUL).
    pub n: usize,
    /// Bytes do texto pedido.
    pub pedido: usize,
    pub cortado: bool,
}

/// Monta o buffer. Vazio ou com NUL dentro é recusado; maior que [`LIMITE`] é cortado numa fronteira de caractere.
pub fn montar(texto: &str) -> Result<Montado, String> {
    if texto.is_empty() {
        return Err("texto vazio".into());
    }
    if texto.contains('\0') {
        return Err("texto com NUL dentro".into());
    }
    let mut n = texto.len().min(LIMITE);
    while !texto.is_char_boundary(n) {
        n -= 1;
    }
    if n == 0 {
        return Err("texto vazio depois do corte".into());
    }
    let mut b = Box::new(Bloco([0u8; TAM_BLOCO]));
    b.0[..n].copy_from_slice(&texto.as_bytes()[..n]);
    Ok(Montado { bloco: b, n, pedido: texto.len(), cortado: n < texto.len() })
}

/// Lê o texto C (até o NUL) em `p`, no máximo `max` bytes. `None` se não achar o NUL ou não der para ler.
pub fn ler_texto(mem: &dyn Mem, p: u64, max: usize) -> Option<Vec<u8>> {
    let mut v = Vec::new();
    while v.len() < max {
        let mut b = [0u8; 16];
        let a = p + v.len() as u64;
        if !mem.read(a, &mut b) {
            // fim da página legível: byte a byte
            let mut um = [0u8; 1];
            if !mem.read(a, &mut um) {
                return None;
            }
            if um[0] == 0 {
                return Some(v);
            }
            v.push(um[0]);
            continue;
        }
        if let Some(i) = b.iter().position(|c| *c == 0) {
            v.extend_from_slice(&b[..i]);
            return Some(v);
        }
        v.extend_from_slice(&b);
    }
    None
}

// ---------------------------------------------------------------- estado e troca

#[derive(Clone, Debug)]
pub struct Troca {
    pub hash: u32,
    pub campo: u64,
    pub original: u64,
    pub nosso: u64,
}

/// Trocas ativas. Cada bloco é vazado de propósito (`Box::leak`): o jogo devolve o ponteiro e o usa DEPOIS de soltar a
/// trava (`0x00B85CF0` solta e devolve), então não dá para saber quando ninguém mais o usa. São no máximo [`MAX_BLOCOS`]
/// blocos de 288 bytes por sessão do cliente.
pub struct Estado {
    pub trocas: Vec<Troca>,
    pub blocos: usize,
}

impl Estado {
    pub const fn novo() -> Self {
        Estado { trocas: Vec::new(), blocos: 0 }
    }
}

/// O que o código precisa do jogo. A versão do jogo está em `vivo` (Windows); os testes usam uma falsa.
pub trait Jogo {
    fn base(&self) -> u64;
    fn mem(&self) -> &dyn Mem;
    /// Entra na trava de texto (0x0AB444B8).
    fn entrar(&mut self);
    fn sair(&mut self);
    /// 0x037580D0(ctx, hash, 1): o objeto da tabela (0 = sem texto). SÓ sob a trava.
    fn objeto(&mut self, hash: u32) -> u64;
    /// 0x0375D280(ctx, hash, 1): o ponteiro do texto pelo caminho do jogo (0 = não existe). SÓ sob a trava.
    fn ponteiro(&mut self, hash: u32) -> u64;
    fn escrever_u64(&mut self, addr: u64, v: u64) -> bool;
}

fn sob_trava<J: Jogo, R>(j: &mut J, f: impl FnOnce(&mut J) -> R) -> R {
    j.entrar();
    let r = f(j);
    j.sair();
    r
}

/// O que `medir` achou (sob a trava).
pub struct Medida {
    pub obj: u64,
    pub bytes: Vec<u8>,
    pub vt: u64,
    pub vt_rva: u64,
    pub classe: Classe,
    /// RVA da função no slot +8 da vtable (None se ilegível).
    pub slot_rva: Option<u64>,
    pub p: u64,
    pub entradas: Vec<u8>,
    pub vetor: u64,
    pub campo: Result<Campo, String>,
}

fn medir<J: Jogo>(j: &mut J, hash: u32) -> Result<Medida, String> {
    let base = j.base();
    let obj = j.objeto(hash);
    let p = j.ponteiro(hash);
    if obj == 0 || p == 0 {
        return Err(format!("o jogo nao tem texto para o hash {hash:#010x}"));
    }
    if !plausivel(obj) {
        return Err(format!("objeto {obj:#x} implausivel"));
    }
    let bytes = j.mem().bytes(obj, OBJ_BYTES).ok_or("objeto ilegivel")?;
    let vt = q(&bytes, 0).unwrap_or(0);
    let vt_rva = vt.wrapping_sub(base);
    let classe = classificar(vt_rva);
    let slot_rva = j.mem().u64(vt + 8).map(|s| s.wrapping_sub(base));
    let (mut entradas, mut vetor) = (Vec::new(), 0);
    if classe == Classe::Local {
        if let Ok((v, n)) = vetor_local(&bytes) {
            vetor = v;
            entradas = j.mem().bytes(v, n * 0x20).unwrap_or_default();
        }
    }
    let campo = if classe != Classe::Desconhecida && slot_rva != slot_esperado(classe) {
        Err(format!("slot +8 da vtable {vt_rva:#x} e {slot_rva:x?}, esperado {:x?}: layout nao bate com o medido", slot_esperado(classe)))
    } else {
        escolher_campo(classe, &bytes, p, &entradas)
    };
    Ok(Medida { obj, bytes, vt, vt_rva, classe, slot_rva, p, entradas, vetor, campo })
}

#[derive(Debug)]
pub struct Resultado {
    pub antes: String,
    pub n: usize,
    pub pedido: usize,
    pub cortado: bool,
    pub campo: u64,
    pub original: u64,
    pub nosso: u64,
    pub classe: Classe,
}

fn texto_lossy(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// Troca o texto do `hash` por `texto` (cortado em [`LIMITE`]). Não toca no texto original, só no ponteiro.
pub fn trocar<J: Jogo>(j: &mut J, est: &mut Estado, hash: u32, texto: &str) -> Result<Resultado, String> {
    conferir(j.mem(), j.base())?;
    let m = montar(texto)?;
    let ja = est.trocas.iter().position(|t| t.hash == hash);
    if ja.is_none() && est.blocos >= MAX_BLOCOS {
        return Err(format!("{MAX_BLOCOS} trocas diferentes ja feitas nesta sessao; recarregue o jogo"));
    }
    let nosso = &*m.bloco as *const Bloco as u64;
    let r = sob_trava(j, |j| -> Result<(u64, u64, u64, Classe, String), String> {
        let med = medir(j, hash)?;
        let campo = med.campo.clone()?;
        let addr = campo.endereco(med.obj);
        let atual = med.p;
        // original = o que o jogo tinha; se já é nosso de uma troca anterior, o original dela.
        let original = match ja.map(|i| &est.trocas[i]) {
            Some(t) if t.campo == addr && t.nosso == atual => t.original,
            _ => atual,
        };
        let antes = ler_texto(j.mem(), atual, 4096).map(|b| texto_lossy(&b)).unwrap_or_else(|| "(ilegivel)".into());
        // o campo tem de valer agora o que o caminho do jogo devolveu
        if j.mem().u64(addr) != Some(atual) {
            return Err("o campo mudou entre a leitura e a escrita".into());
        }
        if !j.escrever_u64(addr, nosso) {
            return Err("escrita falhou (pagina so leitura?)".into());
        }
        // releitura pelo mesmo caminho do jogo
        let p2 = j.ponteiro(hash);
        let lido = (p2 == nosso).then(|| ler_texto(j.mem(), p2, TAM_BLOCO)).flatten();
        if lido.as_deref() != Some(&m.bloco.0[..m.n]) {
            let _ = j.escrever_u64(addr, original);
            return Err(format!("releitura pelo caminho do jogo nao bateu (ponteiro {p2:#x}, esperado {nosso:#x}): troca desfeita"));
        }
        Ok((addr, original, atual, med.classe, antes))
    });
    let (addr, original, _atual, classe, antes) = match r {
        Ok(v) => v,
        Err(e) => return Err(e), // o bloco `m` só é solto aqui; o jogo nunca ficou com o ponteiro
    };
    // o jogo agora aponta para o bloco: nunca mais liberar
    let n = m.n;
    let (pedido, cortado) = (m.pedido, m.cortado);
    Box::leak(m.bloco);
    match ja {
        Some(i) => est.trocas[i] = Troca { hash, campo: addr, original, nosso },
        None => {
            est.trocas.push(Troca { hash, campo: addr, original, nosso });
            est.blocos += 1;
        }
    }
    Ok(Resultado { antes, n, pedido, cortado, campo: addr, original, nosso, classe })
}

/// Devolve o ponteiro original do `hash`. `Ok(texto)` com o que o jogo devolve depois.
pub fn voltar<J: Jogo>(j: &mut J, est: &mut Estado, hash: u32) -> Result<String, String> {
    conferir(j.mem(), j.base())?;
    let i = est.trocas.iter().position(|t| t.hash == hash).ok_or("nada trocado por ponteiro para esse hash")?;
    let t = est.trocas[i].clone();
    let msg = sob_trava(j, |j| -> Result<String, String> {
        match j.mem().u64(t.campo) {
            Some(v) if v == t.nosso => {
                if !j.escrever_u64(t.campo, t.original) {
                    return Err("escrita falhou ao devolver o ponteiro".into());
                }
            }
            Some(v) if v == t.original => {}
            other => return Err(format!("o campo {:#x} vale {other:x?}, nem o nosso nem o original: nada escrito", t.campo)),
        }
        let p = j.ponteiro(hash);
        let txt = ler_texto(j.mem(), p, 4096).map(|b| texto_lossy(&b)).unwrap_or_else(|| "(ilegivel)".into());
        Ok(if p == t.original { format!("original de volta: {txt:?}") } else { format!("ATENCAO: o jogo devolve {p:#x}, esperado o original {:#x}", t.original) })
    });
    // se o campo mudou por fora, a troca deixa de valer de qualquer jeito
    if msg.is_ok() || j.mem().u64(t.campo) != Some(t.nosso) {
        est.trocas.remove(i);
    }
    msg
}

/// Devolve todas as trocas (no reload). Linhas de log.
pub fn restaurar_todas<J: Jogo>(j: &mut J, est: &mut Estado) -> Vec<String> {
    let hashes: Vec<u32> = est.trocas.iter().map(|t| t.hash).collect();
    hashes
        .into_iter()
        .map(|h| match voltar(j, est, h) {
            Ok(s) => format!("nomelongo: {h:#010x} {s}"),
            Err(e) => format!("nomelongo: {h:#010x} NAO devolvido: {e}"),
        })
        .collect()
}

fn hex_qwords(b: &[u8], marca: u64) -> String {
    let mut s = String::new();
    for (i, w) in b.chunks(8).enumerate() {
        let v = u64::from_le_bytes(w.try_into().unwrap_or([0; 8]));
        s.push_str(&format!("\n    +{:#04x}: {v:016x}{}", i * 8, if marca != 0 && v == marca { "   <== ponteiro do texto" } else { "" }));
    }
    s
}

/// `N textolayout <hash>`: só medir (lê o objeto e despeja). Sem escrita.
pub fn layout<J: Jogo>(j: &mut J, hash: u32) -> String {
    if let Err(e) = conferir(j.mem(), j.base()) {
        return format!("textolayout: PARADO, {e}");
    }
    let base = j.base();
    let med = match sob_trava(j, |j| medir(j, hash)) {
        Ok(m) => m,
        Err(e) => return format!("textolayout {hash:#010x}: {e}"),
    };
    let txt = ler_texto(j.mem(), med.p, 4096);
    let mut s = format!(
        "textolayout {hash:#010x}: objeto {:#x} vtable rva {:#x} classe {:?} slot+8 rva {:x?} (esperado {:x?}) ponteiro do texto {:#x} texto {} ({} bytes) limite {LIMITE}",
        med.obj,
        med.vt_rva,
        med.classe,
        med.slot_rva,
        slot_esperado(med.classe),
        med.p,
        txt.as_ref().map_or("(ilegivel)".to_string(), |b| format!("{:?}", texto_lossy(b))),
        txt.as_ref().map_or(0, |b| b.len())
    );
    s.push_str(&format!("\n  objeto (0x80 bytes), candidatos a ponteiro: {:x?}{}", candidatos(&med.bytes, med.p), hex_qwords(&med.bytes, med.p)));
    if med.classe == Classe::Local && !med.entradas.is_empty() {
        s.push_str(&format!("\n  vetor {:#x}, {} entradas:", med.vetor, med.entradas.len() / 0x20));
        for (i, e) in med.entradas.chunks(0x20).enumerate() {
            s.push_str(&format!("\n   entrada {i}:{}", hex_qwords(e, med.p)));
        }
    }
    match &med.campo {
        Ok(c) => s.push_str(&format!("\n  campo escolhido: {c:?} em {:#x} (a troca vale para este hash)", c.endereco(med.obj))),
        Err(e) => s.push_str(&format!("\n  RECUSADO: {e}")),
    }
    s.push_str(&format!("\n  (vtable rva medida: simples {VT_SIMPLES:#x}, local {VT_LOCAL:#x}; mande esta linha inteira)"));
    let _ = base;
    s
}

/// Texto de teste: mais comprido que o original (e que 80 bytes), dentro do limite.
pub fn texto_de_teste(original: usize) -> String {
    let n = (original + 24).clamp(80, LIMITE);
    let mut t = String::from("6M-TESTE-NOME-LONGO ");
    while t.len() < n {
        t.push_str("abcdefghij0123456789 ");
    }
    t.truncate(n);
    t
}

/// `N textolayout <hash> teste`: mede, troca por um texto de teste maior que o original, relê pelo caminho do jogo,
/// devolve e relê de novo. Tudo num comando, com o jogador parado.
pub fn teste<J: Jogo>(j: &mut J, est: &mut Estado, hash: u32) -> String {
    let mut s = layout(j, hash);
    let orig_len = sob_trava(j, |j| {
        let p = j.ponteiro(hash);
        ler_texto(j.mem(), p, 4096).map_or(0, |b| b.len())
    });
    let t = texto_de_teste(orig_len);
    match trocar(j, est, hash, &t) {
        Err(e) => s.push_str(&format!("\n  TESTE: troca RECUSADA: {e}")),
        Ok(r) => {
            s.push_str(&format!(
                "\n  TESTE: trocou {:?} ({} bytes) -> {} bytes{}; campo {:#x} {:#x} -> {:#x}; releitura pelo caminho do jogo: OK",
                r.antes,
                orig_len,
                r.n,
                if r.cortado { " (cortado)" } else { "" },
                r.campo,
                r.original,
                r.nosso
            ));
            match voltar(j, est, hash) {
                Ok(m) => s.push_str(&format!("\n  TESTE: {m}")),
                Err(e) => s.push_str(&format!("\n  TESTE: NAO voltou: {e}")),
            }
        }
    }
    s
}

// ---------------------------------------------------------------- ini e estado global

static LIGADO: AtomicBool = AtomicBool::new(false);
#[cfg_attr(not(windows), allow(dead_code))]
static BASE: AtomicU64 = AtomicU64::new(0);
#[cfg_attr(not(windows), allow(dead_code))]
static ESTADO: Mutex<Estado> = Mutex::new(Estado::novo());

/// `blip_nome_longo = 0|1` (chamado pelo parse do ini).
pub fn set(k: &str, v: &str) -> bool {
    match k {
        "blip_nome_longo" => {
            LIGADO.store(v.trim() == "1", Ordering::Release);
            true
        }
        _ => false,
    }
}

pub fn ligado() -> bool {
    LIGADO.load(Ordering::Acquire)
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn WriteProcessMemory(h: *mut c_void, addr: *mut c_void, buf: *const c_void, n: usize, written: *mut usize) -> i32;
    }

    pub struct JogoVivo {
        base: u64,
        mem: crate::win::SelfMem,
    }

    impl JogoVivo {
        pub fn novo(base: u64) -> Self {
            JogoVivo { base, mem: crate::win::SelfMem }
        }
    }

    const CTX: u64 = 0xFFFF_FFFF_0000_0000;

    impl Jogo for JogoVivo {
        fn base(&self) -> u64 {
            self.base
        }
        fn mem(&self) -> &dyn Mem {
            &self.mem
        }
        fn entrar(&mut self) {
            // SAFETY: mesma trava e mesma função que 0x01CD5270 usa (bytes conferidos em `conferir`).
            unsafe {
                let f: unsafe extern "system" fn(u64) = std::mem::transmute((self.base + 0x4B40) as usize);
                f(self.base + 0x0AB4_44B8);
            }
        }
        fn sair(&mut self) {
            // SAFETY: idem.
            unsafe {
                let f: unsafe extern "system" fn(u64) = std::mem::transmute((self.base + 0x04D9_DAB0) as usize);
                f(self.base + 0x0AB4_44B8);
            }
        }
        fn objeto(&mut self, hash: u32) -> u64 {
            // SAFETY: 0x037580D0 com os argumentos de 0x0375D280 (bytes conferidos); chamado sob a trava.
            unsafe {
                let f: unsafe extern "system" fn(*mut u64, u32, u8, u64) -> u64 = std::mem::transmute((self.base + 0x0375_80D0) as usize);
                let mut ctx = CTX;
                f(&mut ctx, hash, 1, 0)
            }
        }
        fn ponteiro(&mut self, hash: u32) -> u64 {
            // SAFETY: igual a 0x01CD5270 (bytes conferidos); chamado sob a trava.
            unsafe {
                let f: unsafe extern "system" fn(*mut u64, u32, u8) -> u64 = std::mem::transmute((self.base + 0x0375_D280) as usize);
                let mut ctx = CTX;
                f(&mut ctx, hash, 1)
            }
        }
        fn escrever_u64(&mut self, addr: u64, v: u64) -> bool {
            let mut w = 0usize;
            let b = v.to_le_bytes();
            // SAFETY: o kernel valida o destino; 8 bytes de uma origem válida.
            let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), addr as *mut c_void, b.as_ptr().cast(), 8, &mut w) };
            ok != 0 && w == 8
        }
    }

    pub fn trocar(base: u64, hash: u32, texto: &str) -> String {
        BASE.store(base, Ordering::Release);
        let Ok(mut est) = ESTADO.lock() else { return "textohashtroca: erro interno".into() };
        match super::trocar(&mut JogoVivo::novo(base), &mut est, hash, texto) {
            Ok(r) => format!(
                "textohashtroca {hash:#010x} (ponteiro, classe {:?}, campo {:#x}): {:?} -> {} bytes{}; ponteiro {:#x} -> {:#x}; releitura pelo caminho do jogo OK",
                r.classe,
                r.campo,
                r.antes,
                r.n,
                if r.cortado { format!(" (CORTADO de {} para {}, limite {LIMITE})", r.pedido, r.n) } else { String::new() },
                r.original,
                r.nosso
            ),
            Err(e) => format!("textohashtroca (ponteiro): RECUSADO: {e}"),
        }
    }

    /// Há troca por ponteiro ativa para o hash?
    pub fn ativo(hash: u32) -> bool {
        ESTADO.lock().map(|e| e.trocas.iter().any(|t| t.hash == hash)).unwrap_or(false)
    }

    pub fn voltar(base: u64, hash: u32) -> Result<String, String> {
        let Ok(mut est) = ESTADO.lock() else { return Err("erro interno".into()) };
        super::voltar(&mut JogoVivo::novo(base), &mut est, hash)
    }

    pub fn layout(base: u64, hash: u32, com_teste: bool) -> String {
        if !com_teste {
            return super::layout(&mut JogoVivo::novo(base), hash);
        }
        if !ligado() {
            return format!("{}\n  TESTE nao feito: blip_nome_longo = 0 no sixm.ini", super::layout(&mut JogoVivo::novo(base), hash));
        }
        BASE.store(base, Ordering::Release);
        let Ok(mut est) = ESTADO.lock() else { return "textolayout: erro interno".into() };
        super::teste(&mut JogoVivo::novo(base), &mut est, hash)
    }

    /// No reload: devolve todos os ponteiros ao original (os blocos ficam vazados, ver `Estado`).
    pub fn restaurar() -> Vec<String> {
        let base = BASE.load(Ordering::Acquire);
        if base == 0 {
            return vec![];
        }
        let Ok(mut est) = ESTADO.lock() else { return vec![] };
        if est.trocas.is_empty() {
            return vec![];
        }
        super::restaurar_todas(&mut JogoVivo::novo(base), &mut est)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::mem::Mem;
    use std::collections::HashMap;

    const BASE: u64 = 0x1_4000_0000;

    /// Jogo de mentira: memória em regiões, objetos de texto e as duas classes medidas, com o mesmo comportamento
    /// dos slots +8 (0x03756770 e 0x037565C0).
    struct Falso {
        regs: Vec<(u64, Vec<u8>)>,
        objs: HashMap<u32, u64>,
        escritas: usize,
        trava: i32,
        falhar_escrita: bool,
    }

    impl Mem for Falso {
        fn read(&self, addr: u64, out: &mut [u8]) -> bool {
            for (s, d) in &self.regs {
                if addr >= *s && addr + out.len() as u64 <= *s + d.len() as u64 {
                    let o = (addr - *s) as usize;
                    out.copy_from_slice(&d[o..o + out.len()]);
                    return true;
                }
            }
            // blocos nossos (heap do teste): memória real do próprio processo de teste
            if addr >= 0x4000_0000_0000 && addr < 0x7FFF_FFFF_0000 {
                // SAFETY: só endereços do bloco que `montar` alocou e `trocar` vazou (288 bytes, lidos de 16 em 16 a partir do começo).
                unsafe { std::ptr::copy_nonoverlapping(addr as *const u8, out.as_mut_ptr(), out.len()) };
                return true;
            }
            false
        }
    }

    impl Falso {
        fn novo() -> Self {
            let mut f = Falso { regs: vec![], objs: HashMap::new(), escritas: 0, trava: 0, falhar_escrita: false };
            for (rva, h) in CODIGO {
                f.regs.push((BASE + rva, hex(h)));
            }
            // vtables medidas: [0] qualquer, [1] = slot +8
            let mut v = |rva: u64, slot: u64| {
                let mut b = vec![0u8; 16];
                b[8..].copy_from_slice(&(BASE + slot).to_le_bytes());
                f.regs.push((BASE + rva, b));
            };
            v(VT_SIMPLES, SLOT_SIMPLES);
            v(VT_LOCAL, SLOT_LOCAL);
            f
        }
        fn texto(&mut self, addr: u64, t: &str) {
            let mut b = t.as_bytes().to_vec();
            b.extend_from_slice(&[0; 16]);
            self.regs.push((addr, b));
        }
        fn simples(&mut self, hash: u32, obj: u64, texto: u64) {
            let mut o = vec![0u8; 0x80];
            o[0..8].copy_from_slice(&(BASE + VT_SIMPLES).to_le_bytes());
            o[8..16].copy_from_slice(&texto.to_le_bytes());
            self.regs.push((obj, o));
            self.objs.insert(hash, obj);
        }
        /// Classe LOCAL com entradas `(texto, idioma0)`.
        fn local(&mut self, hash: u32, obj: u64, vetor: u64, entradas: &[(u64, u8)]) {
            let mut o = vec![0u8; 0x80];
            o[0..8].copy_from_slice(&(BASE + VT_LOCAL).to_le_bytes());
            o[0xC..0x10].copy_from_slice(&(entradas.len() as u32).to_le_bytes());
            o[0x10..0x18].copy_from_slice(&vetor.to_le_bytes());
            self.regs.push((obj, o));
            let mut v = vec![0u8; entradas.len() * 0x20];
            for (i, (p, lang)) in entradas.iter().enumerate() {
                v[i * 0x20..i * 0x20 + 8].copy_from_slice(&p.to_le_bytes());
                v[i * 0x20 + 8] = *lang;
            }
            self.regs.push((vetor, v));
            self.objs.insert(hash, obj);
        }
    }

    impl Jogo for Falso {
        fn base(&self) -> u64 {
            BASE
        }
        fn mem(&self) -> &dyn Mem {
            self
        }
        fn entrar(&mut self) {
            assert_eq!(self.trava, 0, "trava entrada duas vezes");
            self.trava += 1;
        }
        fn sair(&mut self) {
            assert_eq!(self.trava, 1, "trava solta sem entrar");
            self.trava -= 1;
        }
        fn objeto(&mut self, hash: u32) -> u64 {
            assert_eq!(self.trava, 1, "objeto() fora da trava");
            self.objs.get(&hash).copied().unwrap_or(0)
        }
        fn ponteiro(&mut self, hash: u32) -> u64 {
            assert_eq!(self.trava, 1, "ponteiro() fora da trava");
            let Some(&o) = self.objs.get(&hash) else { return 0 };
            let vt = self.u64(o).unwrap().wrapping_sub(BASE);
            match vt {
                VT_LOCAL => {
                    // 0x037565C0 / 0x03756620 com idioma 0: a entrada de idioma 0 se houver, senão a primeira
                    let n = self.u32(o + 0xC).unwrap() as u64;
                    let v = self.u64(o + 0x10).unwrap();
                    let i = (0..n).find(|i| self.u8(v + i * 0x20 + 8) == Some(0)).unwrap_or(0);
                    self.u64(v + i * 0x20).unwrap()
                }
                _ => self.u64(o + 8).unwrap(),
            }
        }
        fn escrever_u64(&mut self, addr: u64, v: u64) -> bool {
            if self.falhar_escrita {
                return false;
            }
            for (s, d) in &mut self.regs {
                if addr >= *s && addr + 8 <= *s + d.len() as u64 {
                    let o = (addr - *s) as usize;
                    d[o..o + 8].copy_from_slice(&v.to_le_bytes());
                    self.escritas += 1;
                    return true;
                }
            }
            false
        }
    }

    const H: u32 = 0x0774_28A0;
    const OBJ: u64 = 0x2000_0000;
    const TXT: u64 = 0x3000_0000;

    fn simples() -> Falso {
        let mut f = Falso::novo();
        f.texto(TXT, "Garagem");
        f.simples(H, OBJ, TXT);
        f
    }

    fn longo(n: usize) -> String {
        "abcdefghij".chars().cycle().take(n).collect()
    }

    // ------------------------------------------------------------ montar

    #[test]
    fn montar_limites() {
        let m = montar("oi").unwrap();
        assert_eq!((m.n, m.pedido, m.cortado), (2, 2, false));
        assert_eq!(&m.bloco.0[..3], b"oi\0");
        assert_eq!(&*m.bloco as *const Bloco as usize % 16, 0);
        // exatamente no limite: inteiro, e o NUL + a folga de zeros cabem no bloco
        let m = montar(&longo(LIMITE)).unwrap();
        assert_eq!((m.n, m.cortado), (LIMITE, false));
        assert!(m.bloco.0[LIMITE..].iter().all(|b| *b == 0));
        assert!(TAM_BLOCO - LIMITE >= 17);
        // um a mais: cortado em 256
        let m = montar(&longo(LIMITE + 1)).unwrap();
        assert_eq!((m.n, m.pedido, m.cortado), (LIMITE, LIMITE + 1, true));
        // texto enorme
        let m = montar(&longo(100_000)).unwrap();
        assert_eq!((m.n, m.cortado), (LIMITE, true));
        assert_eq!(m.bloco.0[LIMITE], 0);
    }

    #[test]
    fn montar_corta_em_fronteira_de_caractere() {
        // 255 bytes + 'é' (2 bytes) passaria do limite: corta antes do 'é', nunca no meio
        let t = format!("{}é{}", longo(255), "x");
        let m = montar(&t).unwrap();
        assert_eq!((m.n, m.cortado), (255, true));
        assert!(std::str::from_utf8(&m.bloco.0[..m.n]).is_ok());
        // acentos cabem normalmente
        let m = montar("Pães Torreri - Centro").unwrap();
        assert_eq!(std::str::from_utf8(&m.bloco.0[..m.n]).unwrap(), "Pães Torreri - Centro");
        // emoji de 4 bytes na fronteira
        let t = format!("{}😀", longo(254));
        let m = montar(&t).unwrap();
        assert_eq!(m.n, 254);
    }

    #[test]
    fn montar_recusa() {
        assert!(montar("").is_err());
        assert!(montar("a\0b").is_err());
    }

    // ------------------------------------------------------------ escolha do campo

    fn obj_simples(p: u64, extra: &[(usize, u64)]) -> Vec<u8> {
        let mut o = vec![0u8; OBJ_BYTES];
        o[0..8].copy_from_slice(&(BASE + VT_SIMPLES).to_le_bytes());
        o[8..16].copy_from_slice(&p.to_le_bytes());
        for (off, v) in extra {
            o[*off..*off + 8].copy_from_slice(&v.to_le_bytes());
        }
        o
    }

    #[test]
    fn campo_simples() {
        assert_eq!(escolher_campo(Classe::Simples, &obj_simples(TXT, &[]), TXT, &[]), Ok(Campo::Direto(8)));
        // ponteiro em outro lugar: recusa
        let mut o = obj_simples(0, &[(0x20, TXT)]);
        assert!(escolher_campo(Classe::Simples, &o, TXT, &[]).unwrap_err().contains("nao bate"));
        // ponteiro em +8 e também em +0x20: ambíguo, recusa
        o = obj_simples(TXT, &[(0x20, TXT)]);
        assert!(escolher_campo(Classe::Simples, &o, TXT, &[]).is_err());
        // zero / implausível
        assert!(escolher_campo(Classe::Simples, &obj_simples(0, &[]), 0, &[]).is_err());
        assert!(escolher_campo(Classe::Simples, &obj_simples(5, &[]), 5, &[]).is_err());
        assert!(escolher_campo(Classe::Simples, &obj_simples(0xFFFF_FFFF_FFFF_FFFF, &[]), 0xFFFF_FFFF_FFFF_FFFF, &[]).is_err());
    }

    #[test]
    fn campo_local() {
        let vetor = 0x5000_0000u64;
        let mut o = vec![0u8; OBJ_BYTES];
        o[0xC..0x10].copy_from_slice(&3u32.to_le_bytes());
        o[0x10..0x18].copy_from_slice(&vetor.to_le_bytes());
        let mut e = vec![0u8; 3 * 0x20];
        for (i, p) in [0x3000_0100u64, TXT, 0x3000_0200].iter().enumerate() {
            e[i * 0x20..i * 0x20 + 8].copy_from_slice(&p.to_le_bytes());
        }
        assert_eq!(escolher_campo(Classe::Local, &o, TXT, &e), Ok(Campo::Entrada { vetor, indice: 1 }));
        assert_eq!(Campo::Entrada { vetor, indice: 1 }.endereco(0x1234), vetor + 0x20);
        assert_eq!(Campo::Direto(8).endereco(0x1000), 0x1008);
        // ponteiro que não está em nenhuma entrada
        assert!(escolher_campo(Classe::Local, &o, 0x3000_0300, &e).is_err());
        // em duas entradas: ambíguo
        e[2 * 0x20..2 * 0x20 + 8].copy_from_slice(&TXT.to_le_bytes());
        assert!(escolher_campo(Classe::Local, &o, TXT, &e).is_err());
        // contagem absurda ou zero, vetor implausível
        let mut o2 = o.clone();
        o2[0xC..0x10].copy_from_slice(&0u32.to_le_bytes());
        assert!(vetor_local(&o2).is_err());
        o2[0xC..0x10].copy_from_slice(&(MAX_ENTRADAS + 1).to_le_bytes());
        assert!(vetor_local(&o2).is_err());
        o2[0xC..0x10].copy_from_slice(&MAX_ENTRADAS.to_le_bytes());
        assert!(vetor_local(&o2).is_ok());
        o2[0x10..0x18].copy_from_slice(&7u64.to_le_bytes());
        assert!(vetor_local(&o2).is_err());
        // vetor mais curto que a contagem
        assert!(escolher_campo(Classe::Local, &o, TXT, &e[..0x20]).is_err());
    }

    #[test]
    fn campo_desconhecida_so_lista() {
        let o = obj_simples(TXT, &[(0x30, TXT)]);
        let e = escolher_campo(Classe::Desconhecida, &o, TXT, &[]).unwrap_err();
        assert!(e.contains("[8, 30]"), "{e}");
        assert_eq!(candidatos(&o, TXT), vec![8, 0x30]);
        assert!(candidatos(&o, 0).is_empty());
        assert_eq!(classificar(VT_SIMPLES), Classe::Simples);
        assert_eq!(classificar(VT_LOCAL), Classe::Local);
        assert_eq!(classificar(0x1234), Classe::Desconhecida);
    }

    // ------------------------------------------------------------ código do exe

    #[test]
    fn conferir_codigo() {
        let mut f = Falso::novo();
        assert!(conferir(&f, BASE).is_ok());
        // um bit trocado em qualquer trecho: PARADO
        for k in 0..CODIGO.len() {
            let mut g = Falso::novo();
            g.regs[k].1[3] ^= 1;
            assert!(conferir(&g, BASE).unwrap_err().contains("nao bate"), "trecho {k}");
        }
        f.regs.clear();
        assert!(conferir(&f, BASE).is_err());
    }

    // ------------------------------------------------------------ fluxo completo (classe simples)

    #[test]
    fn troca_longa_e_volta() {
        let mut f = simples();
        let mut est = Estado::novo();
        let t = longo(200);
        let r = trocar(&mut f, &mut est, H, &t).unwrap();
        assert_eq!((r.n, r.pedido, r.cortado, r.classe), (200, 200, false, Classe::Simples));
        assert_eq!(r.antes, "Garagem");
        assert_eq!(r.campo, OBJ + 8);
        assert_eq!(r.original, TXT);
        // o jogo (caminho normal) agora devolve o buffer nosso, com o texto e o NUL
        f.entrar();
        let p = f.ponteiro(H);
        f.sair();
        assert_eq!(p, r.nosso);
        assert_eq!(ler_texto(&f, p, 4096).unwrap(), t.as_bytes());
        // o texto original não foi tocado
        assert_eq!(ler_texto(&f, TXT, 64).unwrap(), b"Garagem");
        assert_eq!((est.trocas.len(), est.blocos), (1, 1));
        // volta
        let m = voltar(&mut f, &mut est, H).unwrap();
        assert!(m.contains("original de volta") && m.contains("Garagem"), "{m}");
        f.entrar();
        assert_eq!(f.ponteiro(H), TXT);
        f.sair();
        assert!(est.trocas.is_empty());
        assert_eq!(f.trava, 0);
        assert!(voltar(&mut f, &mut est, H).is_err());
    }

    #[test]
    fn troca_maior_que_o_limite_corta() {
        let mut f = simples();
        let mut est = Estado::novo();
        let r = trocar(&mut f, &mut est, H, &longo(1000)).unwrap();
        assert_eq!((r.n, r.pedido, r.cortado), (LIMITE, 1000, true));
        f.entrar();
        let p = f.ponteiro(H);
        f.sair();
        assert_eq!(ler_texto(&f, p, 4096).unwrap().len(), LIMITE);
    }

    #[test]
    fn trocar_de_novo_guarda_o_original_verdadeiro() {
        let mut f = simples();
        let mut est = Estado::novo();
        let a = trocar(&mut f, &mut est, H, "primeiro nome bem comprido, maior que o original").unwrap();
        let b = trocar(&mut f, &mut est, H, "segundo").unwrap();
        assert_eq!(b.original, TXT, "o original continua sendo o do jogo, nao o buffer da 1a troca");
        assert_ne!(a.nosso, b.nosso);
        assert_eq!((est.trocas.len(), est.blocos), (1, 1));
        voltar(&mut f, &mut est, H).unwrap();
        f.entrar();
        assert_eq!(f.ponteiro(H), TXT);
        f.sair();
    }

    #[test]
    fn classe_local_troca_a_entrada_certa() {
        let mut f = Falso::novo();
        f.texto(0x3000_0000, "Ingles");
        f.texto(0x3000_1000, "Garagem");
        // entrada 0: idioma 3, entrada 1: idioma 0 (a que o jogo devolve para idioma 0)
        f.local(H, OBJ, 0x5000_0000, &[(0x3000_0000, 3), (0x3000_1000, 0)]);
        let mut est = Estado::novo();
        let r = trocar(&mut f, &mut est, H, &longo(150)).unwrap();
        assert_eq!((r.classe, r.campo, r.original), (Classe::Local, 0x5000_0000 + 0x20, 0x3000_1000));
        // a outra entrada não foi tocada
        assert_eq!(f.u64(0x5000_0000), Some(0x3000_0000));
        f.entrar();
        let p = f.ponteiro(H);
        f.sair();
        assert_eq!(ler_texto(&f, p, 4096).unwrap().len(), 150);
        voltar(&mut f, &mut est, H).unwrap();
        assert_eq!(f.u64(0x5000_0000 + 0x20), Some(0x3000_1000));
    }

    // ------------------------------------------------------------ recusas: nada é escrito

    #[test]
    fn classe_desconhecida_nao_escreve() {
        let mut f = simples();
        // vtable de outra classe
        f.regs.iter_mut().find(|(s, _)| *s == OBJ).unwrap().1[0..8].copy_from_slice(&(BASE + 0x0650_0000).to_le_bytes());
        f.regs.push((BASE + 0x0650_0000, vec![0u8; 16]));
        let mut est = Estado::novo();
        let e = trocar(&mut f, &mut est, H, "algo longo demais para caber").unwrap_err();
        assert!(e.contains("desconhecida"), "{e}");
        assert_eq!((f.escritas, f.trava, est.trocas.len(), est.blocos), (0, 0, 0, 0));
    }

    #[test]
    fn slot_diferente_do_medido_nao_escreve() {
        let mut f = simples();
        let r = f.regs.iter_mut().find(|(s, _)| *s == BASE + VT_SIMPLES).unwrap();
        r.1[8..16].copy_from_slice(&(BASE + 0x0100_0000).to_le_bytes());
        let mut est = Estado::novo();
        let e = trocar(&mut f, &mut est, H, "algo longo demais para caber").unwrap_err();
        assert!(e.contains("slot +8"), "{e}");
        assert_eq!((f.escritas, f.trava), (0, 0));
    }

    #[test]
    fn exe_diferente_nao_chama_nem_escreve() {
        let mut f = simples();
        f.regs[3].1[0] ^= 0xFF; // o slot da classe simples
        let mut est = Estado::novo();
        assert!(trocar(&mut f, &mut est, H, "x longo").unwrap_err().contains("nao bate"));
        assert!(layout(&mut f, H).starts_with("textolayout: PARADO"));
        assert_eq!((f.escritas, f.trava), (0, 0));
    }

    #[test]
    fn layout_nao_bate_nao_escreve() {
        // ponteiro do jogo não está em +8: o objeto "simples" guarda o texto em outro campo
        let mut f = Falso::novo();
        f.texto(TXT, "Garagem");
        let mut o = vec![0u8; 0x80];
        o[0..8].copy_from_slice(&(BASE + VT_SIMPLES).to_le_bytes());
        o[0x28..0x30].copy_from_slice(&TXT.to_le_bytes());
        f.regs.push((OBJ, o));
        f.objs.insert(H, OBJ);
        // (o falso lê +8 = 0: devolve ponteiro 0 = "sem texto")
        let mut est = Estado::novo();
        assert!(trocar(&mut f, &mut est, H, "x longo").is_err());
        assert_eq!(f.escritas, 0);
    }

    #[test]
    fn hash_sem_texto() {
        let mut f = simples();
        let mut est = Estado::novo();
        assert!(trocar(&mut f, &mut est, 0x1234, "x").unwrap_err().contains("nao tem texto"));
        assert!(layout(&mut f, 0x1234).contains("nao tem texto"));
        assert_eq!(f.trava, 0);
    }

    #[test]
    fn escrita_que_falha_nao_deixa_registro() {
        let mut f = simples();
        f.falhar_escrita = true;
        let mut est = Estado::novo();
        assert!(trocar(&mut f, &mut est, H, "texto novo bem mais comprido").unwrap_err().contains("escrita falhou"));
        assert_eq!((est.trocas.len(), est.blocos, f.trava), (0, 0, 0));
    }

    #[test]
    fn campo_mudado_por_fora_nao_e_sobrescrito_na_volta() {
        let mut f = simples();
        let mut est = Estado::novo();
        trocar(&mut f, &mut est, H, "texto novo bem mais comprido").unwrap();
        // o jogo religa a entrada para outro texto
        f.texto(0x3100_0000, "Outro");
        f.escrever_u64(OBJ + 8, 0x3100_0000);
        let antes = f.escritas;
        let e = voltar(&mut f, &mut est, H).unwrap_err();
        assert!(e.contains("nem o nosso nem o original"), "{e}");
        assert_eq!(f.escritas, antes);
        assert_eq!(f.u64(OBJ + 8), Some(0x3100_0000));
        assert!(est.trocas.is_empty(), "troca nao vale mais");
    }

    #[test]
    fn limite_de_blocos() {
        let mut f = Falso::novo();
        let mut est = Estado::novo();
        for i in 0..MAX_BLOCOS as u32 {
            let obj = 0x2000_0000 + i as u64 * 0x100;
            let txt = 0x3000_0000 + i as u64 * 0x100;
            f.texto(txt, "a");
            f.simples(100 + i, obj, txt);
            trocar(&mut f, &mut est, 100 + i, "texto maior").unwrap();
        }
        f.texto(0x3800_0000, "a");
        f.simples(999, 0x2800_0000, 0x3800_0000);
        assert!(trocar(&mut f, &mut est, 999, "texto maior").unwrap_err().contains("trocas diferentes"));
        // refazer um hash que já está trocado continua permitido
        trocar(&mut f, &mut est, 100, "texto maior ainda").unwrap();
        assert_eq!(est.blocos, MAX_BLOCOS);
        // restaurar tudo
        let linhas = restaurar_todas(&mut f, &mut est);
        assert_eq!(linhas.len(), MAX_BLOCOS);
        assert!(linhas.iter().all(|l| l.contains("original de volta")), "{linhas:?}");
        assert!(est.trocas.is_empty());
        assert_eq!(f.trava, 0);
    }

    // ------------------------------------------------------------ medição e teste

    #[test]
    fn layout_despeja_e_marca_o_ponteiro() {
        let mut f = simples();
        let s = layout(&mut f, H);
        assert!(s.contains("classe Simples"), "{s}");
        assert!(s.contains("+0x08: 0000000030000000   <== ponteiro do texto"), "{s}");
        assert!(s.contains("campo escolhido: Direto(8)"), "{s}");
        assert!(s.contains("\"Garagem\" (7 bytes)"), "{s}");
        assert_eq!((f.escritas, f.trava), (0, 0), "layout so mede");
    }

    #[test]
    fn layout_local_lista_entradas() {
        let mut f = Falso::novo();
        f.texto(0x3000_0000, "Ingles");
        f.texto(0x3000_1000, "Garagem");
        f.local(H, OBJ, 0x5000_0000, &[(0x3000_0000, 3), (0x3000_1000, 0)]);
        let s = layout(&mut f, H);
        assert!(s.contains("classe Local") && s.contains("2 entradas") && s.contains("entrada 1:"), "{s}");
        assert!(s.contains("Entrada { vetor: 1342177280, indice: 1 }"), "{s}");
    }

    #[test]
    fn teste_troca_le_e_devolve() {
        let mut f = simples();
        let mut est = Estado::novo();
        let s = teste(&mut f, &mut est, H);
        assert!(s.contains("TESTE: trocou \"Garagem\" (7 bytes) -> 80 bytes"), "{s}");
        assert!(s.contains("releitura pelo caminho do jogo: OK"), "{s}");
        assert!(s.contains("TESTE: original de volta: \"Garagem\""), "{s}");
        assert!(est.trocas.is_empty());
        assert_eq!(f.u64(OBJ + 8), Some(TXT));
        // texto de teste: sempre maior que o original e dentro do limite
        assert_eq!(texto_de_teste(7).len(), 80);
        assert_eq!(texto_de_teste(100).len(), 124);
        assert_eq!(texto_de_teste(1000).len(), LIMITE);
        assert!(std::str::from_utf8(texto_de_teste(50).as_bytes()).is_ok());
    }

    #[test]
    fn ler_texto_ate_nul() {
        let mut f = Falso::novo();
        f.regs.push((0x1000, b"abc\0xyz".to_vec()));
        // regiao curta (menos de 16 bytes): lê byte a byte
        assert_eq!(ler_texto(&f, 0x1000, 100).unwrap(), b"abc");
        f.regs.push((0x2000, vec![b'a'; 40]));
        assert_eq!(ler_texto(&f, 0x2000, 100), None, "sem NUL e sem mais memoria");
        f.regs.push((0x3000, vec![b'a'; 300]));
        assert_eq!(ler_texto(&f, 0x3000, 100), None, "passou do maximo sem NUL");
    }

    #[test]
    fn ini() {
        assert!(set("blip_nome_longo", "1"));
        assert!(ligado());
        assert!(set("blip_nome_longo", "0"));
        assert!(!ligado());
        assert!(!set("outra", "1"));
    }
}
