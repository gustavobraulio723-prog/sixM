//! v109: chão depois de nascer/teleporte e saída do limbo.
//!
//! Bug do v108c: o jogador nasceu em -490.7 -1813.1 6.0 antes de a colisão do chão carregar e, ~18 s depois,
//! caiu pelo mapa até z -309; o servidor salvou essa posição e o prendia lá a cada entrada.
//!
//! O que faz (lógica pura aqui; o win.rs executa as ações com nativas já medidas e conferidas pelo hash):
//! - Depois de QUALQUER teleporte do servidor, o jogador fica "segurado" no ponto: se descer mais de
//!   `QUEDA_M` abaixo do alvo, volta para o alvo (_SET_ENTITY_COORDS_NO_OFFSET_DEFERRED, medido no jogo).
//!   Ao mesmo tempo sonda o chão (GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD, `dev.rs`: só acha chão onde a
//!   colisão já carregou). Duas sondas seguidas achando chão perto do alvo = colisão carregada: solta.
//!   Se o chão está um pouco ACIMA do alvo (meio enterrado), sobe para o chão + 1 m. Sem chão em
//!   `PRAZO_MS`: solta assim mesmo (o servidor e o pedido do limbo cuidam do resto).
//! - Abaixo de `VOID_Z` por `VOID_MS` (fora da espera): pede ao servidor para renascer ("__lv:void"),
//!   no máximo uma vez a cada `PEDIDO_MS`.
//! Nada de PLAYER_ID (derruba o jogo nesta build); só PLAYER_PED_ID.

pub const VOID_Z: f32 = -60.0;
pub const VOID_MS: u64 = 1500;
pub const PEDIDO_MS: u64 = 5000;
pub const PRAZO_MS: u64 = 12_000;
pub const QUEDA_M: f32 = 3.0;
pub const SONDA_ACIMA: f32 = 30.0;
pub const PASSO_MS: u64 = 250;
pub const EVENTO_VOID: &str = "__lv:void";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Acao {
    Nada,
    /// Caiu do alvo durante a espera: põe de volta no alvo.
    Segurar([f32; 3]),
    /// Sonda o chão começando deste ponto (de cima para baixo).
    Sondar([f32; 3]),
    /// Pede ao servidor para renascer (evento `EVENTO_VOID`).
    PedirVoid,
}

#[derive(Clone, Copy, Debug)]
struct Alvo {
    to: [f32; 3],
    ate: u64,
    achou: u8,
}

#[derive(Default)]
pub struct Chao {
    alvo: Option<Alvo>,
    void_desde: Option<u64>,
    ultimo_pedido: Option<u64>,
    proximo: u64,
    pub log: Vec<String>,
}

/// v200: o servidor manda o MESMO teleporte várias vezes seguidas (scripts que recolocam + correção do servidor
/// enquanto o jogo ainda carrega o chão). Cada um reiniciava o teleporte e a espera do chão: o jogador ficava
/// segundos parado e "teleportava duas vezes". Repetido = mesmo ponto (até 1,5 m) aplicado há menos de 4 s.
pub fn teleporte_repetido(ultimo: Option<([f32; 3], u64)>, to: [f32; 3], agora: u64) -> bool {
    ultimo.is_some_and(|(p, t)| {
        let (dx, dy, dz) = (p[0] - to[0], p[1] - to[1], p[2] - to[2]);
        agora.saturating_sub(t) < 4000 && dx * dx + dy * dy + dz * dz <= 1.5 * 1.5
    })
}

impl Chao {
    pub fn esperando(&self) -> bool {
        self.alvo.is_some()
    }

    /// O teleporte do servidor foi aplicado agora.
    pub fn teleportado(&mut self, to: [f32; 3], agora: u64) {
        self.alvo = Some(Alvo { to, ate: agora + PRAZO_MS, achou: 0 });
        self.void_desde = None;
        self.proximo = agora;
    }

    /// Uma vez por volta do laço; `pos` = posição lida do jogador.
    pub fn passo(&mut self, agora: u64, pos: Option<[f32; 3]>) -> Acao {
        if agora < self.proximo {
            return Acao::Nada;
        }
        self.proximo = agora + PASSO_MS;
        if let Some(a) = self.alvo {
            if agora >= a.ate {
                self.alvo = None;
                self.log.push(format!("chao: nao confirmado em {} s perto de {:.1} {:.1} {:.1}; soltando", PRAZO_MS / 1000, a.to[0], a.to[1], a.to[2]));
                return Acao::Nada;
            }
            if let Some(p) = pos {
                if p[2] < a.to[2] - QUEDA_M {
                    if let Some(al) = self.alvo.as_mut() {
                        al.achou = 0;
                    }
                    return Acao::Segurar(a.to);
                }
            }
            return Acao::Sondar([a.to[0], a.to[1], a.to[2] + SONDA_ACIMA]);
        }
        let Some(p) = pos else { return Acao::Nada };
        if !(p[2] < VOID_Z) {
            self.void_desde = None;
            return Acao::Nada;
        }
        let desde = *self.void_desde.get_or_insert(agora);
        if agora - desde < VOID_MS {
            return Acao::Nada;
        }
        if self.ultimo_pedido.is_some_and(|t| agora - t < PEDIDO_MS) {
            return Acao::Nada;
        }
        self.ultimo_pedido = Some(agora);
        self.log.push(format!("chao: no limbo (z {:.1}); pedindo ao servidor para renascer", p[2]));
        Acao::PedirVoid
    }

