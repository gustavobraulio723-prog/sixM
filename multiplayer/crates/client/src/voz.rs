//! Chat de voz 3D dentro do jogo. O áudio (microfone, fone, Opus, volume pela distância e lado
//! pela direção) é o motor do `online/voice` compilado como `sixm_voice.dll`, que fica na pasta
//! mods ao lado deste cliente; aqui só a ligação: o cliente carrega o DLL, passa as posições que
//! já tem (a do jogador local, que o laço já lê para mandar ao servidor, e as dos outros, que
//! chegam nos snapshots) e leva os pacotes de/para o servidor (`Msg::Voice`, `lv.rs`).
//! Configuração: a do launcher (`%LOCALAPPDATA%\LeonidaVI\voice.json`).

/// Direção do jogo (`game::read_heading_deg`: graus anti-horário a partir de +x) para a do motor
/// de voz (`spatialize` em `voice_codec.cpp`: graus horário a partir de +y, o norte).
pub fn compass_from_game(heading_ccw_from_x: f32) -> f32 {
    (90.0 - heading_ccw_from_x).rem_euclid(360.0)
}

/// v193: quem está falando no rádio comigo (`__lv:radio [id, falando]` do servidor). A voz dele vai para a
/// minha posição (volume cheio, no ouvido), em vez de vir de onde ele está.
static RADIO: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());

pub fn radio_evento(args: &str) -> Option<(u16, bool)> {
    let v: serde_json::Value = serde_json::from_str(args).ok()?;
    let id = u16::try_from(v.get(0)?.as_u64()?).ok()?;
    let on = v.get(1)?.as_bool()?;
    let mut r = RADIO.lock().unwrap_or_else(|e| e.into_inner());
    r.retain(|x| *x != id);
    if on && r.len() < 256 {
        r.push(id);
    }
    Some((id, on))
}

pub fn radio_ids() -> Vec<u16> {
    RADIO.lock().map(|r| r.clone()).unwrap_or_default()
}

pub fn no_radio(id: u16) -> bool {
    RADIO.lock().map(|r| r.contains(&id)).unwrap_or(false)
}

/// Argumentos do evento `__lv:voice` (`server.cpp`): `[{"enabled":true,"ranges":[3,8,20]}]`.
pub fn parse_server_voice(args: &str) -> Option<(bool, Vec<f32>)> {
    let j = crate::conta::Json::parse(args)?;
    let o = j.as_array()?.first()?;
    let enabled = o.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
    let ranges = o
        .get("ranges")
        .and_then(|r| r.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| match v {
                    crate::conta::Json::Num(n) if n.is_finite() && *n > 0.0 => Some(*n as f32),
                    _ => None,
                })
                .take(8)
                .collect()
        })
        .unwrap_or_default();
    Some((enabled, ranges))
}

#[cfg(windows)]
pub use imp::Voz;

/// Estado da voz para o HUD dos scripts (`sixm_voice_state`). Vira o evento local `6m:voz`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estado {
    pub alcance: i32,
    pub metros: f32,
    pub falando: bool,
    pub ligada: bool,
    pub mudo: bool,
}

const NOMES: [&str; 3] = ["Sussurrar", "Normal", "Gritar"];

impl Estado {
    pub fn de(alcance: i32, metros: f32, falando: i32, bits: i32) -> Estado {
        Estado { alcance, metros, falando: falando != 0, ligada: bits & 1 != 0, mudo: bits & 2 != 0 }
    }
    /// Argumentos do evento `6m:voz` (alcance começa em 1, como no Lua).
    pub fn evento_json(&self) -> String {
        let nome = NOMES.get(self.alcance as usize).copied().unwrap_or("Alcance");
        format!(
            r#"[{{"alcance":{},"nome":"{}","metros":{},"falando":{},"ligada":{},"mudo":{}}}]"#,
            self.alcance + 1,
            nome,
            self.metros.round() as i32,
            self.falando,
            self.ligada,
            self.mudo
        )
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::path::Path;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
    }

