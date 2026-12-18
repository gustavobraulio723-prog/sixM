//! v137: desliga o HUD do jogo pelas OPÇÕES DE INTERFACE do próprio jogador (o mesmo bloco que o menu de opções muda).
//!
//! Fonte (fatos, não código): VI:MP (GPL-3.0) `client/gamehud.h` e `docs/ENGINE-ADDRESSES.md:195-223`, build 1794606036.
//! Lá diz: visto em jogo em 2026-12-15 no 1.0.2.1 — com as opções abaixo em "desligado" o menu mostrava desligado e as
//! partes sumiam; o valor escrito vale na hora. Exceção conhecida: +0x3F1 (controles) não segura; não usamos.
//!
//! Caminho: `[base + 0x0AAD3CE0] + 8` = objeto dono das opções; o slot 9 da vtable dele tem que ser `base + 0x05073A10`
//! (o getter das opções, só conferido, nunca chamado); as opções ficam em `objeto + 0x848` (0x800 bytes).
//! Cada byte que vamos mexer tem que estar entre 0 e 3 antes, senão não escreve nada (não é o bloco certo).
//! Guardamos o valor do jogador na primeira leitura e devolvemos ao sair (`restaurar`).
//! O minimapa e a bússola ficam como o jogador deixou (o mapa é nosso).

use crate::mem::Mem;

pub const DONO_GLOBAL: u32 = 0x0AAD_3CE0;
pub const GETTER: u32 = 0x0507_3A10;
pub const SLOT_GETTER: u64 = 9;
pub const OPCOES_EM: u64 = 0x848;
pub const VALOR_MAX: u8 = 3;

/// (posição dentro do bloco, valor "desligado", o que é)
pub const DESLIGAR: &[(u64, u8, &str)] = &[
    (0x318, 0, "vitais (barra de vida)"),
    (0x319, 0, "estrelas de procurado"),
    (0x31A, 0, "alertas"),
    (0x31B, 0, "dinheiro"),
    (0x31C, 0, "veiculo"),
    (0x36C, 0, "previa da arma"),
    (0x36D, 0, "municao"),
    (0x36E, 0, "ameacas"),
    (0x36F, 0, "zonas de dano"),
    (0x340, 2, "setas do GPS"),
    (0x348, 1, "marcadores no mundo"),
    (0x3F4, 2, "portas"),
    (0x3FC, 0, "indicadores de interacao"),
    (0x371, 0, "descoberta de area"),
    (0x372, 0, "nome da area"),
    (0x373, 0, "ruas"),
    (0x374, 0, "noticias"),
    (0x375, 0, "perfil criminal"),
    (0x376, 0, "relacionamento"),
    (0x377, 0, "mensagens de ajuda"),
    (0x378, 0, "dicas"),
    (0x379, 0, "objetivo"),
    (0x37A, 0, "atualizacoes de missao"),
    (0x37B, 0, "notificacoes do celular"),
    (0x37C, 0, "notificacoes de progresso"),
    (0x3D8, 0, "placar de atividade"),
    (0x3D9, 0, "mensagens de atividade"),
    (0x3DA, 0, "tempo de atividade"),
    (0x3F0, 0, "minigame"),
    (0x3F2, 0, "interacoes no canto"),
    (0x3FD, 0, "controles fixos"),
];

/// Acha o bloco de opções conferindo o getter. `Err` diz o primeiro passo que falhou.
pub fn achar(mem: &dyn Mem, base: u64) -> Result<u64, String> {
    let dono = mem.u64(base + DONO_GLOBAL as u64).filter(|&v| v > 0x10000).ok_or("global vazio")?;
    let obj = mem.u64(dono + 8).filter(|&v| v > 0x10000).ok_or("objeto das opcoes vazio")?;
    let vt = mem.u64(obj).ok_or("vtable ilegivel")?;
    let g = mem.u64(vt + SLOT_GETTER * 8).ok_or("slot 9 ilegivel")?;
    if g != base + GETTER as u64 {
        return Err(format!("slot 9 = {:#x}, esperado base+{GETTER:#010x}", g.wrapping_sub(base)));
    }
    let opc = obj + OPCOES_EM;
    for (off, _, nome) in DESLIGAR {
        match mem.u8(opc + off) {
            Some(v) if v <= VALOR_MAX => {}
            v => return Err(format!("opcao {nome} (+{off:#x}) = {v:?}, fora de 0..3")),
        }
    }
    Ok(opc)
}

