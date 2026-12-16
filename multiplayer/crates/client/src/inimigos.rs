//! `combate_todos_inimigos = 1`: o jogo passa a responder "NÃO são amigos" para qualquer par de peds,
//! para o jogador poder socar/jogar granada/atirar no boneco de outro jogador. DESLIGADO por padrão.
//!
//! MEDIDO NO ARQUIVO (exe SHA-256 e95020b2...8993): a função RVA 0x04FE0120 é o teste central "A é amigo de B?"
//! (chamada por `_IS_FRIENDLY_WITH_PED` 0x04BCF7A0 -> 0x04BE8140 e por dezenas de outros lugares). Os 8 primeiros
//! bytes são `push r15; push r14; push r13; push r12` (4157 4156 4155 4154).
//! MEDIDO NO JOGO (2026-12-16, uma sessão): trocar o começo por `xor eax,eax; ret` (31 C0 C3) fez a granada
//! poder ser jogada no boneco do Oliveira e o soco funcionar (relato do usuário; dano por granada/soco não conferido
//! em número). NÃO medido: efeito em NPCs da cidade (podem brigar entre si), tiro, nem se outro lugar também bloqueia.
//! Antes de escrever, os 8 bytes vivos são conferidos; `restaurar` devolve exatamente os 8 bytes originais.

use crate::mem::Mem;

pub const RVA: u32 = 0x04FE_0120;
pub const ORIGINAL: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54];
pub const PATCH: [u8; 3] = [0x31, 0xC0, 0xC3];

#[derive(Debug, PartialEq, Eq)]
pub enum Estado {
    Original,
    Patchado,
    Desconhecido,
}

pub fn estado(mem: &dyn Mem, base: u64) -> Estado {
    match mem.bytes(base + RVA as u64, ORIGINAL.len()) {
        Some(b) if b == ORIGINAL => Estado::Original,
        Some(b) if b.starts_with(&PATCH) && b[PATCH.len()..] == ORIGINAL[PATCH.len()..] => Estado::Patchado,
        _ => Estado::Desconhecido,
    }
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU64, Ordering};

    unsafe extern "system" {
        fn WriteProcessMemory(p: *mut c_void, addr: *mut c_void, buf: *const c_void, n: usize, written: *mut usize) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
    }

    /// Base onde escrevemos (0 = nada escrito por nós).
    static ESCRITO: AtomicU64 = AtomicU64::new(0);

    fn escrever(base: u64, bytes: &[u8]) -> bool {
        let mut w = 0usize;
        // SAFETY: WriteProcessMemory valida o destino; o endereço foi lido e conferido antes.
        let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), (base + RVA as u64) as *mut c_void, bytes.as_ptr().cast(), bytes.len(), &mut w) };
        ok != 0 && w == bytes.len()
    }

    pub fn aplicar(mem: &dyn Mem, base: u64) -> String {
        match estado(mem, base) {
            Estado::Patchado => "inimigos: ja estava aplicado; nada escrito".into(),
            Estado::Desconhecido => "inimigos: PARADO, os bytes do jogo em 0x04FE0120 nao batem com o exe medido; nada escrito".into(),
            Estado::Original => {
                if !escrever(base, &PATCH) {
                    return "inimigos: a escrita falhou; nada mudou".into();
                }
                if estado(mem, base) != Estado::Patchado {
                    escrever(base, &ORIGINAL);
                    return "inimigos: a leitura de volta nao bateu; desfeito".into();
                }
                ESCRITO.store(base, Ordering::Release);
                "inimigos: ligado (todo mundo e inimigo de todo mundo; experimental)".into()
            }
        }
    }

    pub fn restaurar(mem: &dyn Mem) -> Option<String> {
        let base = ESCRITO.swap(0, Ordering::AcqRel);
        if base == 0 {
            return None;
        }
        if estado(mem, base) != Estado::Patchado {
            return Some("inimigos: nao restaurado, os bytes ja eram outros".into());
        }
        Some(if escrever(base, &ORIGINAL) { "inimigos: devolvido ao original".into() } else { "inimigos: FALHOU ao devolver o original".into() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    const BASE: u64 = 0x7ff6_0000_0000;

    fn com(b: &[u8]) -> FakeMem {
        let mut m = FakeMem::default();
        m.put(BASE + RVA as u64, b.to_vec());
        m
    }

    #[test]
    fn reconhece_original_patchado_e_desconhecido() {
        assert_eq!(estado(&com(&ORIGINAL), BASE), Estado::Original);
        let mut p = ORIGINAL;
        p[..3].copy_from_slice(&PATCH);
        assert_eq!(estado(&com(&p), BASE), Estado::Patchado);
        assert_eq!(estado(&com(&[0x90; 8]), BASE), Estado::Desconhecido);
        assert_eq!(estado(&FakeMem::default(), BASE), Estado::Desconhecido);
    }
}
