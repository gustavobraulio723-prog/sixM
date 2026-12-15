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
//! Second part, `entrada_sessao` (also OFF by default): how the session itself is started. Read
//! from the executable on 2026-12-14, "measured in the file, not tested in the game": the game
//! starts content through "deeplinks" (`americas://Story000/startContent?MODE=Story000[&NEWGAME]`),
//! and `_START_NEW_STORY_MODE()` posts the NEWGAME one. See `SessionMode` and `game::session`.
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

/// `entrada_sessao` in `sixm.ini`: how the game session is started. Everything behind it was read
/// from the executable only ("measured in the file, not tested in the game"); see `game::session`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SessionMode {
    /// Nothing is read or called (default).
    #[default]
    Off,
    /// `entrada_sessao = 1`: read the game-mode manager, the deeplink manager and the save-slot
    /// count from memory and log every change. No call into the game.
    Observe,
    /// `entrada_sessao = 2`: observe, plus call `_START_NEW_STORY_MODE` once, only with 0 save slots.
    NewStory,
    /// `entrada_sessao = 3`: like 2 but also when save slots exist. A new story may autosave over
    /// them: back the saves up first.
    NewStoryEvenWithSaves,
}

impl SessionMode {
    pub fn parse(v: &str) -> Option<SessionMode> {
        match v.trim() {
            "0" => Some(SessionMode::Off),
            "1" => Some(SessionMode::Observe),
            "2" => Some(SessionMode::NewStory),
            "3" => Some(SessionMode::NewStoryEvenWithSaves),
            _ => None,
        }
    }
}

/// Decides when `_START_NEW_STORY_MODE` may be called. At most once per client load.
#[derive(Debug, Default)]
pub struct SessionPlan {
    pub mode: SessionMode,
    done: bool,
    last: Option<SessionState>,
    last_block: Option<&'static str>,
}

use crate::game::session::{hash_name, State as SessionState, HASH_STORY000};

fn dl(v: Option<(u32, u32)>) -> String {
    v.map_or("none".into(), |(ctx, h)| format!("ctx{ctx}:{h:08x}({})", hash_name(h)))
}

pub fn describe_session(s: &SessionState) -> String {
    let modes: Vec<String> = s.modes.iter().map(|h| format!("{h:08x}({})", hash_name(*h))).collect();
    format!(
        "mode={:08x}({}) prev={:08x} boot={:08x}({}) state={:?} saves={} save_at_boot={} deeplink active={} queued={} awaiting={} modes=[{}]",
        s.current,
        hash_name(s.current),
        s.previous,
        s.boot,
        hash_name(s.boot),
        s.state,
        s.save_slots,
        s.had_save_at_boot as u8,
        dl(s.active),
        dl(s.queued),
        s.awaiting as u8,
        modes.join(" ")
    )
}

impl SessionPlan {
    pub fn new(mode: SessionMode) -> SessionPlan {
        SessionPlan { mode, ..Default::default() }
    }

    /// Log line when the state changed since the last reading.
    pub fn changed(&mut self, s: &SessionState) -> Option<String> {
        if self.last.as_ref() == Some(s) {
            return None;
        }
        self.last = Some(s.clone());
        Some(format!("sessao: {}", describe_session(s)))
    }

    /// Why the call is not made now; `None` = every check passed.
    fn blocked(&self, s: &SessionState, player: bool) -> Option<&'static str> {
        if player {
            return Some("the player already exists in the world");
        }
        if s.save_slots > 0 && self.mode != SessionMode::NewStoryEvenWithSaves {
            return Some("save slots exist (entrada_sessao = 2 only acts with none)");
        }
        if !s.modes.contains(&HASH_STORY000) {
            return Some("story000 is not in the game's mode table (yet)");
        }
        if s.active.is_some() || s.queued.is_some() {
            return Some("a deeplink is already active or queued");
        }
        if s.awaiting {
            return Some("the deeplink manager refuses new requests (awaiting flag is 1)");
        }
        None
    }

    /// True = call `_START_NEW_STORY_MODE` now. The second value is a log line for a new reason
    /// the call is being held back.
    pub fn step(&mut self, s: &SessionState, player: bool) -> (bool, Option<String>) {
        if self.done || !matches!(self.mode, SessionMode::NewStory | SessionMode::NewStoryEvenWithSaves) {
            return (false, None);
        }
        match self.blocked(s, player) {
            None => {
                self.done = true;
                (true, None)
            }
            Some(why) if player => {
                // Nothing left to do for this load: a session is running.
                self.done = true;
                (false, Some(format!("sessao: no call, {why}")))
            }
            Some(why) => {
                let new = self.last_block != Some(why);
                self.last_block = Some(why);
                (false, new.then(|| format!("sessao: waiting, {why}")))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> SessionState {
        SessionState { modes: vec![HASH_STORY000], ..Default::default() }
    }

    #[test]
    fn session_mode_parses() {
        assert_eq!(SessionMode::parse("0"), Some(SessionMode::Off));
        assert_eq!(SessionMode::parse("1"), Some(SessionMode::Observe));
        assert_eq!(SessionMode::parse(" 2"), Some(SessionMode::NewStory));
        assert_eq!(SessionMode::parse("3"), Some(SessionMode::NewStoryEvenWithSaves));
        assert_eq!(SessionMode::parse("4"), None);
    }

    #[test]
    fn session_off_and_observe_never_call() {
        for m in [SessionMode::Off, SessionMode::Observe] {
            assert_eq!(SessionPlan::new(m).step(&menu(), false), (false, None));
        }
    }

    #[test]
    fn session_calls_once_when_everything_is_clear() {
        let mut p = SessionPlan::new(SessionMode::NewStory);
        assert_eq!(p.step(&menu(), false), (true, None));
        assert_eq!(p.step(&menu(), false), (false, None));
    }

    #[test]
    fn session_holds_back_and_says_why_once() {
        let mut p = SessionPlan::new(SessionMode::NewStory);
        let cases = [
            SessionState { save_slots: 2, ..menu() },
            SessionState { modes: vec![], ..menu() },
            SessionState { active: Some((0, HASH_STORY000)), ..menu() },
            SessionState { awaiting: true, ..menu() },
            SessionState { queued: Some((0, HASH_STORY000)), ..menu() },
        ];
        for c in &cases {
            let (call, why) = p.step(c, false);
            assert!(!call && why.is_some(), "{c:?}");
            assert_eq!(p.step(c, false), (false, None));
        }
        // still allowed afterwards, when the state clears
        assert!(p.step(&menu(), false).0);
    }

    #[test]
    fn session_with_saves_needs_mode_3() {
        let saves = SessionState { save_slots: 1, ..menu() };
        assert!(!SessionPlan::new(SessionMode::NewStory).step(&saves, false).0);
        assert!(SessionPlan::new(SessionMode::NewStoryEvenWithSaves).step(&saves, false).0);
    }

    #[test]
    fn session_never_calls_once_the_player_exists() {
        let mut p = SessionPlan::new(SessionMode::NewStoryEvenWithSaves);
        let (call, why) = p.step(&menu(), true);
        assert!(!call && why.is_some());
        assert_eq!(p.step(&menu(), false), (false, None));
    }

    #[test]
    fn session_log_only_on_change() {
        let mut p = SessionPlan::new(SessionMode::Observe);
        let line = p.changed(&menu()).unwrap();
        assert!(line.contains("5b5eeffe(story000)") && line.contains("saves=0"), "{line}");
        assert!(p.changed(&menu()).is_none());
        assert!(p.changed(&SessionState { save_slots: 1, ..menu() }).is_some());
    }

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
