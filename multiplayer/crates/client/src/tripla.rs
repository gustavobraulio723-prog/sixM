//! v140: troca tripla sem trava entre dois processos (a técnica do VI:MP, `cli/src/nui_surface.rs`, só a ideia).
//!
//! Três imagens inteiras na memória compartilhada. Quem escreve tem a sua (`back`), quem lê tem a dele, e a terceira
//! fica "no meio" (`meio`, um u32 na memória: índice nos bits 0-1, NOVA no bit 2). Entregar = trocar a sua com a do
//! meio e ligar NOVA; ler = trocar a sua com a do meio só se NOVA estiver ligada. Ninguém espera ninguém e quem lê
//! nunca pega uma imagem pela metade (antes: uma imagem só, e o VODKA pulava o quadro quando pegava a escrita no
//! meio: a camada toda piscava).
//!
//! Cada imagem entregue leva o retângulo que mudou desde a imagem que quem lê tem. Se quem lê não pegou a anterior
//! (NOVA ainda ligada na troca), o retângulo da anterior entra junto no da nova.
//!
//! Usada em dois lugares: o cliente -> VODKA (`tela.rs`, camada do jogo) e o multisix-nui.exe -> cliente
//! (`nui_html.rs`; o lado C++ faz igual em `online/nui/nui_host.cpp`).

use std::sync::atomic::{AtomicU32, Ordering};

pub const NOVA: u32 = 4;
pub const SLOTS: usize = 3;
/// Começo: imagem 0 de quem escreve, 1 no meio, 2 de quem lê.
pub const MEIO_INICIAL: u32 = 1;
pub const LEITOR_INICIAL: u32 = 2;

/// (x, y, w, h); None = nada.
pub type Rect = (u32, u32, u32, u32);

pub fn uniao(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    match (a.filter(|r| r.2 > 0 && r.3 > 0), b.filter(|r| r.2 > 0 && r.3 > 0)) {
        (None, r) | (r, None) => r,
        (Some(a), Some(b)) => {
            let (x0, y0) = (a.0.min(b.0), a.1.min(b.1));
            let (x1, y1) = ((a.0 + a.2).max(b.0 + b.2), (a.1 + a.3).max(b.1 + b.3));
            Some((x0, y0, x1 - x0, y1 - y0))
        }
    }
}

/// O lado de quem escreve.
#[derive(Debug, Clone)]
pub struct Escritor {
    /// A imagem que é nossa agora.
    pub back: u32,
    /// O retângulo da última entrega.
    levado: Option<Rect>,
    /// O que falta copiar para cada imagem ficar igual à atual (cada uma ficou para trás de um jeito).
    pend: [Option<Rect>; SLOTS],
    /// Próxima entrega: tudo (começo, reabriu, tamanho novo).
    tudo: bool,
}

impl Escritor {
    /// `back` = a imagem nossa (guardada na memória compartilhada: sobrevive ao reload do cliente).
    pub fn new(back: u32) -> Escritor {
        Escritor { back: back % SLOTS as u32, levado: None, pend: [None; SLOTS], tudo: true }
    }

    /// Tudo mudou (tamanho novo, imagem nova): as três imagens precisam da imagem inteira.
    pub fn reiniciar(&mut self, w: u32, h: u32) {
        self.pend = [Some((0, 0, w, h)); SLOTS];
        self.tudo = true;
    }

    /// `mudou` mudou na imagem atual: as três imagens ficaram para trás nesse pedaço.
    pub fn marcar(&mut self, mudou: Rect) {
        for p in &mut self.pend {
            *p = uniao(*p, Some(mudou));
        }
    }

    /// O pedaço que falta copiar para a imagem `back` (e esquece: quem chama copia agora).
    pub fn a_copiar(&mut self) -> Option<Rect> {
        self.pend[self.back as usize].take()
    }

