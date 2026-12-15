//! Client chat: history kept for display and the text rules shared with the `online/` server.
//! There is no in-game overlay in this client (no measured way to draw in the game yet), so the
//! history is shown through the console log and the `sixm-chat.txt` file next to the DLL, and
//! input arrives as `N say <text>` / `N /command` lines in `sixm-cmd.txt`. `6M-chat.exe`
//! (`online/chat/overlay_win.cpp`, started by sixm-play) is a separate window over the game that
//! shows that file and writes those lines; it does not touch the game process.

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
    /// Lines pushed since the start (the in-game chat reads the new ones).
    pushed: u64,
}

impl History {
    pub fn push(&mut self, line: String) {
        if self.lines.len() == HISTORY_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
        self.pushed += 1;
    }

    /// Lines pushed after `seen` (a value of [`History::pushed`]), oldest first.
    pub fn since(&self, seen: u64) -> impl Iterator<Item = &String> {
        let new = (self.pushed - seen.min(self.pushed)).min(self.lines.len() as u64) as usize;
        self.lines.iter().skip(self.lines.len() - new)
    }

    pub fn pushed(&self) -> u64 {
        self.pushed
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

/// Text of a `chat:addMessage` server event (the FiveM-style message scripts send to one player):
/// args JSON is `[{"color":[r,g,b],"args":["author","text"]}]` or `[{"args":["text"]}]`.
/// Returns "author: text" (or just the text), cleaned. None when there is no string to show.
pub fn from_add_message(args_json: &str) -> Option<String> {
    let at = args_json.find("\"args\"")?;
    let rest = &args_json[at + 6..];
    let open = rest.find('[')?;
    if !rest[..open].trim_start().starts_with(':') || !rest[..open].trim_start()[1..].trim().is_empty() {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    let mut chars = rest[open + 1..].chars();
    loop {
        match chars.next()? {
            ']' => break,
            '"' => {
                let mut out = String::new();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => match chars.next()? {
                            'n' | 'r' | 't' => out.push(' '),
                            'u' => {
                                let hex: String = (0..4).filter_map(|_| chars.next()).collect();
                                out.push(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).unwrap_or('?'));
                            }
                            c => out.push(c),
                        },
                        c => out.push(c),
                    }
                }
                parts.push(out);
            }
            _ => {} // commas, spaces, non-string items
        }
        if parts.len() == 2 {
            break;
        }
    }
    let line = match parts.as_slice() {
        [author, text] if !author.is_empty() => format!("{author}: {text}"),
        [_, text] | [text] => text.clone(),
        _ => return None,
    };
    let line = clean(&line);
    (!line.is_empty()).then_some(line)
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

    #[test]
    fn add_message_event_becomes_a_chat_line() {
        assert_eq!(from_add_message(r#"[{"args":["Base","Personagem criado!"],"color":[255,95,162]}]"#).as_deref(), Some("Base: Personagem criado!"));
        assert_eq!(from_add_message(r#"[{"color":[1,2,3],"args":["s\u00f3 texto \"x\""]}]"#).as_deref(), Some("só texto \"x\""));
        assert_eq!(from_add_message(r#"[{"args":[]}]"#), None);
        assert_eq!(from_add_message(r#"[{"color":[1,2,3]}]"#), None);
        assert_eq!(from_add_message(r#"[{"args":["a","b"#), None, "truncated");
    }
}