    /// Resultado da sonda (None = não achou chão). Devolve para onde mover o jogador ao soltar (meio enterrado).
    pub fn sonda(&mut self, z: Option<f32>) -> Option<[f32; 3]> {
        let a = self.alvo.as_mut()?;
        let topo = a.to[2] + SONDA_ACIMA;
        let ok = z.filter(|z| z.is_finite() && *z > a.to[2] - 20.0 && *z < topo);
        let Some(z) = ok else {
            a.achou = 0;
            return None;
        };
        a.achou += 1;
        if a.achou < 2 {
            return None;
        }
        let to = a.to;
        self.alvo = None;
        if z > to[2] + 0.3 && z < to[2] + QUEDA_M {
            self.log.push(format!("chao: carregado em z {z:.2} (acima do ponto {:.2}); subindo e soltando", to[2]));
            return Some([to[0], to[1], z + 1.0]);
        }
        self.log.push(format!("chao: carregado em z {z:.2}; soltando"));
        None
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn segura_e_solta_quando_o_chao_carrega() {
        let mut c = Chao::default();
        c.teleportado([-490.7, -1813.1, 6.0], 0);
        assert!(c.esperando());
        assert_eq!(c.passo(0, Some([-490.7, -1813.1, 6.0])), Acao::Sondar([-490.7, -1813.1, 36.0]));
        assert_eq!(c.sonda(None), None);
        // caiu antes de o chao carregar: volta ao alvo
        assert_eq!(c.passo(250, Some([-490.7, -1813.1, -15.0])), Acao::Segurar([-490.7, -1813.1, 6.0]));
        assert_eq!(c.passo(300, Some([-490.7, -1813.1, -15.0])), Acao::Nada, "intervalo entre passos");
        assert!(matches!(c.passo(500, Some([-490.7, -1813.1, 6.0])), Acao::Sondar(_)));
        assert_eq!(c.sonda(Some(5.9)), None, "uma sonda so nao basta");
        assert_eq!(c.sonda(Some(5.9)), None);
        assert!(!c.esperando());
    }

    #[test]
    fn meio_enterrado_sobe() {
        let mut c = Chao::default();
        c.teleportado([0.0, 0.0, 6.0], 0);
        c.passo(0, Some([0.0, 0.0, 6.0]));
        c.sonda(Some(7.2));
        assert_eq!(c.sonda(Some(7.2)), Some([0.0, 0.0, 8.2]));
        // telhado muito acima: nao sobe
        c.teleportado([0.0, 0.0, 6.0], 0);
        c.sonda(Some(20.0));
        assert_eq!(c.sonda(Some(20.0)), None);
    }

    #[test]
    fn sonda_estranha_zera() {
        let mut c = Chao::default();
        c.teleportado([0.0, 0.0, 6.0], 0);
        c.sonda(Some(6.0));
        c.sonda(Some(f32::NAN));
        assert_eq!(c.sonda(Some(6.0)), None);
        assert!(c.esperando(), "NaN zerou a contagem");
        c.sonda(Some(-500.0));
        assert!(c.esperando());
    }

    #[test]
    fn prazo_solta() {
        let mut c = Chao::default();
        c.teleportado([0.0, 0.0, 6.0], 0);
        assert_eq!(c.passo(PRAZO_MS, Some([0.0, 0.0, 6.0])), Acao::Nada);
        assert!(!c.esperando());
        assert!(c.log.iter().any(|l| l.contains("soltando")));
    }

    #[test]
    fn limbo_pede_renascer_com_intervalo() {
        let mut c = Chao::default();
        let fundo = Some([-490.7, -1813.4, -309.5]);
        assert_eq!(c.passo(0, fundo), Acao::Nada);
        assert_eq!(c.passo(1000, fundo), Acao::Nada);
        assert_eq!(c.passo(1500, fundo), Acao::PedirVoid);
        assert_eq!(c.passo(2000, fundo), Acao::Nada);
        assert_eq!(c.passo(6000, fundo), Acao::Nada);
        assert_eq!(c.passo(6500, fundo), Acao::PedirVoid);
        // saiu do limbo: zera
        assert_eq!(c.passo(7000, Some([0.0, 0.0, 5.0])), Acao::Nada);
        assert_eq!(c.passo(7250, fundo), Acao::Nada);
        // esperando o chao depois de um teleporte: nao pede
        c.teleportado([0.0, 0.0, 5.0], 20_000);
        assert!(matches!(c.passo(30_000, fundo), Acao::Segurar(_)));
    }
}

#[cfg(test)]
mod testes_v200 {
    #[test]
    fn teleporte_repetido_ignorado() {
        let p = [-37.5, -1852.5, 4.8];
        assert!(!super::teleporte_repetido(None, p, 1000));
        assert!(super::teleporte_repetido(Some((p, 1000)), [-37.0, -1852.0, 4.8], 2500));
        assert!(!super::teleporte_repetido(Some((p, 1000)), p, 5000)); // 4 s depois vale de novo
        assert!(!super::teleporte_repetido(Some((p, 1000)), [-65.7, -1801.4, 4.5], 1200)); // outro ponto vale
    }
}
