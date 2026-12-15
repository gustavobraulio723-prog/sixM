//! `menu_limpo`: experiência para esconder itens do menu do ESC / abas do mapa pelo uiConditionStore.
//!
//! Medido NO ARQUIVO (exe e95020b2...8993, capstone), NÃO visto no jogo:
//! - O uiConditionStore é um objeto dentro do gerenciador de UI (gerenciador + 0x851C0). O ponteiro dele fica
//!   no global RVA 0x074FA5A8 (`mov [rip+..], r12` em 0x05841E8F, logo depois de 0x05842320 -> loader 0x05844340).
//! - Loader 0x05844340: lê `platform:/data/ui/loose/uiConditionStore` (0x01D08000), cria o objeto de dados
//!   (0x059FEA40) e guarda em store+0x28. Depois 0x05844450 percorre os dados:
//!   dados+0x08 = vetor de entradas de 16 bytes {u32 hash do nome, u32 ?, u64 ponteiro da condição},
//!   dados+0x10 = u16 quantidade. A condição pode ser nula (o laço pula). Para cada condição com
//!   `vtable[+0x28]() != 0` ele põe (hash -> índice) no mapa em store+0x30 (grupos de 16 de 0xD0 bytes,
//!   item de 12 bytes: u32 hash, u32 índice, u16 = 0).
//! - Tipos de condição (vistos no uiFeedConditions carregado na memória, mesmo formato):
//!   uiConditionAnd / uiConditionOr / uiConditionNot / uiConditionAI (CAICondition...).
//! - NÃO medido: qual função avalia a condição (quem lê o vetor), se aceita ponteiro nulo, e quais hashes
//!   são os itens do ESC/abas. Por isso aqui só há comandos de teste, nada automático.
//!
//! Console (só com `menu_limpo = 1` no sixm.ini):
//! - `N menuler`     -> `sixm-out-N.txt`: todas as entradas (índice, hash, ponteiro, vtable RVA, 32 bytes).
//! - `N menutroca a b` -> troca os ponteiros das entradas a e b (repetir desfaz).
//! - `N menucopia a b d` -> entradas a..=b passam a usar a condição da entrada d (procura por metades).
//! - `N menuvolta`   -> devolve todos os ponteiros originais.

use crate::mem::Mem;

/// Ligado por `menu_limpo = 1` (win.rs ao ler o ini).
pub static LIGADO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub const GLOBAL_STORE: u32 = 0x074F_A5A8;

/// Código conferido na imagem viva antes de ler/escrever (rva, bytes).
pub const CODIGO: [(u32, &str); 3] = [
    (0x0584_1E8F, "4c89251287cb01"),
    (0x0584_445C, "4c8b71284d85f60f84ad0000006641837e10000f84a10000004889ce31ed488d7c2430488d5c242c4883c630498b46084189ef49c1e7044a8b4c38"),
    (0x0584_43AD, "488d56284889c14889c7"),
];

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