    type Open = unsafe extern "C" fn() -> i32;
    type Close = unsafe extern "C" fn();
    type Server = unsafe extern "C" fn(i32, *const f32, i32);
    type Listener = unsafe extern "C" fn(f32, f32, f32, f32);
    type Speaker = unsafe extern "C" fn(u16, f32, f32, f32);
    type Incoming = unsafe extern "C" fn(u16, u16, u8, *const u8, i32);
    type Update = unsafe extern "C" fn(i32);
    type Take = unsafe extern "C" fn(*mut u8, i32, *mut u16, *mut u8) -> i32;
    type Note = unsafe extern "C" fn(*mut u8, i32) -> i32;
    type State = unsafe extern "C" fn(*mut i32, *mut f32, *mut i32, *mut i32) -> i32;

    /// As funções do `sixm_voice.dll` (`online/voice/voice_dll.cpp`).
    pub struct Voz {
        close: Close,
        server: Server,
        listener: Listener,
        speaker: Speaker,
        incoming: Incoming,
        update: Update,
        take: Take,
        note: Note,
        state: Option<State>,
    }

    impl Voz {
        /// Carrega `sixm_voice.dll` da pasta e abre microfone e fone. Erro: o motivo, para o log.
        pub fn load(dir: &Path) -> Result<Voz, String> {
            use std::os::windows::ffi::OsStrExt;
            let path = dir.join("sixm_voice.dll");
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            // SAFETY: caminho terminado em NUL que vive durante a chamada.
            let m = unsafe { LoadLibraryW(wide.as_ptr()) };
            if m.is_null() {
                return Err(format!("{} não carregou (falta o arquivo?)", path.display()));
            }
            let sym = |name: &str| -> Result<*mut c_void, String> {
                let c: Vec<u8> = name.bytes().chain(Some(0)).collect();
                // SAFETY: módulo carregado acima e nome terminado em NUL.
                let p = unsafe { GetProcAddress(m, c.as_ptr()) };
                if p.is_null() { Err(format!("sixm_voice.dll sem {name}")) } else { Ok(p) }
            };
            // SAFETY: os tipos são os de voice_dll.cpp (extern "C"); o DLL não é descarregado.
            let v = unsafe {
                Voz {
                    close: std::mem::transmute::<*mut c_void, Close>(sym("sixm_voice_close")?),
                    server: std::mem::transmute::<*mut c_void, Server>(sym("sixm_voice_server")?),
                    listener: std::mem::transmute::<*mut c_void, Listener>(sym("sixm_voice_listener")?),
                    speaker: std::mem::transmute::<*mut c_void, Speaker>(sym("sixm_voice_speaker")?),
                    incoming: std::mem::transmute::<*mut c_void, Incoming>(sym("sixm_voice_incoming")?),
                    update: std::mem::transmute::<*mut c_void, Update>(sym("sixm_voice_update")?),
                    take: std::mem::transmute::<*mut c_void, Take>(sym("sixm_voice_take")?),
                    note: std::mem::transmute::<*mut c_void, Note>(sym("sixm_voice_note")?),
                    // opcional: DLL antigo não tem (HUD fica sem a voz)
                    state: sym("sixm_voice_state").ok().map(|p| std::mem::transmute::<*mut c_void, State>(p)),
                }
            };
            let open = unsafe { std::mem::transmute::<*mut c_void, Open>(sym("sixm_voice_open")?) };
            // SAFETY: função sem argumentos do DLL.
            if unsafe { open() } == 0 {
                return Err("sixm_voice_open falhou".into());
            }
            Ok(v)
        }

