//! Sync v2 do cliente: o SERVIDOR é a autoridade (formato em `online/net/sync2.h`, lógica em
//! `online/server/authority.h`).
//!
//! Quem decide é o dono do servidor (`"sync": 2` no server.json), nunca o jogador: o cliente sempre manda
//! `V2Hello`; servidor antigo ou sem v2 ignora e nada muda. Com o `__v2:welcome`:
//! - as regras (tickRate, velocidades, combate...) vêm do servidor e ficam em `Estado::regras`; mudam em
//!   tempo real com `__v2:config` (console `syncset` do servidor);
//! - o OneSync liga sozinho (veículos são entidades do servidor; o caminho `carros_jogadores` deixa de ser
//!   necessário porque carros ocupados também vão pela rede);
//! - `V2Correct` (posição recusada) vira um `__lv:teleport` local: a mesma rotina que o jogo já usa para
//!   o teleporte do servidor reconcilia o jogador local (natives já medidas; nada novo aqui);
//! - o assento é pedido ao servidor (`__v2:seat`) quando o OneSync diz que estamos dirigindo um carro de rede;
//! - state bags e dimensão ficam guardados aqui (API: `bag`, `bucket`, `regras`).
//! Os jogadores remotos continuam interpolados por `proto::interp` em `puppet.rs`.

use std::collections::BTreeMap;
use std::sync::Mutex;

pub const MSG_HELLO: u8 = 21;
pub const MSG_CORRECT: u8 = 22;
pub const PROTO: u8 = 1;
pub const NO_VEHICLE: u16 = 0xFFFF;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Estado {
    /// O servidor confirmou o v2.
    pub ligado: bool,
    pub bucket: u32,
    /// Regras do dono do servidor (JSON do welcome/config).
    pub regras: serde_json::Value,
    /// bag -> chave -> (valor JSON, versão)
    pub bags: BTreeMap<String, BTreeMap<String, (serde_json::Value, u32)>>,
    /// jogador -> (veículo, assento)
    pub assentos: BTreeMap<u16, (u16, i32)>,
    pub correcoes: u64,
}

static ESTADO: Mutex<Option<Estado>> = Mutex::new(None);

fn com<R>(f: impl FnOnce(&mut Estado) -> R) -> R {
    let mut g = ESTADO.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Estado::default))
}

/// Valor de um state bag ("global", "player:3", "entity:32768").
pub fn bag(bag: &str, key: &str) -> Option<serde_json::Value> {
    com(|e| e.bags.get(bag).and_then(|b| b.get(key)).map(|v| v.0.clone()))
}
pub fn bucket() -> u32 {
    com(|e| e.bucket)
}
pub fn ligado() -> bool {
    com(|e| e.ligado)
}
pub fn regras() -> serde_json::Value {
    com(|e| e.regras.clone())
}
pub fn reset() {
    com(|e| *e = Estado::default());
}

/// Correção do servidor: (clientTime recusado, motivo, posição, heading, velocidade, veículo, assento).
#[derive(Debug, Clone, PartialEq)]
pub struct Correcao {
    pub client_time: u32,
    pub motivo: u8,
    pub pos: [f32; 3],
    pub heading: f32,
    pub vel: [f32; 3],
    pub veiculo: u16,
    pub assento: i8,
}

pub fn parse_correcao(b: &[u8]) -> Option<Correcao> {
    if b.len() < 4 + 1 + 28 + 2 + 1 {
        return None;
    }
    let f = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let c = Correcao {
        client_time: u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        motivo: b[4],
        pos: [f(5), f(9), f(13)],
        heading: f(17),
        vel: [f(21), f(25), f(29)],
        veiculo: u16::from_le_bytes([b[33], b[34]]),
        assento: b[35] as i8,
    };
    (c.pos.iter().all(|v| v.is_finite() && v.abs() < 1.0e6) && c.heading.is_finite()).then_some(c)
}