/// Escritas que faltam: (endereço, valor). `antes` guarda o valor do jogador na primeira vez.
pub fn plano(mem: &dyn Mem, opc: u64, antes: &mut Vec<(u64, u8)>) -> Vec<(u64, u8)> {
    let mut w = Vec::new();
    for &(off, desl, _) in DESLIGAR {
        let a = opc + off;
        let Some(v) = mem.u8(a) else { continue };
        if !antes.iter().any(|(x, _)| *x == a) {
            antes.push((a, v));
        }
        if v != desl && v <= VALOR_MAX {
            w.push((a, desl));
        }
    }
    w
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use std::sync::Mutex;

    struct St {
        opc: Option<u64>,
        antes: Vec<(u64, u8)>,
        falhou: Option<String>,
        logado: bool,
        voltas: u32,
    }
    static ST: Mutex<St> = Mutex::new(St { opc: None, antes: Vec::new(), falhou: None, logado: false, voltas: 0 });

    /// Chamar a cada ~250 ms com o mundo carregado. Devolve linhas de log.
    pub fn tick(mem: &dyn Mem, base: u64) -> Vec<String> {
        let mut log = Vec::new();
        let mut st = ST.lock().unwrap_or_else(|e| e.into_inner());
        if st.opc.is_none() {
            match achar(mem, base) {
                Ok(o) => st.opc = Some(o),
                Err(e) => {
                    if st.falhou.as_deref() != Some(&e) {
                        log.push(format!("opcoes: HUD do jogo NAO desligado ainda ({e})"));
                        st.falhou = Some(e);
                    }
                    return log;
                }
            }
        }
        let opc = st.opc.unwrap_or(0);
        let mut antes = std::mem::take(&mut st.antes);
        let w = plano(mem, opc, &mut antes);
        st.antes = antes;
        for &(a, v) in &w {
            unsafe { std::ptr::write_volatile(a as *mut u8, v) };
        }
        if !st.logado {
            st.logado = true;
            log.push(format!("opcoes: HUD do jogo desligado pelas opcoes de interface ({} opcoes, {} mudadas)", DESLIGAR.len(), w.len()));
        } else if !w.is_empty() {
            st.voltas += 1;
            if st.voltas <= 5 {
                log.push(format!("opcoes: o jogo religou {} opcoes; desligadas de novo", w.len()));
            }
        }
        log
    }

    /// Devolve as opções do jogador (ao sair do jogo/servidor).
    pub fn restaurar(mem: &dyn Mem) -> Option<String> {
        let mut st = ST.lock().unwrap_or_else(|e| e.into_inner());
        if st.antes.is_empty() {
            return None;
        }
        let n = st.antes.len();
        for (a, v) in std::mem::take(&mut st.antes) {
            if mem.u8(a).is_some_and(|x| x <= VALOR_MAX) {
                unsafe { std::ptr::write_volatile(a as *mut u8, v) };
            }
        }
        st.opc = None;
        st.logado = false;
        Some(format!("opcoes: {n} opcoes de interface devolvidas ao jogador"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    fn montar(slot: u64) -> (FakeMem, u64) {
        let base = 0x1_4000_0000u64;
        let (dono, obj, vt) = (0x2000_0000u64, 0x3000_0000u64, 0x4000_0000u64);
        let mut m = FakeMem::default();
        m.put_u64(base + DONO_GLOBAL as u64, dono);
        m.put_u64(dono + 8, obj);
        m.put_u64(obj, vt);
        m.put_u64(vt + 9 * 8, slot);
        let mut blk = vec![1u8; 0x800];
        blk[0x340] = 0;
        blk[0x348] = 0;
        blk[0x3F4] = 0;
        m.put(obj + OPCOES_EM, blk);
        (m, base)
    }

    #[test]
    fn acha_so_com_o_getter_certo_e_planeja_desligar() {
        let (m, base) = montar(0x1_4000_0000 + GETTER as u64);
        let opc = achar(&m, base).expect("acha");
        let mut antes = Vec::new();
        let w = plano(&m, opc, &mut antes);
        assert_eq!(antes.len(), DESLIGAR.len());
        assert_eq!(w.len(), DESLIGAR.len(), "tudo estava ligado");
        assert!(w.contains(&(opc + 0x318, 0)) && w.contains(&(opc + 0x348, 1)) && w.contains(&(opc + 0x340, 2)));
        assert!(!w.iter().any(|(a, _)| *a == opc + 0x330 || *a == opc + 0x3F1), "minimapa e controles ficam");
        let (m2, base2) = montar(0x1_4000_0000 + 0x1234);
        assert!(achar(&m2, base2).is_err());
    }
}
