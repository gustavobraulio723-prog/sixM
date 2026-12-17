//! Nascer "freemode" (padrão conectado a um servidor multiSIX): se o recurso base do servidor não mandar o
//! jogador para lugar nenhum (`__lv:teleport` / `__lv:respawn`) em `spawn_espera` segundos depois de o jogador
//! existir no mundo, o cliente o põe num ponto aleatório de uma lista de pontos seguros, no chão, a céu aberto.
//! O personagem freemode (ped genérico no lugar de Jason/Lucia) é `modelo.rs` (`modelo_jogador`).
//!
//! Tudo é do DONO DO SERVIDOR (`__lv:config`): `spawn_padrao = 0|1`, `spawn_espera = <s>`,
//! `spawn_pontos = x,y,z,h; x,y,z,h; ...` (troca a lista embutida).
//!
//! Pontos embutidos: [runtime] posições do jogador A PÉ lidas da memória do jogo nos logs de teste
//! (`pos x=.. y=.. z=..`, linha a cada 1 s; cada ponto repetido dezenas de vezes = parado no chão), mais o
//! `Config.spawn` do base-6m (lido de volta igual depois do teleporte, HANDOFF) e a posição medida em game.rs.
//! Evitei os z = 11.22 (altura do noclip). NÃO conferido no jogo se algum é interior.
//! GET_GROUND_Z não é usado: a native existe no catálogo VISE mas as células dela não foram medidas por nós.

/// (x, y, z, heading em graus).
pub type Ponto = [f32; 4];

pub const PONTOS_PADRAO: [Ponto; 10] = [
    [-2403.33, -3507.56, 9.24, 246.0],
    [-2392.46, -2253.89, 4.10, 120.0],
    [-2459.06, -2053.31, 5.86, 110.0],
    [-2418.80, -2165.23, 4.15, 97.0],
    [-2449.08, -2071.05, 5.02, 108.0],
    [-301.42, -1869.56, 4.64, 107.0],
    [-549.39, 186.79, 2.55, 155.0],
    [-653.81, 215.52, 3.62, 20.0],
    [-3319.75, -2797.51, 9.20, 145.0],
    [-1146.42, -1452.89, 9.20, 25.0],
];

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// `spawn_padrao`: None = não escrito (liga quando há servidor), Some(false/true).
    pub ligado: Option<bool>,
    /// `spawn_espera` em segundos (padrão 10, 1..=120).
    pub espera_s: u32,
    /// `spawn_pontos`; vazio = `PONTOS_PADRAO`.
    pub pontos: Vec<Ponto>,
}

impl Default for Config {
    fn default() -> Self {
        Config { ligado: None, espera_s: 10, pontos: Vec::new() }
    }
}

impl Config {
    /// false = a chave não é desta parte.
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        match k {
            "spawn_padrao" => self.ligado = Some(v.trim() != "0"),
            "spawn_espera" => {
                if let Ok(n) = v.trim().parse::<u32>() {
                    if (1..=120).contains(&n) {
                        self.espera_s = n;
                    }
                }
            }
            "spawn_pontos" => self.pontos = parse_pontos(v),
            _ => return false,
        }
        true
    }

    pub fn ativo(&self, tem_servidor: bool) -> bool {
        self.ligado.unwrap_or(tem_servidor)
    }

    pub fn lista(&self) -> &[Ponto] {
        if self.pontos.is_empty() { &PONTOS_PADRAO } else { &self.pontos }
    }
}

/// `x,y,z[,h]; x,y,z[,h]` (até 64 pontos; ponto inválido é pulado).
pub fn parse_pontos(v: &str) -> Vec<Ponto> {
    v.split(';')
        .filter_map(|p| {
            let n: Vec<f32> = p.split(',').map(|x| x.trim().parse::<f32>()).collect::<Result<_, _>>().ok()?;
            let ok = |x: &f32| x.is_finite() && x.abs() < 20_000.0;
            match n.as_slice() {
                [x, y, z] if [x, y, z].iter().all(|a| ok(a)) => Some([*x, *y, *z, 0.0]),
                [x, y, z, h] if [x, y, z, h].iter().all(|a| ok(a)) => Some([*x, *y, *z, *h]),
                _ => None,
            }
        })
        .take(64)
        .collect()
}