/// Evento `__v2:*` do servidor. Devolve true se era do v2 (welcome = liga o OneSync na sessão).
pub fn on_event(name: &str, args: &str) -> bool {
    if !name.starts_with("__v2:") {
        return false;
    }
    let Ok(serde_json::Value::Array(a)) = serde_json::from_str::<serde_json::Value>(args) else { return true };
    let n = |i: usize| a.get(i).and_then(|v| v.as_i64());
    com(|e| match name {
        "__v2:welcome" => {
            e.ligado = n(0) == Some(PROTO as i64);
            e.bucket = n(2).unwrap_or(0) as u32;
            e.regras = a.get(3).cloned().unwrap_or_default();
        }
        "__v2:config" => e.regras = a.first().cloned().unwrap_or_default(),
        "__v2:bucket" => {
            e.bucket = n(0).unwrap_or(0) as u32;
            e.bags.retain(|k, _| k == "global"); // o servidor manda de novo o que se vê na dimensão nova
            e.assentos.clear();
        }
        "__v2:bag" => {
            let (Some(bag), Some(key)) = (a.first().and_then(|v| v.as_str()), a.get(1).and_then(|v| v.as_str())) else { return };
            let ver = n(3).unwrap_or(0) as u32;
            let b = e.bags.entry(bag.to_string()).or_default();
            if b.get(key).is_some_and(|old| old.1 > ver) {
                return; // chegou fora de ordem
            }
            match a.get(2) {
                Some(serde_json::Value::Null) | None => {
                    b.remove(key);
                }
                Some(v) => {
                    b.insert(key.to_string(), (v.clone(), ver));
                }
            }
        }
        "__v2:bagdrop" => {
            if let Some(bag) = a.first().and_then(|v| v.as_str()) {
                e.bags.remove(bag);
            }
        }
        "__v2:seat" => {
            let (Some(p), Some(v), Some(s)) = (n(0), n(1), n(2)) else { return };
            if s < 0 {
                e.assentos.remove(&(p as u16));
            } else {
                e.assentos.insert(p as u16, (v as u16, s as i32));
            }
        }
        _ => {}
    });
    true
}

pub fn contar_correcao() {
    com(|e| e.correcoes += 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correcao_layout_igual_ao_servidor() {
        let mut b = Vec::new();
        b.extend_from_slice(&7u32.to_le_bytes());
        b.push(1);
        for v in [1.0f32, 2.0, 3.0, 90.0, 0.0, 0.0, 0.0] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&0xFFFFu16.to_le_bytes());
        b.push(0xFF);
        let c = parse_correcao(&b).unwrap();
        assert_eq!((c.client_time, c.motivo, c.pos, c.heading, c.veiculo, c.assento), (7, 1, [1.0, 2.0, 3.0], 90.0, NO_VEHICLE, -1));
        assert!(parse_correcao(&b[..10]).is_none());
    }

    #[test]
    fn eventos_do_servidor() {
        reset();
        assert!(!on_event("__lv:teleport", "[1,2,3]"));
        assert!(on_event("__v2:welcome", r#"[1,30,0,{"tickRate":30,"footSpeed":15}]"#));
        assert!(ligado() && regras()["footSpeed"] == 15);
        on_event("__v2:config", r#"[{"tickRate":60}]"#);
        assert_eq!(regras()["tickRate"], 60);
        on_event("__v2:bag", r#"["global","clima","chuva",2]"#);
        on_event("__v2:bag", r#"["global","clima","sol",1]"#); // velho: ignora
        assert_eq!(bag("global", "clima"), Some(serde_json::json!("chuva")));
        on_event("__v2:bag", r#"["global","clima",null,3]"#);
        assert_eq!(bag("global", "clima"), None);
        on_event("__v2:seat", "[3,32768,0]");
        assert_eq!(com(|e| e.assentos.get(&3).copied()), Some((32768, 0)));
        on_event("__v2:bucket", "[7]");
        assert_eq!(bucket(), 7);
        reset();
    }
}
