//! Scripts de cliente (como os `client_script` do FiveM). Ao conectar, o cliente
//! baixa do servidor (`http://ip:porta/resources.json` e `/files/<recurso>/<arquivo>`,
//! o mesmo índice que o `leonida-server` já publica) os `shared_script` e
//! `client_script` de cada recurso, confere o SHA-256, guarda em
//! `mods\sixm-cache\` e roda cada recurso num Lua 5.4 próprio e isolado.
//!
//! Os scripts não chamam natives do jogo: falam com o servidor (eventos), com o
//! chat e com as telas (`nui.rs`). API para quem escreve: `docs/scripts-nui.md`.
//! Nada aqui depende do Windows: tudo tem teste.

use crate::nui;
use mlua::{Function, HookTriggers, Lua, LuaOptions, MultiValue, StdLib, Table, Value as LuaValue, VmState};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// Tempo máximo de processador de uma chamada a um script (laço infinito é parado).
pub const CALL_LIMIT: Duration = Duration::from_secs(2);
pub const MEMORY_LIMIT: usize = 64 << 20;
const MAX_FILE: u64 = 4 << 20;
const MAX_TOTAL: u64 = 64 << 20;

// ---------------------------------------------------------------- índice e download

#[derive(Clone, Debug, PartialEq)]
pub struct FileEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResEntry {
    pub name: String,
    pub shared: Vec<String>,
    pub client: Vec<String>,
    pub files: Vec<FileEntry>,
    /// `ui_page` do fxmanifest (vazio = sem página HTML).
    pub ui_page: String,
    /// `provide 'x'` do fxmanifest (Qbox: provide 'qb-core').
    pub provide: Vec<String>,
}

/// Página HTML de um recurso, já baixada: (recurso, pasta no cache, página relativa).
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub resource: String,
    pub folder: PathBuf,
    pub page: String,
}

/// Um recurso pronto para rodar: os scripts na ordem (shared, depois client).
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub name: String,
    pub scripts: Vec<(String, String)>,
    pub extra: Extra,
}

/// O que um recurso tem além dos scripts: nomes que ele responde (`provide`) e arquivos de texto
/// publicados em `files` (.lua/.json) para `LoadResourceFile` (vRP `module()`, ox_lib `require`).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Extra {
    pub provide: Vec<String>,
    pub files: Vec<(String, String)>,
}

/// Caminho relativo seguro (sem `..`, sem raiz, sem `\`, sem `:`).
pub fn safe_path(p: &str) -> bool {
    !p.is_empty()
        && p.len() < 400
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.contains(':')
        && !p.contains('\0')
        && p.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

/// Lê o `/resources.json` do servidor.
pub fn parse_index(text: &str) -> Result<Vec<ResEntry>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("resources.json inválido: {e}"))?;
    let list = v.get("resources").and_then(Value::as_array).ok_or("resources.json sem \"resources\"")?;
    let mut out = Vec::new();
    for r in list {
        let name = r.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        if !safe_path(&name) || name.contains('/') {
            return Err(format!("nome de recurso inválido: {name:?}"));
        }
        let mut files = Vec::new();
        for f in r.get("files").and_then(Value::as_array).into_iter().flatten() {
            let path = f.get("path").and_then(Value::as_str).unwrap_or("").to_string();
            if !safe_path(&path) {
                return Err(format!("{name}: caminho inválido {path:?}"));
            }
            files.push(FileEntry {
                path,
                size: f.get("size").and_then(Value::as_u64).unwrap_or(0),
                sha256: f.get("sha256").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase(),
            });
        }
        let ui_page = r.get("uiPage").and_then(Value::as_str).unwrap_or("").to_string();
        out.push(ResEntry { name, shared: strings(r.get("sharedScripts")), client: strings(r.get("clientScripts")), files, ui_page, provide: strings(r.get("provide")) });
    }
    Ok(out)
}

/// Só os scripts Lua (o que o cliente roda) são baixados.
pub fn wanted(r: &ResEntry) -> Vec<&FileEntry> {
    r.shared.iter().chain(r.client.iter()).filter(|p| p.ends_with(".lua")).filter_map(|p| r.files.iter().find(|f| &f.path == p)).collect()
}

pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// Separa o corpo de uma resposta HTTP/1.x; erro se o status não for 200.
pub fn parse_http(resp: &[u8]) -> Result<Vec<u8>, String> {
    let end = resp.windows(4).position(|w| w == b"\r\n\r\n").ok_or("resposta HTTP sem cabeçalho")?;
    let head = String::from_utf8_lossy(&resp[..end]);
    let status = head.lines().next().unwrap_or("");
    let code = status.split_whitespace().nth(1).unwrap_or("");
    if code != "200" {
        return Err(format!("HTTP {status}"));
    }
    Ok(resp[end + 4..].to_vec())
}

/// GET simples (o servidor fala HTTP/1.0 na mesma porta, em TCP).
pub fn http_get(addr: SocketAddr, path: &str, max: u64) -> Result<Vec<u8>, String> {
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).map_err(|e| format!("{addr}: {e}"))?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(30)));
    s.write_all(format!("GET {path} HTTP/1.0\r\nHost: {addr}\r\nConnection: close\r\n\r\n").as_bytes()).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    s.take(max + 4096).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    parse_http(&buf)
}

fn url_path(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_./~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

const SHA_NAO_CONFERE: &str = "SHA-256 não confere:";

/// O que a thread de download entrega: primeiro os scripts (já podem rodar), depois as páginas HTML.
pub enum Baixado {
    Scripts(Vec<Loaded>, Vec<String>),
    Paginas(Vec<Page>, Vec<String>),
    Erro(String),
}

/// Progresso do download (a thread escreve, o laço do cliente mostra no log se demorar).
static BAIXANDO_AGORA: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
static BAIXADOS: AtomicU64 = AtomicU64::new(0);

/// Baixa (ou acha no cache) os scripts de todos os recursos. `get(caminho)` faz o GET.
pub fn sync(get: &mut dyn FnMut(&str, u64) -> Result<Vec<u8>, String>, cache: &Path) -> Result<(Vec<Loaded>, Vec<String>), String> {
    let index = get("/resources.json", 4 << 20)?;
    let index = parse_index(&String::from_utf8_lossy(&index))?;
    let mut notes = Vec::new();
    let mut total = 0u64;
    let mut out = Vec::new();
    for r in &index {
        let mut fetch = |f: &FileEntry, total: &mut u64, notes: &mut Vec<String>| -> Result<String, String> {
            if f.size > MAX_FILE {
                return Err(format!("{}/{}: arquivo grande demais ({} bytes)", r.name, f.path, f.size));
            }
            *total += f.size;
            if *total > MAX_TOTAL {
                return Err("scripts do servidor passam de 64 MB".into());
            }
            let local = cache.join(&r.name).join(&f.path);
            let cached = std::fs::read(&local).ok().filter(|d| sha256_hex(d) == f.sha256);
            let data = match cached {
                Some(d) => d,
                None => {
                    let url = format!("/files/{}", url_path(&format!("{}/{}", r.name, f.path)));
                    let mut d = get(&url, f.size)?;
                    if sha256_hex(&d) != f.sha256 {
                        // uma segunda tentativa: o arquivo pode ter acabado de ser gravado no servidor
                        d = get(&url, f.size)?;
                    }
                    if sha256_hex(&d) != f.sha256 {
                        return Err(format!("{SHA_NAO_CONFERE} {}/{}", r.name, f.path));
                    }
                    if let Some(dir) = local.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(&local, &d);
                    notes.push(format!("baixado {}/{} ({} bytes)", r.name, f.path, d.len()));
                    d
                }
            };
            Ok(String::from_utf8_lossy(&data).into_owned())
        };
        let mut um = || -> Result<(Vec<(String, String)>, Extra), String> {
            let mut scripts = Vec::new();
            for f in wanted(r) {
                scripts.push((f.path.clone(), fetch(f, &mut total, &mut notes)?));
            }
            let mut extra = Extra { provide: r.provide.clone(), files: Vec::new() };
            for f in r.files.iter().filter(|f| (f.path.ends_with(".lua") || f.path.ends_with(".json")) && !scripts.iter().any(|(p, _)| p == &f.path)) {
                extra.files.push((f.path.clone(), fetch(f, &mut total, &mut notes)?));
            }
            Ok((scripts, extra))
        };
        match um() {
            Ok((scripts, extra)) => {
                if !scripts.is_empty() || !extra.files.is_empty() {
                    out.push(Loaded { name: r.name.clone(), scripts, extra });
                }
            }
            // Um arquivo que mudou no servidor depois de ele ligar derruba só o recurso dele, não todos.
            Err(e) if e.starts_with(SHA_NAO_CONFERE) => {
                notes.push(format!("RECURSO PULADO {}: {} (o arquivo mudou no servidor; reinicie o recurso ou o servidor)", r.name, e));
            }
            Err(e) => return Err(e),
        }
    }
    Ok((out, notes))
}

/// Baixa (ou acha no cache, por SHA-256) TODOS os arquivos publicados de um recurso: HTML, CSS, JS, imagens.
/// Usado para a `ui_page` e o `loadscreen` HTML. Devolve a pasta do recurso no cache.
pub fn sync_files(get: &mut dyn FnMut(&str, u64) -> Result<Vec<u8>, String>, cache: &Path, r: &ResEntry, notes: &mut Vec<String>) -> Result<PathBuf, String> {
    let mut total = 0u64;
    for f in &r.files {
        if f.size > MAX_FILE * 4 {
            return Err(format!("{}/{}: arquivo grande demais ({} bytes)", r.name, f.path, f.size));
        }
        total += f.size;
        if total > MAX_TOTAL * 2 {
            return Err(format!("{}: arquivos passam de 128 MB", r.name));
        }
        let local = cache.join(&r.name).join(&f.path);
        if std::fs::read(&local).ok().is_some_and(|d| sha256_hex(&d) == f.sha256) {
            continue;
        }
        let d = get(&format!("/files/{}", url_path(&format!("{}/{}", r.name, f.path))), f.size)?;
        if sha256_hex(&d) != f.sha256 {
            return Err(format!("{}/{}: SHA-256 não confere", r.name, f.path));
        }
        if let Some(dir) = local.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        std::fs::write(&local, &d).map_err(|e| format!("{}: {e}", local.display()))?;
        notes.push(format!("baixado {}/{} ({} bytes)", r.name, f.path, d.len()));
    }
    Ok(cache.join(&r.name))
}

/// Páginas HTML (`ui_page`) de todos os recursos, com os arquivos baixados.
pub fn sync_pages(get: &mut dyn FnMut(&str, u64) -> Result<Vec<u8>, String>, cache: &Path, notes: &mut Vec<String>) -> Vec<Page> {
    let Ok(index) = get("/resources.json", 4 << 20).and_then(|b| parse_index(&String::from_utf8_lossy(&b))) else { return Vec::new() };
    let mut out = Vec::new();
    for r in index.iter().filter(|r| !r.ui_page.is_empty()) {
        match sync_files(get, cache, r, notes) {
            Ok(folder) => out.push(Page { resource: r.name.clone(), folder, page: r.ui_page.clone() }),
            Err(e) => notes.push(format!("ui_page de {}: {e}", r.name)),
        }
    }
    out
}

/// v164: fotos de rosto que vêm junto com um recurso (`files { 'rostos/*.png' }` no fxmanifest, nome = id do
/// modelo). Só as que faltam na pasta de fotos do jogador são baixadas (as tiradas no PC dele valem mais).
pub fn sync_rostos(get: &mut dyn FnMut(&str, u64) -> Result<Vec<u8>, String>, pasta: &Path, notes: &mut Vec<String>) -> usize {
    let Ok(index) = get("/resources.json", 4 << 20).and_then(|b| parse_index(&String::from_utf8_lossy(&b))) else { return 0 };
    let mut n = 0;
    for r in &index {
        for f in &r.files {
            let Some(id) = f.path.strip_prefix("rostos/").and_then(|x| x.strip_suffix(".png")) else { continue };
            if !crate::rostos::id_ok(id) || f.size > 1 << 20 {
                continue;
            }
            let local = pasta.join(format!("{id}.png"));
            if local.exists() {
                continue;
            }
            match get(&format!("/files/{}", url_path(&format!("{}/{}", r.name, f.path))), f.size) {
                Ok(d) if sha256_hex(&d) == f.sha256 && d.starts_with(b"\x89PNG") => {
                    let _ = std::fs::create_dir_all(pasta);
                    if std::fs::write(&local, &d).is_ok() {
                        crate::rostos::esquecer(id);
                        n += 1;
                    }
                }
                Ok(_) => notes.push(format!("rostos: {}/{} nao confere (SHA-256 ou PNG)", r.name, f.path)),
                Err(e) => notes.push(format!("rostos: {}/{}: {e}", r.name, f.path)),
            }
        }
    }
    if n > 0 {
        notes.push(format!("rostos: {n} foto(s) de rosto vieram do servidor"));
    }
    n
}

/// Pedido de blip vindo de um script do cliente (o módulo de blips só existe no Windows).
fn blip_pedir(p: crate::blip::Pedido) {
    #[cfg(windows)]
    crate::blip::vivo::pedir(p);
    #[cfg(not(windows))]
    let _ = p;
}

/// Teclas para `IsControlPressed` & cia.: só conta com a janela do jogo na frente.
mod teclas {
    #[cfg(windows)]
    pub fn apertada(vk: i32) -> bool {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetForegroundWindow() -> isize;
            fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
            fn GetAsyncKeyState(vk: i32) -> i16;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcessId() -> u32;
        }
        if !(1..=254).contains(&vk) {
            return false;
        }
        // SAFETY: chamadas simples do Win32, sem ponteiros guardados.
        unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
            pid == GetCurrentProcessId() && GetAsyncKeyState(vk) as u16 & 0x8000 != 0
        }
    }
    #[cfg(not(windows))]
    pub fn apertada(_vk: i32) -> bool {
        false
    }
}

// ---------------------------------------------------------------- Lua <-> JSON

/// Tabela Lua -> JSON. Sequência pura (1..n) vira lista; o resto vira objeto
/// (chaves numéricas viram texto "1", "2"...: é assim que os filhos de uma tela chegam a `nui.rs`).
pub fn lua_to_json(v: &LuaValue, depth: usize) -> Value {
    lua_to_json_t(v, depth, false)
}

/// Igual a `lua_to_json`, mas para eventos (`mark` = true): tabelas com chaves inteiras fora da
/// sequência 1..n (table.pack, slots) levam a lista dessas chaves em `__lv_nk` para voltarem como número
/// (o servidor faz o mesmo; `json_to_lua` desfaz).
pub fn lua_to_json_t(v: &LuaValue, depth: usize, mark: bool) -> Value {
    if depth > 32 {
        return Value::Null;
    }
    match v {
        LuaValue::Nil => Value::Null,
        LuaValue::Boolean(b) => Value::Bool(*b),
        LuaValue::Integer(i) => Value::from(*i),
        LuaValue::Number(n) => serde_json::Number::from_f64(*n).map_or(Value::Null, Value::Number),
        LuaValue::String(s) => Value::String(s.to_string_lossy()),
        LuaValue::Table(t) => {
            let mut pairs: Vec<(LuaValue, LuaValue)> = t.pairs::<LuaValue, LuaValue>().flatten().take(100_000).collect();
            let n = pairs.len();
            let is_seq = n > 0 && pairs.iter().all(|(k, _)| matches!(k, LuaValue::Integer(i) if *i >= 1 && *i as usize <= n));
            if is_seq {
                pairs.sort_by_key(|(k, _)| k.as_integer().unwrap_or(0));
                Value::Array(pairs.iter().map(|(_, v)| lua_to_json_t(v, depth + 1, mark)).collect())
            } else if n == 0 {
                Value::Object(Map::new())
            } else {
                let mut m = Map::new();
                let mut nk = Vec::new();
                for (k, v) in &pairs {
                    let key = match k {
                        LuaValue::String(s) => s.to_string_lossy(),
                        LuaValue::Integer(i) => {
                            if mark {
                                nk.push(Value::from(*i));
                            }
                            i.to_string()
                        }
                        LuaValue::Number(f) => f.to_string(),
                        LuaValue::Boolean(b) => b.to_string(),
                        _ => continue,
                    };
                    m.insert(key, lua_to_json_t(v, depth + 1, mark));
                }
                if !nk.is_empty() {
                    m.insert("__lv_nk".into(), Value::Array(nk));
                }
                Value::Object(m)
            }
        }
        _ => Value::Null, // funções, userdata: não atravessam
    }
}

pub fn json_to_lua(lua: &Lua, v: &Value) -> mlua::Result<LuaValue> {
    Ok(match v {
        Value::Null => LuaValue::Nil,
        Value::Bool(b) => LuaValue::Boolean(*b),
        Value::Number(n) => n.as_i64().map_or_else(|| LuaValue::Number(n.as_f64().unwrap_or(0.0)), LuaValue::Integer),
        Value::String(s) => LuaValue::String(lua.create_string(s)?),
        Value::Array(a) => {
            let t = lua.create_table()?;
            for (i, x) in a.iter().enumerate() {
                t.raw_set(i + 1, json_to_lua(lua, x)?)?;
            }
            LuaValue::Table(t)
        }
        Value::Object(m) => {
            if m.len() == 1 && m.contains_key("__cfx_functionReference") {
                return Ok(LuaValue::Nil); // função de outro processo: não atravessa a rede
            }
            let nums: Vec<String> = m.get("__lv_nk").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).map(|i| i.to_string()).collect()).unwrap_or_default();
            let t = lua.create_table()?;
            for (k, x) in m {
                if k == "__lv_nk" {
                    continue;
                }
                match nums.contains(k).then(|| k.parse::<i64>().ok()).flatten() {
                    Some(i) => t.raw_set(i, json_to_lua(lua, x)?)?,
                    None => t.raw_set(k.as_str(), json_to_lua(lua, x)?)?,
                }
            }
            LuaValue::Table(t)
        }
    })
}

/// Copia um valor de um recurso do cliente para outro (exports): tabelas são copiadas, funções viram
/// uma função do outro lado que chama a original na hora (como no FiveM: `GetCoreObject()`, callbacks).
fn cross(sh: &Rc<RefCell<Shared>>, from: (&Lua, &str), to: (&Lua, &str), v: LuaValue, depth: usize) -> mlua::Result<LuaValue> {
    Ok(match v {
        LuaValue::Nil | LuaValue::Boolean(_) | LuaValue::Integer(_) | LuaValue::Number(_) => v,
        LuaValue::String(s) => LuaValue::String(to.0.create_string(s.as_bytes())?),
        LuaValue::Table(t) => {
            if depth > 32 {
                return Ok(LuaValue::Nil);
            }
            let out = to.0.create_table()?;
            for pair in t.pairs::<LuaValue, LuaValue>().take(200_000) {
                let (k, x) = pair?;
                let k = cross(sh, from, to, k, depth + 1)?;
                if k.is_nil() {
                    continue;
                }
                out.raw_set(k, cross(sh, from, to, x, depth + 1)?)?;
            }
            LuaValue::Table(out)
        }
        LuaValue::Function(f) => {
            let sh2 = sh.clone();
            let from_w = from.0.weak();
            let (from_n, to_n) = (from.1.to_string(), to.1.to_string());
            LuaValue::Function(to.0.create_function(move |caller, args: MultiValue| {
                let Some(owner) = from_w.try_upgrade() else {
                    return Err(mlua::Error::runtime(format!("função de {from_n}: o recurso parou")));
                };
                let mut a = Vec::new();
                for x in args {
                    a.push(cross(&sh2, (caller, &to_n), (&owner, &from_n), x, 0)?);
                }
                sh2.borrow_mut().invokers.push(to_n.clone());
                let r = f.call::<MultiValue>(MultiValue::from_iter(a));
                sh2.borrow_mut().invokers.pop();
                let mut back = Vec::new();
                for x in r? {
                    back.push(cross(&sh2, (&owner, &from_n), (caller, &to_n), x, 0)?);
                }
                Ok(MultiValue::from_iter(back))
            })?)
        }
        _ => LuaValue::Nil,
    })
}

// ---------------------------------------------------------------- um recurso

/// O que o cliente sabe do mundo (posições vêm do servidor/cliente, sem natives).
#[derive(Clone, Debug, Default)]
pub struct World {
    pub my_id: u16,
    pub my_name: String,
    pub pos: [f32; 3],
    pub heading: f32,
    /// outros jogadores perto: id, nome, posição
    pub players: Vec<(u16, String, [f32; 3])>,
}

#[derive(Debug, PartialEq)]
pub enum UiOp {
    Set(String, Value),
    Remove(String),
}

/// O que um script pediu durante uma chamada.
#[derive(Default, Debug)]
pub struct Outbox {
    pub server_events: Vec<(String, String)>,
    pub local_events: Vec<(String, Value)>,
    pub ui: Vec<UiOp>,
    pub focus: Option<(bool, bool)>,
    pub logs: Vec<String>,
    pub commands: Vec<String>,
    pub keymaps: Vec<(String, String)>,
    pub exec: Vec<String>,
    pub notes: Vec<String>,
    pub loadscreen_off: bool,
    pub selecao: Option<bool>,
    /// Pedidos de câmera (`SixmCamera*`, camera.rs).
    pub camera: Vec<crate::camera::Pedido>,
    pub nui_sends: Vec<String>,
    pub nui_replies: Vec<(i64, Value)>,
}

/// Estado compartilhado por todos os recursos do cliente (state bags e convars replicados pelo servidor,
/// pasta do KVP, nativas, exports entre recursos).
pub type NativeCaller = Rc<dyn Fn(u32, &[u64]) -> Result<[u64; 4], String>>;

#[derive(Default)]
pub struct Shared {
    pub bags: Map<String, Value>,
    pub convars: Map<String, Value>,
    pub kvp_dir: Option<PathBuf>,
    pub natives: Option<(u8, NativeCaller)>,
    pub luas: HashMap<String, Lua>,
    /// arquivos de texto de cada recurso (scripts + files .lua/.json): LoadResourceFile
    pub files: HashMap<String, HashMap<String, String>>,
    /// provide 'nome' -> recurso que responde
    pub provides: HashMap<String, String>,
    /// quem chamou o export/função agora (GetInvokingResource)
    pub invokers: Vec<String>,
}

impl Shared {
    /// nome exato ou quem tem `provide 'nome'`
    pub fn real_name(&self, res: &str) -> String {
        if self.luas.contains_key(res) || self.files.contains_key(res) {
            return res.to_string();
        }
        self.provides.get(res).cloned().unwrap_or_else(|| res.to_string())
    }
}

/// Procura a nativa pelo hash na tabela gerada. Erro claro se não existe, está bloqueada ou acima do nível.
pub fn native_lookup(hash: u64, level: u8) -> Result<(&'static str, u32), String> {
    let Some(&(name, _, rva, lvl, why)) = crate::natives_table::NATIVES.iter().find(|n| n.1 == hash) else {
        return Err(format!("Citizen.InvokeNative(0x{hash:016X}): nativa desconhecida no multiSIX (só existem as medidas; veja docs/NATIVES.md)"));
    };
    if lvl == 0 {
        return Err(format!("{name} está bloqueada para scripts: {why}"));
    }
    if level == 0 {
        return Err("nativas desligadas neste cliente (scripts_natives = 0 no sixm.ini)".into());
    }
    if lvl > level {
        return Err(format!("{name} só foi conferida no arquivo; precisa de scripts_natives = 2 no sixm.ini"));
    }
    Ok((name, rva))
}

