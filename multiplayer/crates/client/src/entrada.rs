//! "Entrada direta": put the player straight into the map, FiveM style, without the save menu,
//! story intro or cutscenes. OFF by default (`entrada = 0` in `sixm.ini`).
//!
//! What exists today (see `multiplayer/docs/entrada-direta.md` for the full plan):
//! - Observing the game state with catalogue natives (`game::entry`): loading screen, cutscene,
//!   fade, player switch, load scene. None of these has been called by us in the game yet.
//! - Acting with what exists: SHUTDOWN_LOADING_SCREEN, STOP_PLAYER_SWITCH and the teleport that is
//!   measured (`_SET_ENTITY_COORDS_NO_OFFSET_DEFERRED`).
//!
//! DESCONHECIDO (no code, nothing guessed): how to start a session without loading a save, how to
//! stop a running cutscene (no STOP_CUTSCENE-like native in the catalogue), how to fade in (no named
//! fade-in native; `_REVOKE_SCREEN_FADE_OUT` takes a hash we do not know), what the arguments of
//! SET_PLAYER_CONTROL mean. The recipe to measure each is in the document.
//!
//! This file has no game or Windows code: it decides, `win.rs` calls the natives.

/// `entrada` in `sixm.ini`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    /// Nothing is called (default).
    #[default]
    Off,
    /// `entrada = 1`: only the read-only state natives are called; changes are written to the log.
    Observe,
    /// `entrada = 2`: observe, plus close the loading screen, stop a player switch and move the
    /// player to `entrada_pos` once. Experimental, never run in the game.
    Act,
}

impl Mode {
    pub fn parse(v: &str) -> Option<Mode> {
        match v.trim() {
            "0" => Some(Mode::Off),
            "1" => Some(Mode::Observe),
            "2" => Some(Mode::Act),
            _ => None,
        }
    }
}

/// `entrada_pos = x, y, z` (metres, z up).
pub fn parse_pos(v: &str) -> Option<[f32; 3]> {
    let p: Vec<f32> = v.split(',').map(|s| s.trim().parse::<f32>().ok().filter(|f| f.is_finite())).collect::<Option<_>>()?;
    (p.len() == 3).then(|| [p[0], p[1], p[2]])
}

/// One reading of the game state. `None` = that native was not answered (no script tick took it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Obs {
    pub loading_screen: Option<bool>,
    pub initial_loading_screen: Option<bool>,
    pub cutscene: Option<bool>,
    pub faded_in: Option<bool>,
    pub faded_out: Option<bool>,
    pub switch_in_progress: Option<bool>,
    pub load_scene_loaded: Option<bool>,
    pub first_session: Option<bool>,
    /// From our own memory read (game::local_ped + read_position), not a native.
    pub player_position: bool,
}

impl Obs {
    pub fn describe(&self) -> String {
        let b = |v: Option<bool>| match v {
            Some(true) => "1",
            Some(false) => "0",
            None => "?",
        };
        format!(
            "loading={} initial_loading={} cutscene={} faded_in={} faded_out={} switch={} load_scene_loaded={} first_session={} player={}",
            b(self.loading_screen),
            b(self.initial_loading_screen),
            b(self.cutscene),
            b(self.faded_in),
            b(self.faded_out),
            b(self.switch_in_progress),
            b(self.load_scene_loaded),
            b(self.first_session),
            if self.player_position { 1 } else { 0 }
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    ShutdownLoadingScreen,
    StopPlayerSwitch,
    Teleport([f32; 3]),
}

/// Decides what to do with each reading. Every action happens at most once per client load,
/// so a wrong guess cannot loop.
#[derive(Debug, Default)]
pub struct Plan {
    pub mode: Mode,
    pub pos: Option<[f32; 3]>,
    shutdown_done: bool,
    switch_done: bool,
    teleport_done: bool,
    last: Option<Obs>,
}

impl Plan {
    pub fn new(mode: Mode, pos: Option<[f32; 3]>) -> Plan {
        Plan { mode, pos, ..Default::default() }
    }

    /// Returns the log line when the state changed since the last reading.
    pub fn changed(&mut self, obs: &Obs) -> Option<String> {
        if self.last.as_ref() == Some(obs) {
            return None;
        }
        self.last = Some(*obs);
        Some(format!("entrada: {}", obs.describe()))
    }

    pub fn step(&mut self, obs: &Obs) -> Vec<Action> {
        let mut out = Vec::new();
        if self.mode != Mode::Act || !obs.player_position {
            return out;
        }
        // Only once our own memory read already sees the player in the world.
        if obs.loading_screen == Some(true) && !self.shutdown_done {
            self.shutdown_done = true;
            out.push(Action::ShutdownLoadingScreen);
        }
        if obs.switch_in_progress == Some(true) && !self.switch_done {
            self.switch_done = true;
            out.push(Action::StopPlayerSwitch);
        }
        // Teleport only into a calm state: no loading screen, no cutscene, no switch.
        let calm = obs.loading_screen == Some(false) && obs.cutscene == Some(false) && obs.switch_in_progress == Some(false);
        if let (Some(p), true, false) = (self.pos, calm, self.teleport_done) {
            self.teleport_done = true;
            out.push(Action::Teleport(p));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calm() -> Obs {
        Obs {
            loading_screen: Some(false),
            cutscene: Some(false),
            switch_in_progress: Some(false),
            player_position: true,
            ..Default::default()
        }
    }

    #[test]
    fn mode_and_pos_parse() {
        assert_eq!(Mode::parse("0"), Some(Mode::Off));
        assert_eq!(Mode::parse(" 2 "), Some(Mode::Act));
        assert_eq!(Mode::parse("yes"), None);
        assert_eq!(parse_pos("1, -2.5,3"), Some([1.0, -2.5, 3.0]));
        assert_eq!(parse_pos("1,2"), None);
        assert_eq!(parse_pos("1,nan,2"), None);
    }

    #[test]
    fn off_and_observe_never_act() {
        for m in [Mode::Off, Mode::Observe] {
            let mut p = Plan::new(m, Some([1.0, 2.0, 3.0]));
            let o = Obs { loading_screen: Some(true), switch_in_progress: Some(true), ..calm() };
            assert!(p.step(&o).is_empty());
            assert!(p.step(&calm()).is_empty());
        }
    }

    #[test]
    fn act_does_each_thing_once() {
        let mut p = Plan::new(Mode::Act, Some([1.0, 2.0, 3.0]));
        assert!(p.step(&Obs { player_position: false, loading_screen: Some(true), ..Default::default() }).is_empty());
        let busy = Obs { loading_screen: Some(true), switch_in_progress: Some(true), ..calm() };
        assert_eq!(p.step(&busy), vec![Action::ShutdownLoadingScreen, Action::StopPlayerSwitch]);
        assert!(p.step(&busy).is_empty());
        assert_eq!(p.step(&calm()), vec![Action::Teleport([1.0, 2.0, 3.0])]);
        assert!(p.step(&calm()).is_empty());
    }

    #[test]
    fn no_teleport_when_state_unknown() {
        let mut p = Plan::new(Mode::Act, Some([0.0; 3]));
        assert!(p.step(&Obs { player_position: true, ..Default::default() }).is_empty());
    }

    #[test]
    fn change_log_only_on_change() {
        let mut p = Plan::new(Mode::Observe, None);
        assert!(p.changed(&calm()).is_some());
        assert!(p.changed(&calm()).is_none());
        assert!(p.changed(&Obs { cutscene: Some(true), ..calm() }).is_some());
    }
}
