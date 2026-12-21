//! v194: teste de esquiva/rolamento pelo teclado numérico (`SixmEsquiva(n)` dos scripts).
//! O GTA VI tem as animações de "evasion" (memória do jogo: `gameplay@locomotion@male_generic@evasion@dive@run@back_right`,
//! `...@dive@walk@back_right`) e a native `_TASK_PLAY_EVASIVE_ANIM_FROM_COORD` (o ped se joga para longe de um ponto),
//! que no jogo do dono "mexeu mas não foi rolamento" (21/12). Aqui o ponto de ameaça fica em 8 direções em volta do
//! jogador (1..8) para achar a animação certa; 9 = `_TASK_PLAY_JUMP_VARIANT`. RVA/hash/células: VISE (MIT)
//! `streaming-physics-ai-1.0.2.1.md` / vi-natives (`_TaskPlayEvasiveAnimFromCoord.md`: 5 células, ped, v3, int).

/// Direção da ameaça (graus a partir da frente do jogador, anti-horário) por tecla 1..8. 0 = na frente.
pub fn angulo(n: u8) -> Option<f32> {
    match n {
        1 => Some(0.0),     // ameaça na frente: joga para trás
        2 => Some(180.0),   // atrás: joga para frente
        3 => Some(90.0),    // à esquerda: joga para a direita
        4 => Some(-90.0),   // à direita: joga para a esquerda
        5 => Some(45.0),
        6 => Some(-45.0),
        7 => Some(135.0),
        8 => Some(-135.0),
        _ => None,
    }
}

/// Ponto de ameaça a `dist` metros na direção `ang` (graus) a partir da frente (`heading` em radianos, frente = (-sin h, cos h)).
pub fn ponto(pos: [f32; 3], heading_rad: f32, ang_graus: f32, dist: f32) -> [f32; 3] {
    let h = heading_rad + ang_graus.to_radians();
    [pos[0] - h.sin() * dist, pos[1] + h.cos() * dist, pos[2]]
}

/// Células de `_TASK_PLAY_EVASIVE_ANIM_FROM_COORD`: ped (2), v3 (2), int.
pub fn celulas(ped: (u64, u64), ameaca: [f32; 3], flags: i32) -> [u64; 5] {
    let b = |v: f32| v.to_bits() as u64;
    [ped.0, ped.1, b(ameaca[0]) | (b(ameaca[1]) << 32), b(ameaca[2]), flags as u32 as u64]
}

/// v195: ponto de ameaça para o mergulho "de verdade" (tecla 0): o ped se joga para onde anda, então a ameaça fica
/// atrás do movimento; parado, fica na frente (joga para trás). `heading_rad` = GET_ENTITY_HEADING.
pub fn ameaca_mergulho(pos: [f32; 3], vel: [f32; 3], heading_rad: f32) -> [f32; 3] {
    let v = (vel[0] * vel[0] + vel[1] * vel[1]).sqrt();
    if v.is_finite() && v > 0.8 {
        [pos[0] - vel[0] / v * 3.0, pos[1] - vel[1] / v * 3.0, pos[2]]
    } else {
        ponto(pos, if heading_rad.is_finite() { heading_rad } else { 0.0 }, 0.0, 3.0)
    }
}

/// Mergulhou há menos de 1 s (vai no estado do corpo para o servidor: os outros veem o boneco mergulhar).
static MERGULHO_EM: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

pub fn mergulhou_agora() -> bool {
    MERGULHO_EM.lock().ok().and_then(|m| *m).is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(900))
}

static PEDIDO: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0xFF);
static LOG: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Dos scripts: 0 = mergulho para onde anda (o "rolamento" do GTA VI), 1..9 = testes. false = número fora.
pub fn pedir(n: u8) -> bool {
    if n > 9 {
        return false;
    }
    PEDIDO.store(n, std::sync::atomic::Ordering::Release);
    true
}