/// Lua da plataforma (rodado depois do PRELUDE): nativas, exports, state bags, convars, KVP, NUI, loadscreen.
const PLATFORM_PRELUDE: &str = r#"
-- Citizen.InvokeNative(hash, args..., Citizen.ResultAsInteger()) — só nativas da tabela medida
local function _f32bits(x) return (string.unpack('<I4', string.pack('<f', x))) end
local function _bitsf32(b) return (string.unpack('<f', string.pack('<I4', b & 0xFFFFFFFF))) end
local _marker = {}
local function _rk(k) return setmetatable({ __result = k }, _marker) end
Citizen.ResultAsInteger = function() return _rk('int') end
Citizen.ResultAsFloat = function() return _rk('float') end
Citizen.ResultAsVector = function() return _rk('vector') end
Citizen.ResultAsEntity = function() return _rk('entity') end
Citizen.ResultAsBool = function() return _rk('bool') end
Citizen.ResultAsCells = function() return _rk('cells') end
Citizen.PointerValueInt = function() error('ponteiros não são aceitos (nenhuma nativa liberada usa ponteiro)', 2) end
Citizen.PointerValueFloat = Citizen.PointerValueInt
Citizen.PointerValueVector = Citizen.PointerValueInt
function Citizen.InvokeNative(hash, ...)
    local cells, kind = {}, 'int'
    for i = 1, select('#', ...) do
        local a = select(i, ...)
        local t = type(a)
        if t == 'table' and getmetatable(a) == _marker then kind = a.__result
        elseif t == 'boolean' then cells[#cells + 1] = a and 1 or 0
        elseif t == 'number' then
            if math.type(a) == 'integer' then cells[#cells + 1] = a else cells[#cells + 1] = _f32bits(a) end
        elseif t == 'table' and a.__cells then cells[#cells + 1] = a.__cells[1] cells[#cells + 1] = a.__cells[2]
        elseif t == 'table' and a.x and a.y and a.z then
            cells[#cells + 1] = _f32bits(a.x) | (_f32bits(a.y) << 32)
            cells[#cells + 1] = _f32bits(a.z)
        elseif t == 'nil' then cells[#cells + 1] = 0
        else error('Citizen.InvokeNative: argumento ' .. i .. ' do tipo ' .. t .. ' não é aceito', 2) end
        if #cells > 16 then error('Citizen.InvokeNative: no máximo 16 células', 2) end
    end
    local r = __invoke(math.tointeger(hash) or error('hash precisa ser inteiro', 2), cells)
    if kind == 'float' then return _bitsf32(r[1])
    elseif kind == 'vector' then return vector3(_bitsf32(r[1]), _bitsf32(r[1] >> 32), _bitsf32(r[2]))
    elseif kind == 'entity' then return { __cells = { r[1], r[2] } }
    elseif kind == 'bool' then return (r[1] & 0xFF) ~= 0
    elseif kind == 'cells' then return r end
    return r[1]
end
InvokeNative = Citizen.InvokeNative

-- exports
do
    local mine = {}
    __exports_tbl = mine
    local cache = {}
    exports = setmetatable({}, {
        __call = function(_, name, fn) mine[name] = fn end,
        __newindex = function(_, name, fn) mine[name] = fn end,
        __index = function(_, res)
            local p = cache[res]
            if p then return p end
            p = setmetatable({}, { __index = function(t, fname)
                return function(self, ...)
                    if self == t or self == nil then return __xcall(res, fname, table.pack(...)) end
                    return __xcall(res, fname, table.pack(self, ...))
                end
            end })
            cache[res] = p
            return p
        end,
    })
end

-- state bags (cópia do que o servidor replica; escrever aqui só muda localmente)
do
    local function bag(name)
        return setmetatable({}, {
            __index = function(_, k)
                if k == 'set' then return function(self, key, v) __sbset(name, key, v) end end
                if k == 'bag' then return name end
                return __sbget(name, k)
            end,
            __newindex = function(_, k, v) __sbset(name, k, v) end,
        })
    end
    GlobalState = bag('global')
    function Player(src)
        if src == -1 or src == nil then src = __world().id end
        return { state = bag('player:' .. tostring(src)) }
    end
    function Entity(e) return { state = bag('entity:' .. tostring(e)) } end
    LocalPlayer = setmetatable({}, { __index = function(_, k) if k == 'state' then return Player(-1).state end end })
    function GetPlayerFromStateBagName(n) return tonumber((tostring(n):match('^player:(%d+)$'))) or 0 end
    function GetEntityFromStateBagName(n) return tonumber((tostring(n):match('^entity:(%d+)$'))) or 0 end
    local hs, nid = {}, 0
    function AddStateBagChangeHandler(key, bagName, fn) nid = nid + 1 hs[nid] = { key = key, bag = bagName, fn = fn } return nid end
    function RemoveStateBagChangeHandler(id) hs[id] = nil end
    AddEventHandler('__lv:sbchange', function(b, k, v, rep)
        for _, h in pairs(hs) do
            if (h.key == nil or h.key == '' or h.key == k) and (h.bag == nil or h.bag == '' or h.bag == b) then h.fn(b, k, v, 0, rep) end
        end
    end)
end

-- convars replicados (setr / SetConvarReplicated no servidor)
function GetConvar(k, d) local v = __convar(tostring(k)) if v == nil then return d end return tostring(v) end
function GetConvarInt(k, d) local v = tonumber(__convar(tostring(k))) if v == nil then return d end return math.tointeger(v) or math.floor(v) end
function GetConvarFloat(k, d) local v = tonumber(__convar(tostring(k))) if v == nil then return d end return v + 0.0 end

-- KVP local (arquivo por recurso, no PC do jogador)
function SetResourceKvp(k, v) __kvpset(tostring(k), tostring(v)) end
function SetResourceKvpInt(k, v) __kvpset(tostring(k), math.tointeger(v) or math.floor(tonumber(v) or 0)) end
function SetResourceKvpFloat(k, v) __kvpset(tostring(k), (tonumber(v) or 0) + 0.0) end
SetResourceKvpNoSync, SetResourceKvpIntNoSync, SetResourceKvpFloatNoSync = SetResourceKvp, SetResourceKvpInt, SetResourceKvpFloat
function GetResourceKvpString(k) local v = __kvpget(tostring(k)) if v == nil then return nil end return tostring(v) end
function GetResourceKvpInt(k) return math.tointeger(tonumber(__kvpget(tostring(k))) or 0) or 0 end
function GetResourceKvpFloat(k) return (tonumber(__kvpget(tostring(k))) or 0) + 0.0 end
function DeleteResourceKvp(k) __kvpset(tostring(k), nil) end
DeleteResourceKvpNoSync = DeleteResourceKvp
do
    local finds, nf = {}, 0
    function StartFindKvp(prefix) nf = nf + 1 finds[nf] = { keys = __kvpkeys(tostring(prefix or '')), i = 0 } return nf end
    function FindKvp(h) local f = finds[h] if not f then return nil end f.i = f.i + 1 return f.keys[f.i] end
    function EndFindKvp(h) finds[h] = nil end
end

-- NUI: a página do recurso é a tela declarativa (SetUi). SendNUIMessage entrega a mensagem aos
-- handlers do próprio recurso (AddNuiMessageHandler), que atualizam a tela.
do
    local hs = {}
    function AddNuiMessageHandler(fn) hs[#hs + 1] = fn end
    function SendNUIMessage(msg)
        __nuisend(json.encode(msg)) -- página HTML (ui_page), se o recurso tiver
        for _, f in ipairs(hs) do _run_pub(f, msg) end
    end
    function SendNuiMessage(text) SendNUIMessage(json.decode(text)) end
end
function ShutdownLoadingScreenNui() __loadscreen_off() end
-- v116c (6M): tela de escolher/criar personagem. true = fundo escuro por baixo das páginas (a câmera do jogo
-- sem personagem não aparece) até chamar false (personagem escolhido).
function SetCharacterSelect(on) __selecao(on and true or false) end
ShutdownLoadingScreen = ShutdownLoadingScreenNui
-- Câmera da entrada (camera.rs; o cliente precisa de camera = 1). Nada bloqueia: se a câmera não der certo,
-- o jogo segue com a câmera normal e o motivo vai para o sixm-client.log (linhas "camera:").
-- SixmCameraCinematic(x, y, z, { raio, altura, fov, giro (graus/s), angulo }) gira devagar em volta do ponto.
-- SixmCameraSwitchDown(x, y, z, { alturas = {900, 320, 110, 35}, primeiro, passo, suave (ms), fov }) desce do céu
-- até o ponto em cortes (troca de personagem do GTA V) e volta para a câmera do jogo. Sem x,y,z = o jogador.
-- SixmCameraStop(suave_ms) solta a câmera. Aceitam vector3 no lugar de x, y, z.
function SixmCameraAvailable() return __cam_ok() end
-- v134: animacoes por cenario (cena.rs). Cada argumento e um cenario (numero ou "0x1234ABCD"); o primeiro que o jogo
-- aceitar fica (ex.: a versao masculina e a feminina). O cliente confere no jogo e escreve no log.
function SixmPlayScenario(...) return __cena_tocar({...}) end
function SixmStopScenario() return __cena_parar() end
function SixmScenarioPlaying() return __cena_tocando() end
function SixmScenarioAvailable() return __cena_ok() end
-- v130: true so com a NOSSA camera conferida na tela (a ultima conferencia, a cada 1 s, viu a camera de cinema)
function SixmCameraOnScreen() return __cam_tela() end
-- v158b: true enquanto a tela de carregamento do 6M está na frente do jogo
function SixmLoadingScreenActive() return __carregando_tela() end
-- v137: 'M'/'jason' ou 'F'/'lucia' (o sexo do personagem); true se o pedido foi aceito
-- v139: a vida do jogo (0..200, como o FiveM) e se esta morto; nil antes da primeira leitura
function SixmGetHealth() return __vida_ler() end
-- v139: dano (positivo) ou cura (negativo) na escala 0..200, aplicado no jogo
function SixmDamage(n) return __vida_dano(tonumber(n) or 0) end
-- morte.rs: renasce com vida cheia em x, y, z (heading em graus), vivo ou morto, sem tela de morte; sem x, y, z = vida
-- cheia onde está. true se foi para a fila (roda no próximo tick do jogo). Eventos locais: 'sixm:morreu'
-- {killer (-1 = mundo), weapon, motivo ('servidor'|'jogo'|'script'), x, y, z} e 'sixm:renasceu' {x, y, z, heading}.
-- Só vale com morte_instantanea = 1 ou morte_reviver_script = 1 (chaves do servidor); senão avisa uma vez e devolve false.
local __morte_avisou = false
function SixmRespawn(x, y, z, h)
    if not __morte_script_ok() then
        if not __morte_avisou then
            __morte_avisou = true
            print('^3[multiSIX] SixmRespawn/NetworkResurrectLocalPlayer: desligado (morte_instantanea = 0 e morte_reviver_script = 0)^0')
        end
        return false
    end
    if type(x) == 'table' or type(x) == 'vector3' or type(x) == 'vector4' then x, y, z, h = x.x, x.y, x.z, x.w or x.heading or y end
    return __morte_renascer(tonumber(x), tonumber(y), tonumber(z), tonumber(h))
end
-- FiveM: NetworkResurrectLocalPlayer(x, y, z, heading, invincible, changeTime) = SixmRespawn
function NetworkResurrectLocalPlayer(x, y, z, h) return SixmRespawn(x, y, z, h) end
-- liga/desliga a morte instantânea (morri, revivi) pelo script; a chave do servidor é morte_instantanea = 1
function SixmSetInstantDeath(on) return __morte_ligar(on and true or false) end
function SixmInstantDeath() return __morte_ligada() end
-- v140: combustivel do carro em que o jogador esta (combustivel.rs): fracao 0..1 e capacidade do tanque; nil fora de
-- carro ou antes da primeira leitura (a primeira chamada liga a leitura, a cada 0,5 s, por 10 s depois da ultima chamada)
function SixmGetVehicleFuel() return __comb_ler() end
-- v140: enche o tanque ate a fracao 0..1 (posto de gasolina); true se o pedido foi aceito
function SixmSetVehicleFuel(f) return __comb_por(tonumber(f) or -1) end
-- v140: piso do tanque 0..1 (1.0 = combustivel infinito, 0.0 = normal)
function SixmSetVehicleMinFuel(f) return __comb_min(tonumber(f) or -1) end
-- v165: o carro para os scripts (veiculo.rs). alvo: 'current' (o carro em que o jogador esta) ou 'nearby' (o mais
-- perto, achado por SixmGetNearbyVehicle). Leituras: nil fora de carro / longe ou antes da primeira leitura (0,5 s).
-- Acoes: true se foi para a fila (roda no proximo tick do jogo), ou false e o motivo.
local function __veic_tab(driver, key, lock, engine, eh, bh, model, name, dist)
  if driver == nil then return nil end
  return { driver = driver, keyLocked = key, lockStatus = lock, engineOn = engine, engineHealth = eh,
           bodyHealth = bh, model = model, modelName = name, distance = dist }
end
function SixmGetVehicle() return __veic_tab(__veic_ler()) end
function SixmGetNearbyVehicle(r) return __veic_tab(__veic_perto(tonumber(r) or 5)) end
function SixmSetVehicleDoorsLocked(alvo, n) return __veic_acao('tranca', tostring(alvo or 'current'), tonumber(n) or -1, false) end
function SixmUnlockVehicleKeys(alvo) return __veic_acao('destravar', tostring(alvo or 'current'), 0, false) end
function SixmLockVehicleKeys(alvo) return __veic_acao('travar', tostring(alvo or 'current'), 0, false) end
function SixmSetVehicleEngine(on)
  if on == nil then return __veic_acao('soltar', 'current', 0, false) end
  return __veic_acao(on and 'ligar' or 'desligar', 'current', 0, false)
end
function SixmSetVehicleDoor(alvo, porta, abrir) return __veic_acao('porta', tostring(alvo or 'current'), tonumber(porta) or -1, abrir and true or false) end
function SixmRepairVehicle(alvo) return __veic_acao('consertar', tostring(alvo or 'current'), 0, false) end
function SixmSetProtagonist(v) return __protagonista(tostring(v or '')) end
-- v157: corpo OTHER (npc.rs): peds comuns do jogo como corpo do personagem. Catálogo: { {id, label, sexo ('M'/'F'),
-- hash ('0x...'), foto (true se a foto do rosto já existe)}, ... }. SixmStagePed(id) mostra o ped no palco (nil = o
-- jogador); SixmStagePedStatus(id) -> 'ready' | 'loading' | 'failed', motivo | nil. SixmSetPlayerModel(id): o ped vira
-- o jogador (ao entrar no jogo); SixmGetPlayerModel() -> id quando o corpo do jogador já é o ped, senão nil.
function SixmPedCatalog() return __npc_catalogo() end
function SixmStagePed(id) return __npc_previa(id and tostring(id) or '') end
function SixmStagePedStatus(id) return __npc_estado(tostring(id or '')) end
function SixmSetPlayerModel(id) return __npc_trocar(tostring(id or '')) end
function SixmGetPlayerModel() return __npc_ativo() end
-- v159b: onde está a cabeça do ped da prévia (x, y, z) ou nil (sem prévia na tela): a câmera da foto mira nela
function SixmStagePedHead() return __npc_cabeca() end
-- v157: foto do rosto (rostos.rs; o Lua mostra o ped e aponta a câmera para o rosto antes): true se começou;
-- status 'done' | 'busy' | 'failed', motivo | nil. Disponível = captura de quadros do VODKA ligada.
function SixmPedPhoto(id) return __rosto_pedir(tostring(id or '')) end
function SixmPedPhotoStatus(id) return __rosto_estado(tostring(id or '')) end
function SixmPedPhotoAvailable() return __rosto_ok() end
-- v156: HUD: { carro, kmh, motor, porta, oxigenio (0..1), submerso }; nil antes da primeira leitura ou sem as nativas
-- (painel.rs). A primeira chamada liga a leitura (a cada 0,15 s) por 10 s depois da última chamada.
function SixmGetHudInfo() return __painel_ler() end
-- v156: palco da tela de personagem (palco.rs): segura o personagem parado em x, y, z, heading (graus); true se aceito.
function SixmStage(x, y, z, h)
    if type(x) == 'table' then x, y, z, h = x.x, x.y, x.z, x.heading or y end
    return __palco_por(tonumber(x) or 0, tonumber(y) or 0, tonumber(z) or 0, tonumber(h))
end
-- solta o personagem; com x, y, z (heading), leva para lá depois de soltar (o ponto de nascer)
function SixmStageRelease(x, y, z, h)
    if type(x) == 'table' then x, y, z, h = x.x, x.y, x.z, x.heading or y end
    return __palco_soltar(tonumber(x), tonumber(y), tonumber(z), tonumber(h))
end
-- v140: o protagonista de verdade lido no jogo: 'jason', 'lucia' (ou hash em hex); nil antes da primeira leitura
function SixmGetProtagonist() return __protagonista_real() end
-- v140: armas do SEU personagem (armas.rs; o cliente precisa de armas = 1). Nome = id do catalogo do jogo
-- ('klose_k17'), o nome ('Klose K17') ou '0x5875B5DC'; a lista: SixmWeaponCatalog(). O cliente confere com
-- IS_WEAPON_VALID, equipa so se tem lugar no corpo (2 longas, 2 curtas, 1 corpo a corpo, 1 de arremesso) e senao
-- GUARDA; nunca derruba arma no chao. Retornam true se o pedido entrou na fila (o resultado vai para o log, "armas:").
-- municao nil = 1 pente.
function SixmGiveWeapon(nome, municao) return __arma_dar(tostring(nome or ''), tonumber(municao)) end
function SixmCreateObject(m, x, y, z, giro, chao) return __obj_criar(tostring(m or ''), tonumber(x) or 0, tonumber(y) or 0, tonumber(z) or 0, tonumber(giro), chao ~= false, false) end
function SixmCreateWeaponObject(a, x, y, z, giro, chao) return __obj_criar(tostring(a or ''), tonumber(x) or 0, tonumber(y) or 0, tonumber(z) or 0, tonumber(giro), chao ~= false, true) end
function SixmDeleteObject(id) if tonumber(id) then __obj_apagar(math.floor(tonumber(id))) end end
function SixmObjectState(id) if not tonumber(id) then return nil end return __obj_estado(math.floor(tonumber(id))) end
function SixmTestModels(t) if type(t) ~= 'table' then return false end return __obj_testar(t) end
function SixmModelValid(n) return __obj_valido(tostring(n or '')) end
function SixmWeaponModelKnown(a) return __obj_arma_conhecida(tostring(a or '')) end
function SixmRemoveAllWeapons() return __arma_tirar() end
function SixmSetWeaponAmmo(nome, n) return __arma_municao(tostring(nome or ''), tonumber(n) or 0) end
-- a ultima foto (atualiza a cada chamada, chega no proximo quadro): { {id, nome, hash, tipo, noCorpo, naMao, balas}, ... }
function SixmGetWeapons() return __arma_lista() end
function SixmWeaponCatalog() return __arma_catalogo() end
-- v182: hash do GTA V (GetHashKey('WEAPON_PISTOL'), vindo do servidor) -> nome, para virar a arma do GTA VI parecida.
-- Os nomes vêm de uma lista do GTA V e de todo 'weapon_*' que aparece nos arquivos dos recursos (_armaRegistrar).
local _armasNome, _armaDoVi = {}, {}
local function _h32(x) return (math.tointeger(x) or 0) & 0xFFFFFFFF end
local _armasPend = {}
function _armaRegistrar(t)
    for _, n in ipairs(t or {}) do if type(n) == 'string' then _armasPend[#_armasPend + 1] = n end end
end
local function _armasResolver()
    if #_armasPend == 0 or not GetHashKey then return end
    local p = _armasPend
    _armasPend = {}
    for _, n in ipairs(p) do local h = _h32(GetHashKey(n)) if not _armasNome[h] then _armasNome[h] = n end end
end
_armaRegistrar({ 'WEAPON_PISTOL', 'WEAPON_PISTOL_MK2', 'WEAPON_COMBATPISTOL', 'WEAPON_APPISTOL', 'WEAPON_STUNGUN', 'WEAPON_PISTOL50',
    'WEAPON_SNSPISTOL', 'WEAPON_SNSPISTOL_MK2', 'WEAPON_HEAVYPISTOL', 'WEAPON_VINTAGEPISTOL', 'WEAPON_FLAREGUN', 'WEAPON_MARKSMANPISTOL',
    'WEAPON_REVOLVER', 'WEAPON_REVOLVER_MK2', 'WEAPON_DOUBLEACTION', 'WEAPON_CERAMICPISTOL', 'WEAPON_NAVYREVOLVER', 'WEAPON_GADGETPISTOL',
    'WEAPON_MICROSMG', 'WEAPON_SMG', 'WEAPON_SMG_MK2', 'WEAPON_ASSAULTSMG', 'WEAPON_COMBATPDW', 'WEAPON_MACHINEPISTOL', 'WEAPON_MINISMG',
    'WEAPON_TECPISTOL', 'WEAPON_PUMPSHOTGUN', 'WEAPON_PUMPSHOTGUN_MK2', 'WEAPON_SAWNOFFSHOTGUN', 'WEAPON_ASSAULTSHOTGUN', 'WEAPON_BULLPUPSHOTGUN',
    'WEAPON_MUSKET', 'WEAPON_HEAVYSHOTGUN', 'WEAPON_DBSHOTGUN', 'WEAPON_AUTOSHOTGUN', 'WEAPON_COMBATSHOTGUN', 'WEAPON_ASSAULTRIFLE',
    'WEAPON_ASSAULTRIFLE_MK2', 'WEAPON_CARBINERIFLE', 'WEAPON_CARBINERIFLE_MK2', 'WEAPON_ADVANCEDRIFLE', 'WEAPON_SPECIALCARBINE',
    'WEAPON_SPECIALCARBINE_MK2', 'WEAPON_BULLPUPRIFLE', 'WEAPON_BULLPUPRIFLE_MK2', 'WEAPON_COMPACTRIFLE', 'WEAPON_MILITARYRIFLE',
    'WEAPON_HEAVYRIFLE', 'WEAPON_TACTICALRIFLE', 'WEAPON_MG', 'WEAPON_COMBATMG', 'WEAPON_COMBATMG_MK2', 'WEAPON_GUSENBERG',
    'WEAPON_SNIPERRIFLE', 'WEAPON_HEAVYSNIPER', 'WEAPON_HEAVYSNIPER_MK2', 'WEAPON_MARKSMANRIFLE', 'WEAPON_MARKSMANRIFLE_MK2',
    'WEAPON_PRECISIONRIFLE', 'WEAPON_KNIFE', 'WEAPON_DAGGER', 'WEAPON_MACHETE', 'WEAPON_SWITCHBLADE', 'WEAPON_BAT', 'WEAPON_KNUCKLE',
    'WEAPON_HATCHET', 'WEAPON_NIGHTSTICK', 'WEAPON_FLASHLIGHT', 'WEAPON_BATTLEAXE', 'WEAPON_KARAMBIT' })
function __armasTexto(src)
    local t = {}
    for n in tostring(src):gmatch('[Ww][Ee][Aa][Pp][Oo][Nn]_[%w_]+') do t[#t + 1] = n end
    _armaRegistrar(t)
end
local function _armanome(a)
    if type(a) == 'number' then
        _armasResolver()
        local h = _h32(a)
        return _armasNome[h] or string.format('0x%08X', h)
    end
    return tostring(a or '')
end
-- nomes do FiveM: so o proprio personagem (o ped e ignorado)
function GiveWeaponToPed(ped, arma, municao)
    local nome = _armanome(arma)
    local vi = __arma_hash(nome)
    if vi then _armaDoVi[vi] = arma if type(arma) == 'number' then __arma_lembrar(vi, math.tointeger(arma) or 0, true) end end
    return __arma_dar(nome, tonumber(municao))
end
local function _lembrarFraco(arma)
    if type(arma) ~= 'number' then return end
    local vi = __arma_hash(_armanome(arma))
    if vi then __arma_lembrar(vi, math.tointeger(arma) or 0, false) end
end
-- v190: a lista das armas é lida do jogo uma vez por tick (o hud da ZTK chegava a ~15 mil chamadas por tick)
local _minhasL, _minhasT = nil, nil
local function _minhas()
    local t = __now()
    if _minhasL and _minhasT == t then return _minhasL end
    local ok, l = pcall(SixmGetWeapons)
    _minhasL, _minhasT = ok and type(l) == 'table' and l or {}, t
    return _minhasL
end
function HasPedGotWeapon(ped, arma)
    local vi = __arma_hash(_armanome(arma))
    if not vi then return false end
    for _, w in ipairs(_minhas()) do
        if _h32(w.hash) == vi then
            -- v187: varias armas do GTA V viram a mesma do GTA VI; so a que foi dada conta como "tenho"
            local o = _armaDoVi[vi] or __arma_original(vi)
            if o and type(arma) == 'number' and _h32(o) ~= _h32(arma) then return false end
            return true
        end
    end
    return false
end
function GetSelectedPedWeapon(ped)
    for _, w in ipairs(_minhas()) do
        if w.naMao then local h = _h32(w.hash) return _armaDoVi[h] or __arma_original(h) or h end
    end
    return GetHashKey('WEAPON_UNARMED')
end
function IsPedArmed(ped, flags) return GetSelectedPedWeapon(ped) ~= GetHashKey('WEAPON_UNARMED') end
function GetAmmoInPedWeapon(ped, arma)
    local vi = __arma_hash(_armanome(arma))
    for _, w in ipairs(_minhas()) do if _h32(w.hash) == vi then return math.tointeger(w.balas) or 0 end end
    return 0
end
local _desarmado = {}
function SetCurrentPedWeapon(ped, arma, ...)
    local nome = _armanome(arma)
    _lembrarFraco(arma)
    -- v187: quem guarda a arma (desarmado) aparece no log, para achar o script que "tira a arma da mao"
    if nome:upper() == 'WEAPON_UNARMED' then
        local r = (GetCurrentResourceName and GetCurrentResourceName()) or '?'
        local n = (_desarmado[r] or 0) + 1
        _desarmado[r] = n
        if n <= 40 then
            local w = '?'
            for _, x in ipairs(_minhas()) do if x.naMao then w = tostring(x.nome or x.hash) end end
            print(('^3[multiSIX] SetCurrentPedWeapon(WEAPON_UNARMED) pedido por %s (na mao: %s) #%d^0'):format(r, w, n))
        end
    end
    return __arma_mao(nome)
end
local _tirarAviso = {}
function RemoveWeaponFromPed(ped, arma)
    -- v187: ainda NAO tira (o anti-cheat do ZTK tiraria armas boas por engano); so avisa no log quem pediu
    local nome = _armanome(arma)
    local r = (GetCurrentResourceName and GetCurrentResourceName()) or '?'
    local k = r .. '|' .. nome
    if not _tirarAviso[k] then
        _tirarAviso[k] = true
        print(('^3[multiSIX] RemoveWeaponFromPed(%s) pedido por %s: ignorado^0'):format(nome, r))
    end
end
function RemoveAllPedWeapons(ped) return __arma_tirar() end
function SetPedAmmo(ped, arma, n) return __arma_municao(_armanome(arma), tonumber(n) or 0) end
-- v140: roupa por hash de item (o GTA VI não tem drawable/texture). hash = "0x5A25A67E" (ou com pacote
-- "0x44E21C905A25A67E"). true = pedido aceito (o cliente põe/tira no jogo e escreve "roupa:" no sixm-client.log).
-- Vestir NÃO tira a peça antiga do mesmo lugar: tire antes com SixmRemoveItem.
-- v155: sexo (opcional) = sexo do catálogo da peça (1 Jason, 2 Lucia, 0 os dois): se não bate com o corpo de verdade
-- (SixmGetProtagonist), recusa (false) e escreve "roupa: RECUSADO" no log.
function SixmWearItem(h, sexo) return __roupa_vestir(h, sexo) end
function SixmRemoveItem(h) return __roupa_tirar(h) end
-- lista de "0x..." (item | pacote << 32) do que o personagem veste, lida do jogo (nil antes da primeira leitura)
function SixmGetWornItems() return __roupa_usando() end
local function _camargs(x, y, z, o)
    if type(x) == 'table' then o, x, y, z = y, x.x, x.y, x.z end
    local t = {}
    for k, v in pairs(type(o) == 'table' and o or {}) do t[k] = v end
    t.x, t.y, t.z = x, y, z
    return t
end
function SixmCameraCinematic(x, y, z, o) __cam('cinematica', _camargs(x, y, z, o)) end
function SixmCameraSwitchDown(x, y, z, o) __cam('descida', _camargs(x, y, z, o)) end
function SixmCameraStop(ms) __cam('parar', { suave = tonumber(ms) or 0 }) end
function TriggerLatentServerEvent(name, bps, ...) TriggerServerEvent(name, ...) end
"#;

/// Peças do Citizen do FiveM (promise, Await, msgpack, vetores, joaat...): o mesmo arquivo do servidor.
const CITIZEN_INC: &str = include_str!("../../../../online/script/citizen_prelude.inc");

fn citizen_prelude() -> &'static str {
    CITIZEN_INC.trim().trim_start_matches("R\"LUA(").trim_end_matches(")LUA\"")
}

/// v169: funções do FiveM no cliente em cima do que o multiSIX mede (carro atual/perto, vida, teclas, textos, blips).
const FIVEM_CLIENT: &str = include_str!("fivem_cliente.lua");

/// No cliente o Lua não tem `debug`: o mínimo que as bases usam para mensagens de erro.
const CLIENT_COMPAT: &str = r#"
debug = debug or {
    traceback = function(m) if m == nil then return '' end return tostring(m) end,
    getinfo = function() local n = GetCurrentResourceName() return { source = '@' .. n, short_src = n, currentline = 0, what = 'Lua' } end,
}
"#;

const PRELUDE: &str = r#"
local _handlers, _net, _cmds, _nui, _threads = {}, {}, {}, {}, {}
local _log, _now = __log, __now
local function _err(e) _log('erro: ' .. tostring(e)) end
local function _run(fn, ...)
    local co = coroutine.create(fn)
    local ok, w = coroutine.resume(co, ...)
    if not ok then _err(w)
    elseif coroutine.status(co) == 'suspended' then _threads[#_threads + 1] = { co = co, at = _now() + (tonumber(w) or 0) } end
end
function Wait(ms)
    if not coroutine.isyieldable() then error('Wait só funciona dentro de CreateThread, SetTimeout, eventos e callbacks', 2) end
    coroutine.yield(ms or 0)
end
function CreateThread(fn) _run(fn) end
_run_pub = _run
function SetTimeout(ms, fn) _run(function() Wait(ms) fn() end) end
Citizen = { Wait = Wait, CreateThread = CreateThread, SetTimeout = SetTimeout }
function __tick(now)
    local list = _threads
    _threads = {}
    for _, t in ipairs(list) do
        if t.at <= now then
            local ok, w = coroutine.resume(t.co)
            if not ok then _err(w)
            elseif coroutine.status(t.co) == 'suspended' then _threads[#_threads + 1] = { co = t.co, at = now + (tonumber(w) or 0) } end
        else _threads[#_threads + 1] = t end
    end
    return #_threads
end
function AddEventHandler(name, fn)
    local l = _handlers[name] or {}
    _handlers[name] = l
    local h = { name = name, fn = fn }
    l[#l + 1] = h
    return h
end
function RemoveEventHandler(h)
    local l = h and _handlers[h.name]
    if not l then return end
    for i, x in ipairs(l) do if x == h then table.remove(l, i) return end end
end
function RegisterNetEvent(name, fn) _net[name] = true if fn then return AddEventHandler(name, fn) end end
RegisterClientEvent = RegisterNetEvent
function TriggerEvent(name, ...) __emit(name, { ... }, select('#', ...)) end
function TriggerServerEvent(name, ...) __send(name, { ... }, select('#', ...)) end
function __dispatch(name, args, net)
    if net and not _net[name] then return false end
    local l = _handlers[name]
    if not l or #l == 0 then return false end
    for _, h in ipairs({ table.unpack(l) }) do _run(h.fn, table.unpack(args, 1, args.n or #args)) end
    return true
end
function RegisterCommand(name, fn) _cmds[name] = fn __cmd(name) end
function __command(name, args, raw) local f = _cmds[name] if f then _run(f, 0, args, raw) return true end return false end
function ExecuteCommand(line) __exec(tostring(line)) end
function RegisterKeyMapping(cmd, desc, dev, key) __keymap(tostring(cmd), tostring(key)) end
function RegisterNuiCallback(a, fn) _nui[a] = fn end
RegisterNUICallback = RegisterNuiCallback
function __nui(a, data, rid)
    local f = _nui[a]
    if f then _run(f, data, function(r) if rid then __nuireply(rid, r) end end) return true end
    return false
end
function SetUi(name, t) __ui(tostring(name), t) end
function RemoveUi(name) __ui(tostring(name), nil) end
function SetNuiFocus(k, m) __focus(k and true or false, m and true or false) end
function IsNuiFocused() return __focused() end
local _warned = {}
local function _missing(n) return function() if not _warned[n] then _warned[n] = true _log(n .. ' não existe no 6M (veja docs/scripts-nui.md)') end end end
DrawText2D = _missing('DrawText2D (use SetUi)')
-- vetores como no FiveM: vector2/3/4, vec(), troca de campos (v.xy, v.xyz), + - * / , # (tamanho), ==
local vmt = {}
local function _vn(a) return (a.w ~= nil and 4) or (a.z ~= nil and 3) or 2 end
local function _vmk(t) local n = #t if n == 2 then return vector2(t[1], t[2]) elseif n == 3 then return vector3(t[1], t[2], t[3]) elseif n == 4 then return vector4(t[1], t[2], t[3], t[4]) end return nil end
vmt.__index = function(v, k)
    if type(k) == 'string' and #k >= 2 and #k <= 4 and k:match('^[xyzw]+$') then
        local t = {}
        for c in k:gmatch('.') do local x = rawget(v, c) if x == nil then return nil end t[#t + 1] = x end
        return _vmk(t)
    end
    if k == 1 then return rawget(v, 'x') elseif k == 2 then return rawget(v, 'y') elseif k == 3 then return rawget(v, 'z') elseif k == 4 then return rawget(v, 'w') end
    return nil
end
local function _vop(a, b, f)
    if type(a) == 'number' then a, b = b, a end
    local n = _vn(a)
    local r = {}
    for i, c in ipairs({ 'x', 'y', 'z', 'w' }) do
        if i > n then break end
        local bv = type(b) == 'number' and b or (b[c] or 0)
        r[i] = f(a[c], bv)
    end
    return _vmk(r)
end
vmt.__add = function(a, b) return _vop(a, b, function(x, y) return x + y end) end
vmt.__sub = function(a, b)
    if type(a) == 'number' then return _vop(b, a, function(x, y) return y - x end) end
    return _vop(a, b, function(x, y) return x - y end)
end
vmt.__mul = function(a, b) return _vop(a, b, function(x, y) return x * y end) end
vmt.__div = function(a, b) return _vop(a, b, function(x, y) return x / y end) end
vmt.__unm = function(a) return _vop(a, -1, function(x, y) return x * y end) end
vmt.__eq = function(a, b) return a.x == b.x and a.y == b.y and a.z == b.z and a.w == b.w end
vmt.__len = function(a) return math.sqrt(a.x * a.x + a.y * a.y + (a.z or 0) * (a.z or 0) + (a.w or 0) * (a.w or 0)) end
vmt.__tostring = function(a)
    local n = _vn(a)
    if n == 2 then return ('vector2(%.2f, %.2f)'):format(a.x, a.y) end
    if n == 4 then return ('vector4(%.2f, %.2f, %.2f, %.2f)'):format(a.x, a.y, a.z, a.w) end
    return ('vector3(%.2f, %.2f, %.2f)'):format(a.x, a.y, a.z)
end
function vector2(x, y) return setmetatable({ x = x or 0, y = y or 0 }, vmt) end
function vector3(x, y, z)
    if type(x) == 'table' then return setmetatable({ x = x.x or x[1] or 0, y = x.y or x[2] or 0, z = x.z or x[3] or 0 }, vmt) end
    return setmetatable({ x = x or 0, y = y or 0, z = z or 0 }, vmt)
end
function vector4(x, y, z, w) return setmetatable({ x = x or 0, y = y or 0, z = z or 0, w = w or 0 }, vmt) end
function vec(...) local t = { ... } return _vmk(t) or vector3(t[1], t[2], t[3]) end
quat = quat or function(w, x, y, z) return vector4(x, y, z, w) end
function PlayerId() return __world().id end
function PlayerPedId() return __world().id end
function GetPlayerPed(id) if id == -1 or id == nil then return __world().id end return id end
function GetPlayerServerId(id) if id == -1 then return __world().id end return id end
function GetPlayerFromServerId(id) return id end
function GetActivePlayers()
    local w, out = __world(), {}
    if w.id ~= 0 then out[1] = w.id end
    for _, p in ipairs(w.players) do out[#out + 1] = p.id end
    return out
end
local function _find(id)
    local w = __world()
    if id == w.id or id == -1 then return { name = w.name, x = w.x, y = w.y, z = w.z, h = w.h } end
    for _, p in ipairs(w.players) do if p.id == id then return p end end
end
function GetPlayerName(id) local p = _find(id) return p and p.name or '' end
function DoesEntityExist(e) return _find(e) ~= nil end
function GetEntityCoords(e) local p = _find(e) if not p then return vector3() end return vector3(p.x, p.y, p.z) end
function GetEntityHeading(e) local p = _find(e) return p and p.h or 0.0 end
function ShowNotification(text) __note(tostring(text)) end
function print(...)
    local t = table.pack(...)
    for i = 1, t.n do t[i] = tostring(t[i]) end
    _log(table.concat(t, '\t'))
end
local _load = load
load = function(c, n, m, e) if e == nil then return _load(c, n, 't') end return _load(c, n, 't', e) end
"#;

/// Um recurso rodando no seu próprio Lua.
pub struct Runtime {
    pub name: String,
    lua: Lua,
    out: Rc<RefCell<Outbox>>,
    deadline: Arc<AtomicU64>,
    epoch: Instant,
}

/// Corta o texto em pedaços de até `max` bytes sem partir uma letra no meio.
fn utf8_chunks(s: &str, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        let mut cut = rest.len().min(max);
        while !rest.is_char_boundary(cut) {
            cut -= 1;
        }
        out.push(rest[..cut].to_string());
        rest = &rest[cut..];
    }
    out
}

/// v189 `vida_escala_gta5 = 1` (chave do servidor): GetEntityHealth devolve 100 + vida/2 (vivo) e 0 (morto), como os
/// scripts do FiveM esperam (eles tratam "<= 101" como morto; aqui a vida vai de 0 a 200 e só 0 é morto).
pub static VIDA_GTA5: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ARMA_ORIGINAL: std::sync::Mutex<Option<HashMap<u32, i64>>> = std::sync::Mutex::new(None);
static BIG_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn ms_since(epoch: Instant) -> u64 {
    epoch.elapsed().as_millis() as u64
}

impl Runtime {
    pub fn new(name: &str, world: Rc<RefCell<World>>, focus: Rc<RefCell<bool>>) -> mlua::Result<Runtime> {
        let lua = Lua::new_with(StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::COROUTINE | StdLib::UTF8 | StdLib::OS, LuaOptions::default())?;
        {
            // os só com relógio e data (como no servidor)
            let os: Table = lua.globals().get("os")?;
            for k in ["execute", "exit", "remove", "rename", "tmpname", "getenv", "setlocale"] {
                os.raw_set(k, LuaValue::Nil)?;
            }
        }
        lua.set_memory_limit(MEMORY_LIMIT)?;
        let epoch = Instant::now();
        let deadline = Arc::new(AtomicU64::new(u64::MAX));
        let d = deadline.clone();
        lua.set_global_hook(HookTriggers::new().every_nth_instruction(20_000), move |_, _| {
            if ms_since(epoch) > d.load(Ordering::Relaxed) {
                Err(mlua::Error::runtime(format!("script parado: passou de {} s sem devolver o controle (laço sem Wait?)", CALL_LIMIT.as_secs())))
            } else {
                Ok(VmState::Continue)
            }
        })?;
        let out = Rc::new(RefCell::new(Outbox::default()));
        let g = lua.globals();
        let o = out.clone();
        g.set("__log", lua.create_function(move |_, s: String| Ok(o.borrow_mut().logs.push(s)))?)?;
        g.set("__now", lua.create_function(move |_, ()| Ok(ms_since(epoch)))?)?;
        g.set("GetGameTimer", lua.create_function(move |_, ()| Ok(ms_since(epoch)))?)?;
        let rn = name.to_string();
        g.set("GetCurrentResourceName", lua.create_function(move |_, ()| Ok(rn.clone()))?)?;
        let args_of = |t: &Table, n: usize| -> Value { Value::Array((1..=n).map(|i| lua_to_json_t(&t.raw_get(i).unwrap_or(LuaValue::Nil), 0, true)).collect()) };
        let o = out.clone();
        g.set(
            "__send",
            lua.create_function(move |_, (name, t, n): (String, Table, usize)| {
                let args = args_of(&t, n).to_string();
                // o servidor lê pacotes de até 2048 bytes: evento maior vai em pedaços e o servidor junta
                if args.len() <= 1500 {
                    o.borrow_mut().server_events.push((name, args));
                    return Ok(());
                }
                // v169: até 64 KB em pedaços de 1200 bytes (__sixm:big)
                if args.len() > 64 * 1024 {
                    return Err(mlua::Error::runtime("TriggerServerEvent: argumentos grandes demais (máx. 64 KB)"));
                }
                let id = BIG_ID.fetch_add(1, Ordering::Relaxed) as i64;
                let parts: Vec<String> = utf8_chunks(&args, 1200);
                let total = parts.len();
                for (i, p) in parts.into_iter().enumerate() {
                    o.borrow_mut().server_events.push(("__sixm:big".into(), serde_json::json!([id, i, total, name, p]).to_string()));
                }
                Ok(())
            })?,
        )?;
        let o = out.clone();
        g.set("__emit", lua.create_function(move |_, (name, t, n): (String, Table, usize)| Ok(o.borrow_mut().local_events.push((name, args_of(&t, n)))))?)?;
        let o = out.clone();
        g.set(
            "__ui",
            lua.create_function(move |_, (name, t): (String, LuaValue)| {
                let op = match &t {
                    LuaValue::Nil => UiOp::Remove(name),
                    v => UiOp::Set(name, lua_to_json(v, 0)),
                };
                Ok(o.borrow_mut().ui.push(op))
            })?,
        )?;
        let o = out.clone();
        let f = focus.clone();
        g.set(
            "__focus",
            lua.create_function(move |_, (k, m): (bool, bool)| {
                *f.borrow_mut() = k || m;
                Ok(o.borrow_mut().focus = Some((k, m)))
            })?,
        )?;
        g.set("__focused", lua.create_function(move |_, ()| Ok(*focus.borrow()))?)?;
        let o = out.clone();
        g.set("__cmd", lua.create_function(move |_, n: String| Ok(o.borrow_mut().commands.push(n)))?)?;
        let o = out.clone();
        g.set("__keymap", lua.create_function(move |_, (c, k): (String, String)| Ok(o.borrow_mut().keymaps.push((c, k))))?)?;
        let o = out.clone();
        g.set("__exec", lua.create_function(move |_, l: String| Ok(o.borrow_mut().exec.push(l)))?)?;
        let o = out.clone();
        g.set("__note", lua.create_function(move |_, l: String| Ok(o.borrow_mut().notes.push(l)))?)?;
        g.set(
            "__world",
            lua.create_function(move |lua, ()| {
                let w = world.borrow();
                let t = lua.create_table()?;
                t.set("id", w.my_id)?;
                t.set("name", w.my_name.as_str())?;
                t.set("x", w.pos[0])?;
                t.set("y", w.pos[1])?;
                t.set("z", w.pos[2])?;
                t.set("h", w.heading)?;
                let ps = lua.create_table()?;
                for (i, (id, name, p)) in w.players.iter().enumerate() {
                    let e = lua.create_table()?;
                    e.set("id", *id)?;
                    e.set("name", name.as_str())?;
                    e.set("x", p[0])?;
                    e.set("y", p[1])?;
                    e.set("z", p[2])?;
                    ps.raw_set(i + 1, e)?;
                }
                t.set("players", ps)?;
                Ok(t)
            })?,
        )?;
        let json = lua.create_table()?;
        json.set("encode", lua.create_function(|_, v: LuaValue| Ok(lua_to_json(&v, 0).to_string()))?)?;
        json.set(
            "decode",
            lua.create_function(|lua, s: String| match serde_json::from_str::<Value>(&s) {
                Ok(v) => json_to_lua(lua, &v),
                Err(_) => Ok(LuaValue::Nil),
            })?,
        )?;
        g.set("json", json)?;
        let rt = Runtime { name: name.to_string(), lua, out, deadline, epoch };
        rt.guarded(|lua| lua.load(PRELUDE).set_name("=6m-prelude").exec())?;
        Ok(rt)
    }

    /// Liga a API de plataforma (nativas, exports, state bags, convars, KVP, NUI, loadscreen).
    pub fn attach(&self, shared: Rc<RefCell<Shared>>) -> mlua::Result<()> {
        let lua = &self.lua;
        let g = lua.globals();
        let sh = shared.clone();
        g.set(
            "__invoke",
            lua.create_function(move |lua, (hash, cells): (i64, Table)| {
                let (level, caller) = match &sh.borrow().natives {
                    Some((l, c)) => (*l, Some(c.clone())),
                    None => (0, None),
                };
                let (name, rva) = native_lookup(hash as u64, level).map_err(mlua::Error::runtime)?;
                let caller = caller.ok_or_else(|| mlua::Error::runtime("nativas desligadas"))?;
                let args: Vec<u64> = cells.sequence_values::<i64>().filter_map(Result::ok).map(|c| c as u64).take(16).collect();
                let r = caller(rva, &args).map_err(|e| mlua::Error::runtime(format!("{name}: {e}")))?;
                lua.create_sequence_from(r.iter().map(|c| *c as i64))
            })?,
        )?;
        let sh = shared.clone();
        let me = self.name.clone();
        g.set(
            "__xcall",
            lua.create_function(move |lua, (res, name, args): (String, String, Table)| {
                let (real, other) = {
                    let s = sh.borrow();
                    let real = s.real_name(&res);
                    let other = s.luas.get(&real).cloned();
                    (real, other)
                };
                let other = other.ok_or_else(|| mlua::Error::runtime(format!("o recurso {res} não está rodando neste cliente")))?;
                let n: usize = args.get("n").unwrap_or(0);
                let tbl: Table = other.globals().get("__exports_tbl")?;
                let f: Function = tbl.get(name.as_str()).map_err(|_| mlua::Error::runtime(format!("{res} não tem o export {name}")))?;
                let mut mv = Vec::new();
                for i in 1..=n {
                    mv.push(cross(&sh, (lua, &me), (&other, &real), args.raw_get(i)?, 0)?);
                }
                sh.borrow_mut().invokers.push(me.clone());
                let out = f.call::<MultiValue>(MultiValue::from_iter(mv));
                sh.borrow_mut().invokers.pop();
                let mut back = Vec::new();
                for v in out? {
                    back.push(cross(&sh, (&other, &real), (lua, &me), v, 0)?);
                }
                Ok(MultiValue::from_iter(back))
            })?,
        )?;
        let sh = shared.clone();
        let me = self.name.clone();
        g.set(
            "GetInvokingResource",
            lua.create_function(move |_, ()| Ok(sh.borrow().invokers.iter().rev().find(|r| **r != me).cloned()))?,
        )?;
        let sh = shared.clone();
        g.set(
            "LoadResourceFile",
            lua.create_function(move |_, (res, path): (String, String)| {
                let s = sh.borrow();
                let real = s.real_name(&res);
                Ok(s.files.get(&real).and_then(|m| m.get(path.trim_start_matches("./"))).cloned())
            })?,
        )?;
        let sh = shared.clone();
        g.set(
            "GetResourceState",
            lua.create_function(move |_, res: String| {
                let s = sh.borrow();
                let real = s.real_name(&res);
                Ok(if s.luas.contains_key(&real) { "started" } else if s.files.contains_key(&real) { "starting" } else { "missing" })
            })?,
        )?;
        g.set("IsDuplicityVersion", lua.create_function(|_, ()| Ok(false))?)?;
        let sh = shared.clone();
        g.set(
            "__sbget",
            lua.create_function(move |lua, (bag, key): (String, String)| match sh.borrow().bags.get(&bag).and_then(|b| b.get(&key)) {
                Some(v) => json_to_lua(lua, v),
                None => Ok(LuaValue::Nil),
            })?,
        )?;
        let sh = shared.clone();
        let o = self.out.clone();
        g.set(
            "__sbset",
            lua.create_function(move |_, (bag, key, v): (String, String, LuaValue)| {
                let j = lua_to_json(&v, 0);
                let mut s = sh.borrow_mut();
                let b = s.bags.entry(bag.clone()).or_insert_with(|| Value::Object(Map::new()));
                if let Value::Object(m) = b {
                    if j.is_null() {
                        m.remove(&key);
                    } else {
                        m.insert(key.clone(), j.clone());
                    }
                }
                o.borrow_mut().local_events.push(("__lv:sbchange".into(), Value::Array(vec![bag.into(), key.into(), j, false.into()])));
                Ok(())
            })?,
        )?;
        let sh = shared.clone();
        g.set(
            "__convar",
            lua.create_function(move |lua, k: String| match sh.borrow().convars.get(&k) {
                Some(v) => json_to_lua(lua, v),
                None => Ok(LuaValue::Nil),
            })?,
        )?;
        let file = shared.borrow().kvp_dir.as_ref().map(|d| d.join(format!("{}.json", self.name)));
        let kvp: Rc<RefCell<Map<String, Value>>> = Rc::new(RefCell::new(
            file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(),
        ));
        let k2 = kvp.clone();
        g.set(
            "__kvpset",
            lua.create_function(move |_, (k, v): (String, LuaValue)| {
                if k.is_empty() || k.len() > 255 {
                    return Err(mlua::Error::runtime("KVP: chave vazia ou maior que 255"));
                }
                let j = lua_to_json(&v, 0);
                if j.to_string().len() > 64 * 1024 {
                    return Err(mlua::Error::runtime("KVP: valor maior que 64 KB"));
                }
                let mut m = k2.borrow_mut();
                if j.is_null() {
                    m.remove(&k);
                } else {
                    if !m.contains_key(&k) && m.len() >= 10_000 {
                        return Err(mlua::Error::runtime("KVP: limite de 10000 chaves"));
                    }
                    m.insert(k, j);
                }
                if let Some(f) = &file {
                    if let Some(d) = f.parent() {
                        let _ = std::fs::create_dir_all(d);
                    }
                    let _ = std::fs::write(f, Value::Object(m.clone()).to_string());
                }
                Ok(())
            })?,
        )?;
        let k2 = kvp.clone();
        g.set(
            "__kvpget",
            lua.create_function(move |lua, k: String| match k2.borrow().get(&k) {
                Some(v) => json_to_lua(lua, v),
                None => Ok(LuaValue::Nil),
            })?,
        )?;
        g.set(
            "__kvpkeys",
            lua.create_function(move |lua, p: String| {
                let mut keys: Vec<String> = kvp.borrow().keys().filter(|k| k.starts_with(&p)).cloned().collect();
                keys.sort();
                lua.create_sequence_from(keys)
            })?,
        )?;
        let o = self.out.clone();
        g.set("__nuisend", lua.create_function(move |_, s: String| Ok(o.borrow_mut().nui_sends.push(s)))?)?;
        let o = self.out.clone();
        g.set("__nuireply", lua.create_function(move |_, (id, v): (i64, LuaValue)| Ok(o.borrow_mut().nui_replies.push((id, lua_to_json(&v, 0)))))?)?;
        let o = self.out.clone();
        g.set("__loadscreen_off", lua.create_function(move |_, ()| Ok(o.borrow_mut().loadscreen_off = true))?)?;
        let o = self.out.clone();
        g.set("__selecao", lua.create_function(move |_, on: bool| Ok(o.borrow_mut().selecao = Some(on)))?)?;
        let o = self.out.clone();
        g.set(
            "__cam",
            lua.create_function(move |_, (tipo, t): (String, LuaValue)| {
                let mut o = o.borrow_mut();
                match crate::camera::Pedido::do_lua(&tipo, &lua_to_json(&t, 0)) {
                    Ok(p) => o.camera.push(p),
                    Err(e) => o.logs.push(e),
                }
                Ok(())
            })?,
        )?;
        g.set("__cam_ok", lua.create_function(|_, ()| Ok(crate::camera::disponivel()))?)?;
        g.set("__idioma", lua.create_function(|_, ()| Ok(crate::net::idioma::codigo()))?)?;
        g.set(
            "__cena_tocar",
            lua.create_function(|_, t: Table| {
                let mut l = Vec::new();
                for v in t.sequence_values::<LuaValue>().flatten() {
                    let h = match v {
                        LuaValue::Integer(n) => u32::try_from(n).ok(),
                        LuaValue::Number(n) if n >= 0.0 && n <= u32::MAX as f64 && n.fract() == 0.0 => Some(n as u32),
                        LuaValue::String(s) => s.to_str().ok().and_then(|s| crate::cena::hash_de(&s)),
                        _ => None,
                    };
                    l.extend(h);
                }
                Ok(!l.is_empty() && crate::cena::pedir(crate::cena::Pedido::Tocar(l)))
            })?,
        )?;
        g.set("__cena_parar", lua.create_function(|_, ()| Ok(crate::cena::pedir(crate::cena::Pedido::Parar)))?)?;
        g.set("__cena_tocando", lua.create_function(|_, ()| Ok(crate::cena::tocando()))?)?;
        g.set("__cena_ok", lua.create_function(|_, ()| Ok(crate::cena::pronto()))?)?;
        g.set("__vida_ler", lua.create_function(|_, ()| { let r = crate::vida::ler(); Ok((r.map(|x| x.0), r.map(|x| x.1))) })?)?;
        g.set("__comb_ler", lua.create_function(|_, ()| { let r = crate::combustivel::ler(); Ok((r.map(|x| x.0), r.map(|x| x.1))) })?)?;
        // v156: HUD (painel.rs) e palco das telas de personagem (palco.rs)
        g.set(
            "__painel_ler",
            lua.create_function(|lua, ()| {
                let Some(p) = crate::painel::ler() else { return Ok(LuaValue::Nil) };
                let t = lua.create_table()?;
                t.set("carro", p.carro)?;
                t.set("kmh", p.kmh)?;
                t.set("motor", p.motor)?;
                t.set("porta", p.porta)?;
                t.set("oxigenio", p.oxigenio)?;
                t.set("submerso", p.submerso)?;
                Ok(LuaValue::Table(t))
            })?,
        )?;
        g.set(
            "__palco_por",
            lua.create_function(|_, (x, y, z, h): (f64, f64, f64, Option<f64>)| {
                Ok(crate::palco::ponto(x, y, z, h.unwrap_or(0.0)).is_some_and(crate::palco::por))
            })?,
        )?;
        g.set(
            "__palco_soltar",
            lua.create_function(|_, (x, y, z, h): (Option<f64>, Option<f64>, Option<f64>, Option<f64>)| {
                let d = match (x, y, z) {
                    (Some(x), Some(y), Some(z)) => crate::palco::ponto(x, y, z, h.unwrap_or(0.0)),
                    _ => None,
                };
                Ok(crate::palco::soltar(d))
            })?,
        )?;
        g.set("__comb_por", lua.create_function(|_, f: f64| Ok(crate::combustivel::por(f)))?)?;
        // v165: carro (veiculo.rs)
        fn veic_valores(i: Option<crate::veiculo::Info>) -> (Option<bool>, Option<bool>, Option<i32>, Option<bool>, Option<f32>, Option<f32>, Option<String>, Option<String>, Option<f32>) {
            match i {
                Some(i) => (
                    Some(i.motorista),
                    Some(i.chave_travada),
                    Some(i.tranca),
                    Some(i.motor),
                    Some(i.saude_motor),
                    Some(i.saude_lataria),
                    Some(format!("0x{:016X}", i.modelo)),
                    Some(crate::carro::nome_do_modelo(i.modelo)),
                    Some(i.distancia),
                ),
                None => (None, None, None, None, None, None, None, None, None),
            }
        }
        // v169: camada FiveM no cliente (FIVEM_CLIENT): teclas, blips e GPS
        g.set("__key", lua.create_function(|_, vk: i32| Ok(teclas::apertada(vk)))?)?;
        // v170: texto 3D / World3dToScreen2d: pontos do mundo -> tela (projecao.rs, um quadro de atraso)
        g.set(
            "__proj_set",
            lua.create_function(|_, t: Table| {
                let mut v = Vec::new();
                for p in t.sequence_values::<Table>().flatten().take(crate::projecao::MAX) {
                    v.push([p.get::<f32>(1).unwrap_or(f32::NAN), p.get::<f32>(2).unwrap_or(f32::NAN), p.get::<f32>(3).unwrap_or(f32::NAN)]);
                }
                crate::projecao::pedir(v);
                Ok(())
            })?,
        )?;
        g.set(
            "__proj_get",
            lua.create_function(|lua, ()| {
                let t = lua.create_table()?;
                for (i, r) in crate::projecao::resultado().into_iter().enumerate() {
                    match r {
                        Some((x, y)) => t.raw_set(i + 1, lua.create_sequence_from([x, y])?)?,
                        None => t.raw_set(i + 1, false)?,
                    }
                }
                Ok(t)
            })?,
        )?;
        g.set(
            "__blip_set",
            lua.create_function(|_, (id, x, y, z, sprite, cor, escala): (u32, f32, f32, f32, Option<u32>, Option<i32>, Option<f32>)| {
                let ok = [x, y, z].iter().all(|v| v.is_finite() && v.abs() < 100_000.0);
                if ok {
                    let b = crate::blip::Blip { pos: [x, y, z], sprite: sprite.unwrap_or(0), cor, escala, estilo: None, nome: 0, cores: None };
                    blip_pedir(crate::blip::Pedido::Por(id, b));
                }
                Ok(ok)
            })?,
        )?;
        g.set("__blip_del", lua.create_function(|_, id: u32| Ok(blip_pedir(crate::blip::Pedido::Tirar(id))))?)?;
        g.set(
            "__waypoint",
            lua.create_function(|_, (x, y, z): (Option<f32>, Option<f32>, Option<f32>)| {
                let p = match (x, y, z) {
                    (Some(x), Some(y), z) => Some([x, y, z.unwrap_or(0.0)]),
                    _ => None,
                };
                Ok(blip_pedir(crate::blip::Pedido::Gps(p.filter(|p| p.iter().all(|v| v.is_finite() && v.abs() < 100_000.0)))))
            })?,
        )?;
        g.set("__veic_ler", lua.create_function(|_, ()| Ok(veic_valores(crate::veiculo::atual())))?)?;
        g.set("__veic_perto", lua.create_function(|_, r: f64| Ok(veic_valores(crate::veiculo::perto(r))))?)?;
        g.set(
            "__veic_acao",
            lua.create_function(|_, (o, alvo, n, abrir): (String, String, f64, bool)| {
                use crate::veiculo::{Acao, Alvo};
                let Some(alvo) = Alvo::de(&alvo) else { return Ok((false, Some("target must be 'current' or 'nearby'".to_string()))) };
                let n = if n.is_finite() { n.round() as i32 } else { -1 };
                let a = match o.as_str() {
                    "tranca" => Acao::Tranca { alvo, estado: n },
                    "destravar" => Acao::Chave { alvo, travar: false },
                    "travar" => Acao::Chave { alvo, travar: true },
                    "ligar" => Acao::Motor(Some(true)),
                    "desligar" => Acao::Motor(Some(false)),
                    "soltar" => Acao::Motor(None),
                    "porta" => Acao::Porta { alvo, porta: n, abrir },
                    "consertar" => Acao::Consertar { alvo },
                    _ => return Ok((false, Some("unknown action".to_string()))),
                };
                Ok(match crate::veiculo::pedir(a) {
                    Ok(()) => (true, None),
                    Err(m) => (false, Some(m.to_string())),
                })
            })?,
        )?;
        // v189: carros dos scripts do FiveM (carro.rs): CreateVehicle, TaskWarpPedIntoVehicle, DeleteVehicle, carros do servidor
        g.set("__carro_nome", lua.create_function(|_, n: String| Ok(crate::carro::lembrar_nome(&n)))?)?;
        g.set(
            "__carro_criar",
            lua.create_function(|_, (nome, x, y, z, h): (String, f32, f32, f32, f32)| {
                // v189: `carros_gta5 = 0`: o nome como veio (sem trocar por carro do GTA VI)
                let cands = if crate::carro::vivo::gta5() { crate::carro::candidatos(&nome) } else { vec![crate::carro::nome_cru(&nome)] };
                let modelos: Vec<u64> = cands.iter().filter_map(|n| crate::carro::modelo(n)).collect();
                if modelos.is_empty() || ![x, y, z, h].iter().all(|v| v.is_finite()) {
                    return Ok((false, format!("modelo/posicao invalidos ({nome})")));
                }
                if !crate::carro::vivo::pronto() {
                    return Ok((false, format!("carros parado (carros = 1 no sixm.ini); seria {}", cands.join(", "))));
                }
                let r = crate::carro::vivo::pedir(crate::carro::Pedido::CriarEm { modelos, pos: [x, y, z], heading_rad: h.to_radians() });
                Ok((r.starts_with("pedido"), format!("{r} (de '{nome}': {})", cands.join(", "))))
            })?,
        )?;
        g.set(
            "__carro_sentar",
            lua.create_function(|_, (id, assento): (Option<i64>, i64)| {
                let servidor = id.and_then(|i| u16::try_from(i).ok());
                Ok(crate::carro::vivo::pedir_sentar(servidor, assento.clamp(-2, 16) as i32))
            })?,
        )?;
        g.set("__carro_apagar", lua.create_function(|_, ()| Ok(crate::carro::vivo::pedir(crate::carro::Pedido::Apagar)))?)?;
        g.set(
            "__carro_servidor",
            lua.create_function(|_, id: i64| {
                Ok(match u16::try_from(id).ok().and_then(crate::carro::veiculo_do_servidor) {
                    Some(v) => (Some(v.pos[0]), Some(v.pos[1]), Some(v.pos[2]), Some(v.heading_deg), Some(v.modelo)),
                    None => (None, None, None, None, None),
                })
            })?,
        )?;
        g.set("__carro_candidatos", lua.create_function(|_, n: String| Ok(crate::carro::candidatos(&n).join(",")))?)?;
        g.set("__comb_min", lua.create_function(|_, f: f64| Ok(crate::combustivel::minimo(f)))?)?;
        g.set("__vida_dano", lua.create_function(|_, n: f64| Ok(n.is_finite() && crate::vida::danificar(n.round() as i32)))?)?;
        // morte.rs: renascer (x, y, z, rumo em graus; sem x,y,z = vida cheia onde está) e ligar a morte instantânea
        g.set(
            "__morte_renascer",
            lua.create_function(|_, (x, y, z, h): (Option<f64>, Option<f64>, Option<f64>, Option<f64>)| {
                let pos = match (x, y, z) {
                    (Some(x), Some(y), Some(z)) => Some([x as f32, y as f32, z as f32]),
                    _ => None,
                };
                if pos.is_some_and(|p| !crate::morte::ponto_valido(p)) {
                    return Ok(false);
                }
                Ok(crate::morte::vivo::ponto_do_script(pos, h.map(|h| h as f32)))
            })?,
        )?;
        g.set("__morte_ligar", lua.create_function(|_, on: bool| Ok(crate::morte::vivo::ligar_morte(on)))?)?;
        g.set("__morte_ligada", lua.create_function(|_, ()| Ok(crate::morte::ligada()))?)?;
        g.set("__morte_script_ok", lua.create_function(|_, ()| Ok(crate::morte::reviver_script_ok()))?)?;
        g.set("__protagonista", lua.create_function(|_, v: String| Ok(crate::protagonista::alvo_de(&v).is_some_and(crate::protagonista::pedir)))?)?;
        g.set("__protagonista_real", lua.create_function(|_, ()| Ok(crate::protagonista::real()))?)?;
        // v157: corpo OTHER (npc.rs) e fotos dos rostos (rostos.rs)
        g.set(
            "__npc_catalogo",
            lua.create_function(|lua, ()| {
                let fotos: std::collections::HashSet<String> = crate::rostos::com_foto().into_iter().collect();
                let t = lua.create_table()?;
                for (i, (id, h, sexo)) in crate::npc_catalogo::MODELOS.iter().enumerate() {
                    let e = lua.create_table()?;
                    e.set("id", *id)?;
                    e.set("label", crate::npc_catalogo::rotulo(id))?;
                    e.set("sexo", sexo.to_string())?;
                    e.set("hash", format!("{h:#018x}"))?;
                    e.set("foto", fotos.contains(*id))?;
                    t.raw_set(i + 1, e)?;
                }
                Ok(t)
            })?,
        )?;
        g.set(
            "__npc_previa",
            lua.create_function(|_, id: String| {
                if id.is_empty() {
                    return Ok(crate::npc::previa(None));
                }
                Ok(crate::npc_catalogo::achar(&id).is_some_and(|m| crate::npc::previa(Some(m.1))))
            })?,
        )?;
        g.set(
            "__npc_estado",
            lua.create_function(|_, id: String| {
                let Some(m) = crate::npc_catalogo::achar(&id) else { return Ok((Some("failed".to_string()), Some("not in the catalogue".to_string()))) };
                Ok(match crate::npc::estado(m.1) {
                    crate::npc::Estado::Nenhum => (None, None),
                    crate::npc::Estado::Carregando => (Some("loading".into()), None),
                    crate::npc::Estado::Pronto => (Some("ready".into()), None),
                    crate::npc::Estado::Falhou(w) => (Some("failed".into()), Some(w)),
                })
            })?,
        )?;
        g.set(
            "__npc_cabeca",
            lua.create_function(|_, ()| {
                // v161b: só com o ped já no lugar do palco (antes a câmera mirava onde ele ainda não estava)
                let c = crate::npc::cabeca().filter(|c| c.no_lugar).map(|c| c.cabeca);
                Ok(c.map_or((None, None, None), |v| (Some(v[0] as f64), Some(v[1] as f64), Some(v[2] as f64))))
            })?,
        )?;
        g.set("__npc_trocar", lua.create_function(|_, id: String| Ok(crate::npc_catalogo::achar(&id).is_some_and(|m| crate::npc::trocar(m.1))))?)?;
        g.set(
            "__npc_ativo",
            lua.create_function(|_, ()| Ok(crate::npc::ativo().map(|m| crate::npc_catalogo::MODELOS.iter().find(|x| x.1 == m).map_or_else(|| format!("{m:#018x}"), |x| x.0.to_string()))))?,
        )?;
        g.set("__rosto_pedir", lua.create_function(|_, id: String| Ok(crate::npc_catalogo::achar(&id).is_some_and(|m| crate::rostos::pedir(m.0))))?)?;
        g.set(
            "__rosto_estado",
            lua.create_function(|_, id: String| {
                Ok(match crate::npc_catalogo::achar(&id).and_then(|m| crate::rostos::status(m.0)) {
                    None => (None, None),
                    Some(crate::rostos::Status::Andando) => (Some("busy".to_string()), None),
                    Some(crate::rostos::Status::Pronto) => (Some("done".to_string()), None),
                    Some(crate::rostos::Status::Falhou(w)) => (Some("failed".to_string()), Some(w)),
                })
            })?,
        )?;
        g.set("__rosto_ok", lua.create_function(|_, ()| Ok(crate::rostos::disponivel()))?)?;
        // v181: objetos (objeto.rs). Criar devolve um id (ou nil quando `objetos` está desligado / modelo inválido).
        g.set(
            "__obj_criar",
            lua.create_function(|_, (m, x, y, z, giro, chao, arma): (String, f64, f64, f64, Option<f64>, Option<bool>, Option<bool>)| {
                let modelo = if arma == Some(true) {
                    match crate::armas::arma(&m) {
                        Some(h) => crate::objeto::Modelo::Arma(h),
                        None => return Ok(None),
                    }
                } else {
                    match crate::objeto::modelo(&m) {
                        Some(k) => crate::objeto::Modelo::Chave(k),
                        None => return Ok(None),
                    }
                };
                let pos = [x as f32, y as f32, z as f32];
                if !pos.iter().all(|v| v.is_finite() && v.abs() < 32768.0) {
                    return Ok(None);
                }
                let giro = giro.map(|g| (g as f32).to_radians()).unwrap_or(0.0);
                Ok(crate::objeto::api::criar(modelo, pos, giro, chao.unwrap_or(true)))
            })?,
        )?;
        g.set("__obj_apagar", lua.create_function(|_, id: u32| { crate::objeto::api::apagar(id); Ok(()) })?)?;
        g.set(
            "__obj_estado",
            lua.create_function(|_, id: u32| Ok(match crate::objeto::api::estado(id) { Some((a, b)) => (Some(a.to_string()), b), None => (None, None) }))?,
        )?;
        g.set(
            "__obj_testar",
            lua.create_function(|_, t: mlua::Table| {
                let mut v = Vec::new();
                for n in t.sequence_values::<String>().take(512) {
                    v.push(n?);
                }
                Ok(crate::objeto::api::testar(v))
            })?,
        )?;
        g.set("__obj_valido", lua.create_function(|_, n: String| Ok(crate::objeto::api::valido(&n)))?)?;
        g.set(
            "__obj_arma_conhecida",
            lua.create_function(|_, n: String| Ok(crate::armas::arma(&n).is_some_and(crate::objeto::api::arma_conhecida)))?,
        )?;
        // v140: armas (armas.rs). true = o pedido entrou na fila do cliente (armas = 1 e conferido no jogo).
        g.set(
            "__arma_dar",
            lua.create_function(|_, (nome, municao): (String, Option<f64>)| {
                let Some(hash) = crate::armas::arma(&nome) else { return Ok(false) };
                let municao = match municao {
                    None => None,
                    Some(n) if n.is_finite() && (0.0..=9999.0).contains(&n) => Some(n.round() as u32),
                    Some(_) => return Ok(false),
                };
                Ok(crate::armas::pedir_do_script(crate::armas::Pedido::Dar { hash, municao }))
            })?,
        )?;
        g.set("__vida_gta5", lua.create_function(|_, ()| Ok(VIDA_GTA5.load(std::sync::atomic::Ordering::Relaxed)))?)?;
        // v194: teste de esquiva/rolamento (1..8 = direção da ameaça, 9 = pulo variante)
        g.set("SixmEsquiva", lua.create_function(|_, n: i64| Ok(u8::try_from(n).is_ok_and(crate::esquiva::pedir)))?)?;
        // v192: vitais do servidor (vida, colete, morto) de um jogador pelo id; nil = o servidor ainda não mandou
        g.set(
            "__vitais",
            lua.create_function(|_, id: i64| {
                let v = u16::try_from(id).ok().and_then(crate::estado::vitais);
                Ok((v.map(|x| x.0), v.map(|x| x.1), v.map(|x| x.2)))
            })?,
        )?;
        g.set("__arma_hash", lua.create_function(|_, n: String| Ok(crate::armas::arma(&n).map(|h| h as i64)))?)?;
        // v189: arma "addon" de base FiveM (skin) -> arma base; vale para todos os recursos
        g.set("SixmWeaponAlias", lua.create_function(|_, (n, b): (String, String)| Ok(crate::armas::apelidar(&n, &b)))?)?;
        g.set(
            "__arma_mao",
            lua.create_function(|_, n: String| {
                let Some(hash) = crate::armas::arma(&n) else { return Ok(false) };
                Ok(crate::armas::pedir_do_script(crate::armas::Pedido::Equipar { hash }))
            })?,
        )?;
        g.set("__arma_tirar", lua.create_function(|_, ()| Ok(crate::armas::pedir_do_script(crate::armas::Pedido::Tirar)))?)?;
        // v187: arma do GTA VI -> hash que o script do FiveM usou ao dar/equipar, IGUAL para todos os recursos
        // (antes cada recurso tinha a sua tabela; o hotbar e o anti-cheat do ZTK viam o hash do GTA VI e achavam
        // que a arma era "nao autorizada"). forte = veio de GiveWeaponToPed (sempre grava); fraco = so se vazio.
        g.set(
            "__arma_lembrar",
            lua.create_function(|_, (vi, orig, forte): (i64, i64, bool)| {
                let mut m = ARMA_ORIGINAL.lock().unwrap_or_else(|e| e.into_inner());
                let t = m.get_or_insert_with(HashMap::new);
                let k = vi as u32;
                if forte || !t.contains_key(&k) {
                    t.insert(k, orig);
                }
                Ok(())
            })?,
        )?;
        g.set(
            "__arma_original",
            lua.create_function(|_, vi: i64| {
                let m = ARMA_ORIGINAL.lock().unwrap_or_else(|e| e.into_inner());
                Ok(m.as_ref().and_then(|t| t.get(&(vi as u32)).copied()))
            })?,
        )?;
        g.set(
            "__arma_municao",
            lua.create_function(|_, (nome, n): (String, f64)| {
                let Some(hash) = crate::armas::arma(&nome) else { return Ok(false) };
                if !n.is_finite() || !(0.0..=9999.0).contains(&n) {
                    return Ok(false);
                }
                Ok(crate::armas::pedir_do_script(crate::armas::Pedido::Municao { hash, n: n.round() as u32 }))
            })?,
        )?;
        g.set(
            "__arma_lista",
            lua.create_function(|lua, ()| {
                crate::armas::pedir_do_script(crate::armas::Pedido::Atualizar);
                let t = lua.create_table()?;
                for (i, f) in crate::armas::foto().into_iter().enumerate() {
                    let e = lua.create_table()?;
                    e.set("id", f.id)?;
                    e.set("nome", f.nome)?;
                    e.set("hash", f.hash as i64)?;
                    e.set("tipo", f.tipo.nome())?;
                    e.set("noCorpo", f.no_corpo)?;
                    e.set("naMao", f.na_mao)?;
                    e.set("balas", f.balas)?;
                    t.raw_set(i + 1, e)?;
                }
                Ok(t)
            })?,
        )?;
        g.set(
            "__arma_catalogo",
            lua.create_function(|lua, ()| {
                let t = lua.create_table()?;
                for (i, c) in crate::armas_catalogo::CATALOGO.iter().enumerate() {
                    let e = lua.create_table()?;
                    e.set("id", crate::armas::id_de(c.nome))?;
                    e.set("nome", c.nome)?;
                    e.set("hash", c.hash as i64)?;
                    e.set("categoria", crate::armas_catalogo::CATEGORIAS[c.cat as usize])?;
                    e.set("classe", c.classe)?;
                    e.set("fabricante", c.fabricante)?;
                    e.set("calibre", c.calibre)?;
                    t.raw_set(i + 1, e)?;
                }
                Ok(t)
            })?,
        )?;
        // v140 (roupa.rs): roupa por hash de item; o hash vem como texto "0x..." (u64 não cabe em número do Lua sem sinal)
        let item_lua = |v: LuaValue| -> Option<u64> {
            match v {
                LuaValue::Integer(n) if n > 0 => Some(n as u64),
                LuaValue::Number(n) if n > 0.0 && n <= u32::MAX as f64 && n.fract() == 0.0 => Some(n as u64),
                LuaValue::String(s) => s.to_str().ok().and_then(|s| crate::roupa::item_de_texto(&s)),
                _ => None,
            }
        };
        // v155: 2o argumento opcional = sexo do catálogo da peça (1 Jason, 2 Lucia, 0 os dois); confere com o corpo de verdade
        g.set(
            "__roupa_vestir",
            lua.create_function(move |_, (v, sexo): (LuaValue, LuaValue)| {
                let sexo = match sexo {
                    LuaValue::Integer(n) => Some(n as i64),
                    LuaValue::Number(n) if n.is_finite() => Some(n as i64),
                    _ => None,
                };
                Ok(item_lua(v).is_some_and(|i| crate::roupa::vestir_conferido(i, sexo)))
            })?,
        )?;
        g.set("__roupa_tirar", lua.create_function(move |_, v: LuaValue| Ok(item_lua(v).is_some_and(|i| crate::roupa::pedir(crate::roupa::Pedido::Tirar(i)))))?)?;
        g.set(
            "__roupa_usando",
            lua.create_function(|lua, ()| match crate::roupa::usando() {
                Some(v) => Ok(LuaValue::Table(lua.create_sequence_from(v.into_iter().map(crate::roupa::hex))?)),
                None => Ok(LuaValue::Nil),
            })?,
        )?;
        g.set("__carregando_tela", lua.create_function(|_, ()| Ok(crate::carregando::NA_TELA.load(std::sync::atomic::Ordering::Acquire)))?)?;
        g.set("__cam_tela", lua.create_function(|_, ()| Ok(crate::camera::NA_TELA.load(std::sync::atomic::Ordering::Acquire)))?)?;
        self.guarded(|lua| lua.load(PLATFORM_PRELUDE).set_name("=multisix-platform").exec())?;
        self.guarded(|lua| lua.load(CLIENT_COMPAT).set_name("=multisix-compat").exec())?;
        self.guarded(|lua| lua.load(citizen_prelude()).set_name("=multisix-citizen").exec())?;
        self.guarded(|lua| {
            lua.globals().set("__fivem_nomes", format!("{} {}", crate::fivem_nomes::NOMES, crate::fivem_nomes::NOMES_GTAV))?;
            lua.load(FIVEM_CLIENT).set_name("=multisix-fivem").exec()
        })?;
        shared.borrow_mut().luas.insert(self.name.clone(), self.lua.clone());
        Ok(())
    }

    /// Roda `f` com o limite de tempo ligado.
    fn guarded<R>(&self, f: impl FnOnce(&Lua) -> mlua::Result<R>) -> mlua::Result<R> {
        self.deadline.store(ms_since(self.epoch) + CALL_LIMIT.as_millis() as u64, Ordering::Relaxed);
        let r = f(&self.lua);
        self.deadline.store(u64::MAX, Ordering::Relaxed);
        r
    }

    fn call(&self, func: &str, args: impl mlua::IntoLuaMulti) -> mlua::Result<LuaValue> {
        self.guarded(|lua| lua.globals().get::<Function>(func)?.call::<LuaValue>(args))
    }

    /// Roda um arquivo do recurso.
    pub fn exec(&self, file: &str, src: &str) -> mlua::Result<()> {
        self.guarded(|lua| {
            // CfxLua do FiveM (`hash`, +=, ?., /* */) -> Lua 5.4, pelo mesmo tradutor do servidor (prelúdio)
            if src.contains("eapon_") || src.contains("EAPON_") {
                if let Ok(f) = lua.globals().get::<Function>("__armasTexto") {
                    let _ = f.call::<()>(src);
                }
            }
            let code: String = match lua.globals().get::<Function>("__sixm_cfx") {
                Ok(f) if src.contains(['`', '=', '?', '*']) => f.call::<String>(src).unwrap_or_else(|_| src.to_string()),
                _ => src.to_string(),
            };
            lua.load(code).set_name(if file.starts_with('@') { format!("@{file}") } else { format!("@@{}/{}", self.name, file) }).exec() // nome como no FiveM: "@recurso/arquivo.lua"
        })
    }

    pub fn tick(&self) -> mlua::Result<()> {
        let now = ms_since(self.epoch);
        self.call("__tick", now).map(|_| ())
    }

    /// Entrega um evento. `net` = veio do servidor (precisa de RegisterNetEvent).
    pub fn dispatch(&self, name: &str, args: &Value, net: bool) -> mlua::Result<bool> {
        let args = match args {
            Value::Array(_) => args.clone(),
            other => Value::Array(vec![other.clone()]),
        };
        let n = args.as_array().map_or(0, Vec::len);
        let t = json_to_lua(&self.lua, &args)?;
        if let LuaValue::Table(t) = &t {
            t.raw_set("n", n)?;
        }
        Ok(self.call("__dispatch", (name, t, net))?.as_boolean().unwrap_or(false))
    }

    pub fn command(&self, name: &str, args: &[&str], raw: &str) -> mlua::Result<bool> {
        let t = self.lua.create_sequence_from(args.iter().copied())?;
        Ok(self.call("__command", (name, t, raw))?.as_boolean().unwrap_or(false))
    }

    /// Callback de página HTML (fetch https://<recurso>/<nome>); `rid` volta em `__nuireply`.
    pub fn nui_cb(&self, action: &str, data: &Value, rid: i64) -> mlua::Result<bool> {
        let d = json_to_lua(&self.lua, data)?;
        Ok(self.call("__nui", (action, d, rid))?.as_boolean().unwrap_or(false))
    }

    pub fn nui(&self, action: &str, data: &Value) -> mlua::Result<bool> {
        let d = json_to_lua(&self.lua, data)?;
        Ok(self.call("__nui", (action, d))?.as_boolean().unwrap_or(false))
    }

    pub fn take(&self) -> Outbox {
        std::mem::take(&mut *self.out.borrow_mut())
    }

    /// Avalia uma expressão (testes).
    pub fn eval(&self, src: &str) -> mlua::Result<Value> {
        self.guarded(|lua| lua.load(src).eval::<MultiValue>().map(|m| m.into_iter().next().map_or(Value::Null, |v| lua_to_json(&v, 0))))
    }
}

// ---------------------------------------------------------------- teclas

/// Nome de tecla do `RegisterKeyMapping` -> código virtual do Windows.
pub fn vk_of(key: &str) -> Option<u16> {
    let k = key.trim().to_ascii_uppercase();
    let b = k.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) {
        return Some(u16::from(b[0])); // 'A'..'Z' = 0x41.., '0'..'9' = 0x30..
    }
    if let Some(n) = k.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()).filter(|n| (1..=12).contains(n)) {
        return Some(0x6F + n);
    }
    if let Some(n) = k.strip_prefix("NUMPAD").and_then(|n| n.parse::<u16>().ok()).filter(|n| *n <= 9) {
        return Some(0x60 + n);
    }
    Some(match k.as_str() {
        "PAGEUP" => 0x21,
        "PAGEDOWN" => 0x22,
        "END" => 0x23,
        "HOME" => 0x24,
        "INSERT" => 0x2D,
        "DELETE" => 0x2E,
        "LMENU" | "ALT" => 0x12,
        "CAPITAL" | "CAPSLOCK" => 0x14,
        "LSHIFT" | "RSHIFT" | "SHIFT" => 0x10,
        "LCONTROL" | "RCONTROL" | "CONTROL" | "CTRL" | "LCTRL" => 0x11,
        "SPACE" => 0x20,
        "RETURN" | "ENTER" => 0x0D,
        "BACK" | "BACKSPACE" => 0x08,
        "LEFT" => 0x25,
        "UP" => 0x26,
        "RIGHT" => 0x27,
        "DOWN" => 0x28,
        "MOUSE_MIDDLE" | "MOUSE_BUTTON3" => 0x04,
        "MOUSE_EXTRABTN1" | "MOUSE_BUTTON4" => 0x05,
        "MOUSE_EXTRABTN2" | "MOUSE_BUTTON5" => 0x06,
        // v182: no GTA VI o TAB é a roda de armas: o que as bases do FiveM põem no TAB vai para o F1
        "TAB" => 0x70,
        "GRAVE" | "OEM_3" => 0xC0,
        "MINUS" => 0xBD,
        "PLUS" | "EQUALS" => 0xBB,
        _ => return None,
    })
}

// ---------------------------------------------------------------- todos os recursos

/// O que o laço do cliente precisa fazer depois de um passo dos scripts.
#[derive(Default, Debug)]
pub struct Out {
    pub server_events: Vec<(String, String)>,
    /// linhas para o chat ("Autor: texto")
    pub chat: Vec<String>,
    /// linhas para o sixm-client.log
    pub logs: Vec<String>,
    /// comandos que nenhum script tem: vão para o servidor como chat "/..."
    pub server_commands: Vec<String>,
    /// pedidos de câmera dos scripts, na ordem (win.rs entrega ao camera.rs)
    pub camera: Vec<crate::camera::Pedido>,
}

#[derive(Default)]
pub struct Scripts {
    /// v169: eventos grandes do servidor chegando em pedaços (id -> nome, partes)
    big: std::collections::BTreeMap<i64, (String, Vec<Option<String>>)>,
    runtimes: Vec<Runtime>,
    pub world: Rc<RefCell<World>>,
    focus_flag: Rc<RefCell<bool>>,
    pub screens: nui::Screens,
    commands: HashMap<String, usize>,
    keymaps: Vec<(u16, String)>,
    /// v189: teclas apertadas que dispararam um `+comando` (soltar dispara o `-comando`).
    teclas_seguradas: Vec<u16>,
    download: Option<Receiver<Baixado>>,
    download_desde: Option<(Instant, Instant)>,
    /// v190: os scripts já rodam enquanto as páginas HTML ainda baixam; o que eles mandam para a página
    /// (SendNUIMessage / SetNuiFocus) fica guardado aqui e é entregue quando a página abrir.
    esperando_paginas: Option<HashMap<String, (Vec<String>, Option<(bool, bool)>)>>,
    /// Páginas HTML dos recursos (ui_page) e comandos para o multisix-nui.exe (nui_html.rs).
    pub pages: Vec<Page>,
    pub html_out: Vec<Value>,
    /// Recurso com página HTML que está com o foco (SetNuiFocus): teclado/mouse vão para ela.
    pub html_focus: Option<(String, bool)>,
    pending: Vec<(String, Value)>,
    /// v156: último `6m:voz` (os recursos que começam depois também recebem)
    voz: Option<Value>,
    out: Out,
    /// Um script chamou ShutdownLoadingScreenNui()/ShutdownLoadingScreen() (win.rs tira a tela de carregamento).
    pub loadscreen_shutdown: bool,
    /// v116c: algum recurso está na tela de personagem (`SetCharacterSelect`): recurso -> ligado.
    pub selecao: Vec<String>,
    pub shared: Rc<RefCell<Shared>>,
    /// v189: recurso com `__tick` lento vira linha no log (perf; sem isto a volta lenta dizia só "resto").
    lua_lento: LuaLento,
}

/// v189: um `__tick` de recurso com LUA_LENTO_MS ou mais vira 1 linha (no máximo 1 a cada 10 s; as outras contadas).
pub const LUA_LENTO_MS: f64 = 8.0;

#[derive(Default, Debug)]
pub struct LuaLento {
    ultimo: Option<Instant>,
    calados: u32,
}

impl LuaLento {
    pub fn anotar(&mut self, recurso: &str, ms: f64, agora: Instant) -> Option<String> {
        if ms < LUA_LENTO_MS {
            return None;
        }
        if self.ultimo.is_some_and(|t| agora.saturating_duration_since(t) < std::time::Duration::from_secs(10)) {
            self.calados += 1;
            return None;
        }
        self.ultimo = Some(agora);
        let c = std::mem::take(&mut self.calados);
        Some(format!(
            "scripts: [{recurso}] tick lento {ms:.1} ms (laco do cliente){}",
            if c > 0 { format!(" [+{c} outro(s) lento(s) sem linha]") } else { String::new() }
        ))
    }
}

impl Scripts {
    /// Baixa os scripts do servidor em segundo plano; `poll` os inicia quando chegarem.
    /// Troca as páginas HTML (fecha as antigas, abre as novas no multisix-nui.exe).
    pub fn set_pages(&mut self, pages: Vec<Page>) {
        for p in std::mem::take(&mut self.pages) {
            self.html_out.push(serde_json::json!({"op": "destroy", "res": p.resource}));
        }
        for p in &pages {
            self.html_out.push(serde_json::json!({"op": "create", "res": p.resource, "folder": p.folder.to_string_lossy(), "page": p.page}));
            self.out.logs.push(format!("scripts: [{}] ui_page {}", p.resource, p.page));
        }
        self.html_focus = None;
        // v190: o que os scripts mandaram para a página enquanto ela baixava
        if let Some(mut esp) = self.esperando_paginas.take() {
            for p in &pages {
                if let Some((fila, foco)) = esp.remove(&p.resource) {
                    for s in fila {
                        self.html_out.push(serde_json::json!({"op": "send", "res": p.resource, "json": s}));
                    }
                    if let Some((k, m)) = foco {
                        self.html_out.push(serde_json::json!({"op": "focus", "res": p.resource, "keys": k, "mouse": m}));
                        self.html_focus = (k || m).then(|| (p.resource.clone(), m));
                    }
                }
            }
        }
        self.pages = pages;
    }

    /// Algum script do servidor já está rodando.
    pub fn rodando(&self) -> bool {
        !self.runtimes.is_empty()
    }

    /// O multisix-nui.exe foi reaberto (v114c: depois de trocar um exe de protocolo diferente): abre de novo as páginas.
    pub fn html_recriar(&mut self) {
        for p in &self.pages {
            self.html_out.push(serde_json::json!({"op": "create", "res": p.resource, "folder": p.folder.to_string_lossy(), "page": p.page}));
        }
    }

    /// fetch(`https://<recurso>/<nome>`) de uma página: chama o RegisterNUICallback; a resposta vai em `html_out`.
    pub fn html_callback(&mut self, res: &str, name: &str, body: &str, id: i64) {
        let data: Value = serde_json::from_str(body).unwrap_or_else(|_| Value::String(body.to_string()));
        let mut handled = false;
        if let Some(i) = self.runtimes.iter().position(|r| r.name == res) {
            let r = self.runtimes[i].nui_cb(name, &data, id);
            handled = self.after(i, r).unwrap_or(false);
        }
        if !handled {
            self.html_out.push(serde_json::json!({"op": "reply", "id": id, "ok": false, "data": "null"}));
        }
        self.settle();
    }

    /// Liga Citizen.InvokeNative (nível 1 ou 2; ver `native_lookup`).
    pub fn set_natives(&mut self, level: u8, caller: NativeCaller) {
        self.shared.borrow_mut().natives = Some((level, caller));
    }

    pub fn start_download(&mut self, server: SocketAddr, cache: PathBuf) {
        self.shared.borrow_mut().kvp_dir = Some(cache.join("kvp"));
        let (tx, rx) = channel();
        self.download = Some(rx);
        self.download_desde = Some((Instant::now(), Instant::now()));
        std::thread::spawn(move || {
            BAIXADOS.store(0, Ordering::Relaxed);
            let mut get = |p: &str, max: u64| {
                if let Ok(mut g) = BAIXANDO_AGORA.lock() {
                    *g = p.to_string();
                }
                let r = http_get(server, p, max);
                BAIXADOS.fetch_add(1, Ordering::Relaxed);
                r
            };
            // v190: os scripts saem assim que chegam; as páginas (HTML, imagens, ~100 MB numa base grande)
            // e as fotos de rosto vêm depois. Antes tudo esperava tudo, e pela internet ficava minutos sem HUD.
            match sync(&mut get, &cache) {
                Ok((l, notes)) => {
                    if tx.send(Baixado::Scripts(l, notes)).is_err() {
                        return;
                    }
                    let mut notes = Vec::new();
                    let pages = sync_pages(&mut get, &cache, &mut notes);
                    if let Some(pasta) = crate::rostos::pasta_rostos() {
                        sync_rostos(&mut get, &pasta, &mut notes);
                    }
                    let _ = tx.send(Baixado::Paginas(pages, notes));
                }
                Err(e) => {
                    let _ = tx.send(Baixado::Erro(e));
                }
            }
        });
    }

    /// Para tudo (desconectou): telas, foco, comandos.
    pub fn stop_all(&mut self) {
        if !self.runtimes.is_empty() {
            self.out.logs.push(format!("scripts: parados ({} recursos)", self.runtimes.len()));
        }
        if !self.runtimes.is_empty() {
            // a câmera de script nunca fica presa: recurso parado / desconectou = solta
            self.out.camera.push(crate::camera::Pedido::Parar { suave_ms: 0 });
            // v159b: nem palco nem prévia de NPC presos (recurso reiniciado / desconectou no meio da tela de personagem)
            crate::npc::previa(None);
            if crate::palco::ativo_agora() {
                crate::palco::soltar(None);
            }
        }
        self.runtimes.clear();
        self.set_pages(Vec::new());
        self.shared.borrow_mut().luas.clear();
        self.commands.clear();
        self.keymaps.clear();
        self.teclas_seguradas.clear();
        self.screens.clear();
        self.selecao.clear();
        *self.focus_flag.borrow_mut() = false;
        self.download = None;
        self.esperando_paginas = None;
    }

    pub fn running(&self) -> Vec<String> {
        self.runtimes.iter().map(|r| r.name.clone()).collect()
    }

    /// Inicia os recursos (troca os que já rodavam).
    pub fn start(&mut self, loaded: Vec<Loaded>) {
        self.stop_all();
        self.iniciar(loaded);
    }

    fn iniciar(&mut self, loaded: Vec<Loaded>) {
        {
            let mut s = self.shared.borrow_mut();
            s.files.clear();
            s.provides.clear();
            s.invokers.clear();
            for l in &loaded {
                let m = s.files.entry(l.name.clone()).or_default();
                for (p, t) in l.scripts.iter().chain(l.extra.files.iter()) {
                    m.insert(p.clone(), t.clone());
                }
                for pv in &l.extra.provide {
                    s.provides.insert(pv.clone(), l.name.clone());
                }
            }
        }
        for l in loaded {
            let rt = match Runtime::new(&l.name, self.world.clone(), self.focus_flag.clone()).and_then(|rt| rt.attach(self.shared.clone()).map(|_| rt)) {
                Ok(rt) => rt,
                Err(e) => {
                    self.out.logs.push(format!("scripts: [{}] não iniciou: {e}", l.name));
                    continue;
                }
            };
            self.runtimes.push(rt);
            let i = self.runtimes.len() - 1;
            for (file, src) in &l.scripts {
                if let Err(e) = self.runtimes[i].exec(file, src) {
                    self.out.logs.push(format!("scripts: [{}] erro em {file}: {e}", l.name));
                }
                self.drain(i);
            }
            self.out.logs.push(format!("scripts: [{}] iniciado ({} arquivos)", l.name, l.scripts.len()));
        }
        let names: Vec<String> = self.running();
        for i in 0..self.runtimes.len() {
            for n in &names {
                let r = self.runtimes[i].dispatch("onClientResourceStart", &Value::Array(vec![Value::String(n.clone())]), false);
                self.after(i, r);
            }
        }
        if let Some(v) = self.voz.clone() {
            self.pending.push(("6m:voz".into(), v));
        }
        // v181: como o spawnmanager do FiveM: as bases (vRP/ZTK/Creative) esperam 'playerSpawned' para carregar o jogador
        self.pending.push(("playerSpawned".into(), Value::Array(vec![serde_json::json!({"x": 0.0, "y": 0.0, "z": 0.0, "heading": 0.0})])));
        self.settle();
    }

    /// v156: evento local do próprio cliente (TriggerEvent) para todos os recursos, ex. `6m:voz` (args = lista JSON).
    pub fn local_event(&mut self, name: &str, args_json: &str) {
        let args: Value = serde_json::from_str(args_json).unwrap_or(Value::Array(Vec::new()));
        if name == "6m:voz" {
            self.voz = Some(args.clone());
        }
        self.pending.push((name.to_string(), args));
        self.settle();
    }

    fn after<T>(&mut self, i: usize, r: mlua::Result<T>) -> Option<T> {
        match r {
            Ok(v) => {
                self.drain(i);
                Some(v)
            }
            Err(e) => {
                self.out.logs.push(format!("scripts: [{}] {e}", self.runtimes[i].name));
                self.drain(i);
                None
            }
        }
    }

    /// Recolhe o que o recurso `i` pediu.
    fn drain(&mut self, i: usize) {
        let name = self.runtimes[i].name.clone();
        let o = self.runtimes[i].take();
        for l in o.logs {
            self.out.logs.push(format!("[{name}] {l}"));
        }
        self.out.server_events.extend(o.server_events);
        for c in o.commands {
            self.commands.insert(c, i);
        }
        for (cmd, key) in o.keymaps {
            match vk_of(&key) {
                Some(vk) => {
                    self.keymaps.retain(|(v, c)| !(*v == vk && *c == cmd));
                    self.keymaps.push((vk, cmd));
                }
                None => self.out.logs.push(format!("[{name}] RegisterKeyMapping: tecla '{key}' desconhecida")),
            }
        }
        for op in o.ui {
            match op {
                UiOp::Set(n, v) => {
                    if let Err(e) = self.screens.set(&name, &n, &v) {
                        self.out.logs.push(format!("[{name}] SetUi('{n}'): {e}"));
                    }
                }
                UiOp::Remove(n) => self.screens.remove(&name, &n),
            }
        }
        if let Some((k, m)) = o.focus {
            self.screens.set_focus(k, m);
            if let Some(esp) = &mut self.esperando_paginas {
                esp.entry(name.clone()).or_default().1 = Some((k, m));
            }
            if self.pages.iter().any(|p| p.resource == name) {
                self.html_out.push(serde_json::json!({"op": "focus", "res": name, "keys": k, "mouse": m}));
                self.html_focus = (k || m).then(|| (name.clone(), m));
            }
        }
        for s in o.nui_sends {
            if self.pages.iter().any(|p| p.resource == name) {
                self.html_out.push(serde_json::json!({"op": "send", "res": name, "json": s}));
            } else if let Some(esp) = &mut self.esperando_paginas {
                let fila = &mut esp.entry(name.clone()).or_default().0;
                if fila.len() < 300 {
                    fila.push(s);
                }
            }
        }
        for (id, v) in o.nui_replies {
            let data = if v.is_string() { v.as_str().unwrap_or("").to_string() } else { v.to_string() };
            self.html_out.push(serde_json::json!({"op": "reply", "id": id, "ok": true, "data": data}));
        }
        self.out.camera.extend(o.camera);
        if let Some(on) = o.selecao {
            self.selecao.retain(|r| *r != name);
            if on {
                self.selecao.push(name.clone());
            }
            self.out.logs.push(format!("[{name}] tela de personagem {}", if on { "aberta: fundo escuro por baixo das paginas" } else { "fechada" }));
        }
        if o.loadscreen_off {
            self.loadscreen_shutdown = true;
        }
        for n in o.notes {
            self.out.chat.push(format!("6M: {n}"));
        }
        for line in o.exec {
            self.run_command(&line);
        }
        for (ev, args) in o.local_events {
            self.pending.push((ev, args));
        }
    }

    /// Entrega os eventos locais (TriggerEvent) a todos os recursos.
    fn settle(&mut self) {
        for _ in 0..16 {
            let evs = std::mem::take(&mut self.pending);
            if evs.is_empty() {
                return;
            }
            for (ev, args) in evs {
                if ev == "chat:addMessage" {
                    if let Some(l) = crate::chat::from_add_message(&args.to_string()) {
                        self.out.chat.push(l);
                    }
                }
                for i in 0..self.runtimes.len() {
                    let r = self.runtimes[i].dispatch(&ev, &args, false);
                    self.after(i, r);
                }
            }
        }
        self.pending.clear();
        self.out.logs.push("scripts: eventos locais em cadeia demais; parei".into());
    }

    /// Evento do servidor (TriggerClientEvent).
    pub fn server_event(&mut self, name: &str, args_json: &str) {
        if name == "__sixm:big" {
            // v169: evento grande do servidor em pedaços: [id, parte, total, nome, pedaço]
            let v: Value = serde_json::from_str(args_json).unwrap_or(Value::Null);
            let (Some(id), Some(i), Some(n), Some(real), Some(p)) =
                (v.get(0).and_then(Value::as_i64), v.get(1).and_then(Value::as_u64), v.get(2).and_then(Value::as_u64), v.get(3).and_then(Value::as_str), v.get(4).and_then(Value::as_str))
            else {
                return;
            };
            if !(2..=1024).contains(&n) || i >= n || p.len() > 1800 || real.starts_with("__") {
                return;
            }
            let e = self.big.entry(id).or_insert_with(|| (real.to_string(), vec![None; n as usize]));
            if e.0 != real || e.1.len() != n as usize {
                self.big.remove(&id);
                return;
            }
            e.1[i as usize] = Some(p.to_string());
            if e.1.iter().all(Option::is_some) {
                let (real, parts) = self.big.remove(&id).unwrap_or_default();
                let whole: String = parts.into_iter().flatten().collect();
                self.server_event(&real, &whole);
            }
            while self.big.len() > 8 {
                let k = *self.big.keys().next().unwrap_or(&0);
                self.big.remove(&k);
            }
            return;
        }
        let args: Value = serde_json::from_str(args_json).unwrap_or(Value::Array(Vec::new()));
        // replicação da plataforma (state bags e convars do servidor)
        match name {
            "__lv:sb" => {
                if let Some([Value::String(bag), Value::String(key), v]) = args.as_array().map(Vec::as_slice) {
                    {
                        let mut s = self.shared.borrow_mut();
                        let b = s.bags.entry(bag.clone()).or_insert_with(|| Value::Object(Map::new()));
                        if let Value::Object(m) = b {
                            if v.is_null() {
                                m.remove(key);
                            } else {
                                m.insert(key.clone(), v.clone());
                            }
                        }
                    }
                    self.pending.push(("__lv:sbchange".into(), Value::Array(vec![bag.clone().into(), key.clone().into(), v.clone(), true.into()])));
                    self.settle();
                }
                return;
            }
            "__lv:sbsync" => {
                if let Some(Value::Object(all)) = args.get(0) {
                    self.shared.borrow_mut().bags = all.clone();
                }
                return;
            }
            "__lv:convars" => {
                if let Some(Value::Object(c)) = args.get(0) {
                    let mut s = self.shared.borrow_mut();
                    for (k, v) in c {
                        s.convars.insert(k.clone(), v.clone());
                    }
                }
                return;
            }
            _ => {}
        }
        for i in 0..self.runtimes.len() {
            let r = self.runtimes[i].dispatch(name, &args, true);
            self.after(i, r);
        }
        self.settle();
    }

    /// "/cmd a b" ou "cmd a b": roda um comando local; senão vai para o servidor.
    /// Devolve true se um script tinha o comando.
    pub fn run_command(&mut self, line: &str) -> bool {
        let raw = line.trim().trim_start_matches('/');
        let mut parts = raw.split_whitespace();
        let Some(name) = parts.next() else { return false };
        let args: Vec<&str> = parts.collect();
        if let Some(&i) = self.commands.get(name) {
            if i < self.runtimes.len() {
                let r = self.runtimes[i].command(name, &args, raw);
                self.after(i, r);
                self.settle();
                return true;
            }
        }
        false
    }

    /// Comando local, ou para o servidor (ExecuteCommand).
    fn exec_or_server(&mut self, line: &str) {
        if !self.run_command(line) {
            self.out.server_commands.push(format!("/{}", line.trim().trim_start_matches('/')));
        }
    }

    /// Uma tecla do jogo (sem foco nas telas, chat fechado).
    pub fn key_down(&mut self, vk: u16) {
        let cmds: Vec<String> = self.keymaps.iter().filter(|(v, _)| *v == vk).map(|(_, c)| c.clone()).collect();
        if cmds.iter().any(|c| c.starts_with('+')) && !self.teclas_seguradas.contains(&vk) {
            self.teclas_seguradas.push(vk);
        }
        for c in cmds {
            self.exec_or_server(&c);
        }
    }

    /// v189: tecla solta. Como no FiveM, `RegisterKeyMapping('+x', ...)` roda `-x` ao soltar; só se o `+x` rodou
    /// (tecla apertada fora do chat/tela). O `-x` só roda local (comando sem dono não vira chat "/-x" no servidor).
    pub fn key_up(&mut self, vk: u16) {
        let Some(i) = self.teclas_seguradas.iter().position(|v| *v == vk) else { return };
        self.teclas_seguradas.remove(i);
        let cmds: Vec<String> = self.keymaps.iter().filter(|(v, c)| *v == vk && c.starts_with('+')).map(|(_, c)| format!("-{}", &c[1..])).collect();
        for c in cmds {
            self.run_command(&c);
        }
    }

    /// v189: o jogo perdeu o foco (ou o laço pediu): solta tudo que estava segurado (o soltar não chegaria).
    pub fn soltar_teclas(&mut self) {
        for vk in self.teclas_seguradas.clone() {
            self.key_up(vk);
        }
    }

    /// As teclas que algum script mapeou.
    pub fn watched_keys(&self) -> Vec<u16> {
        self.keymaps.iter().map(|(v, _)| *v).collect()
    }

    fn action(&mut self, hit: Option<(String, nui::Action)>) {
        let Some((res, a)) = hit else { return };
        let Some(i) = self.runtimes.iter().position(|r| r.name == res) else { return };
        let r = self.runtimes[i].nui(&a.action, &a.data);
        if self.after(i, r) == Some(false) {
            self.out.logs.push(format!("[{res}] ação '{}' sem RegisterNuiCallback", a.action));
        }
        self.settle();
    }

    pub fn ui_key(&mut self, k: nui::UiKey) {
        let hit = self.screens.key(k);
        self.action(hit);
    }

    pub fn ui_click(&mut self, x: f32, y: f32, vw: f32, f: &mut crate::tela::Fonts) {
        let hit = self.screens.click(x, y, vw, f);
        self.action(hit);
    }

    /// Uma tecla/clique que chegou da janela do jogo. Devolve true se ficou com
    /// os scripts (o chat não deve ver). Com o chat aberto, tudo vai para o chat.
    /// v158b: ações que as rolagens pediram (chegou perto do fim de uma lista que carrega aos poucos).
    fn pendentes(&mut self) {
        for hit in self.screens.tomar_pendentes() {
            self.action(Some(hit));
        }
    }

    pub fn input(&mut self, key: &crate::tela::Key, chat_open: bool, vw: f32, f: &mut crate::tela::Fonts) -> bool {
        use crate::tela::Key;
        use nui::UiKey;
        if let Key::VkUp(vk) = key {
            // soltar vale sempre (o `+` pode ter sido apertado antes do chat/tela abrir)
            self.key_up(*vk);
            return true;
        }
        if chat_open {
            return false;
        }
        if let Key::Vk(vk) = key {
            if !self.screens.focused() {
                self.key_down(*vk);
            }
            return true;
        }
        if !self.screens.focused() {
            return false;
        }
        match *key {
            Key::Char(c) => self.ui_key(UiKey::Char(c)),
            Key::Enter => self.ui_key(UiKey::Enter),
            Key::Escape => self.ui_key(UiKey::Escape),
            Key::Backspace => self.ui_key(UiKey::Backspace),
            Key::Tab => self.ui_key(UiKey::Tab),
            Key::Up => self.ui_key(UiKey::Up),
            Key::Down => self.ui_key(UiKey::Down),
            Key::MouseLeft => {
                if let Some((x, y)) = self.screens.cursor {
                    self.ui_click(x, y, vw, f);
                }
            }
            Key::Wheel(n) => {
                self.screens.wheel(n, vw, f);
                self.pendentes();
            }
            Key::MouseUp => self.screens.mouse_up(),
            Key::Open | Key::Vk(_) | Key::VkUp(_) => {}
        }
        true
    }

    /// Há scripts rodando ou baixando.
    pub fn active(&self) -> bool {
        !self.runtimes.is_empty() || self.download.is_some() || !self.screens.is_empty()
    }

    /// Um passo (a cada volta do laço do cliente): timers, Wait, download.
    pub fn poll(&mut self) -> Out {
        self.pendentes();
        if let Some(rx) = &self.download {
            match rx.try_recv() {
                Ok(Baixado::Scripts(loaded, notes)) => {
                    self.out.logs.extend(notes.into_iter().map(|n| format!("scripts: {n}")));
                    let segundos = self.download_desde.map(|(d, _)| d.elapsed().as_secs_f32()).unwrap_or(0.0);
                    self.out.logs.push(format!("scripts: scripts prontos em {segundos:.1} s; paginas HTML continuam baixando"));
                    // stop_all apagaria o download que ainda vai trazer as páginas: guarda e devolve
                    let rx = self.download.take();
                    let desde = self.download_desde.take();
                    self.stop_all();
                    self.download = rx;
                    self.download_desde = desde;
                    self.esperando_paginas = Some(HashMap::new());
                    self.iniciar(loaded);
                }
                Ok(Baixado::Paginas(pages, notes)) => {
                    self.download = None;
                    self.download_desde = None;
                    self.out.logs.extend(notes.into_iter().map(|n| format!("scripts: {n}")));
                    self.set_pages(pages);
                }
                Ok(Baixado::Erro(e)) => {
                    self.download = None;
                    self.download_desde = None;
                    self.out.logs.push(format!("scripts: não baixei os scripts do servidor ({e})"));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.download = None;
                    self.out.logs.push("scripts: o download dos scripts parou sem resposta (thread caiu)".into());
                }
                Err(_) => {
                    if let Some((desde, ultimo)) = &mut self.download_desde {
                        if ultimo.elapsed() >= Duration::from_secs(15) {
                            *ultimo = Instant::now();
                            let agora = BAIXANDO_AGORA.lock().map(|g| g.clone()).unwrap_or_default();
                            self.out.logs.push(format!(
                                "scripts: ainda baixando ha {} s ({} pedidos prontos; agora: {agora})",
                                desde.elapsed().as_secs(),
                                BAIXADOS.load(Ordering::Relaxed)
                            ));
                        }
                    }
                }
            }
        }
        for i in 0..self.runtimes.len() {
            let t = Instant::now();
            let r = self.runtimes[i].tick();
            let agora = Instant::now();
            if let Some(l) = self.lua_lento.anotar(&self.runtimes[i].name, agora.saturating_duration_since(t).as_secs_f64() * 1000.0, agora) {
                self.out.logs.push(l);
            }
            self.after(i, r);
        }
        self.settle();
        std::mem::take(&mut self.out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vida_escala_gta5_v189() {
        let rt = Runtime::new("t", Default::default(), Default::default()).unwrap();
        rt.attach(Rc::new(RefCell::new(Shared::default()))).unwrap();
        rt.eval("SixmGetHealth = function() return __h, __morto end; __dano = 0; SixmDamage = function(d) __dano = d end").unwrap();
        VIDA_GTA5.store(false, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(rt.eval("__h = 100; __morto = false; return GetEntityHealth(PlayerPedId())").unwrap(), json!(100));
        VIDA_GTA5.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(rt.eval("__h = 100; return GetEntityHealth(PlayerPedId())").unwrap(), json!(151));
        assert_eq!(rt.eval("__h = 200; return GetEntityHealth(PlayerPedId())").unwrap(), json!(200));
        assert_eq!(rt.eval("__h = 1; return GetEntityHealth(PlayerPedId())").unwrap(), json!(102));
        assert_eq!(rt.eval("return GetEntityHealth(9999)").unwrap(), json!(200), "boneco vivo no padrao GTA V");
        assert_eq!(rt.eval("__h = 0; __morto = true; return GetEntityHealth(PlayerPedId())").unwrap(), json!(0));
        // SetEntityHealth(150) no padrão GTA V = 100 de 200 aqui
        assert_eq!(rt.eval("__h = 200; __morto = false; SetEntityHealth(PlayerPedId(), 151); return __dano").unwrap(), json!(99));
        assert_eq!(rt.eval("__h = 200; SetEntityHealth(PlayerPedId(), 100); return __dano").unwrap(), json!(200));
        VIDA_GTA5.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    #[test]
    fn v192_vitais_dos_outros_e_colete() {
        let rt = Runtime::new("t", Default::default(), Default::default()).unwrap();
        rt.attach(Rc::new(RefCell::new(Shared::default()))).unwrap();
        let v = |h: u16, a: u16, f: u8| crate::combat::Vitals { health: h, armor: a, weapon: 0, flags: f };
        crate::estado::guardar_vitais(&[(731, v(120, 40, 0)), (732, v(0, 0, crate::combat::VITALS_DEAD))]);
        assert_eq!(rt.eval("return GetPedArmour(731)").unwrap(), json!(40));
        assert_eq!(rt.eval("return GetPedArmour(7777)").unwrap(), json!(0), "sem vitais: 0");
        assert_eq!(rt.eval("return IsEntityDead(732)").unwrap(), json!(true));
        assert_eq!(rt.eval("return IsEntityDead(731)").unwrap(), json!(false));
        assert_eq!(rt.eval("return GetEntityHealth(732)").unwrap(), json!(0));
        let h = rt.eval("return GetEntityHealth(731)").unwrap();
        assert!(h == json!(120) || h == json!(161), "{h}");
    }
    use serde_json::json;

    fn one(src: &str) -> Scripts {
        let mut s = Scripts::default();
        s.start(vec![Loaded { extra: Default::default(), name: "teste".into(), scripts: vec![("client.lua".into(), src.into())] }]);
        s
    }

    #[test]
    fn mais_e_menos_comando_ao_apertar_e_soltar() {
        // v189: RegisterKeyMapping('+x') dispara '+x' ao apertar e '-x' ao soltar (ZTK: segurar tecla)
        let mut s = one(
            "n = 0 m = 0 RegisterCommand('+agir', function() n = n + 1 end) RegisterCommand('-agir', function() m = m + 1 end) \
             RegisterKeyMapping('+agir', 'x', 'keyboard', 'E') RegisterCommand('menu', function() end) RegisterKeyMapping('menu', 'x', 'keyboard', 'F2')",
        );
        s.poll();
        s.key_up(0x45);
        assert_eq!(s.runtimes[0].eval("return m").unwrap(), json!(0), "soltar sem apertar: nada");
        s.key_down(0x45);
        s.key_up(0x45);
        s.key_up(0x45);
        assert_eq!(s.runtimes[0].eval("return n .. ',' .. m").unwrap(), json!("1,1"), "um '-' por aperto");
        // tecla sem '+': soltar não roda nada nem manda '/-menu' ao servidor
        s.key_down(0x71);
        s.key_up(0x71);
        assert!(s.poll().server_commands.is_empty());
        // chat aberto: o aperto não vai, o soltar de um aperto anterior vai
        let mut f = crate::tela::Fonts::load();
        s.key_down(0x45);
        assert!(s.input(&crate::tela::Key::VkUp(0x45), true, 1920.0, &mut f));
        assert_eq!(s.runtimes[0].eval("return n .. ',' .. m").unwrap(), json!("2,2"));
        // perdeu o foco: solta o que estava segurado
        s.key_down(0x45);
        s.soltar_teclas();
        s.soltar_teclas();
        assert_eq!(s.runtimes[0].eval("return n .. ',' .. m").unwrap(), json!("3,3"));
    }

    #[test]
    fn lua_lento_uma_linha_a_cada_10s() {
        let mut l = LuaLento::default();
        let t0 = Instant::now();
        assert!(l.anotar("hud", LUA_LENTO_MS - 0.1, t0).is_none(), "rapido nao vira linha");
        assert!(l.anotar("hud", 30.0, t0).unwrap().contains("[hud] tick lento 30.0 ms"));
        for k in 1..=5u64 {
            assert!(l.anotar("hud", 30.0, t0 + std::time::Duration::from_secs(k)).is_none());
        }
        let x = l.anotar("radio", 12.0, t0 + std::time::Duration::from_secs(11)).unwrap();
        assert!(x.contains("[radio]") && x.contains("+5 outro(s)"), "{x}");
    }

    #[test]
    fn morte_instantanea_no_lua() {
        // morte.rs: com morte_instantanea = 0 e morte_reviver_script = 0 (padrão) fica como antes: só um aviso, uma vez,
        // e false; sem erro de "nil value". (Com as chaves, fora do jogo o pedido também não entra na fila: false.)
        let mut s = one("r1 = NetworkResurrectLocalPlayer(10.0, 20.0, 5.0, 90.0) r2 = SixmRespawn(vector3(10, 20, 5)) r3 = SixmRespawn(0, 0, 0) r4 = SixmInstantDeath()");
        let out = s.poll();
        assert!(!out.logs.iter().any(|l| l.contains("erro")), "{:?}", out.logs);
        assert_eq!(out.logs.iter().filter(|l| l.contains("SixmRespawn/NetworkResurrectLocalPlayer: desligado")).count(), 1, "{:?}", out.logs);
        let rt = &s.runtimes[0];
        assert_eq!(rt.eval("return type(NetworkResurrectLocalPlayer) .. type(SixmRespawn) .. type(SixmSetInstantDeath)").unwrap(), json!("functionfunctionfunction"));
        assert_eq!(rt.eval("return r1 == false and r2 == false and r3 == false and r4 == false").unwrap(), json!(true));
        // eventos locais chegam aos handlers do recurso
        s.runtimes[0].eval("AddEventHandler('sixm:renasceu', function(p) nasceu = p.x end)").unwrap();
        s.local_event("sixm:renasceu", "[{\"x\": 10.5, \"y\": 20, \"z\": 5}]");
        assert_eq!(s.runtimes[0].eval("return nasceu").unwrap(), json!(10.5));
    }

    #[test]
    fn base6m_tela_de_personagens() {
        // o client.lua de verdade do base-6m (escolha/criação de personagem dentro do jogo)
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../server-data/base-6m/resources/[base]/base-6m/");
        let rd = |f: &str| std::fs::read_to_string(format!("{base}{f}")).unwrap();
        let mut s = Scripts::default();
        s.start(vec![Loaded { extra: Default::default(), name: "base-6m".into(), scripts: ["locale.lua", "locales/en.lua", "locales/pt.lua", "locales/fr.lua", "config.lua", "client.lua"].iter().map(|f| (f.to_string(), rd(f))).collect() }]);
        // conta sem personagem: abre direto a criação
        s.server_event("base6m:personagens", r#"[{"lista":[],"max":3}]"#);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        assert!(!s.screens.is_empty() && s.screens.focused());
        s.runtimes[0].nui("pers_criar", &json!({"valores": {"nome": "Lu", "sobrenome": "Reis", "idade": "25"}})).unwrap();
        let out = s.poll();
        assert!(out.server_events.iter().any(|(n, a)| n == "base6m:criarPersonagem" && a.contains("\"sexo\":\"M\"") && a.contains("\"idade\":25")), "{:?}", out.server_events);
        // com personagens: lista; jogar e apagar (só com confirmação)
        s.server_event("base6m:personagens", r#"[{"lista":[{"id":4,"nome":"Lu","sobrenome":"Reis","idade":25,"grupo":"Civil","banco":1,"carteira":2}],"max":3}]"#);
        s.poll();
        s.runtimes[0].nui("pers_jogar", &json!({})).unwrap();
        s.runtimes[0].nui("pers_apagar", &json!({})).unwrap();
        s.runtimes[0].nui("pers_apagar_sim", &json!({})).unwrap();
        let ev: Vec<_> = s.poll().server_events;
        assert_eq!(ev, vec![("base6m:escolherPersonagem".to_string(), "[4]".to_string()), ("base6m:apagarPersonagem".to_string(), "[4,true]".to_string())]);
        // nasceu: a tela sai e o foco volta ao jogo
        s.server_event("base6m:identidade", r#"[{"id":4}]"#);
        s.poll();
        assert!(s.screens.is_empty() && !s.screens.focused());
    }

    #[test]
    fn combustivel_fora_do_jogo() {
        // v140: sem o jogo (testes) a leitura é nil e os pedidos são recusados (fora de 0..1 também)
        let mut s = one(
            "local f, c = SixmGetVehicleFuel(); print(tostring(f) .. ' ' .. tostring(c) .. ' ' .. tostring(SixmSetVehicleFuel(0.5)) .. ' ' .. tostring(SixmSetVehicleMinFuel(2)))",
        );
        let out = s.poll();
        assert!(out.logs.iter().any(|l| l.contains("nil nil false false")), "{:?}", out.logs);
    }

    #[test]
    fn veiculo_fora_do_jogo() {
        // v165: sem o jogo, leituras nil; ações recusadas com motivo; alvo errado recusado antes
        let mut s = one(
            "local ok1, m1 = SixmUnlockVehicleKeys('current'); local ok2, m2 = SixmSetVehicleDoor('lua', 0, true); print(tostring(SixmGetVehicle()) .. '|' .. tostring(SixmGetNearbyVehicle(5)) .. '|' .. tostring(ok1) .. '|' .. tostring(m1) .. '|' .. tostring(ok2) .. '|' .. tostring(m2) .. '|' .. tostring(SixmSetVehicleEngine(nil)))",
        );
        let out = s.poll();
        assert!(
            out.logs.iter().any(|l| l.contains("nil|nil|false|vehicle functions only run in the game|false|target must be 'current' or 'nearby'|false")),
            "{:?}",
            out.logs
        );
    }

    #[test]
    fn base_rp_chaves() {
        // v165: o rp-chaves de verdade carrega sem erro, registra L e Y e, sem jogo, avisa "nenhum carro perto"
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../server-data/base-rp/resources/[rp]/");
        let rd = |p: &str| std::fs::read_to_string(format!("{base}{p}")).unwrap();
        let mut s = Scripts::default();
        s.start(vec![Loaded { extra: Default::default(), name: "rp-chaves".into(), scripts: ["locale.lua", "locales/en.lua", "locales/pt.lua", "locales/fr.lua", "client.lua"].iter().map(|f| (f.to_string(), rd(&format!("rp-chaves/{f}")))).collect() }]);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro") && !l.contains("desconhecida")), "{:?}", out.logs);
    }

    #[test]
    fn base_rp_emotes() {
        // v134: o rp-emotes de verdade carrega sem erro, lista, recusa nome errado e pede o cenário (sem jogo: SixmPlayScenario
        // existe mas o cena.rs não está pronto, então avisa "Não deu")
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../server-data/base-rp/resources/[rp]/");
        let rd = |p: &str| std::fs::read_to_string(format!("{base}{p}")).unwrap();
        let mut s = Scripts::default();
        s.start(vec![Loaded { extra: Default::default(), name: "rp-emotes".into(), scripts: ["locale.lua", "locales/en.lua", "locales/pt.lua", "locales/fr.lua", "client.lua"].iter().map(|f| (f.to_string(), rd(&format!("rp-emotes/{f}")))).collect() }]);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        for linha in ["e", "e nada", "e dancar", "e parar"] {
            assert!(s.run_command(linha), "{linha}");
        }
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        let chat: Vec<String> = out.chat.iter().cloned().collect();
        let tudo = format!("{chat:?} {:?}", out.logs);
        assert!(tudo.contains("/e dancar") || tudo.contains("dancar"), "{tudo}");
    }

    #[test]
    fn base_rp_loja_de_roupas() {
        // v140: rp-roupas de verdade (catálogo do Kerosene, MIT): abre pelo comando, mostra a loja do sexo certo,
        // compra manda o hash ao servidor, e o 'rp:roupas:aplicar' do servidor vira pedidos ao roupa.rs (tirar, vestir)
        use crate::tela::Key;
        let mut f = crate::tela::Fonts::load();
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../server-data/base-rp/resources/[rp]/");
        let rd = |p: &str| std::fs::read_to_string(format!("{base}{p}")).unwrap();
        // o servidor ao menos compila (roda no servidor C++, com exports do rp-base)
        mlua::Lua::new().load(rd("rp-roupas/server.lua")).into_function().expect("server.lua compila");
        // v155: o corpo de verdade no jogo (SixmGetProtagonist) = Jason, o mesmo do personagem "M"
        crate::protagonista::anotar_real(crate::protagonista::JASON);
        let mut s = Scripts::default();
        s.start(vec![Loaded {
            extra: Default::default(),
            name: "rp-roupas".into(),
            scripts: vec![
                ("config.lua".into(), rd("rp-roupas/config.lua")),
                ("catalogo.lua".into(), rd("rp-roupas/catalogo.lua")),
                ("shared.lua".into(), rd("rp-roupas/shared.lua")),
                ("client.lua".into(), rd("rp-roupas/client.lua")),
            ],
        }]);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        let rt = s.runtimes.iter().position(|r| r.name == "rp-roupas").unwrap();
        // catálogo e regras puras
        let lua = s.runtimes[rt].lua.clone();
        let (total, jason, lucia, achou, nao_serve, hash): (i64, i64, i64, bool, bool, String) = lua
            .load(
                r#"
                local function conta(sexo) local n = 0
                    for _, c in ipairs(RoupasCatalogo.categorias) do local _, _, _, t = Roupas.pagina(c, sexo, '', 1, 9); n = n + t end
                    return n end
                return RoupasCatalogo.total, conta('M'), conta('F'), Roupas.achar('0x5A25A67E', 'M') ~= nil,
                    Roupas.achar('0x5A25A67E', 'F') == nil, Roupas.hashDe('0x44E21C905a25a67e')
            "#,
            )
            .eval()
            .unwrap();
        assert!(total > 4000, "{total}");
        assert!(jason > 1000 && lucia > 1000 && jason + lucia >= total, "{jason} {lucia} {total}");
        assert!(achou && nao_serve, "a camiseta 5A25A67E é do Jason (Kerosene: gender 1)");
        assert_eq!(hash, "5A25A67E");
        assert!(s.run_command("roupas"));
        assert!(s.poll().server_events.contains(&("rp:roupas:abrir".to_string(), "[]".to_string())));
        s.server_event("rp:roupas", r#"[{"sexo":"M","usando":{"Shoes":"0BADF00D"},"salvas":[{"nome":"Praia","pecas":3}],"carteira":500,"abrir":true}]"#);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        assert!(s.screens.focused());
        assert_eq!(s.screens.names().last().unwrap().1, "rp_roupas");
        assert!(s.runtimes[rt].nui("roupas_mais", &json!({})).unwrap(), "v158b: lista que rola carrega mais (sem páginas)");
        s.runtimes[rt].nui("roupas_cat", &json!({"dados": {"i": 3}})).unwrap();
        s.runtimes[rt].nui("roupas_buscar", &json!({"valores": {"busca": "hoodie"}})).unwrap();
        s.runtimes[rt].nui("roupas_comprar", &json!({"dados": {"h": "5A25A67E"}})).unwrap();
        s.runtimes[rt].nui("roupas_tirar", &json!({"dados": {"c": "Shoes"}})).unwrap();
        s.runtimes[rt].nui("roupas_salvar", &json!({"valores": {"nome": "Festa"}})).unwrap();
        s.runtimes[rt].nui("roupas_usar", &json!({"dados": {"i": 1}})).unwrap();
        let ev = s.poll().server_events;
        for e in [("rp:roupas:comprar", r#"["5A25A67E","M"]"#), ("rp:roupas:tirar", r#"["Shoes"]"#), ("rp:roupas:salvar", r#"["Festa"]"#), ("rp:roupas:usarSalva", r#"[1,"M"]"#)] {
            assert!(ev.contains(&(e.0.to_string(), e.1.to_string())), "{e:?} em {ev:?}");
        }
        let _ = crate::roupa::fila_para_teste();
        s.server_event("rp:roupas:aplicar", r#"[{"tirar":["0BADF00D"],"vestir":["5A25A67E"]}]"#);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        assert_eq!(crate::roupa::fila_para_teste(), [crate::roupa::Pedido::Tirar(0x0BAD_F00D), crate::roupa::Pedido::Vestir(0x5A25_A67E)]);
        // v147: a camiseta que o personagem já veste (mesma categoria do catálogo, que o servidor não conhece) sai;
        // a calça (outra categoria), o corpo (fora do catálogo) e a própria peça nova ficam
        crate::roupa::guardar_usando(&[0x44E2_1C90_F318_83A7, 0x44E2_1C90_C04C_0DEC, 0x44E2_1C90_9D58_B3A0, 0x44E2_1C90_5A25_A67E]);
        s.server_event("rp:roupas:aplicar", r#"[{"tirar":[],"vestir":["5A25A67E"]}]"#);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        assert_eq!(crate::roupa::fila_para_teste(), [crate::roupa::Pedido::Tirar(0xC04C_0DEC), crate::roupa::Pedido::Vestir(0x5A25_A67E)]);
        crate::roupa::limpar_usando_para_teste();
        // v155 (v154c em jogo: personagem masculino nasceu Lucia e a loja vestiu peças do Jason nela): corpo Lucia com
        // personagem "M" -> a loja não vende, o 'aplicar' não veste nada; quando o corpo vira Jason, pede a roupa de novo
        crate::protagonista::anotar_real(crate::protagonista::LUCIA);
        s.runtimes[rt].nui("roupas_cat", &json!({"dados": {"i": 1}})).unwrap();
        s.runtimes[rt].nui("roupas_comprar", &json!({"dados": {"h": "5A25A67E"}})).unwrap();
        s.runtimes[rt].nui("roupas_usar", &json!({"dados": {"i": 1}})).unwrap();
        s.server_event("rp:roupas:aplicar", r#"[{"tirar":[],"vestir":["5A25A67E"],"sexo":"M"}]"#);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        assert!(out.server_events.iter().all(|e| e.0 != "rp:roupas:comprar" && e.0 != "rp:roupas:usarSalva"), "{:?}", out.server_events);
        assert!(crate::roupa::fila_para_teste().is_empty(), "nada vestido no corpo errado");
        assert!(out.logs.iter().any(|l| l.contains("NAO vestido")), "{:?}", out.logs);
        crate::protagonista::anotar_real(crate::protagonista::JASON);
        s.runtimes[rt].nui("roupas_cat", &json!({"dados": {"i": 1}})).unwrap();
        let ev = s.poll().server_events;
        assert!(ev.contains(&("rp:roupas:revestir".to_string(), "[]".to_string())), "{ev:?}");
        // a rede de segurança do Rust: peça do Jason (sexo 1) com o corpo da Lucia é recusada mesmo chamada direto
        crate::protagonista::anotar_real(crate::protagonista::LUCIA);
        let (com_sexo, sem_sexo): (bool, bool) = lua.load("return SixmWearItem('0x5A25A67E', 1), SixmWearItem('0x5A25A67E')").eval().unwrap();
        assert!(!com_sexo && sem_sexo);
        assert_eq!(crate::roupa::fila_para_teste(), [crate::roupa::Pedido::Vestir(0x5A25_A67E)]);
        crate::protagonista::anotar_real(0);
        // Esc fecha
        s.input(&Key::Escape, false, 1920.0, &mut f);
        s.poll();
        assert!(!s.screens.focused());
    }

    #[test]
    fn base_rp_tela_nativa_de_personagens() {
        // v120c: o rp-personagens de verdade (tela nativa, como o chat) junto com o client do rp-base
        use crate::tela::Key;
        let mut f = crate::tela::Fonts::load();
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../server-data/base-rp/resources/[rp]/");
        let rd = |p: &str| std::fs::read_to_string(format!("{base}{p}")).unwrap();
        let mut s = Scripts::default();
        s.start(vec![
            Loaded {
                extra: Default::default(),
                name: "rp-base".into(),
                scripts: vec![
                    ("config.lua".into(), rd("rp-base/config.lua")),
                    ("shared/regras.lua".into(), rd("rp-base/shared/regras.lua")),
                    ("client/main.lua".into(), rd("rp-base/client/main.lua")),
                ],
            },
            Loaded { extra: Default::default(), name: "rp-personagens".into(), scripts: vec![("client.lua".into(), rd("rp-personagens/client.lua"))] },
        ]);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        // personagem que já existe: a lista aparece com o foco; seta e Enter entram com ele
        s.server_event("rp:personagens", r#"[{"lista":[{"id":7,"nome":"Ian","sobrenome":"Oliveira","idade":20,"sexo":"M","dinheiro":1500,"grupos":["Admin"]}],"max":3}]"#);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        assert!(!s.screens.is_empty() && s.screens.focused(), "tela nativa aberta com o foco");
        // v156: o primeiro já vem escolhido (borda de ouro): seta para cima dá o foco a ele e Enter entra
        // (embaixo dele fica o cartão "criar personagem" e o CONFIRMAR)
        assert!(s.input(&Key::Up, false, 1920.0, &mut f));
        assert!(s.input(&Key::Enter, false, 1920.0, &mut f));
        let ev = s.poll().server_events;
        assert!(ev.contains(&("rp:escolherPersonagem".to_string(), "[7]".to_string())), "{ev:?}");
        // o CONFIRMAR também entra com o escolhido
        let rt = s.runtimes.iter().position(|r| r.name == "rp-personagens").unwrap();
        s.server_event("rp:personagens", r#"[{"lista":[{"id":7,"nome":"Ian","sobrenome":"Oliveira","idade":20,"sexo":"M","dinheiro":1500,"grupos":[]},{"id":9,"nome":"Lu","sobrenome":"Reis","idade":30,"sexo":"F","dinheiro":10,"grupos":[]}],"max":3}]"#);
        s.poll();
        s.runtimes[rt].nui("rpp_sel", &json!({"dados": {"id": 9}})).unwrap();
        s.runtimes[rt].nui("rpp_confirmar", &json!({})).unwrap();
        let ev = s.poll().server_events;
        assert!(ev.contains(&("rp:escolherPersonagem".to_string(), "[9]".to_string())), "{ev:?}");
        // sem personagem: abre a criação; digita, Tab entre os campos, Enter na idade cria
        s.server_event("rp:personagens", r#"[{"lista":[],"max":3}]"#);
        s.poll();
        for (texto, tab) in [("Lu", true), ("Reis", true), ("25", false)] {
            if s.screens.focused() {
                for c in texto.chars() {
                    assert!(s.input(&Key::Char(c), false, 1920.0, &mut f));
                }
            }
            if tab {
                s.input(&Key::Tab, false, 1920.0, &mut f);
            }
        }
        s.input(&Key::Enter, false, 1920.0, &mut f);
        let ev = s.poll().server_events;
        let criar = ev.iter().find(|(n, _)| n == "rp:criarPersonagem").unwrap_or_else(|| panic!("{ev:?}"));
        assert!(criar.1.contains("\"nome\":\"Lu\"") && criar.1.contains("\"sobrenome\":\"Reis\"") && criar.1.contains("\"idade\":25"), "{}", criar.1);
        // entrou: a tela de personagem sai, o teclado volta para o jogo e ficam só HUD, avisos e dica (sem foco)
        s.server_event("rp:entrou", r#"[{"id":8}]"#);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        assert!(!s.screens.focused());
        let nomes: Vec<String> = s.screens.names().into_iter().map(|(_, n)| n).collect();
        assert_eq!(nomes, ["rp_hud", "rp_hud_topo", "rp_avisos", "rp_dica"]);
        s.server_event("rp:hud", r#"[{"vida":200,"vidaMax":200,"colete":0,"fome":90,"sede":80,"carteira":1500,"banco":3000,"hora":"21:03","id":1,"personagem":8}]"#);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        // I abre o inventário: tela nova POR ÚLTIMO (recebe o teclado), com o foco
        assert!(s.run_command("inventario"));
        assert!(s.poll().server_events.contains(&("rp:inv:abrir".to_string(), "[]".to_string())));
        s.server_event("rp:inv", r#"[{"abrir":true,"itens":[{"item":"agua","nome":"Água","qtd":3,"peso":0.5,"usavel":true}],"peso":1.5,"max":30,"perto":[{"id":2,"nome":"Reflexo"}],"chao":[]}]"#);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        assert!(s.screens.focused());
        assert_eq!(s.screens.names().last().unwrap().1, "rp_inventario");
        // um aviso chegando com o inventário aberto não rouba o teclado (atualiza a tela de avisos, não cria outra)
        s.server_event("rp:notify", r#"[{"tipo":"sucesso","texto":"Você bebeu água"}]"#);
        s.poll();
        assert_eq!(s.screens.names().last().unwrap().1, "rp_inventario");
        // seta + Enter escolhem o item; aparecem os botões; usar e dar mandam para o servidor
        assert!(s.input(&Key::Down, false, 1920.0, &mut f));
        assert!(s.input(&Key::Enter, false, 1920.0, &mut f));
        s.poll();
        let rt = s.runtimes.iter().position(|r| r.name == "rp-base").unwrap();
        s.runtimes[rt].nui("inv_usar", &json!({})).unwrap();
        s.runtimes[rt].nui("inv_dar", &json!({"dados": {"alvo": 2}, "valores": {"qtd": "2"}})).unwrap();
        s.runtimes[rt].nui("inv_atalho", &json!({"dados": {"slot": 1}})).unwrap();
        let ev = s.poll().server_events;
        assert!(ev.contains(&("rp:inv:usar".to_string(), "[\"agua\"]".to_string())), "{ev:?}");
        assert!(ev.contains(&("rp:inv:dar".to_string(), "[\"agua\",2,2]".to_string())), "{ev:?}");
        // Esc fecha; a tecla 1 usa o item do atalho
        s.input(&Key::Escape, false, 1920.0, &mut f);
        s.poll();
        assert!(!s.screens.focused());
        assert!(s.run_command("atalho1"));
        assert!(s.poll().server_events.contains(&("rp:inv:usar".to_string(), "[\"agua\"]".to_string())));
        // banco: digitar o valor vai para o campo (o teclado é da tela do banco)
        s.server_event("rp:banco", r#"[{"abrir":true,"agencia":"Banco Central","conta":8,"carteira":1500,"banco":3000,"extrato":[{"quando":1,"valor":-50,"detalhe":"Saque"}]}]"#);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        assert!(s.screens.focused());
        for c in "50".chars() {
            assert!(s.input(&Key::Char(c), false, 1920.0, &mut f));
        }
        let rt = s.runtimes.iter().position(|r| r.name == "rp-base").unwrap();
        s.runtimes[rt].nui("banco_depositar", &json!({"valores": {"valor": "50"}})).unwrap();
        assert!(s.poll().server_events.contains(&("rp:banco:depositar".to_string(), "[50]".to_string())));
        s.server_event("rp:banco", r#"[{"fechar":true}]"#);
        s.poll();
        assert!(!s.screens.focused());
        assert_eq!(s.screens.names().len(), 4, "sobram HUD (2), avisos e dica");
    }

    #[test]
    fn base_rp_camera_da_entrada() {
        // rp-personagens de verdade: cinema na tela de personagem, descida no rp:entrou
        use crate::camera::{Descida, Orbita, Pedido};
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../server-data/base-rp/resources/[rp]/");
        let rd = |p: &str| std::fs::read_to_string(format!("{base}{p}")).unwrap();
        let cfg = rd("rp-base/config.lua");
        assert!(cfg.contains("Config.cameraEntrada") && cfg.contains("Config.cameraDescida"));
        let mut s = Scripts::default();
        s.start(vec![Loaded { extra: Default::default(), name: "rp-personagens".into(), scripts: vec![("client.lua".into(), rd("rp-personagens/client.lua"))] }]);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        s.server_event(
            "rp:personagens",
            r#"[{"lista":[],"max":3,"camera":{"ligada":true,"centro":{"x":-59.35,"y":-1873.96,"z":5.0},"raio":320,"altura":170,"fov":45,"giro":1.2,"angulo":225}}]"#,
        );
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        assert_eq!(
            out.camera,
            vec![Pedido::Cinematica(Orbita { centro: [-59.35, -1873.96, 5.0], raio: 320.0, altura: 170.0, fov: 45.0, giro: 1.2, angulo: 225.0 })]
        );
        // servidor sem câmera: nada pedido
        s.server_event("rp:personagens", r#"[{"lista":[],"max":3}]"#);
        assert!(s.poll().camera.is_empty());
        s.server_event(
            "rp:entrou",
            r#"[{"id":8,"pos":{"x":-59.35,"y":-1873.96,"z":5.0},"descida":{"ligada":true,"alturas":[900,320,110,35],"primeiro":1200,"passo":700,"suave":1100,"fov":50}}]"#,
        );
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        assert_eq!(out.camera, vec![Pedido::Descida(Descida { alvo: Some([-59.35, -1873.96, 5.0]), ..Descida::default() })]);
        assert!(!s.screens.focused());
    }

    /// Prévia das telas da Base RP com o desenho de verdade do jogo: `SIXM_PREVIA=<pasta> cargo test previa_telas_base_rp -- --ignored`
    /// grava <pasta>/<tela>.rgba (2560x1440, RGBA pré-multiplicado) para montar sobre uma foto.
    #[test]
    #[ignore]
    fn previa_telas_base_rp() {
        use crate::tela::Key;
        let Ok(pasta) = std::env::var("SIXM_PREVIA") else { return };
        let (w, h) = (2560u32, 1440u32);
        let s1 = h as f32 / 1080.0;
        let mut f = crate::tela::Fonts::load();
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../server-data/base-rp/resources/[rp]/");
        let rd = |p: &str| std::fs::read_to_string(format!("{base}{p}")).unwrap();
        let novo = || {
            let mut s = Scripts::default();
            s.start(vec![
                Loaded {
                    extra: Default::default(),
                    name: "rp-base".into(),
                    scripts: vec![
                        ("config.lua".into(), rd("rp-base/config.lua")),
                        ("shared/regras.lua".into(), rd("rp-base/shared/regras.lua")),
                        ("client/main.lua".into(), rd("rp-base/client/main.lua")),
                    ],
                },
                Loaded { extra: Default::default(), name: "rp-personagens".into(), scripts: vec![("client.lua".into(), rd("rp-personagens/client.lua"))] },
            ]);
            s.poll();
            s
        };
        let grava = |s: &mut Scripts, nome: &str, f: &mut crate::tela::Fonts| {
            let mut cv = crate::tela::Canvas::new(w, h);
            s.screens.cursor = None;
            s.screens.draw(&mut cv, f);
            std::fs::write(format!("{pasta}/{nome}.rgba"), &cv.px).unwrap();
        };
        let _ = s1;
        let lista = r#"[{"lista":[{"id":1,"nome":"Ian","sobrenome":"Oliveira","idade":24,"sexo":"M","dinheiro":2500,"grupos":["Admin"]},{"id":2,"nome":"Lu","sobrenome":"Reis","idade":31,"sexo":"F","dinheiro":980,"grupos":[]}],"max":3,"camera":{"ligada":true,"centro":{"x":-59.35,"y":-1873.96,"z":5.0}}}]"#;
        let mut s = novo();
        s.server_event("rp:personagens", lista);
        s.poll();
        s.input(&Key::Down, false, 1920.0, &mut f);
        s.poll();
        grava(&mut s, "personagens", &mut f);
        let mut s = novo();
        s.server_event("rp:personagens", r#"[{"lista":[],"max":3}]"#);
        s.poll();
        for c in "Ian".chars() {
            s.input(&Key::Char(c), false, 1920.0, &mut f);
        }
        s.poll();
        grava(&mut s, "criar", &mut f);
        let mut s = novo();
        s.server_event("rp:entrou", r#"[{"id":1}]"#);
        s.server_event("rp:hud", r#"[{"vida":180,"vidaMax":200,"colete":40,"fome":72,"sede":15,"carteira":2500,"banco":14600,"hora":"21:03","id":1,"personagem":1,"falando":true}]"#);
        s.server_event("rp:notify", r#"[{"tipo":"sucesso","texto":"Você bebeu água."}]"#);
        s.server_event("rp:anuncio", r#"[{"texto":"Evento na praia às 22h. Tragam os carros!","por":"Oliveira"}]"#);
        s.poll();
        let rt = s.runtimes.iter().position(|r| r.name == "rp-base").unwrap();
        s.runtimes[rt].eval("bancoPerto = 1").ok();
        grava(&mut s, "hud", &mut f);
        s.server_event("rp:inv", r#"[{"abrir":true,"itens":[{"item":"agua","nome":"Água","qtd":3,"peso":0.5,"usavel":true},{"item":"sanduiche","nome":"Sanduíche","qtd":2,"peso":0.3,"usavel":true},{"item":"documento","nome":"Documento","qtd":1,"peso":0.1,"usavel":false},{"item":"celular","nome":"Celular","qtd":1,"peso":0.2,"usavel":false}],"peso":2.2,"max":30,"perto":[{"id":2,"nome":"Reflexo"}],"chao":[{"id":5,"item":"bandagem","nome":"Bandagem","qtd":2}]}]"#);
        s.poll();
        s.input(&Key::Down, false, 1920.0, &mut f);
        s.input(&Key::Enter, false, 1920.0, &mut f);
        s.poll();
        grava(&mut s, "inventario", &mut f);
        s.input(&Key::Escape, false, 1920.0, &mut f);
        s.poll();
        s.server_event("rp:banco", r#"[{"abrir":true,"agencia":"Banco Central de Leonida","conta":1,"carteira":2500,"banco":14600,"extrato":[{"quando":1,"valor":-200,"detalhe":"Saque"},{"quando":2,"valor":1500,"detalhe":"Salário"},{"quando":3,"valor":-80,"detalhe":"Transferência para conta 2"}]}]"#);
        s.poll();
        grava(&mut s, "banco", &mut f);
    }

    #[test]
    fn palco_da_tela_de_personagem() {
        // v156: com Config.palco preenchido o personagem fica no palco (SixmStage), a câmera é uma órbita parada olhando
        // para ele, escolher outro personagem troca o corpo e pede a roupa dele; entrar solta o palco no ponto de nascer.
        // Sem coordenadas: câmera de cinema de antes.
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../server-data/base-rp/resources/[rp]/");
        let rd = |p: &str| std::fs::read_to_string(format!("{base}{p}")).unwrap();
        let espia = "chamadas = {}
            function SixmStage(x, y, z, h) chamadas[#chamadas + 1] = ('palco %.1f %.1f %.1f %.0f'):format(x, y, z, h) return true end
            function SixmStageRelease(x, y, z) chamadas[#chamadas + 1] = ('solta %.1f %.1f %.1f'):format(x or 0, y or 0, z or 0) return true end
            function SixmSetProtagonist(v) chamadas[#chamadas + 1] = 'corpo ' .. v return true end
            naTela = false
            function SixmCameraOnScreen() return naTela end
            AddEventHandler('rp:roupas:previa', function(id) chamadas[#chamadas + 1] = 'roupa ' .. id end)";
        let novo = || {
            let mut s = Scripts::default();
            s.start(vec![Loaded { extra: Default::default(), name: "rp-personagens".into(), scripts: vec![("espia.lua".into(), espia.into()), ("client.lua".into(), rd("rp-personagens/client.lua"))] }]);
            s.poll();
            s
        };
        let chamadas = |s: &Scripts| -> Vec<String> {
            match s.runtimes[0].eval("return chamadas").unwrap() {
                Value::Array(a) => a.iter().map(|v| v.as_str().unwrap_or("").to_string()).collect(),
                _ => Vec::new(),
            }
        };
        let lista = r#""lista":[{"id":7,"nome":"Ian","sobrenome":"O","idade":20,"sexo":"M"},{"id":9,"nome":"Lu","sobrenome":"R","idade":30,"sexo":"F"}],"max":3"#;
        let mut s = novo();
        s.server_event("rp:personagens", &format!(r#"[{{{lista},"palco":{{"personagem":{{"x":100.0,"y":200.0,"z":30.0,"heading":0.0}},"distancia":3.0,"altura":0.5,"lado":0.0,"fov":40}}}}]"#));
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        // v157b: a câmera do palco ainda não está na tela (carregando / abertura): o personagem NÃO vai para o palco ainda
        assert!(chamadas(&s).is_empty(), "{:?}", chamadas(&s));
        assert!(!out.server_events.iter().any(|(n, _)| n == "rp:palco:pedir"));
        s.runtimes[0].eval("naTela = true").unwrap();
        s.server_event("rp:personagens", &format!(r#"[{{{lista},"palco":{{"personagem":{{"x":100.0,"y":200.0,"z":30.0,"heading":0.0}},"distancia":3.0,"altura":0.5,"lado":0.0,"fov":40}}}}]"#));
        let out2 = s.poll();
        assert_eq!(chamadas(&s), ["palco 100.0 200.0 30.0 0", "corpo M", "roupa 7"]);
        assert!(out2.server_events.iter().any(|(n, _)| n == "rp:palco:pedir"), "quem leva é o servidor: {:?}", out2.server_events);
        assert!(out2.camera.is_empty(), "a câmera do palco já foi pedida uma vez");
        // heading 0 (o do /coords: 0 = +x): câmera 3 m a leste, olhando para ele (órbita parada: giro 0, ângulo 0 = leste)
        match &out.camera[..] {
            [crate::camera::Pedido::Cinematica(o)] => {
                assert!((o.centro[0] - 100.0).abs() < 1e-3 && (o.centro[1] - 200.0).abs() < 1e-3 && (o.centro[2] - 30.3).abs() < 1e-3, "{o:?}");
                assert!((o.raio - 3.0).abs() < 1e-3 && (o.altura - 0.2).abs() < 1e-3 && o.angulo.abs() < 1e-3 && o.giro == 0.0, "{o:?}");
            }
            c => panic!("{c:?}"),
        }
        s.runtimes[0].nui("rpp_sel", &json!({"dados": {"id": 9}})).unwrap();
        s.poll();
        assert_eq!(chamadas(&s)[3..], ["corpo F", "roupa 9"]);
        s.server_event("rp:entrou", r#"[{"id":9,"sexo":"F","pos":{"x":-59.35,"y":-1873.96,"z":5.0}}]"#);
        s.poll();
        assert!(chamadas(&s).contains(&"solta -59.4 -1874.0 5.0".to_string()), "{:?}", chamadas(&s));
        // sem coordenadas: câmera de cinema, nada de palco
        let mut s = novo();
        s.server_event("rp:personagens", &format!(r#"[{{{lista},"camera":{{"centro":{{"x":1.5,"y":2.5,"z":3.0}}}}}}]"#));
        let out = s.poll();
        assert!(chamadas(&s).is_empty(), "{:?}", chamadas(&s));
        assert!(matches!(&out.camera[..], [crate::camera::Pedido::Cinematica(o)] if o.centro == [1.5, 2.5, 3.0] && o.giro != 0.0), "{:?}", out.camera);
    }

    #[test]
    fn corpo_other_na_tela_de_personagem() {
        // v157: OTHER abre a grade dos peds do jogo; clicar mostra o ped no palco (SixmStagePed), USE THIS BODY escolhe,
        // criar manda `modelo`; ao entrar com modelo o ped vira o jogador e só então o palco solta.
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../server-data/base-rp/resources/[rp]/");
        let rd = |p: &str| std::fs::read_to_string(format!("{base}{p}")).unwrap();
        let espia = "chamadas = {}
            ativo = nil
            function SixmStage() return true end
            function SixmStageRelease() chamadas[#chamadas + 1] = 'solta' return true end
            function SixmSetProtagonist(v) chamadas[#chamadas + 1] = 'corpo ' .. v return true end
            function SixmPedCatalog() return { { id = 'a_m_m_myways_00', label = 'Myways', sexo = 'M', hash = '0x1', foto = false },
                { id = 'a_f_x_aa_swampfolk_casual_mixed_low_00', label = 'Swampfolk Casual', sexo = 'F', hash = '0x2', foto = true } } end
            function SixmStagePed(id) chamadas[#chamadas + 1] = 'npc ' .. tostring(id) return true end
            function SixmStagePedStatus(id) return 'ready' end
            function SixmSetPlayerModel(id) chamadas[#chamadas + 1] = 'vira ' .. id; ativo = id return true end
            function SixmGetPlayerModel() return ativo end
            function SixmPedPhotoAvailable() return false end
            naTela = false
            function SixmCameraOnScreen() return naTela end";
        let mut s = Scripts::default();
        s.start(vec![Loaded { extra: Default::default(), name: "rp-personagens".into(), scripts: vec![("espia.lua".into(), espia.into()), ("client.lua".into(), rd("rp-personagens/client.lua"))] }]);
        s.poll();
        let chamadas = |s: &Scripts| -> Vec<String> {
            match s.runtimes[0].eval("return chamadas").unwrap() {
                Value::Array(a) => a.iter().map(|v| v.as_str().unwrap_or("").to_string()).collect(),
                _ => Vec::new(),
            }
        };
        s.server_event("rp:personagens", r#"[{"lista":[],"max":3,"palco":{"personagem":{"x":100.0,"y":200.0,"z":30.0,"heading":0.0},"rosto":{"altura":0.6}}}]"#);
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro") && !l.contains("SetUi(")), "{:?}", out.logs);
        s.runtimes[0].nui("rpp_outro", &json!({})).unwrap();
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro") && !l.contains("SetUi(")), "{:?}", out.logs);
        s.runtimes[0].nui("rpp_npc", &json!({"dados": {"id": "a_f_x_aa_swampfolk_casual_mixed_low_00"}})).unwrap();
        let out = s.poll();
        // v157b: a câmera do palco ainda não está na tela: nada no palco e nenhum pedido ao servidor
        assert!(!chamadas(&s).iter().any(|c| c.starts_with("npc ")), "{:?}", chamadas(&s));
        assert!(!out.server_events.iter().any(|(n, _)| n == "rp:palco:pedir"));
        // a câmera chegou: o palco liga (o servidor leva o jogador) e o ped escolhido aparece
        s.runtimes[0].eval("naTela = true").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(400));
        let out = s.poll();
        assert!(out.server_events.iter().any(|(n, _)| n == "rp:palco:pedir"), "{:?}", out.server_events);
        assert!(chamadas(&s).contains(&"npc a_f_x_aa_swampfolk_casual_mixed_low_00".to_string()), "{:?}", chamadas(&s));
        std::thread::sleep(std::time::Duration::from_millis(450));
        s.poll();
        s.runtimes[0].nui("rpp_npc_usar", &json!({})).unwrap();
        s.poll();
        s.runtimes[0].nui("rpp_criar", &json!({"valores": {"nome": "Ana", "sobrenome": "Silva", "idade": "30"}})).unwrap();
        let out = s.poll();
        let criar = out.server_events.iter().find(|e| e.0 == "rp:criarPersonagem").expect("criar");
        assert!(criar.1.contains("a_f_x_aa_swampfolk_casual_mixed_low_00") && criar.1.contains("\"F\""), "{criar:?}");
        // entrar: vira o ped, depois solta o palco; nada de Jason/Lucia
        s.server_event("rp:entrou", r#"[{"id":3,"sexo":"F","modelo":"a_f_x_aa_swampfolk_casual_mixed_low_00","pos":{"x":1.0,"y":2.0,"z":3.0}}]"#);
        s.poll();
        std::thread::sleep(std::time::Duration::from_millis(450));
        s.poll();
        let c = chamadas(&s);
        let vira = c.iter().position(|x| x.starts_with("vira ")).expect("vira");
        let solta = c.iter().position(|x| x == "solta").expect("solta");
        assert!(vira < solta, "{c:?}");
        assert!(!c[vira..].iter().any(|x| x.starts_with("corpo ")), "nada de Jason/Lucia depois: {c:?}");
    }

    /// v156: prévia do HUD e das telas de personagem do desenho do Ian, em PNG 1920x1080 por cima de uma cena do jogo
    /// (a foto de referência desfocada) e lado a lado com a referência:
    /// `SIXM_PREVIA_PNG=<pasta> cargo test previa_png_hud_personagem -- --ignored`. Precisa de `.ref/` na raiz do repositório.
    /// v159b (bug do v159c): ver um corpo OTHER e voltar deixava o ped no palco e o jogador invisível; entrar com Jason
    /// levava o ped junto. O espião guarda o que aparece no palco (`noPalco`) e se o jogador está visível.
    #[test]
    fn other_nunca_sobra_no_palco() {
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../server-data/base-rp/resources/[rp]/");
        let rd = |p: &str| std::fs::read_to_string(format!("{base}{p}")).unwrap();
        let espia = "chamadas = {}
            ativo = nil
            noPalco = nil -- o ped da prévia que aparece (nil = o jogador, visível)
            fotos = {}
            function SixmStage() return true end
            function SixmStageRelease() chamadas[#chamadas + 1] = 'solta'; noPalco = nil return true end
            function SixmSetProtagonist(v) chamadas[#chamadas + 1] = 'corpo ' .. v return true end
            function SixmPedCatalog() return { { id = 'a_m_m_myways_00', label = 'Myways', sexo = 'M', hash = '0x1', foto = fotos.a_m_m_myways_00 == true },
                { id = 'a_f_x_aa_swampfolk_casual_mixed_low_00', label = 'Swampfolk Casual', sexo = 'F', hash = '0x2', foto = true } } end
            function SixmStagePed(id) chamadas[#chamadas + 1] = 'npc ' .. tostring(id); noPalco = id return true end
            function SixmStagePedStatus(id) return 'ready' end
            function SixmStagePedHead() if noPalco then return 1.0, 2.0, 3.6 end end
            function SixmSetPlayerModel(id) chamadas[#chamadas + 1] = 'vira ' .. id; ativo = id; noPalco = nil return true end
            function SixmGetPlayerModel() return ativo end
            function SixmPedPhotoAvailable() return true end
            function SixmPedPhoto(id) fotos[id] = true return true end
            function SixmPedPhotoStatus(id) return 'done' end
            function SixmCameraOnScreen() return true end";
        let novo = || {
            let mut s = Scripts::default();
            s.start(vec![Loaded { extra: Default::default(), name: "rp-personagens".into(), scripts: vec![("espia.lua".into(), espia.into()), ("client.lua".into(), rd("rp-personagens/client.lua"))] }]);
            s.poll();
            s
        };
        let palco = |s: &Scripts| s.runtimes[0].eval("return noPalco").unwrap();
        let chamadas = |s: &Scripts| -> Vec<String> {
            match s.runtimes[0].eval("return chamadas").unwrap() {
                Value::Array(a) => a.iter().map(|v| v.as_str().unwrap_or("").to_string()).collect(),
                _ => Vec::new(),
            }
        };
        let espera = |s: &mut Scripts, ms: u64| {
            let t0 = std::time::Instant::now();
            while t0.elapsed().as_millis() < ms as u128 {
                std::thread::sleep(std::time::Duration::from_millis(50));
                s.poll();
            }
        };
        let lista = r#"[{"lista":[{"id":7,"nome":"Ian","sobrenome":"O","idade":20,"sexo":"M"},{"id":9,"nome":"Lu","sobrenome":"R","idade":30,"sexo":"F"}],"max":3,"palco":{"personagem":{"x":1.0,"y":2.0,"z":3.0,"heading":0.0}}}]"#;
        let swamp = "a_f_x_aa_swampfolk_casual_mixed_low_00";
        // 1) criação -> OTHER -> clica num ped (aparece) -> BACK: o ped sai, o jogador aparece
        let mut s = novo();
        s.server_event("rp:personagens", lista);
        espera(&mut s, 400);
        assert_eq!(palco(&s), Value::Null);
        s.runtimes[0].nui("rpp_novo", &json!({})).unwrap();
        s.runtimes[0].nui("rpp_outro", &json!({})).unwrap();
        s.runtimes[0].nui("rpp_npc", &json!({"dados": {"id": swamp}})).unwrap();
        s.poll();
        assert_eq!(palco(&s), json!(swamp));
        s.runtimes[0].nui("rpp_npc_voltar", &json!({})).unwrap();
        s.poll();
        assert_eq!(palco(&s), Value::Null, "BACK: ped fora, jogador visivel: {:?}", chamadas(&s));
        // 2) OTHER -> TAKE MISSING PHOTOS (o caminho do v159c) -> fim das fotos sem ped escolhido: ninguém fica no palco
        s.runtimes[0].nui("rpp_outro", &json!({})).unwrap();
        s.runtimes[0].nui("rpp_npc_fotos", &json!({})).unwrap();
        espera(&mut s, 300);
        assert_eq!(palco(&s), json!("a_m_m_myways_00"), "o ped da foto aparece");
        espera(&mut s, 3500);
        assert_eq!(s.runtimes[0].eval("return fotos.a_m_m_myways_00").unwrap(), json!(true));
        assert_eq!(palco(&s), Value::Null, "depois das fotos: {:?}", chamadas(&s));
        // 3) viu um OTHER, voltou à seleção e entrou com o Jason: sem ped, jogador visível, sem troca de corpo para NPC
        s.runtimes[0].nui("rpp_npc", &json!({"dados": {"id": swamp}})).unwrap();
        s.poll();
        assert_eq!(palco(&s), json!(swamp));
        s.runtimes[0].nui("rpp_npc_voltar", &json!({})).unwrap();
        s.runtimes[0].nui("rpp_voltar", &json!({})).unwrap();
        s.runtimes[0].eval("noPalco = 'sobrou_de_antes'").unwrap(); // mesmo que algo tenha ficado preso
        s.server_event("rp:entrou", r#"[{"id":7,"sexo":"M","pos":{"x":1.0,"y":2.0,"z":3.0}}]"#);
        s.poll();
        assert_eq!(palco(&s), Value::Null, "entrar com Jason limpa o palco: {:?}", chamadas(&s));
        let c = chamadas(&s);
        assert!(!c.iter().any(|x| x.starts_with("vira ")) && c.iter().rev().take(3).any(|x| x == "corpo M"), "{c:?}");
        // 4) entrar com OTHER: o jogador VIRA o ped (modelo do jogador = o do NPC) e nenhum ped sobra
        let mut s = novo();
        s.server_event("rp:personagens", lista);
        espera(&mut s, 400);
        s.server_event("rp:entrou", &format!(r#"[{{"id":9,"sexo":"F","modelo":"{swamp}","pos":{{"x":1.0,"y":2.0,"z":3.0}}}}]"#));
        espera(&mut s, 500);
        assert_eq!(s.runtimes[0].eval("return SixmGetPlayerModel()").unwrap(), json!(swamp));
        assert_eq!(palco(&s), Value::Null);
        let c = chamadas(&s);
        let vira = c.iter().position(|x| x.starts_with("vira ")).expect("vira");
        assert!(c[vira..].contains(&"solta".to_string()) && !c[vira..].iter().any(|x| x.starts_with("corpo ") || x.starts_with("npc ")), "{c:?}");
    }

    /// v159b: auditoria da tela de personagem: um clique no cartão só escolhe (dois rápidos entram), CONFIRM sem
    /// personagem avisa, criação confere o nome na hora (sem ir ao servidor), sem logotipo grande nem véu preso.
    #[test]
    fn tela_de_personagem_sem_armadilhas() {
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../server-data/base-rp/resources/[rp]/");
        let rd = |p: &str| std::fs::read_to_string(format!("{base}{p}")).unwrap();
        let espia = "carregando = true
            function SixmLoadingScreenActive() return carregando end
            function SixmCameraOnScreen() return true end
            function SixmStage() return true end";
        let mut s = Scripts::default();
        s.start(vec![Loaded { extra: Default::default(), name: "rp-personagens".into(), scripts: vec![("espia.lua".into(), espia.into()), ("client.lua".into(), rd("rp-personagens/client.lua"))] }]);
        s.poll();
        s.server_event("rp:personagens", r#"[{"lista":[{"id":7,"nome":"Ian","sobrenome":"O","idade":20,"sexo":"M"},{"id":9,"nome":"Lu","sobrenome":"R","idade":30,"sexo":"F"}],"max":3,"palco":{"personagem":{"x":1.0,"y":2.0,"z":3.0,"heading":0.0}}}]"#);
        std::thread::sleep(std::time::Duration::from_millis(400));
        let out = s.poll();
        assert!(out.logs.iter().all(|l| !l.contains("rro")), "{:?}", out.logs);
        let tela = |s: &Scripts| s.screens.arvore("rp_personagens").unwrap_or_default();
        let veu = |s: &Scripts| s.screens.arvore("rp_personagens_veu");
        assert!(veu(&s).is_some_and(|v| !v.contains("logo")), "véu sem o logotipo grande");
        assert_eq!(tela(&s).matches("\"logo\"").count(), 1, "só o logotipo pequeno da coluna");
        // o carregamento sai: o véu vai junto
        s.runtimes[0].eval("carregando = false").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(250));
        s.poll();
        assert!(veu(&s).is_none(), "véu fora quando o carregamento sai");
        // um clique no cartão já escolhido (o primeiro) NÃO entra; dois rápidos entram
        s.runtimes[0].nui("rpp_sel", &json!({"dados": {"id": 7}})).unwrap();
        let out = s.poll();
        assert!(!out.server_events.iter().any(|e| e.0 == "rp:escolherPersonagem"), "um clique só escolhe");
        std::thread::sleep(std::time::Duration::from_millis(600));
        s.runtimes[0].nui("rpp_sel", &json!({"dados": {"id": 9}})).unwrap();
        s.runtimes[0].nui("rpp_sel", &json!({"dados": {"id": 9}})).unwrap();
        let out = s.poll();
        assert_eq!(out.server_events.iter().filter(|e| e.0 == "rp:escolherPersonagem").count(), 1, "duplo clique entra (uma vez)");
        // CONFIRM de novo enquanto espera o servidor: trava (nada de pedido duplicado)
        s.runtimes[0].nui("rpp_confirmar", &json!({})).unwrap();
        let out = s.poll();
        assert!(!out.server_events.iter().any(|e| e.0 == "rp:escolherPersonagem"));
        // o servidor recusou (resposta destrava) e a criação confere na hora, sem ir ao servidor
        s.server_event("rp:personagens", r#"[{"lista":[{"id":7,"nome":"Ian","sobrenome":"O","idade":20,"sexo":"M"}],"max":3,"erro":"Character not found."}]"#);
        s.poll();
        assert!(tela(&s).contains("Character not found."));
        s.runtimes[0].nui("rpp_novo", &json!({})).unwrap();
        for (v, erro) in [
            (json!({"nome": "  ", "sobrenome": "Silva", "idade": "30"}), "Fill in first and last name."),
            (json!({"nome": "An4", "sobrenome": "Silva", "idade": "30"}), "letters only"),
            (json!({"nome": "A", "sobrenome": "Silva", "idade": "30"}), "at least 2 letters"),
            (json!({"nome": "Abcdefghijklmnopq", "sobrenome": "Silva", "idade": "30"}), "up to 16 letters"),
            (json!({"nome": "Ana", "sobrenome": "Silva", "idade": "3x"}), "whole number"),
        ] {
            s.runtimes[0].nui("rpp_criar", &json!({ "valores": v })).unwrap();
            let out = s.poll();
            assert!(!out.server_events.iter().any(|e| e.0 == "rp:criarPersonagem"), "{v}");
            assert!(tela(&s).contains(erro), "{erro}: {}", tela(&s));
        }
        // acentos valem; espaços em volta saem
        s.runtimes[0].nui("rpp_criar", &json!({"valores": {"nome": " José ", "sobrenome": "Conceição", "idade": " 24 "}})).unwrap();
        let out = s.poll();
        let c = out.server_events.iter().find(|e| e.0 == "rp:criarPersonagem").expect("criar");
        assert!(c.1.contains("\"José\"") && c.1.contains("Conceição") && c.1.contains("24"), "{c:?}");
    }

    /// v159b: prévia da SELEÇÃO nova (degradê que some, traços pequenos na esquerda, sem logotipo no meio) em 16:9 e
    /// 21:9, e da grade OTHER em 21:9. `SIXM_PREVIA_PNG=<pasta> cargo test -- --ignored previa_png_selecao_larguras`
    #[test]
    #[ignore]
    fn previa_png_selecao_larguras() {
        use crate::tela::Canvas;
        let Ok(pasta) = std::env::var("SIXM_PREVIA_PNG") else { return };
        let raiz = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../");
        let (iw, ih, fundo) = crate::nui_vetor::decodificar_png(&std::fs::read(format!("{raiz}.ref/hud-no-jogo.png")).unwrap()).unwrap();
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../server-data/base-rp/resources/[rp]/");
        let rd = |p: &str| std::fs::read_to_string(format!("{base}{p}")).unwrap();
        let mut f = crate::tela::Fonts::load();
        let lista = r#"[{"lista":[{"id":4,"nome":"Oliveira","sobrenome":"Lua","idade":19,"sexo":"M"},{"id":5,"nome":"Multi","sobrenome":"Six","idade":22,"sexo":"F"}],"max":3,"palco":{"personagem":{"x":1.0,"y":2.0,"z":3.0,"heading":0.0}}}]"#;
        let espia = "function SixmCameraOnScreen() return true end
            function SixmStage() return true end
            function SixmLoadingScreenActive() return false end
            function SixmPedCatalog() local t = {} for i = 1, 40 do t[i] = { id = ('a_m_m_teste_%02d'):format(i), label = 'Person ' .. i, sexo = i % 2 == 0 and 'F' or 'M', hash = '0x1', foto = false } end return t end
            function SixmStagePed() return true end
            function SixmStagePedStatus() return 'ready' end
            function SixmSetPlayerModel() return true end";
        for (nome, w, h, grade) in [("selecao-16x9", 1920u32, 1080u32, false), ("selecao-21x9", 3440, 1440, false), ("grade-npc-21x9", 3440, 1440, true)] {
            let mut s = Scripts::default();
            s.start(vec![Loaded { extra: Default::default(), name: "rp-personagens".into(), scripts: vec![("espia.lua".into(), espia.into()), ("client.lua".into(), rd("rp-personagens/client.lua"))] }]);
            s.poll();
            s.server_event("rp:personagens", lista);
            std::thread::sleep(std::time::Duration::from_millis(350));
            s.poll();
            if grade {
                s.runtimes[0].nui("rpp_novo", &json!({})).unwrap();
                s.runtimes[0].nui("rpp_outro", &json!({})).unwrap();
                s.poll();
            }
            s.screens.remove("rp-personagens", "rp_personagens_veu"); // (sem carregamento ele fica 1,7 s)
            let mut cv = Canvas::new(w, h);
            s.screens.cursor = None;
            s.screens.draw(&mut cv, &mut f);
            let mut rgb = vec![0u8; (w * h * 3) as usize];
            for i in 0..(w * h) as usize {
                let (x, y) = ((i as u32 % w) * iw / w, (i as u32 / w) * ih / h);
                let k = ((y * iw + x) * 4) as usize;
                let a = f32::from(cv.px[i * 4 + 3]) / 255.0;
                for q in 0..3 {
                    rgb[i * 3 + q] = (f32::from(cv.px[i * 4 + q]) + f32::from(fundo[k + q]) * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
                }
            }
            // a direita é o jogo: nada nosso por cima do personagem (do meio para a direita, alfa ~0)
            let alfa_dir = (w * 62 / 100..w).flat_map(|x| (0..h).step_by(7).map(move |y| (x, y))).map(|(x, y)| cv.px[((y * w + x) * 4 + 3) as usize]).max().unwrap();
            assert!(alfa_dir < 24, "{nome}: alfa na direita {alfa_dir}");
            std::fs::create_dir_all(&pasta).unwrap();
            let arq = std::fs::File::create(format!("{pasta}/{nome}.png")).unwrap();
            let mut e = png::Encoder::new(std::io::BufWriter::new(arq), w, h);
            e.set_color(png::ColorType::Rgb);
            e.set_depth(png::BitDepth::Eight);
            e.write_header().unwrap().write_image_data(&rgb).unwrap();
        }
    }

    #[test]
    #[ignore]
    fn previa_png_hud_personagem() {
        use crate::tela::{Canvas, Key};
        let Ok(pasta) = std::env::var("SIXM_PREVIA_PNG") else { return };
        let raiz = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../");
        let ler_png = |p: &str| crate::nui_vetor::decodificar_png(&std::fs::read(format!("{raiz}.ref/{p}")).unwrap()).unwrap();
        let (w, h) = (1920u32, 1080u32);
        // fundo: a cena do jogo da referência, desfocada (o HUD do desenho some) e redimensionada para 1920x1080
        let cena = {
            let (iw, ih, px) = ler_png("hud-no-jogo.png");
            let mut img: Vec<f32> = (0..(w * h) as usize)
                .flat_map(|i| {
                    let (x, y) = ((i as u32 % w) * iw / w, (i as u32 / w) * ih / h);
                    let k = ((y * iw + x) * 4) as usize;
                    [f32::from(px[k]), f32::from(px[k + 1]), f32::from(px[k + 2])]
                })
                .collect();
            for _ in 0..3 {
                for horiz in [true, false] {
                    let r = 14i32;
                    let src = img.clone();
                    let (n, m) = if horiz { (h, w) } else { (w, h) };
                    for a in 0..n as i32 {
                        for b in 0..m as i32 {
                            let mut acc = [0.0f32; 3];
                            let mut c = 0.0;
                            let mut t = b - r;
                            while t <= b + r {
                                if t >= 0 && t < m as i32 {
                                    let (x, y) = if horiz { (t, a) } else { (a, t) };
                                    let k = ((y as u32 * w + x as u32) * 3) as usize;
                                    acc[0] += src[k];
                                    acc[1] += src[k + 1];
                                    acc[2] += src[k + 2];
                                    c += 1.0;
                                }
                                t += 3;
                            }
                            let (x, y) = if horiz { (b, a) } else { (a, b) };
                            let k = ((y as u32 * w + x as u32) * 3) as usize;
                            for q in 0..3 {
                                img[k + q] = acc[q] / c;
                            }
                        }
                    }
                }
            }
            img
        };
        let salvar = |nome: &str, rgb: &[u8], ww: u32, hh: u32| {
            let f = std::fs::File::create(format!("{pasta}/{nome}.png")).unwrap();
            let mut e = png::Encoder::new(std::io::BufWriter::new(f), ww, hh);
            e.set_color(png::ColorType::Rgb);
            e.set_depth(png::BitDepth::Eight);
            e.write_header().unwrap().write_image_data(rgb).unwrap();
        };
        let mut f = crate::tela::Fonts::load();
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../server-data/base-rp/resources/[rp]/");
        let rd = |p: &str| std::fs::read_to_string(format!("{base}{p}")).unwrap();
        let novo = || {
            let mut s = Scripts::default();
            s.start(vec![
                Loaded {
                    extra: Default::default(),
                    name: "rp-base".into(),
                    scripts: vec![
                        ("config.lua".into(), rd("rp-base/config.lua")),
                        ("shared/regras.lua".into(), rd("rp-base/shared/regras.lua")),
                        ("client/main.lua".into(), rd("rp-base/client/main.lua")),
                    ],
                },
                Loaded {
                    extra: Default::default(),
                    name: "rp-personagens".into(),
                    // a câmera do 6M "na tela": o fundo da esquerda escurece e o jogo aparece na direita
                    scripts: vec![("previa.lua".into(), "function SixmCameraOnScreen() return true end".into()), ("client.lua".into(), rd("rp-personagens/client.lua"))],
                },
            ]);
            s.poll();
            s
        };
        let grava = |s: &mut Scripts, nome: &str, f: &mut crate::tela::Fonts, refimg: &str| {
            let mut cv = Canvas::new(w, h);
            s.screens.cursor = None;
            s.screens.draw(&mut cv, f);
            let mut rgb = vec![0u8; (w * h * 3) as usize];
            for i in 0..(w * h) as usize {
                let a = f32::from(cv.px[i * 4 + 3]) / 255.0;
                for q in 0..3 {
                    rgb[i * 3 + q] = (f32::from(cv.px[i * 4 + q]) + cena[i * 3 + q] * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
                }
            }
            salvar(nome, &rgb, w, h);
            // lado a lado: referência | nossa (metade do tamanho cada)
            let (rw, rh, rpx) = ler_png(refimg);
            let (lw, lh) = (w, h / 2);
            let mut lado = vec![12u8; (lw * lh * 3) as usize];
            for y in 0..lh {
                for x in 0..lw / 2 {
                    let (sx, sy) = (x * rw / (lw / 2), y * rh / lh);
                    let k = ((sy * rw + sx) * 4) as usize;
                    let o = ((y * lw + x) * 3) as usize;
                    lado[o..o + 3].copy_from_slice(&rpx[k..k + 3]);
                    let k2 = (((y * 2) * w + x * 2) * 3) as usize;
                    let o2 = ((y * lw + lw / 2 + x) * 3) as usize;
                    lado[o2..o2 + 3].copy_from_slice(&rgb[k2..k2 + 3]);
                }
            }
            salvar(&format!("{nome}-lado-a-lado"), &lado, lw, lh);
        };
        std::fs::create_dir_all(&pasta).unwrap();
        // telas de personagem
        let lista = r#"[{"lista":[{"id":15023,"nome":"Oliveira","sobrenome":"Lua","idade":24,"sexo":"M","dinheiro":2500,"grupos":[]},{"id":15024,"nome":"Lucia","sobrenome":"Reflexo","idade":27,"sexo":"F","dinheiro":980,"grupos":[]}],"max":3,"camera":{"ligada":true,"centro":{"x":-59.35,"y":-1873.96,"z":5.0}}}]"#;
        let mut s = novo();
        s.server_event("rp:personagens", lista);
        s.poll();
        grava(&mut s, "selecao-abertura", &mut f, "selecao.png");
        s.screens.remove("rp-personagens", "rp_personagens_veu");
        grava(&mut s, "selecao", &mut f, "selecao.png");
        let mut s = novo();
        s.server_event("rp:personagens", r#"[{"lista":[],"max":3,"camera":{"ligada":true,"centro":{"x":-59.35,"y":-1873.96,"z":5.0}}}]"#);
        s.poll();
        s.screens.remove("rp-personagens", "rp_personagens_veu");
        for c in "Oliveira".chars() {
            s.input(&Key::Char(c), false, 1920.0, &mut f);
        }
        s.input(&Key::Tab, false, 1920.0, &mut f);
        for c in "Lua".chars() {
            s.input(&Key::Char(c), false, 1920.0, &mut f);
        }
        s.poll();
        grava(&mut s, "criacao", &mut f, "criacao.png");
        // HUD a pé e no carro (direção Sul: heading do jogo 270 = horário 180 a partir do norte)
        let mut s = novo();
        s.world.borrow_mut().heading = 270.0;
        s.server_event("rp:entrou", r#"[{"id":1}]"#);
        s.local_event("6m:voz", r#"[{"alcance":2,"nome":"Normal","metros":8,"falando":false,"ligada":true,"mudo":false}]"#);
        let hud = r#"[{"vida":175,"vidaMax":200,"colete":64,"fome":72,"sede":45,"carteira":2500,"banco":14600,"hora":"21:03","id":1,"personagem":1}]"#;
        crate::painel::TESTE.with(|t| *t.borrow_mut() = Some(crate::painel::Painel { oxigenio: Some(0.8), ..Default::default() }));
        s.server_event("rp:hud", hud);
        s.poll();
        grava(&mut s, "hud-a-pe", &mut f, "hud-no-jogo.png");
        // entra no carro: o velocímetro sobe e aparece (300 ms); no meio da animação e parado
        s.screens.tempo_ms = 1000;
        crate::painel::TESTE.with(|t| *t.borrow_mut() = Some(crate::painel::Painel { carro: true, kmh: 61.0, motor: true, porta: false, oxigenio: Some(1.0), submerso: false }));
        s.server_event("rp:hud", hud);
        s.poll();
        s.screens.tempo_ms = 1060;
        grava(&mut s, "hud-carro-entrando", &mut f, "hud-no-jogo.png");
        s.screens.tempo_ms = 1400;
        grava(&mut s, "hud-carro", &mut f, "hud-no-jogo.png");
        crate::painel::TESTE.with(|t| *t.borrow_mut() = None);
        // v158b: listas que rolam: a grade OTHER (60 peds de mentira, sem foto) e a loja de roupas, roladas com a roda
        let mut s = Scripts::default();
        let espia = "function SixmCameraOnScreen() return true end
            function SixmStage() return true end
            function SixmStagePed() return true end
            function SixmStagePedStatus() return 'ready' end
            function SixmSetPlayerModel() return true end
            function SixmGetPlayerModel() return nil end
            function SixmPedPhotoAvailable() return true end
            function SixmPedCatalog() local t = {} for i = 1, 60 do t[i] = { id = ('a_m_y_ped_%02d'):format(i), label = ('City Person %d'):format(i),
                sexo = i % 2 == 0 and 'F' or 'M', hash = '0x1', foto = false } end return t end";
        s.start(vec![Loaded { extra: Default::default(), name: "rp-personagens".into(), scripts: vec![("espia.lua".into(), espia.into()), ("client.lua".into(), rd("rp-personagens/client.lua"))] }]);
        s.poll();
        s.server_event("rp:personagens", r#"[{"lista":[],"max":3,"palco":{"personagem":{"x":100.0,"y":200.0,"z":30.0,"heading":0.0}}}]"#);
        s.poll();
        s.screens.remove("rp-personagens", "rp_personagens_veu");
        s.runtimes[0].nui("rpp_outro", &json!({})).unwrap();
        s.poll();
        s.screens.cursor = Some((400.0, 500.0));
        s.input(&Key::Wheel(-3), false, 1920.0, &mut f);
        s.poll();
        s.screens.damage(w, h, &mut f);
        grava(&mut s, "grade-npc-rolando", &mut f, "criacao.png");
        crate::protagonista::anotar_real(crate::protagonista::JASON);
        let mut s = Scripts::default();
        s.start(vec![Loaded {
            extra: Default::default(),
            name: "rp-roupas".into(),
            scripts: vec![
                ("config.lua".into(), rd("rp-roupas/config.lua")),
                ("catalogo.lua".into(), rd("rp-roupas/catalogo.lua")),
                ("shared.lua".into(), rd("rp-roupas/shared.lua")),
                ("client.lua".into(), rd("rp-roupas/client.lua")),
            ],
        }]);
        s.poll();
        s.server_event("rp:roupas", r#"[{"sexo":"M","usando":{},"salvas":[{"nome":"Beach","pecas":3}],"carteira":500,"abrir":true}]"#);
        s.poll();
        s.screens.cursor = Some((900.0, 600.0));
        s.input(&Key::Wheel(-4), false, 1920.0, &mut f);
        s.poll();
        s.screens.damage(w, h, &mut f);
        grava(&mut s, "loja-rolando", &mut f, "criacao.png");
        crate::protagonista::anotar_real(0);
    }

    #[test]
    fn paths_are_checked() {
        assert!(safe_path("client.lua") && safe_path("html/a b.lua"));
        for bad in ["", "../x.lua", "a/../../x", "/etc/passwd", "C:/x", "a\\b", "a//b", "./a"] {
            assert!(!safe_path(bad), "{bad}");
        }
    }

    #[test]
    fn index_and_http_parse() {
        let idx = r#"{"revision":3,"resources":[{"name":"base","sharedScripts":["config.lua"],"clientScripts":["client.lua","x.js"],
            "files":[{"path":"config.lua","size":3,"sha256":"AB"},{"path":"client.lua","size":5,"sha256":"cd"},{"path":"x.js","size":1,"sha256":"ef"}]}]}"#;
        let r = parse_index(idx).unwrap();
        assert_eq!(r[0].files[0].sha256, "ab");
        let w: Vec<_> = wanted(&r[0]).iter().map(|f| f.path.clone()).collect();
        assert_eq!(w, ["config.lua", "client.lua"], "shared antes, só .lua");
        assert!(parse_index(r#"{"resources":[{"name":"../x"}]}"#).is_err());
        assert!(parse_index(r#"{"resources":[{"name":"a","files":[{"path":"../../x"}]}]}"#).is_err());
        assert_eq!(parse_http(b"HTTP/1.0 200 OK\r\nA: b\r\n\r\nbody").unwrap(), b"body");
        assert!(parse_http(b"HTTP/1.0 404 Not Found\r\n\r\n{}").unwrap_err().contains("404"));
        assert_eq!(url_path("base/a b.lua"), "base/a%20b.lua");
    }

    #[test]
    fn sync_downloads_checks_sha_and_uses_cache() {
        let dir = std::env::temp_dir().join(format!("sixm-scripts-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let src = b"print('oi')";
        let index = json!({"resources":[{"name":"r","clientScripts":["c.lua"],"files":[{"path":"c.lua","size":src.len(),"sha256":sha256_hex(src)}]}]}).to_string();
        let mut calls = Vec::new();
        let mut get = |p: &str, _: u64| -> Result<Vec<u8>, String> {
            calls.push(p.to_string());
            Ok(if p == "/resources.json" { index.clone().into_bytes() } else { src.to_vec() })
        };
        let (l, notes) = sync(&mut get, &dir).unwrap();
        assert_eq!(l, vec![Loaded { extra: Default::default(), name: "r".into(), scripts: vec![("c.lua".into(), "print('oi')".into())] }]);
        assert_eq!(notes.len(), 1);
        let (_, notes) = sync(&mut get, &dir).unwrap();
        assert!(notes.is_empty(), "segunda vez vem do cache");
        assert_eq!(calls, ["/resources.json", "/files/r/c.lua", "/resources.json"]);
        // conteúdo trocado no caminho: pula SÓ esse recurso (tenta 2 vezes), os outros carregam
        let index2 = json!({"resources":[
            {"name":"r","clientScripts":["c.lua"],"files":[{"path":"c.lua","size":src.len(),"sha256":sha256_hex(src)}]},
            {"name":"ok","clientScripts":["d.lua"],"files":[{"path":"d.lua","size":1,"sha256":sha256_hex(b"y")}]}]}).to_string();
        let mut pedidos = Vec::new();
        let mut bad = |p: &str, _: u64| -> Result<Vec<u8>, String> {
            pedidos.push(p.to_string());
            Ok(if p == "/resources.json" { index2.clone().into_bytes() } else if p == "/files/ok/d.lua" { b"y".to_vec() } else { b"x".to_vec() })
        };
        let _ = std::fs::remove_dir_all(&dir);
        let (l, notes) = sync(&mut bad, &dir).unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].name, "ok");
        assert!(notes.iter().any(|n| n.starts_with("RECURSO PULADO r:") && n.contains("SHA-256")), "{notes:?}");
        assert_eq!(pedidos.iter().filter(|p| *p == "/files/r/c.lua").count(), 2);
        // erro de rede continua derrubando tudo (o chamador tenta de novo)
        let mut rede = |p: &str, _: u64| -> Result<Vec<u8>, String> { if p == "/resources.json" { Ok(index.clone().into_bytes()) } else { Err("timeout".into()) } };
        let _ = std::fs::remove_dir_all(&dir);
        assert!(sync(&mut rede, &dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lua_json_round_trip() {
        let rt = Runtime::new("t", Default::default(), Default::default()).unwrap();
        assert_eq!(rt.eval("return {1, 2, 'x'}").unwrap(), json!([1, 2, "x"]));
        assert_eq!(rt.eval("return {tipo='coluna', {tipo='texto'}}").unwrap(), json!({"tipo": "coluna", "1": {"tipo": "texto"}}));
        assert_eq!(rt.eval("return json.encode({a=1})").unwrap(), json!("{\"a\":1}"));
        assert_eq!(rt.eval("return json.decode('[1,{\"b\":true}]')[2].b").unwrap(), json!(true));
        assert_eq!(rt.eval("return #(vector3(3,4,0) - vector3(0,0,0))").unwrap(), json!(5.0));
    }

    #[test]
    fn sandbox_has_no_io_os_require_or_binary_load() {
        let rt = Runtime::new("t", Default::default(), Default::default()).unwrap();
        assert_eq!(rt.eval("return type(io), type(os), type(require), type(dofile), type(debug)").unwrap(), json!("nil"));
        assert_eq!(rt.eval("return (load('\\27Lua'))").unwrap(), Value::Null);
        assert_eq!(rt.eval("return load('return 7')()").unwrap(), json!(7));
    }

    #[test]
    fn endless_loop_is_stopped() {
        let rt = Runtime::new("t", Default::default(), Default::default()).unwrap();
        let t = Instant::now();
        let e = rt.exec("x.lua", "local i = 0 while true do i = i + 1 end").unwrap_err().to_string();
        assert!(e.contains("script parado"), "{e}");
        assert!(t.elapsed() < CALL_LIMIT + Duration::from_secs(2));
        // dentro de uma thread também
        let mut s = one("CreateThread(function() Wait(0) while true do end end)");
        let t = Instant::now();
        std::thread::sleep(Duration::from_millis(5));
        let out = s.poll();
        assert!(out.logs.iter().any(|l| l.contains("script parado")), "{:?}", out.logs);
        assert!(t.elapsed() < CALL_LIMIT + Duration::from_secs(2));
        // e o recurso continua vivo
        assert!(s.run_command("nada") == false);
    }

    #[test]
    fn events_threads_and_server_events() {
        let mut s = one(
            r#"
            RegisterNetEvent('srv:oi', function(a, b) TriggerServerEvent('cli:resposta', a + b, nil, 'x') end)
            AddEventHandler('so:local', function() TriggerServerEvent('nao:deveria') end)
            CreateThread(function() Wait(30) TriggerServerEvent('depois') end)
            AddEventHandler('onClientResourceStart', function(n) print('start ' .. n) end)
        "#,
        );
        let out = s.poll();
        assert!(out.logs.iter().any(|l| l == "[teste] start teste"), "{:?}", out.logs);
        s.server_event("srv:oi", "[2, 3]");
        s.server_event("so:local", "[]"); // sem RegisterNetEvent: o servidor não chega
        let out = s.poll();
        assert_eq!(out.server_events, vec![("cli:resposta".into(), "[5,null,\"x\"]".into())]);
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(s.poll().server_events, vec![("depois".into(), "[]".into())]);
    }

    #[test]
    fn local_events_cross_resources_and_chat() {
        let mut s = Scripts::default();
        s.start(vec![
            Loaded { extra: Default::default(), name: "a".into(), scripts: vec![("c.lua".into(), "RegisterCommand('oi', function(src, args) TriggerEvent('b:ping', args[1]) end)".into())] },
            Loaded {
                extra: Default::default(),
                name: "b".into(),
                scripts: vec![(
                    "c.lua".into(),
                    "AddEventHandler('b:ping', function(x) TriggerEvent('chat:addMessage', {args={'B', 'pong ' .. x}}) ShowNotification('ok') end)".into(),
                )],
            },
        ]);
        s.poll();
        assert!(s.run_command("/oi 42"));
        assert!(!s.run_command("/naoexiste"));
        let out = s.poll();
        let mut chat = out.chat.clone();
        chat.sort();
        assert_eq!(chat, vec!["6M: ok".to_string(), "B: pong 42".to_string()]);
    }

    #[test]
    fn keymaps_and_exec_fallback_to_server() {
        let mut s = one("RegisterCommand('menu', function() print('abriu') end) RegisterKeyMapping('menu', 'x', 'keyboard', 'F2') RegisterKeyMapping('car', 'x', 'keyboard', 'k') RegisterKeyMapping('y', 'x', 'keyboard', 'nada')");
        let out = s.poll();
        assert!(out.logs.iter().any(|l| l.contains("'nada' desconhecida")));
        assert_eq!(s.watched_keys(), vec![0x71, 0x4B]);
        s.key_down(0x71);
        s.key_down(0x4B);
        let out = s.poll();
        assert!(out.logs.contains(&"[teste] abriu".to_string()));
        assert_eq!(out.server_commands, vec!["/car".to_string()]);
        assert_eq!(vk_of("f12"), Some(0x7B));
        assert_eq!(vk_of("NUMPAD5"), Some(0x65));
        assert_eq!(vk_of("e"), Some(0x45));
    }

    #[test]
    fn ui_round_trip_from_lua_to_callback() {
        let mut f = crate::tela::Fonts::load();
        let mut s = one(
            r#"
            RegisterCommand('menu', function()
                SetUi('m', { tipo='coluna', largura=300, padding=10, esc='fechar',
                    { tipo='entrada', id='nome', valor='Ian' },
                    { tipo='botao', texto='OK', acao='ok', dados={ preco=10 } } })
                SetNuiFocus(true, true)
            end)
            RegisterNuiCallback('ok', function(d) TriggerServerEvent('comprou', d.valores.nome, d.dados.preco, IsNuiFocused()) end)
            RegisterNuiCallback('fechar', function() RemoveUi('m') SetNuiFocus(false, false) end)
            SetUi('ruim', { tipo='janela' })
        "#,
        );
        let out = s.poll();
        assert!(out.logs.iter().any(|l| l.contains("SetUi('ruim')") && l.contains("janela")), "{:?}", out.logs);
        s.run_command("menu");
        assert!(s.screens.focused());
        let p = s.screens.screen_mut("teste", "m").unwrap().placed(1920.0, &mut f).to_vec();
        let b = p.iter().find(|q| q.kind == nui::Kind::Button).unwrap().rect;
        s.ui_click(b.x + 1.0, b.y + 1.0, 1920.0, &mut f);
        assert_eq!(s.poll().server_events, vec![("comprou".into(), "[\"Ian\",10,true]".into())]);
        s.ui_key(nui::UiKey::Escape);
        assert!(s.screens.is_empty() && !s.screens.focused());
        s.stop_all();
        assert!(!s.run_command("menu"), "parado, sem comandos");
    }

    #[test]
    fn window_input_routing() {
        use crate::tela::Key;
        let mut f = crate::tela::Fonts::load();
        let mut s = one(
            r#"
            RegisterCommand('m', function()
                SetUi('m', { tipo='coluna', largura=300, esc='x', { tipo='entrada', id='t', acao='ok' } })
                SetNuiFocus(true, true)
            end)
            RegisterKeyMapping('m', 'x', 'keyboard', 'F2')
            RegisterNuiCallback('ok', function(d) TriggerServerEvent('ok', d.valores.t) end)
            RegisterNuiCallback('x', function() SetNuiFocus(false, false) end)
        "#,
        );
        s.poll();
        assert!(!s.input(&Key::Char('a'), false, 1920.0, &mut f), "sem foco: letra é do chat/jogo");
        assert!(!s.input(&Key::Vk(0x71), true, 1920.0, &mut f), "chat aberto: tudo do chat");
        assert!(s.input(&Key::Vk(0x71), false, 1920.0, &mut f));
        assert!(s.screens.focused());
        for c in "oi".chars() {
            assert!(s.input(&Key::Char(c), false, 1920.0, &mut f));
        }
        s.input(&Key::Enter, false, 1920.0, &mut f);
        assert_eq!(s.poll().server_events, vec![("ok".into(), "[\"oi\"]".into())]);
        s.input(&Key::Escape, false, 1920.0, &mut f);
        assert!(!s.screens.focused());
        assert!(!s.input(&Key::Char('a'), false, 1920.0, &mut f));
    }

    #[test]
    fn camera_pedidos_do_lua_chegam_na_ordem_e_param_ao_parar() {
        use crate::camera::{Descida, Orbita, Pedido};
        let mut s = Scripts::default();
        s.start(vec![Loaded {
            extra: Default::default(),
            name: "rp".into(),
            scripts: vec![(
                "c.lua".into(),
                r#"
                disp = SixmCameraAvailable()
                SixmCameraCinematic(1, 2, 3, { raio = 100, giro = 2 })
                SixmCameraCinematic(vector3(4, 5, 6))
                SixmCameraSwitchDown(7, 8, 9, { alturas = { 500, 50 }, suave = 600 })
                SixmCameraSwitchDown()
                SixmCameraSwitchDown('a')
                SixmCameraStop(300)
                "#
                .into(),
            )],
        }]);
        let out = s.poll();
        assert_eq!(s.runtimes[0].eval("return disp").unwrap(), json!(false), "sem camera.rs iniciado");
        assert_eq!(
            out.camera,
            vec![
                Pedido::Cinematica(Orbita { centro: [1.0, 2.0, 3.0], raio: 100.0, giro: 2.0, ..Orbita::default() }),
                Pedido::Cinematica(Orbita { centro: [4.0, 5.0, 6.0], ..Orbita::default() }),
                Pedido::Descida(Descida { alvo: Some([7.0, 8.0, 9.0]), alturas: vec![500.0, 50.0], suave_ms: 600, ..Descida::default() }),
                Pedido::Descida(Descida::default()),
                Pedido::Parar { suave_ms: 300 },
            ]
        );
        assert!(out.logs.iter().any(|l| l.contains("[rp]") && l.contains("SixmCameraSwitchDown")), "{:?}", out.logs);
        // recurso parado / desconectou: a câmera é sempre solta
        s.stop_all();
        assert_eq!(s.poll().camera, vec![Pedido::Parar { suave_ms: 0 }]);
        s.stop_all();
        assert!(s.poll().camera.is_empty(), "sem recursos rodando: nada a soltar");
    }

    #[test]
    fn armas_lua() {
        let mut s = Scripts::default();
        s.start(vec![Loaded { extra: Default::default(), name: "rp".into(), scripts: vec![("c.lua".into(), "cat = SixmWeaponCatalog()".into())] }]);
        let app = &s.runtimes[0];
        assert_eq!(app.eval("return #cat").unwrap(), json!(130));
        assert_eq!(app.eval("for _, a in ipairs(cat) do if a.id == 'klose_k17' then return a.hash end end").unwrap(), json!(0x5875_B5DCu32));
        assert_eq!(app.eval("return cat[1].categoria .. '|' .. cat[1].nome").unwrap(), json!("Pistols|Duke 1922"));
        // fora do Windows não há jogo: tudo responde false, sem erro, e os nomes do FiveM existem
        for f in [
            "SixmGiveWeapon('klose_k17', 60)",
            "SixmGiveWeapon('nada de nome;')",
            "SixmRemoveAllWeapons()",
            "SixmSetWeaponAmmo('Klose K17', 10)",
            "GiveWeaponToPed(0, 0x5875B5DC, 30, false, true)",
            "GiveWeaponToPed(0, -1, 30)",
            "GiveWeaponToPed(0, 1.5, 30)",
            "RemoveAllPedWeapons(0)",
            "SetPedAmmo(0, 'klose_k17', 5)",
        ] {
            assert_eq!(app.eval(&format!("return {f}")).unwrap(), json!(false), "{f}");
        }
        assert_eq!(app.eval("return type(SixmGetWeapons())").unwrap(), json!("table"));
    }

    #[test]
    fn plataforma_exports_bags_convars_kvp_nui_loadscreen() {
        let mut s = Scripts::default();
        let dir = std::env::temp_dir().join(format!("multisix-kvp-{}", std::process::id()));
        s.shared.borrow_mut().kvp_dir = Some(dir.clone());
        s.start(vec![
            Loaded { extra: Default::default(), name: "banco".into(), scripts: vec![("c.lua".into(), "exports('Soma', function(a, b) return a + b, 'ok' end)".into())] },
            Loaded {
                extra: Default::default(),
                name: "app".into(),
                scripts: vec![(
                    "c.lua".into(),
                    r#"
                    local a, b = exports.banco:Soma(2, 3)
                    soma = a .. b
                    mudou = nil
                    AddStateBagChangeHandler('dinheiro', '', function(bag, key, value) mudou = bag .. '=' .. tostring(value) end)
                    SetResourceKvp('nome', 'Lu') SetResourceKvpInt('n', 7)
                    AddNuiMessageHandler(function(m) ultima = m.tipo end)
                    SendNUIMessage({ tipo = 'abrir' })
                    ShutdownLoadingScreenNui()
                    SetCharacterSelect(true)
                    "#
                    .into(),
                )],
            },
        ]);
        let app = &s.runtimes[1];
        assert_eq!(app.eval("return soma").unwrap(), json!("5ok"));
        assert_eq!(app.eval("return ultima").unwrap(), json!("abrir"));
        assert!(s.loadscreen_shutdown);
        assert_eq!(s.selecao.len(), 1);
        s.server_event("__lv:sb", r#"["player:3","dinheiro",50]"#);
        s.server_event("__lv:convars", r#"[{"mundo":"leonida"}]"#);
        let app = &s.runtimes[1];
        assert_eq!(app.eval("return mudou").unwrap(), json!("player:3=50"));
        assert_eq!(app.eval("return Player(3).state.dinheiro").unwrap(), json!(50));
        assert_eq!(app.eval("return GetConvar('mundo', 'x') .. GetConvar('nada', 'x')").unwrap(), json!("leonidax"));
        assert_eq!(app.eval("return GetResourceKvpString('nome') .. GetResourceKvpInt('n')").unwrap(), json!("Lu7"));
        assert_eq!(app.eval("local h = StartFindKvp('n') local k = FindKvp(h) EndFindKvp(h) return k").unwrap(), json!("n"));
        assert!(dir.join("app.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bases_fivem_no_cliente_funcoes_provide_arquivos_citizen() {
        let mut s = Scripts::default();
        s.start(vec![
            Loaded {
                name: "qbx_core".into(),
                scripts: vec![(
                    "client.lua".into(),
                    r#"
                    local Core = { Functions = {}, Shared = { Items = { agua = { label = 'Agua' } } } }
                    function Core.Functions.Soma(a, b) return a + b end
                    function Core.Functions.Callback(cb) cb('oi', 42) end
                    function Core.Functions.Quem() return GetInvokingResource() end
                    exports('GetCoreObject', function() return Core end)
                    exports('Pack', function(...) return table.pack(...) end)
                    "#
                    .into(),
                )],
                extra: Extra { provide: vec!["qb-core".into()], files: vec![("lib/Tunnel.lua".into(), "return { nome = 'tunnel' }".into())] },
            },
            Loaded {
                extra: Default::default(),
                name: "meu_job".into(),
                scripts: vec![(
                    "c.lua".into(),
                    r#"
                    local QB = exports['qb-core']:GetCoreObject()
                    soma = QB.Functions.Soma(2, 3)
                    QB.Functions.Callback(function(a, n) cb = a .. n end)
                    quem = QB.Functions.Quem()
                    item = QB.Shared.Items.agua.label
                    local p = exports['qb-core']:Pack('a', nil, 'c')
                    pack = p.n .. tostring(p[1]) .. tostring(p[2]) .. tostring(p[3])
                    tunnel = load(LoadResourceFile('qb-core', 'lib/Tunnel.lua'))().nome
                    estado = GetResourceState('qb-core')
                    lado = tostring(IsDuplicityVersion()) .. GetGameName()
                    mp = msgpack.unpack(msgpack.pack({ x = 1, y = 'b' })).y
                    hash = GetHashKey('adder')
                    hora = type(os.time())
                    local pr = promise.new()
                    CreateThread(function() aguardado = Citizen.Await(pr) end)
                    SetTimeout(0, function() pr:resolve('ok') end)
                    "#
                    .into(),
                )],
            },
        ]);
        for _ in 0..5 {
            for r in &s.runtimes {
                r.tick().unwrap();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let app = &s.runtimes[1];
        assert_eq!(app.eval("return soma").unwrap(), json!(5));
        assert_eq!(app.eval("return cb").unwrap(), json!("oi42"));
        assert_eq!(app.eval("return quem").unwrap(), json!("meu_job"));
        assert_eq!(app.eval("return item").unwrap(), json!("Agua"));
        assert_eq!(app.eval("return pack").unwrap(), json!("3anilc"));
        assert_eq!(app.eval("return tunnel").unwrap(), json!("tunnel"));
        assert_eq!(app.eval("return estado").unwrap(), json!("started"));
        assert_eq!(app.eval("return lado").unwrap(), json!("falsefivem"));
        assert_eq!(app.eval("return mp").unwrap(), json!("b"));
        assert_eq!(app.eval("return hash").unwrap(), json!(-1216765807));
        assert_eq!(app.eval("return hora").unwrap(), json!("number"));
        assert_eq!(app.eval("return aguardado").unwrap(), json!("ok"));
        assert_eq!(app.eval("return os.execute").unwrap(), Value::Null);
    }

    /// Roda os client_scripts de um servidor de verdade sem o jogo (erros de carga e do primeiro minuto).
    /// SIXM_SERVIDOR=127.0.0.1:30120 cargo test -p sixm-client base_real_no_cliente -- --ignored --nocapture
    #[test]
    #[ignore]
    fn base_real_no_cliente() {
        let Ok(alvo) = std::env::var("SIXM_SERVIDOR") else { return };
        let addr: SocketAddr = alvo.parse().unwrap();
        let cache = std::env::temp_dir().join("sixm-teste-cache");
        let _ = std::fs::remove_dir_all(&cache);
        let mut s = Scripts::default();
        s.start_download(addr, cache);
        let voltas: usize = std::env::var("SIXM_VOLTAS").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
        let ev = std::env::var("SIXM_EV").ok();
        for volta in 0..voltas {
            if volta == voltas / 2 {
                if let Some(e) = &ev {
                    if let Some((n, a)) = e.split_once('|') {
                        println!("EVENTO {n} {a}");
                        s.server_event(n, a);
                    }
                }
            }
            let out = s.poll();
            for l in out.logs {
                println!("LOG {l}");
            }
            for c in out.chat {
                println!("CHAT {c}");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        println!("RUNTIMES {}", s.runtimes.len());
        if let Ok(e) = std::env::var("SIXM_EVAL") {
            if let Some((r, code)) = e.split_once('|') {
                if let Some(rt) = s.runtimes.iter().find(|x| x.name == r) {
                    println!("EVAL {:?}", rt.eval(code));
                }
            }
            for _ in 0..30 {
                for l in s.poll().logs {
                    println!("LOG {l}");
                }
            }
            if let Ok(e2) = std::env::var("SIXM_EVAL2") {
                if let Some(rt) = s.runtimes.iter().find(|x| e.starts_with(&format!("{}|", x.name))) {
                    println!("EVAL2 {:?}", rt.eval(&e2));
                }
            }
        }
    }

    #[test]
    fn chaves_numericas_atravessam_eventos() {
        let lua = Lua::new();
        let t: LuaValue = lua.load("return table.pack('a', nil, 'c')").eval().unwrap();
        let j = lua_to_json_t(&t, 0, true);
        assert!(j.get("__lv_nk").is_some());
        assert!(lua_to_json(&t, 0).get("__lv_nk").is_none());
        let back = json_to_lua(&lua, &j).unwrap();
        lua.globals().set("t", back).unwrap();
        let r: String = lua.load("return t.n .. t[1] .. tostring(t[2]) .. t[3] .. tostring(t['1'])").eval().unwrap();
        assert_eq!(r, "3anilcnil");
        // do servidor: referência de função vira nil
        assert!(json_to_lua(&lua, &json!({"__cfx_functionReference": "x:1:2"})).unwrap().is_nil());
    }

    #[test]
    fn camada_fivem_no_cliente() {
        let mut s = Scripts::default();
        s.start(vec![Loaded {
            extra: Default::default(),
            name: "job".into(),
            scripts: vec![(
                "c.lua".into(),
                r#"
                Config = Config or {}
                Config.ok = true
                -- v176: funcoes que faltam no GTA VI nao derrubam o script
                falta_livery = GetVehicleLivery(1)
                falta_r, falta_g, falta_b = GetVehicleCustomPrimaryColour(1)
                falta_neon = IsVehicleNeonLightEnabled(1, 0)
                falta_anim = HasAnimSetLoaded('move_m@drunk')
                falta_ids = GetPlayerIdentifiers(0)
                SetVehicleLivery(1, 2)
                falta_ok = true
                veh = GetVehiclePedIsIn(PlayerPedId(), false)
                perto = GetClosestVehicle(0.0, 0.0, 0.0, 5.0)
                tecla = IsControlJustPressed(0, 38)
                BeginTextCommandThefeedPost('STRING')
                AddTextComponentSubstringPlayerName('Pago: $')
                AddTextComponentInteger(150)
                EndTextCommandThefeedPostTicker(false, true)
                AddTextEntry('ajuda', 'Aperte ~INPUT_CONTEXT~ para abrir')
                BeginTextCommandDisplayHelp('ajuda')
                EndTextCommandDisplayHelp(0, false, true, -1)
                b = AddBlipForCoord(10.0, 20.0, 30.0)
                SetBlipSprite(b, 50)
                SetBlipColour(b, 2)
                existe = DoesBlipExist(b)
                RemoveBlip(b)
                sumiu = not DoesBlipExist(b)
                DrawMarker(1, 0, 0, 0)
                DrawMarker(1, 0, 0, 0)
                faltando = type(NaoExisteNoFiveM)
                dist = GetDistanceBetweenCoords(0, 0, 0, 3, 4, 0, true)
                SetDrawOrigin(1.0, 2.0, 3.0) BeginTextCommandDisplayText('STRING') AddTextComponentSubstringPlayerName('3D') EndTextCommandDisplayText(0.0, 0.0) ClearDrawOrigin()
                na_tela = GetScreenCoordFromWorldCoord(1.0, 2.0, 3.0)
                "#
                .into(),
            )],
        }]);
        let mut out = s.poll(); // a primeira volta: o tick do recurso desenha o que foi pedido no quadro
        let ajuda = s.screens.names().iter().any(|(_, n)| n == "__fivem_help");
        let o2 = s.poll(); // quadro seguinte sem pedir a ajuda de novo: ela some (como no FiveM)
        let sumiu_ajuda = !s.screens.names().iter().any(|(_, n)| n == "__fivem_help");
        out.chat.extend(o2.chat);
        out.logs.extend(o2.logs);
        let app = &s.runtimes[0];
        assert_eq!(app.eval("return Config.ok").unwrap(), json!(true), "Config = Config or {{}} continua funcionando");
        assert_eq!(app.eval("return falta_ok").unwrap(), json!(true), "funcao que falta no GTA VI nao derruba o script");
        assert_eq!(app.eval("return {falta_livery, falta_r, falta_b, falta_neon, falta_anim, #falta_ids}").unwrap(), json!([0, 0, 0, false, true, 0]));
        assert_eq!(app.eval("return veh").unwrap(), json!(0));
        assert_eq!(app.eval("return perto").unwrap(), json!(0));
        assert_eq!(app.eval("return tecla").unwrap(), json!(false));
        assert_eq!(app.eval("return existe and sumiu").unwrap(), json!(true));
        assert_eq!(app.eval("return faltando").unwrap(), json!("nil"));
        assert_eq!(app.eval("return dist").unwrap(), json!(5.0));
        assert_eq!(app.eval("return na_tela").unwrap(), json!(false), "sem o jogo: fora da tela");
        assert!(out.chat.iter().any(|n| n == "6M: Pago: $150"), "{:?}", out.chat);
        let marcador: Vec<_> = out.logs.iter().filter(|l| l.contains("DrawMarker")).collect();
        assert_eq!(marcador.len(), 1, "avisa uma vez só: {:?}", out.logs);
        assert!(out.logs.iter().any(|l| l.contains("SetBlipSprite")), "{:?}", out.logs);
        assert!(ajuda && sumiu_ajuda, "ajuda aparece no quadro em que foi pedida e some depois");
    }

    #[test]
    fn evento_grande_em_pedacos() {
        let mut s = Scripts::default();
        s.start(vec![Loaded {
            extra: Default::default(),
            name: "r".into(),
            scripts: vec![("c.lua".into(), "RegisterNetEvent('big:down', function(t) tamanho = #t.texto end) function manda() TriggerServerEvent('big:up', { texto = string.rep('z', 20000) }) end".into())],
        }]);
        let args = serde_json::json!([{ "texto": "y".repeat(20000) }]).to_string();
        let parts = utf8_chunks(&args, 1200);
        let n = parts.len();
        for (i, p) in parts.iter().enumerate().rev() {
            s.server_event("__sixm:big", &serde_json::json!([9, i, n, "big:down", p]).to_string());
        }
        assert_eq!(s.runtimes[0].eval("return tamanho").unwrap(), json!(20000));
        s.runtimes[0].eval("manda()").unwrap();
        let out = s.poll();
        let pedacos: Vec<_> = out.server_events.iter().filter(|(n, _)| n == "__sixm:big").collect();
        assert_eq!(pedacos.len(), 17);
        assert!(pedacos.iter().all(|(_, a)| a.len() <= 1800), "cada pedaço cabe num pacote de 2048 bytes");
        let mut whole = String::new();
        for (_, a) in &pedacos {
            let v: Value = serde_json::from_str(a).unwrap();
            assert_eq!(v[3], "big:up");
            whole.push_str(v[4].as_str().unwrap());
        }
        let v: Value = serde_json::from_str(&whole).unwrap();
        assert_eq!(v[0]["texto"].as_str().unwrap().len(), 20000);
    }

    #[test]
    fn nativas_so_da_tabela() {
        let mut s = Scripts::default();
        let calls = Rc::new(RefCell::new(Vec::<(u32, Vec<u64>)>::new()));
        let c2 = calls.clone();
        s.set_natives(1, Rc::new(move |rva, a: &[u64]| {
            c2.borrow_mut().push((rva, a.to_vec()));
            Ok([0x0000_0001_0000_0002, 0, 0, 0])
        }));
        s.start(vec![Loaded { extra: Default::default(), name: "n".into(), scripts: vec![("c.lua".into(), String::new())] }]);
        let rt = &s.runtimes[0];
        // PLAYER_PED_ID (nível 1): vai para o RVA da tabela
        let e = rt.eval("local e = Citizen.InvokeNative(0x6471F11FF69D8A77, Citizen.ResultAsEntity()) return e.__cells[1]").unwrap();
        assert_eq!(e, json!(0x0000_0001_0000_0002u64 as i64));
        assert_eq!(calls.borrow()[0].0, 0x0450_4480);
        // vetor vira 2 células, bool vira 0/1
        rt.eval("Citizen.InvokeNative(0x8A3BB2FCB3507760, 5, vector3(1.0, 2.0, 3.0), true)").unwrap();
        let a = calls.borrow()[1].1.clone();
        assert_eq!(a.len(), 4);
        assert_eq!(a[1] & 0xFFFF_FFFF, 1.0f32.to_bits() as u64);
        assert_eq!(a[1] >> 32, 2.0f32.to_bits() as u64);
        assert_eq!(a[3], 1);
        // desconhecida, bloqueada e nível 2
        let err = |src: &str| rt.eval(src).unwrap_err().to_string();
        assert!(err("Citizen.InvokeNative(0x1234)").contains("desconhecida"));
        assert!(err("Citizen.InvokeNative(0x0565F19B487129C6)").contains("bloqueada"));
        assert!(err("Citizen.InvokeNative(0x6DEF2C9A2589560C)").contains("scripts_natives = 2"));
        assert_eq!(calls.borrow().len(), 2);
    }

    #[test]
    fn pagina_html_mensagens_foco_e_callback() {
        let mut s = Scripts::default();
        s.start(vec![Loaded {
            extra: Default::default(),
            name: "loja".into(),
            scripts: vec![(
                "c.lua".into(),
                r#"
                RegisterNUICallback('comprar', function(data, cb) cb({ ok = true, item = data.item }) end)
                RegisterCommand('abrir', function() SetNuiFocus(true, true) SendNUIMessage({ tipo = 'abrir' }) end)
                "#
                .into(),
            )],
        }]);
        s.set_pages(vec![Page { resource: "loja".into(), folder: PathBuf::from("c:/cache/loja"), page: "html/index.html".into() }]);
        assert_eq!(s.html_out.remove(0)["op"], "create");
        assert!(s.run_command("/abrir"));
        let ops: Vec<String> = s.html_out.iter().map(|v| v["op"].as_str().unwrap().to_string()).collect();
        assert_eq!(ops, vec!["focus", "send"]);
        assert_eq!(s.html_out[1]["json"], r#"{"tipo":"abrir"}"#);
        assert_eq!(s.html_focus, Some(("loja".into(), true)));
        s.html_out.clear();
        s.html_callback("loja", "comprar", r#"{"item":"pao"}"#, 7);
        assert_eq!(s.html_out[0]["op"], "reply");
        assert_eq!(s.html_out[0]["id"], 7);
        let data: Value = serde_json::from_str(s.html_out[0]["data"].as_str().unwrap()).unwrap();
        assert_eq!(data, json!({"ok": true, "item": "pao"}));
        s.html_out.clear();
        s.html_callback("loja", "naoexiste", "{}", 8);
        assert_eq!(s.html_out[0]["ok"], false);
    }

    #[test]
    fn v190_scripts_antes_das_paginas_guardam_mensagens_e_foco() {
        let mut s = Scripts::default();
        let (tx, rx) = channel();
        s.download = Some(rx);
        s.download_desde = Some((Instant::now(), Instant::now()));
        tx.send(Baixado::Scripts(
            vec![Loaded {
                extra: Default::default(),
                name: "hud".into(),
                scripts: vec![("c.lua".into(), "SendNUIMessage({ a = 1 }) SetNuiFocus(true, false)".into())],
            }],
            vec![],
        ))
        .unwrap();
        s.poll();
        assert!(s.rodando(), "scripts rodam antes das paginas");
        assert!(s.download.is_some(), "continua esperando as paginas");
        assert!(s.html_out.iter().all(|v| v["op"] != "send"), "sem pagina ainda: nada vai para o nui");
        tx.send(Baixado::Paginas(vec![Page { resource: "hud".into(), folder: PathBuf::from("c:/cache/hud"), page: "index.html".into() }], vec![])).unwrap();
        s.poll();
        assert!(s.download.is_none());
        let ops: Vec<String> = s.html_out.iter().map(|v| v["op"].as_str().unwrap().to_string()).collect();
        assert_eq!(ops, vec!["create", "send", "focus"]);
        assert_eq!(s.html_out[1]["json"], r#"{"a":1}"#);
        assert_eq!(s.html_focus, Some(("hud".into(), false)));
    }

#[cfg(test)]
mod testes_rostos_do_servidor {
    use super::*;
    #[test]
    fn baixa_so_as_fotos_que_faltam() {
        let png: Vec<u8> = b"\x89PNG fake".to_vec();
        let sha = sha256_hex(&png);
        let idx = format!(r#"{{"resources":[{{"name":"rp-personagens","shared":[],"client":["client.lua"],"files":[
            {{"path":"client.lua","size":1,"sha256":"00"}},
            {{"path":"rostos/a_m_m_novo_00.png","size":{n},"sha256":"{sha}"}},
            {{"path":"rostos/a_m_m_ja_tem_00.png","size":{n},"sha256":"{sha}"}}]}}]}}"#, n = png.len());
        let d = std::env::temp_dir().join(format!("sixm-rostos-srv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a_m_m_ja_tem_00.png"), b"minha").unwrap();
        let mut pedidos = Vec::new();
        let mut get = |p: &str, _m: u64| -> Result<Vec<u8>, String> {
            pedidos.push(p.to_string());
            if p == "/resources.json" { Ok(idx.clone().into_bytes()) } else { Ok(png.clone()) }
        };
        let mut notes = Vec::new();
        assert_eq!(sync_rostos(&mut get, &d, &mut notes), 1);
        assert_eq!(pedidos, ["/resources.json", "/files/rp-personagens/rostos/a_m_m_novo_00.png"]);
        assert_eq!(std::fs::read(d.join("a_m_m_ja_tem_00.png")).unwrap(), b"minha", "a do jogador fica");
        assert!(d.join("a_m_m_novo_00.png").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}

}
