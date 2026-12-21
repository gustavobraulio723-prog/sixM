//! `sixm-play.exe [-connect host:port] [-name player] [-vodka <folder>] [-gamepath <folder>] [-online]
//!                [-password <senha>] [-charname <personagem>] [-character <id>] [-license <licença>]`
//!
//! 1. Finds the VODKA folder (the one with `vodka-launcher.exe` and `mods\sixm_client.dll`).
//! 2. Writes the server, player name and chosen character (`personagem`) into `mods\sixm.ini`,
//!    keeping every other line. The server password goes to `mods\sixm-senha.txt`, which the
//!    client reads once and deletes (no password: a leftover file is deleted here).
//!    `-license` and `-character` are accepted and not used: the client reads the launcher's
//!    licence file itself (`conta.rs`), and the character is found on the server by name.
//! 3. Starts `vodka-launcher.exe --play`: VODKA's quick play (0.7.2 and newer) starts the game
//!    with the settings saved in VODKA and opens no launcher window unless the start fails.
//! 4. Starts `6M-chat.exe` (the chat window over the game, `online/chat/overlay_win.cpp`) when it
//!    is beside this program, in the VODKA folder or one level above it (the installer's `{app}`),
//!    with `-mods`, `-vodka` and `-gamepath`. It is a separate window that reads `mods\sixm-chat.txt`
//!    and writes `mods\sixm-cmd.txt`; it does not touch the game process.
//!
//! 5. Story save: the game counts saves at start-up (0x01B6B6B0, see docs/entrada-direta.md); with a
//!    save it boots story000 "continue" straight to the map, with none it plays the prologue. A save
//!    copied from another player is rejected by the game (seen in the 2-player test), so saves are
//!    NEVER copied (`save_base` is gone). A player with no save still connects: the server turns on
//!    `sem_save` through `__lv:config`. The result is only logged in `mods\sixm-play-save.txt`.
//!
//! 6. VODKA's `bindings.ini` (in the `-gamepath` folder, and in VODKA's data folder if one is
//!    there) gets `DpadUp = none` (arrow-up = d-pad up opens the GTA VI phone) and `Right` removed from
//!    `DpadRight` (arrow-right switches to Lucia); blocking inside the game does not work (measured:
//!    phone not seen by IS_CONTROL_JUST_PRESSED, STOP_PLAYER_SWITCH freezes ~30 s). Only those lines
//!    change; a one-time copy `bindings-backup-multisix.ini` is kept. No file: nothing (VODKA
//!    writes its defaults on the first run; the next start patches them).
//!
//! The argument names are the ones the repository's launcher passes (`launchArgs` in
//! `launcher.config.json`). `-online` is accepted and not used; `-gamepath` is only used for
//! `bindings.ini` (the game itself starts from the folder already chosen in VODKA).
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::{Path, PathBuf};

mod janela;
mod prefetch;

