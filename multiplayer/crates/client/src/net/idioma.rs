//! Idioma do jogador: inglês (padrão), português (pt-BR) ou francês.
//!
//! O launcher grava `idioma = en|pt|fr` no `mods\sixm.ini` quando o jogador escolhe (Configurações > Idioma).
//! `net::parse_ini` lê a chave e chama [`definir`]; sem a chave (ou com valor estranho) fica inglês.
//! Os scripts Lua leem com `__idioma()` (ver docs/IDIOMAS.md) e mandam ao servidor (`multisix:idioma`), que então
//! fala com cada jogador no idioma dele. As telas nativas (carregando.rs) usam [`t`].

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En = 0,
    Pt = 1,
    Fr = 2,
}

impl Lang {
    /// `en`, `pt`, `pt-BR`, `pt_br`, `fr`, `fr-FR`... (maiúsculas tanto faz). Qualquer outra coisa: `None`.
    pub fn parse(v: &str) -> Option<Lang> {
        let c: String = v.trim().chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().to_ascii_lowercase();
        match c.as_str() {
            "en" => Some(Lang::En),
            "pt" | "br" => Some(Lang::Pt),
            "fr" => Some(Lang::Fr),
            _ => None,
        }
    }
    pub fn codigo(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Pt => "pt",
            Lang::Fr => "fr",
        }
    }
}

static ATUAL: AtomicU8 = AtomicU8::new(0);

/// Idioma da sessão (chamado por `net::parse_ini` com a chave `idioma`).
pub fn definir(l: Lang) {
    ATUAL.store(l as u8, Ordering::Relaxed);
}

/// Valor da chave `idioma` do sixm.ini: válido troca, inválido volta para inglês.
pub fn definir_texto(v: &str) {
    definir(Lang::parse(v).unwrap_or_default());
}

pub fn atual() -> Lang {
    match ATUAL.load(Ordering::Relaxed) {
        1 => Lang::Pt,
        2 => Lang::Fr,
        _ => Lang::En,
    }
}

/// "en" | "pt" | "fr" (o que o Lua recebe em `__idioma()`).
pub fn codigo() -> &'static str {
    atual().codigo()
}

/// Escolhe o texto do idioma atual (telas nativas com poucos textos).
pub fn t<'a>(pt: &'a str, en: &'a str, fr: &'a str) -> &'a str {
    escolher(atual(), pt, en, fr)
}

pub fn escolher<'a>(l: Lang, pt: &'a str, en: &'a str, fr: &'a str) -> &'a str {
    match l {
        Lang::Pt => pt,
        Lang::Fr if !fr.is_empty() => fr,
        _ => en,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_aceita_variantes_e_recusa_o_resto() {
        assert_eq!(Lang::parse("en"), Some(Lang::En));
        assert_eq!(Lang::parse(" PT-BR "), Some(Lang::Pt));
        assert_eq!(Lang::parse("pt_br"), Some(Lang::Pt));
        assert_eq!(Lang::parse("fr-FR"), Some(Lang::Fr));
        assert_eq!(Lang::parse("de"), None);
        assert_eq!(Lang::parse(""), None);
    }

    #[test]
    fn escolher_usa_ingles_quando_falta_frances() {
        assert_eq!(escolher(Lang::En, "Jogar", "Play", "Jouer"), "Play");
        assert_eq!(escolher(Lang::Pt, "Jogar", "Play", "Jouer"), "Jogar");
        assert_eq!(escolher(Lang::Fr, "Jogar", "Play", "Jouer"), "Jouer");
        assert_eq!(escolher(Lang::Fr, "Jogar", "Play", ""), "Play");
        assert_eq!(Lang::Fr.codigo(), "fr");
    }
}