pub fn drenar() -> Vec<String> {
    LOG.lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default()
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicU8, Ordering};

    const EVASIVA: (u32, u64) = (0x044C_7AD0, 0x77F8_B2C3_0096_2D33);
    const PULO_VARIANTE: (u32, u64) = (0x044C_7BB0, 0xD55E_176A_FBCE_32A7);
    const GET_ENTITY_HEADING: u32 = crate::game::native::GET_ENTITY_HEADING;
    const GET_ENTITY_COORDS: u32 = crate::game::native::GET_ENTITY_COORDS;
    const PLAYER_PED_ID: u32 = crate::game::native::PLAYER_PED_ID;
    static CONFERIDO: AtomicU8 = AtomicU8::new(0);
    const NADA: u8 = 0xFF;

    fn conferido(base: u64) -> bool {
        match CONFERIDO.load(Ordering::Relaxed) {
            1 => true,
            2 => false,
            _ => {
                let m = crate::win::SelfMem;
                let ok = crate::cru::conferir_hash(&m, base, EVASIVA.0, EVASIVA.1) && crate::cru::conferir_hash(&m, base, PULO_VARIANTE.0, PULO_VARIANTE.1);
                CONFERIDO.store(if ok { 1 } else { 2 }, Ordering::Relaxed);
                if let Ok(mut l) = LOG.lock() {
                    l.push(format!("esquiva: handlers {}", if ok { "conferidos" } else { "ERRADOS (nada sera chamado)" }));
                }
                ok
            }
        }
    }

    pub fn script_tick(base: u64) {
        let n = PEDIDO.swap(NADA, Ordering::AcqRel);
        if n == NADA || !conferido(base) {
            return;
        }
        // SAFETY: handlers conferidos pelo hash embutido; células como o handler desempacota; thread de script.
        unsafe {
            let me = hook::call_native(base, PLAYER_PED_ID, &[]);
            if me[0] == 0 && me[1] == 0 {
                return;
            }
            let ped = (me[0], me[1]);
            if n == 9 {
                hook::call_native(base, PULO_VARIANTE.0, &[ped.0, ped.1]);
                if let Ok(mut l) = LOG.lock() {
                    l.push("esquiva: tecla 9 = _TASK_PLAY_JUMP_VARIANT".into());
                }
                return;
            }
            let c = hook::call_native(base, GET_ENTITY_COORDS, &[ped.0, ped.1, 1]);
            let pos = [f32::from_bits(c[0] as u32), f32::from_bits((c[0] >> 32) as u32), f32::from_bits(c[1] as u32)];
            let h = f32::from_bits(hook::call_native(base, GET_ENTITY_HEADING, &[ped.0, ped.1])[0] as u32);
            if !pos.iter().all(|v| v.is_finite()) || !h.is_finite() {
                return;
            }
            if n == 0 {
                let v = hook::call_native(base, crate::game::carro::GET_ENTITY_VELOCITY.0, &[ped.0, ped.1, 0xFFFF_FFFF]);
                let vel = [f32::from_bits(v[0] as u32), f32::from_bits((v[0] >> 32) as u32), f32::from_bits(v[1] as u32)];
                let p = ameaca_mergulho(pos, vel, h);
                hook::call_native(base, EVASIVA.0, &celulas(ped, p, 0));
                if let Ok(mut m) = MERGULHO_EM.lock() {
                    *m = Some(std::time::Instant::now());
                }
                if let Ok(mut l) = LOG.lock() {
                    l.push(format!("esquiva: mergulho (tecla 0), velocidade {:.1} m/s", (vel[0] * vel[0] + vel[1] * vel[1]).sqrt()));
                }
                return;
            }
            let Some(ang) = angulo(n) else { return };
            let p = ponto(pos, h, ang, 3.0);
            hook::call_native(base, EVASIVA.0, &celulas(ped, p, 0));
            if let Ok(mut l) = LOG.lock() {
                l.push(format!("esquiva: tecla {n}: ameaca a {ang:.0} graus da frente ({:.1}, {:.1}, {:.1})", p[0], p[1], p[2]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ponto_na_frente_e_celulas() {
        // heading 0 = frente +y
        let p = ponto([10.0, 20.0, 3.0], 0.0, 0.0, 3.0);
        assert!((p[0] - 10.0).abs() < 1e-4 && (p[1] - 23.0).abs() < 1e-4 && p[2] == 3.0);
        // 90 graus (esquerda, anti-horário): frente vira -x
        let e = ponto([0.0, 0.0, 0.0], 0.0, 90.0, 3.0);
        assert!((e[0] + 3.0).abs() < 1e-4 && e[1].abs() < 1e-4);
        let c = celulas((1, 2), [1.0, 2.0, 3.0], 0);
        assert_eq!((c[0], c[1], c[4]), (1, 2, 0));
        assert_eq!(f32::from_bits((c[2] >> 32) as u32), 2.0);
        assert!(pedir(9) && pedir(0) && !pedir(10));
        // andando para +x: a ameaça fica atrás (-x), o ped mergulha para +x; parado: ameaça na frente
        let a = ameaca_mergulho([0.0, 0.0, 1.0], [4.0, 0.0, 0.0], 0.0);
        assert!((a[0] + 3.0).abs() < 1e-4 && a[1].abs() < 1e-4);
        let p = ameaca_mergulho([0.0, 0.0, 1.0], [0.0, 0.0, 0.0], 0.0);
        assert!((p[1] - 3.0).abs() < 1e-4);
        assert_eq!(angulo(9), None);
    }
}