#[derive(Debug, Default, PartialEq)]
struct Args {
    server: Option<String>,
    name: Option<String>,
    vodka: Option<PathBuf>,
    password: Option<String>,
    charname: Option<String>,
    gamepath: Option<PathBuf>,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut out = Args::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |what: &str| it.next().cloned().ok_or(format!("{what} needs a value"));
        match a.trim_start_matches('-').to_ascii_lowercase().as_str() {
            "connect" => out.server = Some(value("-connect")?),
            "name" => out.name = Some(value("-name")?),
            "vodka" => out.vodka = Some(PathBuf::from(value("-vodka")?)),
            "gamepath" => {
                let g = value("-gamepath")?;
                out.gamepath = (!g.is_empty()).then(|| PathBuf::from(g));
            }
            "password" => out.password = Some(value("-password")?),
            "charname" => out.charname = Some(value("-charname")?),
            "license" | "character" => {
                value(a)?;
            }
            "online" => {}
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if let Some(s) = &out.server {
        let ok = s.rsplit_once(':').is_some_and(|(h, p)| !h.is_empty() && p.parse::<u16>().is_ok_and(|p| p != 0));
        if !ok || s.contains(['\r', '\n', '#', ' ']) {
            return Err(format!("-connect must be host:port, got {s:?}"));
        }
    }
    if let Some(n) = &out.name {
        if n.is_empty() || n.len() > 24 || n.contains(['\r', '\n', '#', '=']) {
            return Err(format!("-name is not usable: {n:?}"));
        }
    }
    if let Some(n) = &out.charname {
        if n.trim().is_empty() || n.chars().count() > 40 || n.contains(['\r', '\n', '#', '=']) {
            return Err(format!("-charname is not usable: {n:?}"));
        }
    }
    if let Some(p) = &out.password {
        if p.len() > 255 || p.contains(['\r', '\n']) {
            return Err("-password is not usable (line break or longer than 255)".into());
        }
    }
    Ok(out)
}

/// Sets `server` and `name` in the ini text. An existing key keeps its place; a missing one is
/// appended. Comments and every other key are kept as they are.
#[cfg(test)]
fn update_ini(text: &str, server: Option<&str>, name: Option<&str>) -> String {
    update_ini_keys(text, &[("server", server), ("name", name)])
}

/// Same, for any keys: each `Some` value replaces (or appends) its key.
fn update_ini_keys(text: &str, keys: &[(&str, Option<&str>)]) -> String {
    let mut wanted: Vec<(&str, Option<&str>, bool)> = keys.iter().map(|(k, v)| (*k, *v, false)).collect();
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let key = line.split('#').next().unwrap_or("").split_once('=').map(|(k, _)| k.trim().to_ascii_lowercase());
        let slot = wanted.iter_mut().find(|(k, v, _)| v.is_some() && key.as_deref() == Some(*k));
        match slot {
            Some((k, Some(v), done)) => {
                if !*done {
                    lines.push(format!("{k} = {v}"));
                    *done = true;
                }
            }
            _ => lines.push(line.to_string()),
        }
    }
    for (k, v, done) in wanted {
        if let (Some(v), false) = (v, done) {
            lines.push(format!("{k} = {v}"));
        }
    }
    let mut out = lines.join("\r\n");
    out.push_str("\r\n");
    out
}

fn is_vodka_dir(dir: &Path) -> bool {
    dir.join("vodka-launcher.exe").is_file() && dir.join("vodka.exe").is_file()
}

/// Where VODKA is: the folder given, else beside this program, else one level up (this program
/// sitting in `mods`), else the 6M installer's folder (`{app}\jogo`, `installer/6M.iss`, default
/// `%LOCALAPPDATA%\Programs\6M\jogo`), else VODKA's own default install folder.
fn find_vodka(given: Option<&Path>, exe_dir: &Path, local_app_data: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    candidates.extend(given.map(Path::to_path_buf));
    candidates.push(exe_dir.to_path_buf());
    candidates.extend(exe_dir.parent().map(Path::to_path_buf));
    candidates.extend(local_app_data.map(|l| l.join("Programs").join("6M").join("jogo")));
    candidates.extend(local_app_data.map(|l| l.join("VODKA")));
    candidates.into_iter().find(|c| is_vodka_dir(c))
}

/// `chat_janela = 1` in sixm.ini: also start the separate chat window.
fn wants_chat_window(ini: &str) -> bool {
    ini.lines().any(|l| {
        let l = l.trim();
        l.split_once('=').is_some_and(|(k, v)| k.trim() == "chat_janela" && v.trim() == "1")
    })
}

/// `6M-chat.exe` beside this program, in the VODKA folder or in the folder above it.
fn find_chat(exe_dir: &Path, vodka: &Path) -> Option<PathBuf> {
    let mut dirs = vec![exe_dir.to_path_buf(), vodka.to_path_buf()];
    dirs.extend(vodka.parent().map(Path::to_path_buf));
    dirs.into_iter().map(|d| d.join("6M-chat.exe")).find(|p| p.is_file())
}

