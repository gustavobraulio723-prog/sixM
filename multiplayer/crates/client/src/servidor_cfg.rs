//! Configuração do DONO DO SERVIDOR (regra do produto): mundo, trânsito, primeira entrada, scripts permitidos,
//! PvP etc. vêm do servidor e passam por cima do `sixm.ini` do jogador. O `sixm.ini` do jogador fica só com
//! coisas locais (teclas, voz, gráfico, debug, endereço do servidor).
//!
//! Como chega:
//! - Evento de servidor `__lv:config` com uma lista de `"chave=valor"`, ex.:
//!   `["mundo_branco=1", "cru_transito=0", "primeira_vez_auto=1", "sem_save=1", "thread_proprio=1"]`.
//!   O dono manda isso ao jogador entrar (no `playerJoining` do recurso base) e quando quiser mudar.
//! - Chaves de tempo real valem na hora (`cru_transito`/`transito`, ver `aplicar_ao_vivo`). As de partida
//!   (`mundo_branco`, `sem_save`, `thread_proprio`, ...) precisam existir ANTES do jogo abrir: o cliente grava a
//!   última config recebida em `sixm-servidor.ini` (pasta do cliente) e na próxima abertura ela é lida DEPOIS do
//!   `sixm.ini` do jogador, então ganha.
//! - Sem servidor (nada recebido nunca): valem os padrões seguros do código.
//! Chaves que não são do dono (fora de `CHAVES`) são ignoradas, para o servidor não mexer em coisa local.

pub const ARQUIVO: &str = "sixm-servidor.ini";

/// Chaves que o servidor pode definir. Prefixos terminam em `_`.
pub const CHAVES: &[&str] = &[
    "mundo_branco", "mundo_branco_", "cru", "cru_", "zerado", "sem_autosave", "primeira_vez_auto", "thread_proprio",
    "thread_proprio_story", "sem_save", "entrada", "entrada_pos", "entrada_sessao", "combat", "combate_", "pvp", "pvp_",
    "clima", "clima_", "hora", "blips", "blip_", "icones", "icones_", "armas", "carros", "carro_", "modelo", "personagem",
    "spawn", "puppets", "menu_esc_", "pausa", "pausa_", "hud", "hud_", "onesync", "onesync_",
];

pub fn do_servidor(k: &str) -> bool {
    let k = k.trim().to_ascii_lowercase();
    CHAVES.iter().any(|c| if c.ends_with('_') { k.starts_with(c) } else { k == *c })
}

/// `__lv:config` -> linhas `chave = valor` aceitas. `None` se não é este evento.
pub fn parse_evento(nome: &str, args: &str) -> Option<Vec<(String, String)>> {
    if nome != "__lv:config" {
        return None;
    }
    let inner = args.trim().strip_prefix('[')?.strip_suffix(']')?;
    let mut out = Vec::new();
    for item in inner.split("\",") {
        let item = item.trim().trim_matches('"').trim();
        if let Some((k, v)) = item.split_once('=') {
            let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_string());
            if do_servidor(&k) && !v.contains('\n') {
                out.push((k, v));
            }
        }
    }
    Some(out)
}

/// Texto do `sixm-servidor.ini`.
pub fn arquivo(linhas: &[(String, String)]) -> String {
    let mut s = String::from("# escrito pelo multiSIX com a config do servidor (__lv:config); nao editar\n");
    for (k, v) in linhas {
        s.push_str(&format!("{k} = {v}\n"));
    }
    s
}

/// Junta o ini do jogador e o do servidor: só as chaves do servidor do arquivo dele, e depois (ganham).
pub fn juntar(jogador: &str, servidor: Option<&str>) -> String {
    let mut t = jogador.to_string();
    if let Some(s) = servidor {
        t.push('\n');
        for l in s.lines() {
            let limpa = l.split('#').next().unwrap_or("");
            if limpa.split_once('=').is_some_and(|(k, _)| do_servidor(k)) {
                t.push_str(limpa);
                t.push('\n');
            }
        }
    }
    t
}

/// O que dá para mudar sem reabrir o jogo. Devolve as linhas de log.
pub fn aplicar_ao_vivo(linhas: &[(String, String)]) -> Vec<String> {
    let mut log = Vec::new();
    for (k, v) in linhas {
        if k == "cru_transito" || k == "mundo_branco_transito" {
            if let Ok(n) = v.parse::<i32>() {
                log.push(crate::cru::definir_transito(n));
            }
        }
    }
    log
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_chaves_do_dono() {
        let l = parse_evento("__lv:config", r#"["mundo_branco=1", "cru_transito=0", "server=1.2.3.4:1", "voz_dispositivo=x"]"#).unwrap();
        assert_eq!(l, vec![("mundo_branco".into(), "1".into()), ("cru_transito".into(), "0".into())]);
        assert!(parse_evento("__lv:outro", "[]").is_none());
    }

    #[test]
    fn servidor_ganha_do_jogador() {
        let t = juntar("mundo_branco = 0\nserver = a\n", Some("mundo_branco = 1\nserver = b\n"));
        let c = crate::net::parse_ini(&t);
        assert!(c.branco.ligado);
        let sem = crate::net::parse_ini(&juntar("primeira_vez_auto = 0\n", None));
        assert!(!sem.primeira.ligado);
        assert!(crate::net::parse_ini("").primeira.ligado, "padrao seguro sem servidor");
    }
}