pub fn conferir(mem: &dyn Mem, base: u64) -> Result<(), String> {
    for (rva, h) in CODIGO {
        let want = hex(h);
        match mem.bytes(base + rva as u64, want.len()) {
            Some(got) if got == want => {}
            _ => return Err(format!("codigo em {rva:#010x} nao bate")),
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entrada {
    pub indice: u16,
    pub hash: u32,
    /// Endereço do campo do ponteiro (vetor + 16*i + 8).
    pub campo: u64,
    pub cond: u64,
}

/// Lê as entradas do store vivo.
pub fn ler(mem: &dyn Mem, base: u64) -> Result<Vec<Entrada>, String> {
    let store = mem.u64(base + GLOBAL_STORE as u64).filter(|p| *p != 0).ok_or("global do store vazio")?;
    let dados = mem.u64(store + 0x28).filter(|p| *p != 0).ok_or("store+0x28 vazio (nao carregou?)")?;
    let vetor = mem.u64(dados + 8).filter(|p| *p != 0).ok_or("vetor vazio")?;
    let n = mem.u16(dados + 0x10).ok_or("contagem ilegivel")?;
    if n == 0 || n > 8192 {
        return Err(format!("contagem estranha {n}"));
    }
    let raw = mem.bytes(vetor, n as usize * 16).ok_or("vetor ilegivel")?;
    Ok((0..n as usize)
        .map(|i| Entrada {
            indice: i as u16,
            hash: u32::from_le_bytes(raw[i * 16..i * 16 + 4].try_into().unwrap()),
            campo: vetor + i as u64 * 16 + 8,
            cond: u64::from_le_bytes(raw[i * 16 + 8..i * 16 + 16].try_into().unwrap()),
        })
        .collect())
}

pub fn texto(mem: &dyn Mem, base: u64, v: &[Entrada]) -> String {
    let mut t = format!("# uiConditionStore: {} entradas (indice hash ponteiro vtable_rva bytes0..32)\n", v.len());
    for e in v {
        let vt = if e.cond != 0 { mem.u64(e.cond) } else { None };
        let vt = vt.map_or("-".to_string(), |p| if p >= base { format!("{:#x}", p - base) } else { format!("abs {p:#x}") });
        let b = if e.cond != 0 { mem.bytes(e.cond, 32) } else { None };
        let b = b.map_or("-".to_string(), |b| b.iter().map(|x| format!("{x:02x}")).collect());
        t.push_str(&format!("{} {:#010x} {:#x} {} {}\n", e.indice, e.hash, e.cond, vt, b));
    }
    t
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Ler,
    Troca(u16, u16),
    Copia(u16, u16, u16),
    Volta,
}

pub fn parse_cmd(nome: &str, a: &[&str]) -> Option<Pedido> {
    let n = |s: &str| s.parse::<u16>().ok();
    Some(match (nome, a) {
        ("menuler", []) => Pedido::Ler,
        ("menutroca", [x, y]) => Pedido::Troca(n(x)?, n(y)?),
        ("menucopia", [x, y, d]) if n(x)? <= n(y)? => Pedido::Copia(n(x)?, n(y)?, n(d)?),
        ("menuvolta", []) => Pedido::Volta,
        _ => return None,
    })
}

/// Escritas (campo, novo valor) para um pedido. `originais` = valores achados na primeira mexida.
pub fn plano(v: &[Entrada], p: &Pedido, originais: &[(u64, u64)]) -> Result<Vec<(u64, u64)>, String> {
    let get = |i: u16| v.get(i as usize).ok_or(format!("indice {i} fora (tem {})", v.len()));
    Ok(match p {
        Pedido::Ler => vec![],
        Pedido::Troca(a, b) => {
            let (a, b) = (get(*a)?, get(*b)?);
            vec![(a.campo, b.cond), (b.campo, a.cond)]
        }
        Pedido::Copia(a, b, d) => {
            let d = get(*d)?.cond;
            if d == 0 {
                return Err("doador nulo".into());
            }
            (*a..=*b).map(|i| get(i).map(|e| (e.campo, d))).collect::<Result<_, _>>()?
        }
        Pedido::Volta => originais.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    fn fake() -> (FakeMem, u64) {
        let base = 0x1_4000_0000u64;
        let mut m = FakeMem::default();
        m.put_u64(base + GLOBAL_STORE as u64, 0x5000);
        m.put_u64(0x5028, 0x6000);
        let mut d = vec![0u8; 0x18];
        d[8..16].copy_from_slice(&0x7000u64.to_le_bytes());
        d[0x10..0x12].copy_from_slice(&3u16.to_le_bytes());
        m.put(0x6000, d);
        let mut e = vec![0u8; 48];
        for (i, (h, p)) in [(0xaau32, 0x9000u64), (0xbb, 0), (0xcc, 0x9100)].iter().enumerate() {
            e[i * 16..i * 16 + 4].copy_from_slice(&h.to_le_bytes());
            e[i * 16 + 8..i * 16 + 16].copy_from_slice(&p.to_le_bytes());
        }
        m.put(0x7000, e);
        (m, base)
    }

    #[test]
    fn le_entradas() {
        let (m, base) = fake();
        let v = ler(&m, base).unwrap();
        assert_eq!(v.len(), 3);
        assert_eq!(v[2], Entrada { indice: 2, hash: 0xcc, campo: 0x7028, cond: 0x9100 });
        assert!(texto(&m, base, &v).contains("1 0x000000bb 0x0 - -"));
    }

    #[test]
    fn planos() {
        let (m, base) = fake();
        let v = ler(&m, base).unwrap();
        assert_eq!(plano(&v, &Pedido::Troca(0, 2), &[]).unwrap(), vec![(0x7008, 0x9100), (0x7028, 0x9000)]);
        assert_eq!(plano(&v, &Pedido::Copia(0, 1, 2), &[]).unwrap(), vec![(0x7008, 0x9100), (0x7018, 0x9100)]);
        assert!(plano(&v, &Pedido::Copia(0, 0, 1), &[]).is_err());
        assert!(plano(&v, &Pedido::Troca(0, 9), &[]).is_err());
        assert_eq!(parse_cmd("menucopia", &["3", "1", "0"]), None);
        assert_eq!(parse_cmd("menutroca", &["3", "1"]), Some(Pedido::Troca(3, 1)));
    }
}
