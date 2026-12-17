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

/// v106 `mundo_branco_blips = 1`: os ícones que o story000 cria no mapa/radar. MEDIDO NO ARQUIVO (exe e95020b2):
/// o story000 só cria blip por estas 2 nativas (used.json do dump 5b5eeffe: _BLIP_ADD_FOR_STYLE 21 lugares, estilos
/// 0x6cd4a9af 0xcd9e909b 0x21cc972f 0xca06c0c9 0xfbe1b64e 0xc8a4c90e 0x35fa3557 0xd5287ecc + 3 variáveis;
/// BLIP_ADD_FOR_ENTITY 12 lugares, estilo 0xdb06a0d3). A seta do jogador (0x3ea0a440) não aparece no story000 e a
/// bússola (0xa41c8e01/0xd9819535) é criada pelo motor (0x05845DB0), não por nativa. Nenhum `call`/`jmp` direto no
/// .text e nenhum ponteiro absoluto: só a tabela de nativas. Os dois handlers devolvem o handle em `[[rcx+8]]` (qword).
/// Troca: os 12 primeiros bytes viram `mov rax,[rcx+8]; mov qword [rax],0; ret` = "nenhum blip" (handle 0).
/// Handle 0 é seguro depois: BLIP_ADD_MODIFIER (0x044F8BA0) e _BLIP_SET_STYLE (0x05AAC6F0) buscam o blip por
/// 0x00C1A900, que devolve nulo para handle <= 0 (`test edi,edi; jle`), e os dois testam o nulo.
/// Escrito com todas as outras linhas de execução paradas (hook::write_code). Os blips do 6M usam BLIP_ADD_FOR_COORDS.
/// NÃO medido: efeito visível; se algum outro script liberado (regions) usa estas nativas.
pub const BLIPS: [(&str, u32, [u8; 12]); 2] = [
    ("_BLIP_ADD_FOR_STYLE", 0x044B_C230, [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89]),
    ("BLIP_ADD_FOR_ENTITY", 0x044B_C040, [0x56, 0x57, 0x48, 0x83, 0xEC, 0x58, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89]),
];

/// mov rax, qword ptr [rcx+8]; mov qword ptr [rax], 0; ret
pub const STUB_ZERO: [u8; 12] = [0x48, 0x8B, 0x41, 0x08, 0x48, 0xC7, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC3];

pub fn estado_blip(mem: &dyn Mem, base: u64, i: usize) -> Estado {
    let (_, rva, orig) = BLIPS[i];
    match mem.bytes(base + rva as u64, 12) {
        Some(b) if b == orig => Estado::Original,
        Some(b) if b == STUB_ZERO => Estado::Patchado,
        _ => Estado::Desconhecido,
    }
}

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

    static BLIPS_ESCRITO: AtomicU64 = AtomicU64::new(0);

    /// v106: tudo ou nada, como `aplicar`.
    pub fn aplicar_blips(mem: &dyn Mem, base: u64) -> String {
        let est: Vec<Estado> = (0..BLIPS.len()).map(|i| estado_blip(mem, base, i)).collect();
        if let Some(i) = est.iter().position(|e| *e == Estado::Desconhecido) {
            return format!("blips_historia: PARADO, {} nao bate com o exe medido; nada escrito", BLIPS[i].0);
        }
        let mut n = 0;
        for (i, e) in est.iter().enumerate() {
            if *e == Estado::Original {
                if let Err(err) = crate::hook::write_code((base + BLIPS[i].1 as u64) as *mut u8, &STUB_ZERO) {
                    BLIPS_ESCRITO.store(base, Ordering::Release);
                    restaurar_blips(mem);
                    return format!("blips_historia: escrita falhou em {} ({err}); desfeito", BLIPS[i].0);
                }
                n += 1;
            }
        }
        BLIPS_ESCRITO.store(base, Ordering::Release);
        format!("blips_historia: ligado ({n} nativas: _BLIP_ADD_FOR_STYLE e BLIP_ADD_FOR_ENTITY devolvem 0; o story000 nao cria mais icones)")
    }

    pub fn restaurar_blips(mem: &dyn Mem) -> Option<String> {
        let base = BLIPS_ESCRITO.swap(0, Ordering::AcqRel);
        if base == 0 {
            return None;
        }
        let mut n = 0;
        for i in 0..BLIPS.len() {
            if estado_blip(mem, base, i) == Estado::Patchado && crate::hook::write_code((base + BLIPS[i].1 as u64) as *mut u8, &BLIPS[i].2).is_ok() {
                n += 1;
            }
        }
        Some(format!("blips_historia: {n} nativas devolvidas ao original"))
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

    #[test]
    fn blips_tabela() {
        assert_ne!(BLIPS[0].1, BLIPS[1].1);
        assert!(BLIPS.iter().all(|b| b.2[..2] == [0x56, 0x57] && b.2[6..10] == [0x83, 0x79, 0x10, 0x00]));
        assert!(BLIPS.iter().all(|b| !NATIVAS.iter().any(|n| n.1 == b.1)));
        assert_eq!(STUB_ZERO[11], RET);
    }

    /// Memória com um pedaço só: (endereço inicial, bytes).
    struct M(Vec<(u64, Vec<u8>)>);
    impl Mem for M {
        fn read(&self, a: u64, out: &mut [u8]) -> bool {
            for (ini, b) in &self.0 {
                if a >= *ini && a + out.len() as u64 <= ini + b.len() as u64 {
                    let o = (a - ini) as usize;
                    out.copy_from_slice(&b[o..o + out.len()]);
                    return true;
                }
            }
            false
        }
    }

    #[test]
    fn estado_dos_blips() {
        let base = 0x1000u64;
        let m = M(vec![(base + BLIPS[0].1 as u64, BLIPS[0].2.to_vec()), (base + BLIPS[1].1 as u64, STUB_ZERO.to_vec())]);
        assert_eq!(estado_blip(&m, base, 0), Estado::Original);
        assert_eq!(estado_blip(&m, base, 1), Estado::Patchado);
        let m2 = M(vec![(base + BLIPS[0].1 as u64, vec![0xC3; 12])]);
        assert_eq!(estado_blip(&m2, base, 0), Estado::Desconhecido);
    }
}
