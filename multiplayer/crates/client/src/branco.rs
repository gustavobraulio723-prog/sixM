//! `mundo_branco = 1`: "blank world" the FiveM way. OFF by default. NOTHING here has run in the game.
//!
//! FiveM (scrEngine.cpp) stops every stock script with one hook and hosts its own script threads.
//! Our equivalent, built only from measured pieces:
//! - [file] every script start goes through ONE slot, RVA 0x06C32278 (`game::scripts::START_SLOT`), which
//!   the game fills with 0x029DE990 at start-up. Our function sits in it and refuses every start that is
//!   not in the allowlist (`cru_bloquear = 4`, list `cru_permitir`, default `cru::PERMITIR_PADRAO`).
//!   Returning 0 is what the game's own function does for a script that is not loaded.
//! - NEW here: the slot is taken as soon as the game has written it (`mundo_branco_cedo`), from the client
//!   thread, not on the first script tick with a player. So starts that happen while the game boots are
//!   seen (and, with `mundo_branco_cedo = 2`, refused). Until now they were only killed afterwards.
//! - Scripts already running are asked to leave, then terminated after 5 s (`cru_matar_jeito = 2`).
//! - story000 stays: our natives run inside its thread (hook.rs). [unknown] how to create a thread of our
//!   own (PLANO P6) and how to stop story000's logic without killing it. Recipes: `docs/mundo-branco.md`.
//! - The rest is the existing measured modules switched on together: cru (phone, missions, blips, HUD,
//!   events, police, traffic), zerado (no switch/ability, clean ped), sem_autosave = 2.
//! - Spawn point: the server sends `__lv:teleport` / `__lv:respawn` (already handled in win.rs).
//!
//! The preset only fills keys at their defaults; a key written in `sixm.ini` wins (except `cru` and
//! `cru_bloquear`, which ARE the mode).

/// `mundo_branco*` keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// `mundo_branco = 0|1` (default 0).
    pub ligado: bool,
    /// `mundo_branco_cedo = 0|1|2` (default 1). 0 = slot taken on the first tick with a player (old cru way).
    /// 1 = taken as soon as the game writes it; starts before the player exists are only LOGGED (measures
    /// the boot set), refused from the first tick with a player on. 2 = refused from the boot on.
    pub cedo: u8,
    /// `mundo_branco_transito = 0|1|2` (default 1): level of `cru_transito` the preset uses (0 = keep the
    /// game's traffic and peds).
    pub transito: u8,
    /// `mundo_branco_atividades = 0|1` (default 0): lojas/casas/interacoes/eventos do mundo (atividades.rs).
    pub atividades: u8,
    /// v106 `mundo_branco_blips = 0|1` (default 0): o story000 não cria ícones (atividades.rs, BLIPS).
    pub blips: u8,
    /// v106 `mundo_branco_atividades_cedo = 0|1` (default 0): atividades/blips entram 3 s depois de a abertura
    /// ser encerrada (cru::ABERTURA_ENCERRAR), sem esperar o "jogador pronto" (que nos logs v100c..v105c nunca
    /// veio e caía nos 60 s; atividades entravam 50..60 s depois da abertura).
    pub cedo_atividades: u8,
    /// v108 `mundo_branco_ui_historia = 0|1` (default 0): UI/tutorial/prompts/interações/colecionáveis/pesca e avisos
    /// de HUD do story000 (atividades.rs, UI_HISTORIA + UI_ZERO). Entra no momento em que a abertura é encerrada.
    pub ui_historia: u8,
}

impl Default for Config {
    fn default() -> Self {
        Config { ligado: false, cedo: 1, transito: 1, atividades: 0, blips: 0, cedo_atividades: 0, ui_historia: 0 }
    }
}

impl Config {
    /// Returns false when the key is not ours or the value is bad (a bad value changes nothing).
    pub fn set(&mut self, k: &str, v: &str) -> bool {
        let Ok(n) = v.trim().parse::<u8>() else { return false };
        match k {
            "mundo_branco" if n <= 1 => self.ligado = n == 1,
            "mundo_branco_cedo" if n <= 2 => self.cedo = n,
            "mundo_branco_transito" if n <= 2 => self.transito = n,
            "mundo_branco_atividades" if n <= 1 => self.atividades = n,
            "mundo_branco_blips" if n <= 1 => self.blips = n,
            "mundo_branco_atividades_cedo" if n <= 1 => self.cedo_atividades = n,
            "mundo_branco_ui_historia" if n <= 1 => self.ui_historia = n,
            _ => return false,
        }
        true
    }
}