pub fn escolher(lista: &[Ponto], semente: u64) -> Option<Ponto> {
    if lista.is_empty() {
        return None;
    }
    let mut x = semente ^ 0x9E37_79B9_7F4A_7C15;
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    Some(lista[(x % lista.len() as u64) as usize])
}

/// Relógio do nascer padrão. `tick` devolve o ponto UMA vez, quando passou o tempo sem teleporte do servidor.
#[derive(Clone, Debug, Default)]
pub struct Relogio {
    desde_ms: Option<u64>,
    feito: bool,
}

impl Relogio {
    /// O servidor já mandou o jogador para algum lugar: o padrão não age mais.
    pub fn servidor_mandou(&mut self) {
        self.feito = true;
    }

    /// `agora_ms` monotônico; `jogador` = o ped do jogador existe e estamos conectados.
    pub fn tick(&mut self, cfg: &Config, tem_servidor: bool, jogador: bool, agora_ms: u64, semente: u64) -> Option<Ponto> {
        if self.feito || !cfg.ativo(tem_servidor) || !jogador {
            return None;
        }
        let d = *self.desde_ms.get_or_insert(agora_ms);
        if agora_ms.saturating_sub(d) < cfg.espera_s as u64 * 1000 {
            return None;
        }
        self.feito = true;
        escolher(cfg.lista(), semente)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pontos() {
        assert_eq!(parse_pontos("1,2,3; 4,5,6,90 ; x,1,2; 1,2"), vec![[1.0, 2.0, 3.0, 0.0], [4.0, 5.0, 6.0, 90.0]]);
        assert!(parse_pontos("").is_empty());
        let mut c = Config::default();
        assert_eq!(c.lista().len(), PONTOS_PADRAO.len());
        assert!(c.set("spawn_pontos", "10,20,30"));
        assert_eq!(c.lista(), &[[10.0, 20.0, 30.0, 0.0]]);
        assert!(!c.set("spawn", "1"));
        c.set("spawn_espera", "999");
        assert_eq!(c.espera_s, 10);
    }

    #[test]
    fn padrao_so_com_servidor() {
        let mut c = Config::default();
        assert!(c.ativo(true) && !c.ativo(false));
        c.set("spawn_padrao", "0");
        assert!(!c.ativo(true));
    }

    #[test]
    fn relogio() {
        let c = Config::default();
        let mut r = Relogio::default();
        assert_eq!(r.tick(&c, true, false, 0, 1), None, "sem jogador nao conta");
        assert_eq!(r.tick(&c, true, true, 1_000, 1), None);
        assert_eq!(r.tick(&c, true, true, 10_999, 1), None);
        let p = r.tick(&c, true, true, 11_000, 1).unwrap();
        assert!(PONTOS_PADRAO.contains(&p));
        assert_eq!(r.tick(&c, true, true, 20_000, 1), None, "uma vez so");
        let mut r2 = Relogio::default();
        r2.tick(&c, true, true, 0, 1);
        r2.servidor_mandou();
        assert_eq!(r2.tick(&c, true, true, 60_000, 1), None, "servidor mandou: padrao nao age");
        let mut r3 = Relogio::default();
        r3.tick(&c, false, true, 0, 1);
        assert_eq!(r3.tick(&c, false, true, 60_000, 1), None, "sem servidor nao age");
    }

    #[test]
    fn escolhe_varia() {
        let l = &PONTOS_PADRAO;
        let mut vistos = std::collections::HashSet::new();
        for s in 0..200u64 {
            vistos.insert(escolher(l, s).unwrap()[0].to_bits());
        }
        assert!(vistos.len() >= 5);
        assert_eq!(escolher(&[], 3), None);
    }
}
