//! Client chat: history kept for display and the text rules shared with the `online/` server.
//! There is no in-game overlay in this client (no measured way to draw in the game yet), so the
//! history is shown through the console log and the `sixm-chat.txt` file next to the DLL, and
//! input arrives as `N say <text>` / `N /command` lines in `sixm-cmd.txt`.

use std::collections::VecDeque;

/// `kMaxChatBytes` in `online/net/protocol.h`.
pub const MAX_CHAT_BYTES: usize = 200;
/// Sender id the `online/` server uses for its own messages (`kServerId` in server.cpp).
pub const SERVER_ID: u16 = 0xFFFF;
pub const HISTORY_LINES: usize = 100;

/// Removes control characters and cuts to `MAX_CHAT_BYTES` without splitting a UTF-8 character,
/// the same as the server does. Empty result means nothing to send.
pub fn clean(text: &str) -> String {
    let mut out: String = text.chars().filter(|c| !c.is_control()).collect();
    let out_trim = out.trim();
    if out_trim.len() != out.len() {
        out = out_trim.to_string();
    }
    if out.len() > MAX_CHAT_BYTES {
        let mut n = MAX_CHAT_BYTES;
        while !out.is_char_boundary(n) {
            n -= 1;
        }
        out.truncate(n);
    }
    out
}

#[derive(Default)]
pub struct History {
    lines: VecDeque<String>,
}

impl History {
    pub fn push(&mut self, line: String) {
        if self.lines.len() == HISTORY_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }

    pub fn lines(&self) -> impl Iterator<Item = &String> {
        self.lines.iter()
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The whole history as text, oldest first, one message per line.
    pub fn render(&self) -> String {
        let mut s = String::new();
        for l in &self.lines {
            s.push_str(l);
            s.push('\n');
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_strips_and_cuts_on_char_boundary() {
        assert_eq!(clean("  oi\u{1}  "), "oi");
        let long = format!("{}ção", "x".repeat(MAX_CHAT_BYTES - 1));
        assert_eq!(clean(&long), "x".repeat(MAX_CHAT_BYTES - 1));
        assert_eq!(clean("\n\t"), "");
    }

    #[test]
    fn history_keeps_last_lines() {
        let mut h = History::default();
        for i in 0..HISTORY_LINES + 5 {
            h.push(format!("m{i}"));
        }
        assert_eq!(h.len(), HISTORY_LINES);
        assert_eq!(h.lines().next().unwrap(), "m5");
        assert!(h.render().ends_with(&format!("m{}\n", HISTORY_LINES + 4)));
    }
}