fn chat_args(vodka: &Path, gamepath: Option<&Path>) -> Vec<std::ffi::OsString> {
    let mut a: Vec<std::ffi::OsString> = vec!["-mods".into(), vodka.join("mods").into_os_string(), "-vodka".into(), vodka.as_os_str().to_owned()];
    if let Some(g) = gamepath {
        a.push("-gamepath".into());
        a.push(g.as_os_str().to_owned());
    }
    a
}

/// Versao obrigatoria: antes de abrir o jogo, o `sixm-core.bin` da pasta mods precisa ser o oficial (lista assinada do 6M-Setup, hosting/setup-manifest.json
/// no GitHub). Se for outro, baixa. Se nao der (sem internet, download corrompido), NAO abre o jogo.
/// `versao_obrigatoria = 0` no sixm.ini desliga (desenvolvimento).
fn garantir_versao_oficial(mods: &Path) -> Result<(), String> {
    let ini = std::fs::read_to_string(mods.join("sixm.ini")).unwrap_or_default();
    let mut cfg = sixm_update::Config::default();
    if let Some(v) = ini_value(&ini, "versao_obrigatoria") {
        cfg.set("versao_obrigatoria", v);
    }
    if !cfg.obrigatoria {
        return Ok(());
    }
    #[cfg(windows)]
    {
        let espera = |i: u32| std::thread::sleep(std::time::Duration::from_secs([2u64, 4, 8, 15, 30, 30, 30][i.min(6) as usize]));
        match sixm_update::garantir_versao(&sixm_update::winhttp::WinHttp, mods, None, 8, &espera) {
            sixm_update::Gate::Liberado { .. } | sixm_update::Gate::Atualizado { .. } => Ok(()),
            sixm_update::Gate::Bloqueado(motivo) => Err(format!(
                "O 6M so abre com a versao mais nova e nao consegui deixar o jogo nela.\n\n{motivo}\n\nConfira a internet e tente de novo."
            )),
        }
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

fn run(args: &[String]) -> Result<String, String> {
    let args = parse_args(args)?;
    let exe = std::env::current_exe().map_err(|e| format!("cannot find my own path: {e}"))?;
    let exe_dir = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let vodka = find_vodka(args.vodka.as_deref(), &exe_dir, local.as_deref())
        .ok_or("VODKA was not found (vodka-launcher.exe and vodka.exe). Install VODKA, or pass -vodka <folder>.")?;
    let mods = vodka.join("mods");
    garantir_versao_oficial(&mods)?;
    for needed in ["sixm_client.dll", "sixm-core.bin"] {
        if !mods.join(needed).is_file() {
            return Err(format!("{} is missing in {}", needed, mods.display()));
        }
    }
    let ini = mods.join("sixm.ini");
    if args.server.is_some() || args.name.is_some() || args.charname.is_some() {
        let before = std::fs::read_to_string(&ini).unwrap_or_default();
        let after = update_ini_keys(
            &before,
            &[("server", args.server.as_deref()), ("name", args.name.as_deref()), ("personagem", args.charname.as_deref().map(str::trim))],
        );
        std::fs::write(&ini, after).map_err(|e| format!("cannot write {}: {e}", ini.display()))?;
    }
    write_password(&mods, args.password.as_deref())?;
    let ini_text = std::fs::read_to_string(&ini).unwrap_or_default();
    let env_data = std::env::var_os("LARP_DATA_DIR").map(PathBuf::from);
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
    let given_data = ini_value(&ini_text, "save_base_dados").filter(|v| !v.is_empty()).map(PathBuf::from);
    let data_dir = find_data_dir(given_data.as_deref(), env_data.as_deref(), &vodka, local.as_deref(), roaming.as_deref());
    // Só registra: sem save também entra (o servidor liga o sem_save e o jogador cai direto no mundo).
    let (_has_save, save_line) = story_save(data_dir.as_deref());
    let _ = std::fs::write(mods.join("sixm-play-save.txt"), format!("{save_line}\r\n"));
    // v197: todos os scripts e páginas do servidor baixados ANTES de abrir o jogo (janelinha com o progresso).
    // `baixar_antes = 0` no sixm.ini desliga.
    let servidor = args.server.clone().or_else(|| ini_value(&ini_text, "server").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()));
    let scripts_line = match servidor.as_deref().filter(|_| ini_value(&ini_text, "baixar_antes").is_none_or(|v| v.trim() != "0")) {
        Some(s) => prefetch::preparar(s, &mods)?,
        None => "scripts: sem servidor no sixm.ini, nada baixado antes".to_string(),
    };
    let _ = std::fs::write(mods.join("sixm-play-scripts.txt"), format!("{scripts_line}\r\n"));
    let mut bind_dirs: Vec<PathBuf> = args.gamepath.iter().cloned().collect();
    bind_dirs.extend(data_dir);
    let bind_line = bind_dirs.iter().map(|d| fix_bindings_file(d)).collect::<Vec<_>>().join("; ");
    let _ = std::fs::write(mods.join("sixm-play-bindings.txt"), format!("{bind_line}\r\n"));
    std::process::Command::new(vodka.join("vodka-launcher.exe"))
        .arg("--play")
        .current_dir(&vodka)
        .spawn()
        .map_err(|e| format!("cannot start VODKA: {e}"))?;
    // The chat is drawn inside the game now (client tela.rs + VODKA's 6M layer); the separate
    // window only starts when mods\sixm.ini asks for it with `chat_janela = 1`.
    let janela = std::fs::read_to_string(mods.join("sixm.ini")).is_ok_and(|t| wants_chat_window(&t));
    let chat = match find_chat(&exe_dir, &vodka).filter(|_| janela) {
        Some(c) => match std::process::Command::new(&c).args(chat_args(&vodka, args.gamepath.as_deref())).spawn() {
            Ok(_) => format!("chat {}", c.display()),
            Err(e) => format!("chat not started: {e}"),
        },
        None if !janela => "chat: inside the game (chat_janela = 0)".to_string(),
        None => "chat: 6M-chat.exe not found".to_string(),
    };
    Ok(format!("started VODKA quick play from {}; {save_line}; {scripts_line}; server {}; {chat}", vodka.display(), args.server.as_deref().unwrap_or("(as in sixm.ini)")))
}

/// New value for one `bindings.ini` line, or `None` = keep it. `DpadUp` -> `none` (arrow-up opens the
/// phone); `DpadRight` loses `Right` (arrow-right switches to Lucia; `E` stays, it is used elsewhere).
fn fixed_value(key: &str, value: &str) -> Option<String> {
    let keys: Vec<&str> = value.split(',').map(str::trim).filter(|k| !k.is_empty()).collect();
    let drop: &[&str] = if key.eq_ignore_ascii_case("DpadUp") {
        &["*"]
    } else if key.eq_ignore_ascii_case("DpadRight") {
        &["right"]
    } else {
        return None;
    };
    let kept: Vec<&str> = keys.iter().copied().filter(|k| !k.eq_ignore_ascii_case("none") && !drop.iter().any(|d| *d == "*" || k.eq_ignore_ascii_case(d))).collect();
    let new = if kept.is_empty() { "none".to_string() } else { kept.join(", ") };
    (new != value.trim()).then_some(new)
}

/// Applies `fixed_value` to every line, every other byte kept (CRLF too). `None` = nothing to change.
fn fix_bindings(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let end = &line[body.len()..];
        match body.split_once('=').filter(|_| !body.trim_start().starts_with('#')).and_then(|(k, v)| Some((k, fixed_value(k.trim(), v)?))) {
            Some((k, new)) => {
                out.push_str(k);
                out.push_str("= ");
                out.push_str(&new);
                out.push_str(end);
                changed = true;
            }
            None => out.push_str(line),
        }
    }
    changed.then_some(out)
}