        pub fn server(&self, enabled: bool, ranges: &[f32]) {
            // SAFETY: ponteiro e tamanho do slice.
            unsafe { (self.server)(enabled as i32, ranges.as_ptr(), ranges.len() as i32) }
        }
        pub fn listener(&self, pos: [f32; 3], compass_deg: f32) {
            unsafe { (self.listener)(pos[0], pos[1], pos[2], compass_deg) }
        }
        pub fn speaker(&self, id: u16, pos: [f32; 3]) {
            unsafe { (self.speaker)(id, pos[0], pos[1], pos[2]) }
        }
        pub fn incoming(&self, v: &crate::lv::Voice) {
            // SAFETY: ponteiro e tamanho do vetor.
            unsafe { (self.incoming)(v.speaker, v.seq, v.range, v.opus.as_ptr(), v.opus.len() as i32) }
        }
        pub fn update(&self, connected: bool) {
            unsafe { (self.update)(connected as i32) }
        }
        /// Próximo pacote para o servidor: (seq, alcance, Opus).
        pub fn take(&self) -> Option<(u16, u8, Vec<u8>)> {
            let mut buf = [0u8; 1200];
            let (mut seq, mut range) = (0u16, 0u8);
            // SAFETY: buffer com o tamanho passado e saídas válidas.
            let n = unsafe { (self.take)(buf.as_mut_ptr(), buf.len() as i32, &mut seq, &mut range) };
            (n > 0).then(|| (seq, range, buf[..n as usize].to_vec()))
        }
        /// Estado para o HUD; `None` com DLL antigo ou voz fechada.
        pub fn estado(&self) -> Option<super::Estado> {
            let f = self.state?;
            let (mut i, mut m, mut t, mut b) = (0i32, 0f32, 0i32, 0i32);
            // SAFETY: quatro saídas válidas.
            (unsafe { f(&mut i, &mut m, &mut t, &mut b) } != 0).then(|| super::Estado::de(i, m, t, b))
        }
        /// Próxima mensagem para o log e o chat.
        pub fn note(&self) -> Option<String> {
            let mut buf = [0u8; 600];
            // SAFETY: buffer com o tamanho passado.
            let n = unsafe { (self.note)(buf.as_mut_ptr(), buf.len() as i32) };
            (n > 0).then(|| String::from_utf8_lossy(&buf[..n as usize]).into_owned())
        }
    }

    impl Drop for Voz {
        fn drop(&mut self) {
            unsafe { (self.close)() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estado_vira_evento() {
        let e = Estado::de(1, 8.0, 1, 1);
        assert_eq!(e.evento_json(), r#"[{"alcance":2,"nome":"Normal","metros":8,"falando":true,"ligada":true,"mudo":false}]"#);
        let e = Estado::de(4, 40.4, 0, 2);
        assert!(e.evento_json().contains(r#""nome":"Alcance","metros":40,"falando":false,"ligada":false,"mudo":true"#));
        assert_ne!(Estado::de(0, 3.0, 0, 1), Estado::de(0, 3.0, 1, 1));
    }

    #[test]
    fn heading_to_compass() {
        // +y (norte) no jogo é 90° anti-horário a partir de +x; no motor de voz é 0°
        assert!((compass_from_game(90.0) - 0.0).abs() < 1e-4);
        // +x (leste): 0° no jogo, 90° no motor de voz
        assert!((compass_from_game(0.0) - 90.0).abs() < 1e-4);
        // -x (oeste): 180° no jogo, 270° no motor
        assert!((compass_from_game(180.0) - 270.0).abs() < 1e-4);
        assert!((compass_from_game(270.0) - 180.0).abs() < 1e-4);
    }

    #[test]
    fn radio_liga_e_desliga() {
        assert_eq!(radio_evento("[812,true]"), Some((812, true)));
        assert!(no_radio(812));
        assert_eq!(radio_evento("[812,false]"), Some((812, false)));
        assert!(!no_radio(812));
        assert_eq!(radio_evento("[\"x\"]"), None);
    }

    #[test]
    fn server_voice_event() {
        assert_eq!(parse_server_voice(r#"[{"enabled":true,"ranges":[3,8,20]}]"#), Some((true, vec![3.0, 8.0, 20.0])));
        assert_eq!(parse_server_voice(r#"[{"enabled":false,"ranges":[]}]"#), Some((false, vec![])));
        assert_eq!(parse_server_voice(r#"[{"ranges":[5,-1,"x"]}]"#), Some((true, vec![5.0])));
        assert_eq!(parse_server_voice("[]"), None);
        assert_eq!(parse_server_voice("lixo"), None);
    }
}
