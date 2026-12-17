//! `mundo_branco_atividades = 1` (com `mundo_branco = 1`): tira do mundo as atividades que o story000 arma
//! (gatilhos de área de lojas/casas/propriedades, interações "segure para usar", locais descobertos, eventos do
//! mundo). DESLIGADO por padrão. NADA disto rodou no jogo.
//!
//! MEDIDO NO ARQUIVO (exe e95020b2...8993): no blank só rodam story000 (+0xd65ed092); as lojas/atividades não são
//! scripts separados, são armadas por estas nativas dentro do story000 (contagem no story000.asm do dump 5b5eeffe).
//! Cada uma: handler próprio (RVA único no catálogo VISE), sem chamada direta no .text (só a tabela de nativas),
//! começa com `56 57 48 83 EC xx 83 79` e guarda o próprio hash; o VM chama com 0 retornos e o handler não grava
//! retorno. Trocar o 1º byte por `ret` (C3) = a nativa não faz nada. Escrito só quando o jogador já está livre
//! (a abertura não é afetada); `restaurar` devolve o byte original.
//! NÃO medido: o que já foi armado ANTES do jogador ficar livre continua; efeito visível no jogo.

use crate::mem::Mem;

/// (nome, RVA, 8 bytes originais do arquivo)
pub const NATIVAS: [(&str, u32, [u8; 8]); 9] = [
    ("_SET_SCRIPT_AREA_EVENT_TRIGGER", 0x03C1_A810, [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79]),
    ("_REGISTER_SCRIPT_AREA_EVENT_TRIGGER_FOR_ENTITY", 0x03C1_A2C0, [0x56, 0x57, 0x48, 0x83, 0xEC, 0x58, 0x83, 0x79]),
    ("_REGISTER_SCRIPT_AREA_EVENT_TRIGGER_FOR_ENTITY_TAG", 0x03C1_A240, [0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79]),
    ("_REGISTER_INTERACTION_ON_TRIGGERED", 0x0450_4EA0, [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79]),
    ("_REGISTER_INTERACTION_ON_USE_CHANGED", 0x0450_4F60, [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79]),
    ("_GRANT_INTERACTION", 0x0450_2530, [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79]),
    ("_ADD_INTERACTION_CONTEXT", 0x044F_BDD0, [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79]),
    ("_SET_DISCOVERED_CONTENT_LOCATION", 0x03CD_6C10, [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79]),
    ("_EMIT_WORLD_FLOW_EVENT", 0x044B_E0A0, [0x56, 0x57, 0x48, 0x83, 0xEC, 0x48, 0x83, 0x79]),
];

pub const RET: u8 = 0xC3;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Estado {
    Original,
    Patchado,
    Desconhecido,
}

pub fn estado(mem: &dyn Mem, base: u64, i: usize) -> Estado {
    let (_, rva, orig) = NATIVAS[i];
    match mem.bytes(base + rva as u64, 8) {
        Some(b) if b == orig => Estado::Original,
        Some(b) if b[0] == RET && b[1..] == orig[1..] => Estado::Patchado,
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

    static ESCRITO: AtomicU64 = AtomicU64::new(0);

    fn escrever(addr: u64, b: u8) -> bool {
        let mut w = 0usize;
        // SAFETY: endereço conferido antes; 1 byte.
        let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), addr as *mut c_void, (&b as *const u8).cast(), 1, &mut w) };
        ok != 0 && w == 1
    }

    /// Tudo ou nada: se algum handler não bate com o arquivo, nada é escrito.
    pub fn aplicar(mem: &dyn Mem, base: u64) -> String {
        let est: Vec<Estado> = (0..NATIVAS.len()).map(|i| estado(mem, base, i)).collect();
        if let Some(i) = est.iter().position(|e| *e == Estado::Desconhecido) {
            return format!("atividades: PARADO, {} nao bate com o exe medido; nada escrito", NATIVAS[i].0);
        }
        let mut n = 0;
        for (i, e) in est.iter().enumerate() {
            if *e == Estado::Original {
                if !escrever(base + NATIVAS[i].1 as u64, RET) {
                    ESCRITO.store(base, Ordering::Release);
                    restaurar(mem);
                    return format!("atividades: escrita falhou em {}; desfeito", NATIVAS[i].0);
                }
                n += 1;
            }
        }
        ESCRITO.store(base, Ordering::Release);
        format!("atividades: ligado ({n} nativas desligadas: areas de loja/casa, interacoes, locais, eventos do mundo)")
    }

    pub fn restaurar(mem: &dyn Mem) -> Option<String> {
        let base = ESCRITO.swap(0, Ordering::AcqRel);
        if base == 0 {
            return None;
        }
        let mut n = 0;
        for i in 0..NATIVAS.len() {
            if estado(mem, base, i) == Estado::Patchado && escrever(base + NATIVAS[i].1 as u64, NATIVAS[i].2[0]) {
                n += 1;
            }
        }
        Some(format!("atividades: {n} nativas devolvidas ao original"))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn rvas_unicos() {
        let mut v: Vec<u32> = NATIVAS.iter().map(|n| n.1).collect();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), NATIVAS.len());
        assert!(NATIVAS.iter().all(|n| n.2[0] == 0x56));
    }
}