/// Patches `<dir>\bindings.ini` (see 6. above). Returns a line for the log.
fn fix_bindings_file(dir: &Path) -> String {
    let file = dir.join("bindings.ini");
    let Ok(bytes) = std::fs::read(&file) else { return format!("bindings: no {}", file.display()) };
    let text = String::from_utf8_lossy(&bytes);
    let Some(new) = fix_bindings(&text) else { return format!("bindings: {} ok", file.display()) };
    let backup = dir.join("bindings-backup-multisix.ini");
    if !backup.exists() {
        let _ = std::fs::write(&backup, &bytes);
    }
    match std::fs::write(&file, new) {
        Ok(()) => format!("bindings: {} fixed (DpadUp = none, DpadRight without Right)", file.display()),
        Err(e) => format!("bindings: cannot write {}: {e}", file.display()),
    }
}

fn ini_value<'a>(ini: &'a str, key: &str) -> Option<&'a str> {
    ini.lines().filter_map(|l| l.split('#').next()?.split_once('=')).find(|(k, _)| k.trim().eq_ignore_ascii_case(key)).map(|(_, v)| v.trim())
}

/// VODKA's data folder (VODKA README: `LARP_DATA_DIR`, else a `data` folder beside vodka.exe, else
/// `%LOCALAPPDATA%\larp\data`; `app.skuza.vodka\data` is also tried because the app id names it).
/// Only a folder that already has the game's `7952987A` folder counts: nothing is guessed.
fn find_data_dir(given: Option<&Path>, env: Option<&Path>, vodka: &Path, local: Option<&Path>, roaming: Option<&Path>) -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = Vec::new();
    c.extend(given.map(Path::to_path_buf));
    c.extend(env.map(Path::to_path_buf));
    c.push(vodka.join("data"));
    c.extend(roaming.map(|r| r.join("app.skuza.vodka").join("data"))); // %APPDATA% (where the saves were seen)
    c.extend(local.map(|l| l.join("app.skuza.vodka").join("data")));
    c.extend(local.map(|l| l.join("larp").join("data")));
    c.into_iter().find(|d| d.join("7952987A").is_dir())
}