/// Applies the preset to the other modules' configs. Returns the log lines.
pub fn aplicar(b: &Config, cru: &mut crate::cru::Config, zerado: &mut crate::zerado::Config, autosave: &mut crate::autosave::Config) -> Vec<String> {
    if !b.ligado {
        return Vec::new();
    }
    cru.cru = true;
    cru.bloquear = 4;
    if cru.matar_modo == 0 {
        cru.matar_modo = 1;
    }
    if cru.matar_jeito == 0 {
        cru.matar_jeito = 2;
    }
    for (i, (r, _)) in crate::cru::RECURSOS.iter().enumerate() {
        if cru.niveis[i].is_none() {
            cru.niveis[i] = Some(if *r == crate::cru::Recurso::Transito { b.transito } else { 1 });
        }
    }
    zerado.ligado = true;
    if autosave.nivel == 0 {
        autosave.nivel = 2;
    }
    vec![
        format!(
            "mundo_branco: ligado (experimental, nunca rodou no jogo). Largada {}; lista branca = {}",
            match b.cedo {
                0 => "tomada no 1o tick com jogador",
                1 => "tomada assim que o jogo grava o slot; antes do jogador so LOG",
                _ => "tomada assim que o jogo grava o slot e ja RECUSA desde o boot",
            },
            if cru.permitir.is_empty() { "padrao (cru::PERMITIR_PADRAO)" } else { "cru_permitir" }
        ),
        format!("mundo_branco: {}; zerado 1; sem_autosave {}", cru.descrever(), autosave.nivel),
        "mundo_branco: o ponto de nascer vem do servidor (__lv:teleport / __lv:respawn)".into(),
    ]
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn chaves() {
        let mut c = Config::default();
        assert!(!c.ligado && c.cedo == 1 && c.transito == 1);
        assert!(c.set("mundo_branco", "1") && c.ligado);
        assert!(c.set("mundo_branco_cedo", "2") && c.cedo == 2);
        assert!(!c.set("mundo_branco_cedo", "3") && c.cedo == 2);
        assert!(!c.set("mundo_branco", "x") && c.ligado);
        assert!(c.set("mundo_branco_transito", "0") && c.transito == 0);
        assert!(!c.set("outra", "1"));
        assert!(c.set("mundo_branco_blips", "1") && c.blips == 1);
        assert!(!c.set("mundo_branco_blips", "2") && c.blips == 1);
        assert!(c.set("mundo_branco_atividades_cedo", "1") && c.cedo_atividades == 1);
        assert!(c.set("mundo_branco_ui_historia", "1") && c.ui_historia == 1);
    }

    #[test]
    fn desligado_nao_mexe() {
        let (mut cru, mut z, mut a) = (crate::cru::Config::default(), crate::zerado::Config::default(), crate::autosave::Config::default());
        assert!(aplicar(&Config::default(), &mut cru, &mut z, &mut a).is_empty());
        assert_eq!(cru, crate::cru::Config::default());
        assert!(!z.ligado && a.nivel == 0);
    }

    #[test]
    fn preset_e_chave_explicita_ganha() {
        let b = Config { ligado: true, cedo: 1, transito: 0, ..Config::default() };
        let mut cru = crate::cru::Config::default();
        assert!(cru.set("cru_hud", "2") && cru.set("cru_matar_jeito", "1"));
        let (mut z, mut a) = (crate::zerado::Config::default(), crate::autosave::Config::default());
        let l = aplicar(&b, &mut cru, &mut z, &mut a);
        assert!(!l.is_empty());
        assert!(cru.cru && cru.lista_branca() && cru.matar_modo == 1 && cru.matar_jeito == 1);
        assert_eq!(cru.nivel(crate::cru::Recurso::Hud), 2);
        assert_eq!(cru.nivel(crate::cru::Recurso::Missoes), 1);
        assert_eq!(cru.nivel(crate::cru::Recurso::Transito), 0);
        assert!(z.ligado && a.nivel == 2);
        // story000 always allowed; mission scripts measured as missions are not.
        assert!(!cru.alvo(crate::cru::joaat("story000")) && cru.alvo(crate::cru::joaat("vehicleracing")));
    }
}