    /// A imagem `back` está escrita e `mudou` é o que difere da entrega anterior. Escreve o retângulo da imagem com
    /// `meta(imagem, ret)` e a põe no meio. Devolve o retângulo escrito.
    pub fn entregar(&mut self, meio: &AtomicU32, w: u32, h: u32, mudou: Rect, meta: impl FnOnce(u32, Rect)) -> Rect {
        let pendente = meio.load(Ordering::Acquire) & NOVA != 0;
        let r = if std::mem::take(&mut self.tudo) {
            (0, 0, w, h)
        } else if pendente {
            uniao(self.levado, Some(mudou)).unwrap_or(mudou)
        } else {
            mudou
        };
        meta(self.back, r);
        let antes = meio.swap(self.back | NOVA, Ordering::AcqRel);
        self.levado = Some(r);
        self.back = antes & 3;
        r
    }
}

/// O lado de quem lê.
#[derive(Debug, Clone)]
pub struct Leitor {
    pub frente: u32,
}

impl Default for Leitor {
    fn default() -> Leitor {
        Leitor { frente: LEITOR_INICIAL }
    }
}

impl Leitor {
    /// A imagem mais nova, se tem uma que ainda não pegamos: o índice dela.
    pub fn pegar(&mut self, meio: &AtomicU32) -> Option<u32> {
        if meio.load(Ordering::Acquire) & NOVA == 0 {
            return None;
        }
        self.frente = meio.swap(self.frente, Ordering::AcqRel) & 3;
        Some(self.frente)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Simula as três imagens como vetores e confere que quem lê, copiando só os retângulos, fica igual a quem escreve.
    #[test]
    fn leitor_fica_igual_com_so_os_retangulos() {
        let (w, h) = (16u32, 8u32);
        let n = (w * h) as usize;
        let meio = AtomicU32::new(MEIO_INICIAL);
        let mut slots = vec![vec![0u8; n]; 3];
        let mut meta = [(0u32, 0u32, 0u32, 0u32); 3];
        let mut canvas = vec![0u8; n];
        let mut esc = Escritor::new(0);
        esc.reiniciar(w, h);
        let mut lei = Leitor::default();
        let mut textura = vec![0u8; n];
        let mut x = 7u32;
        for passo in 0..400u32 {
            // muda um retângulo qualquer
            x = x.wrapping_mul(1103515245).wrapping_add(12345);
            let r = ((x >> 3) % w, (x >> 9) % h, 1 + (x >> 13) % 4, 1 + (x >> 17) % 3);
            let r = (r.0, r.1, r.2.min(w - r.0), r.3.min(h - r.1));
            for j in r.1..r.1 + r.3 {
                for i in r.0..r.0 + r.2 {
                    canvas[(j * w + i) as usize] = passo as u8;
                }
            }
            esc.marcar(r);
            if let Some(c) = esc.a_copiar() {
                let b = esc.back as usize;
                for j in c.1..c.1 + c.3 {
                    for i in c.0..c.0 + c.2 {
                        slots[b][(j * w + i) as usize] = canvas[(j * w + i) as usize];
                    }
                }
            }
            assert_eq!(slots[esc.back as usize], canvas, "a imagem de quem escreve ficou igual à atual");
            esc.entregar(&meio, w, h, r, |s, rr| meta[s as usize] = rr);
            // quem lê pega às vezes (pula entregas)
            if x % 3 != 0 {
                if let Some(s) = lei.pegar(&meio) {
                    let rr = meta[s as usize];
                    for j in rr.1..rr.1 + rr.3 {
                        for i in rr.0..rr.0 + rr.2 {
                            textura[(j * w + i) as usize] = slots[s as usize][(j * w + i) as usize];
                        }
                    }
                    assert_eq!(textura, slots[s as usize], "passo {passo}: a textura de quem lê ficou igual à imagem pegada");
                }
            }
            // as três imagens nunca são a mesma
            let m = meio.load(Ordering::Relaxed) & 3;
            assert!(m != esc.back && m != lei.frente && esc.back != lei.frente);
        }
    }

    #[test]
    fn sem_imagem_nova_nao_troca() {
        let meio = AtomicU32::new(MEIO_INICIAL);
        let mut lei = Leitor::default();
        assert_eq!(lei.pegar(&meio), None);
        let mut esc = Escritor::new(0);
        esc.entregar(&meio, 4, 4, (0, 0, 1, 1), |_, r| assert_eq!(r, (0, 0, 4, 4), "a primeira é inteira"));
        assert_eq!(lei.pegar(&meio), Some(0));
        assert_eq!(lei.pegar(&meio), None);
        assert_eq!(esc.back, 1);
    }
}