/// Any `SARC*` folder or file up to 4 levels under `dir`.
fn has_story_save(dir: &Path, depth: u32) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    rd.flatten().any(|e| {
        let name = e.file_name().to_string_lossy().to_ascii_uppercase();
        name.starts_with("SARC") || (depth > 0 && e.path().is_dir() && has_story_save(&e.path(), depth - 1))
    })
}

/// Does the player have a story save? `Some(false)` only when VODKA's data folder was found and has
/// no `SARC*`; `None` when the data folder is unknown (nothing is guessed). Never copies anything.
fn story_save(data: Option<&Path>) -> (Option<bool>, String) {
    let Some(data) = data else { return (None, "save: VODKA data folder not found (not checked)".into()) };
    let saves = data.join("7952987A").join("saves");
    if has_story_save(&saves, 4) {
        (Some(true), format!("save: story save found in {}", saves.display()))
    } else {
        (Some(false), format!("save: no story save in {} (play the intro once; saves are never copied)", saves.display()))
    }
}

/// The password goes in a separate file that the client deletes after reading it; with no
/// password a leftover file (another server's) is removed.
fn write_password(mods: &Path, password: Option<&str>) -> Result<(), String> {
    let file = mods.join("sixm-senha.txt");
    match password {
        Some(p) if !p.is_empty() => std::fs::write(&file, format!("{p}\r\n")).map_err(|e| format!("cannot write {}: {e}", file.display())),
        _ => {
            let _ = std::fs::remove_file(&file);
            Ok(())
        }
    }
}

#[cfg(windows)]
fn show_error(text: &str) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: *mut std::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    let wide = |s: &str| std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (t, c) = (wide(text), wide("6M"));
    // SAFETY: both strings are NUL-terminated and live for the call.
    unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), 0x10) };
}

