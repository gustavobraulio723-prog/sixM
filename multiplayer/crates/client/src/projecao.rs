//! v170: posição na tela de pontos do mundo, para o texto 3D dos scripts (FiveM: `SetDrawOrigin` + `DrawText`,
//! `World3dToScreen2d`, `GetScreenCoordFromWorldCoord`).
//!
//! Os scripts pedem até `MAX` pontos por quadro; no tick do jogo cada ponto passa por
//! GET_SCREEN_COORD_FROM_WORLD_COORD (game.rs `look`: células medidas no exe; já usada pelas plaquinhas de nome
//! do puppet.rs; não chama o handler do script) e o resultado fica para o próximo quadro dos scripts.
//! Resultado: x e y de 0 a 1, ou nada quando o ponto está fora da tela ou atrás da câmera.

use std::sync::Mutex;

pub const MAX: usize = 64;

/// pedidos (mundo) e respostas (tela), na mesma ordem
static ESTADO: Mutex<(Vec<[f32; 3]>, Vec<Option<(f32, f32)>>)> = Mutex::new((Vec::new(), Vec::new()));

/// Troca a lista de pontos que o tick do jogo vai projetar (só pontos com números normais).
pub fn pedir(pontos: Vec<[f32; 3]>) {
    let pontos: Vec<[f32; 3]> = pontos.into_iter().filter(|p| p.iter().all(|v| v.is_finite() && v.abs() < 100_000.0)).take(MAX).collect();
    if let Ok(mut e) = ESTADO.lock() {
        e.0 = pontos;
    }
}

/// O último resultado (mesma ordem do último pedido que chegou ao tick).
pub fn resultado() -> Vec<Option<(f32, f32)>> {
    ESTADO.lock().map(|e| e.1.clone()).unwrap_or_default()
}

/// Só o resultado da função do jogo: dentro da tela (0..1) ou nada.
pub fn aceitar(on: bool, x: f32, y: f32) -> Option<(f32, f32)> {
    (on && x.is_finite() && y.is_finite() && (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)).then_some((x, y))
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;

    fn f32_bits(v: f32) -> u64 {
        v.to_bits() as u64
    }

    /// No tick do jogo (thread de script): projeta os pontos pedidos.
    pub fn script_tick(base: u64) {
        let Ok(mut e) = ESTADO.try_lock() else { return };
        if e.0.is_empty() {
            if !e.1.is_empty() {
                e.1.clear();
            }
            return;
        }
        let mut out = Vec::with_capacity(e.0.len());
        for p in &e.0 {
            let (mut sx, mut sy) = (-1.0f32, -1.0f32);
            let c0 = f32_bits(p[0]) | (f32_bits(p[1]) << 32);
            let c1 = f32_bits(p[2]);
            // SAFETY: GET_SCREEN_COORD_FROM_WORLD_COORD com as células medidas no exe (game.rs `look`): vetor em 2
            // células, dois ponteiros f32 nossos (vivos durante a chamada); devolve BOOL na célula 0.
            let r = unsafe {
                hook::call_native(
                    base,
                    crate::game::look::GET_SCREEN_COORD_FROM_WORLD_COORD,
                    &[c0, c1, &mut sx as *mut f32 as u64, &mut sy as *mut f32 as u64],
                )
            };
            out.push(aceitar(r[0] & 1 != 0, sx, sy));
        }
        e.1 = out;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_dentro_da_tela() {
        assert_eq!(aceitar(true, 0.5, 0.25), Some((0.5, 0.25)));
        assert_eq!(aceitar(false, 0.5, 0.25), None);
        assert_eq!(aceitar(true, -1.0, -1.0), None);
        assert_eq!(aceitar(true, f32::NAN, 0.2), None);
    }

    #[test]
    fn pedido_limpo() {
        pedir(vec![[1.0, 2.0, 3.0], [f32::NAN, 0.0, 0.0], [1e9, 0.0, 0.0]]);
        assert_eq!(ESTADO.lock().unwrap().0.len(), 1);
        pedir((0..200).map(|i| [i as f32, 0.0, 0.0]).collect());
        assert_eq!(ESTADO.lock().unwrap().0.len(), MAX);
        pedir(Vec::new());
    }
}