#[cfg(not(windows))]
fn show_error(text: &str) {
    eprintln!("{text}");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = run(&args);
    let line = match &result {
        Ok(m) => format!("ok: {m}"),
        Err(e) => format!("error: {e}"),
    };
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::write(exe.with_file_name("sixm-play.log"), format!("{line}\r\n"));
    }
    if let Err(e) = result {
        show_error(&e);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn bindings_dpad_up_is_turned_off() {
        let t = "# DpadUp = Up\r\nHorn = N\r\nDpadUp = Up\r\nDpadDown = Down\r\n";
        let f = fix_bindings(t).unwrap();
        assert_eq!(f, "# DpadUp = Up\r\nHorn = N\r\nDpadUp = none\r\nDpadDown = Down\r\n");
        assert_eq!(fix_bindings(&f), None, "second run changes nothing");
        assert_eq!(fix_bindings("DpadUp=Up, W"), Some("DpadUp= none".into()));
        assert_eq!(fix_bindings("A = Shift\n"), None);
        assert_eq!(fix_bindings("DpadRight = E, Right\r\n").as_deref(), Some("DpadRight = E\r\n"));
        assert_eq!(fix_bindings("DpadRight = E\r\n"), None);
        assert_eq!(fix_bindings("DpadRight = Right").as_deref(), Some("DpadRight = none"));
        let d = std::env::temp_dir().join(format!("sixm-bind-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(fix_bindings_file(&d).starts_with("bindings: no"));
        std::fs::write(d.join("bindings.ini"), t).unwrap();
        fix_bindings_file(&d);
        std::fs::write(d.join("bindings.ini"), t).unwrap();
        fix_bindings_file(&d);
        assert_eq!(std::fs::read_to_string(d.join("bindings-backup-multisix.ini")).unwrap(), t);
        assert_eq!(std::fs::read_to_string(d.join("bindings.ini")).unwrap(), f);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn launcher_arguments_are_understood() {
        let a = parse_args(&s(&["-online", "-connect", "play.example.com:30120", "-name", "Ian", "-gamepath", "D:\\Games\\GTA VI"])).unwrap();
        assert_eq!(a, Args { server: Some("play.example.com:30120".into()), name: Some("Ian".into()), gamepath: Some("D:\\Games\\GTA VI".into()), ..Args::default() });
        let b = parse_args(&s(&["-connect", "a:1", "-license", "lv1-x", "-password", "p w", "-character", "c7", "-charname", "Ana Silva"])).unwrap();
        assert_eq!((b.password.as_deref(), b.charname.as_deref()), (Some("p w"), Some("Ana Silva")));
        assert!(parse_args(&s(&["-charname", "a = b"])).is_err());
        assert!(parse_args(&s(&["-password", "a\nb"])).is_err());
        assert!(parse_args(&s(&["-license"])).is_err());
        assert_eq!(parse_args(&[]).unwrap(), Args::default());
        assert!(parse_args(&s(&["-connect"])).is_err());
        assert!(parse_args(&s(&["-connect", "no-port"])).is_err());
        assert!(parse_args(&s(&["-connect", "host:0"])).is_err());
        assert!(parse_args(&s(&["-connect", "a:1\nprobe = 1"])).is_err(), "no second line smuggled into the ini");
        assert!(parse_args(&s(&["-name", "x = y"])).is_err());
        assert!(parse_args(&s(&["-wat"])).is_err());
    }

    #[test]
    fn ini_keeps_everything_but_server_and_name() {
        let before = "# 6M\r\nserver = 127.0.0.1:30121\r\nname = Ian\r\nprotocol = lv\r\npuppets = 1\r\n# note\r\nwalk = 1\r\n";
        let after = update_ini(before, Some("10.0.0.5:30120"), Some("Gus"));
        assert_eq!(after, "# 6M\r\nserver = 10.0.0.5:30120\r\nname = Gus\r\nprotocol = lv\r\npuppets = 1\r\n# note\r\nwalk = 1\r\n");
        assert_eq!(update_ini(before, None, None), before);
        assert_eq!(update_ini("protocol = lv\n", Some("a:1"), None), "protocol = lv\r\nserver = a:1\r\n");
        assert_eq!(update_ini("", Some("a:1"), Some("B")), "server = a:1\r\nname = B\r\n");
        assert_eq!(update_ini("server = x:1\nSERVER = y:2\n", Some("a:1"), None), "server = a:1\r\n", "duplicates collapse");
    }

    #[test]
    fn character_and_password() {
        assert_eq!(update_ini_keys("name = Ian\r\n", &[("personagem", Some("Ana Silva"))]), "name = Ian\r\npersonagem = Ana Silva\r\n");
        let d = std::env::temp_dir().join(format!("sixm-play-pw-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        write_password(&d, Some("segredo")).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("sixm-senha.txt")).unwrap(), "segredo\r\n");
        write_password(&d, None).unwrap();
        assert!(!d.join("sixm-senha.txt").exists(), "a password left for another server is removed");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn vodka_is_looked_for_in_order() {
        let root = std::env::temp_dir().join(format!("sixm-play-test-{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b").join("VODKA"));
        for d in [&a, &b] {
            std::fs::create_dir_all(d.join("mods")).unwrap();
            std::fs::write(d.join("vodka-launcher.exe"), b"x").unwrap();
            std::fs::write(d.join("vodka.exe"), b"x").unwrap();
        }
        let nowhere = root.join("nowhere");
        assert_eq!(find_vodka(Some(&a), &nowhere, Some(&root.join("b"))), Some(a.clone()), "the given folder wins");
        assert_eq!(find_vodka(None, &a.join("mods"), None), Some(a.clone()), "program placed in mods");
        assert_eq!(find_vodka(None, &nowhere, Some(&root.join("b"))), Some(b.clone()), "default install folder");
        assert_eq!(find_vodka(Some(&nowhere), &nowhere, None), None);
        // 6M-chat.exe: in the installer's {app} (VODKA's parent)
        assert_eq!(find_chat(&nowhere, &a), None);
        std::fs::write(root.join("6M-chat.exe"), b"x").unwrap();
        assert_eq!(find_chat(&nowhere, &a), Some(root.join("6M-chat.exe")));
        let ca = chat_args(&a, Some(Path::new("G")));
        assert_eq!(ca.len(), 6);
        assert_eq!(ca[1], a.join("mods").into_os_string());
        assert_eq!(chat_args(&a, None).len(), 4);
        // 6M installer layout: {localappdata}\Programs\6M\jogo wins over VODKA's own folder
        let inst = root.join("b").join("Programs").join("6M").join("jogo");
        std::fs::create_dir_all(inst.join("mods")).unwrap();
        std::fs::write(inst.join("vodka-launcher.exe"), b"x").unwrap();
        std::fs::write(inst.join("vodka.exe"), b"x").unwrap();
        assert_eq!(find_vodka(None, &nowhere, Some(&root.join("b"))), Some(inst.clone()), "installer folder");
        assert_eq!(find_vodka(Some(&nowhere), &nowhere, Some(&root.join("b"))), Some(inst), "a wrong -vodka falls through");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn story_save_is_only_checked_never_copied() {
        let root = std::env::temp_dir().join(format!("sixm-play-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (vodka, local, roaming) = (root.join("vodka"), root.join("local"), root.join("roaming"));
        assert_eq!(find_data_dir(None, None, &vodka, Some(&local), Some(&roaming)), None, "nothing guessed");
        assert_eq!(story_save(None).0, None);
        let data = roaming.join("app.skuza.vodka").join("data");
        std::fs::create_dir_all(data.join("7952987A").join("saves")).unwrap();
        assert_eq!(find_data_dir(None, None, &vodka, Some(&local), Some(&roaming)), Some(data.clone()));
        assert_eq!(story_save(Some(&data)).0, Some(false));
        let slot = data.join("7952987A").join("saves").join("0009000000000001").join("u").join("SARC0000~ab");
        std::fs::create_dir_all(&slot).unwrap();
        assert_eq!(story_save(Some(&data)).0, Some(true));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn chat_window_only_when_asked() {
        assert!(!wants_chat_window("server = x\n"));
        assert!(!wants_chat_window("chat_janela = 0\n"));
        assert!(!wants_chat_window("# chat_janela = 1\n"));
        assert!(wants_chat_window("a = 1\nchat_janela = 1\n"));
    }
}
