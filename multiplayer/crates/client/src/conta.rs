//! Conta e personagem no servidor `lv` (o `online/` deste repositório), sem nada de jogo:
//! - a licença vem do arquivo que o launcher 6M cria (`%APPDATA%\LeonidaVIOnline\license.key`);
//! - a senha do servidor vem do `sixm-play` (arquivo de uma vez só, apagado depois de lido);
//! - o personagem escolhido no launcher vem no `sixm.ini` (`personagem = Nome`).
//! Depois do Welcome: `List`; se o personagem existe, `Load`; se não, `Create` e então `Load`.
//! Formato das mensagens: `handleAccount` em `online/server/server.cpp`.

use crate::lv::{account_op, is_valid_license, Credentials};
use std::path::Path;

/// Arquivo de licença do launcher (o mesmo de `src/ui.cpp`: FOLDERID_RoamingAppData = %APPDATA%).
pub fn license_path(appdata: &Path) -> std::path::PathBuf {
    appdata.join("LeonidaVIOnline").join("license.key")
}

/// Lê a licença; vazio se não existir ou se não estiver no formato certo.
pub fn read_license(file: &Path) -> String {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let first = text.lines().next().unwrap_or("").trim();
    if is_valid_license(first) { first.to_string() } else { String::new() }
}

/// Senha de uma vez só, escrita pelo `sixm-play` em `mods\sixm-senha.txt`: lida e apagada.
pub fn take_password(file: &Path) -> String {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    if !text.is_empty() {
        let _ = std::fs::remove_file(file);
    }
    text.lines().next().unwrap_or("").chars().take(255).collect()
}

pub fn credentials(appdata: Option<&Path>, password_file: &Path) -> Credentials {
    Credentials { license: appdata.map(|a| read_license(&license_path(a))).unwrap_or_default(), password: take_password(password_file) }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Estado {
    Parado,
    Listando,
    Criando,
    Carregando(u32),
    Pronto(u32),
    Falhou(String),
}

/// Decide os pedidos de conta. Não faz rede: devolve o que mandar e o que escrever no log.
#[derive(Debug)]
pub struct Conta {
    pub personagem: Option<String>,
    pub estado: Estado,
}

pub type Pedido = (u8, String);

impl Conta {
    pub fn new(personagem: Option<String>) -> Self {
        Conta { personagem: personagem.filter(|p| !p.trim().is_empty()), estado: Estado::Parado }
    }

    /// Chamado logo depois de conectar (de novo a cada reconexão).
    pub fn conectou(&mut self, tem_licenca: bool) -> Option<Pedido> {
        if !tem_licenca || self.personagem.is_none() {
            self.estado = Estado::Parado;
            return None;
        }
        self.estado = Estado::Listando;
        Some((account_op::LIST, "{}".into()))
    }

    /// Resposta do servidor. Devolve o próximo pedido (se houver) e uma linha para o log.
    pub fn resposta(&mut self, op: u8, json: &str) -> (Option<Pedido>, String) {
        let v = match Json::parse(json) {
            Some(v) => v,
            None => return (None, "conta: resposta inválida do servidor".into()),
        };
        if v.get("ok").and_then(Json::as_bool) != Some(true) {
            let erro = v.get("error").and_then(Json::as_str).unwrap_or("erro desconhecido").to_string();
            self.estado = Estado::Falhou(erro.clone());
            return (None, format!("conta: o servidor recusou ({erro})"));
        }
        let quero = self.personagem.clone().unwrap_or_default();
        match (op, &self.estado) {
            (account_op::LIST, Estado::Listando) => {
                let lista = v.get("characters").and_then(Json::as_array).cloned().unwrap_or_default();
                let achado = lista.iter().find(|c| c.get("name").and_then(Json::as_str).is_some_and(|n| n.eq_ignore_ascii_case(quero.trim())));
                if let Some(id) = achado.and_then(|c| c.get("id")).and_then(Json::as_u32) {
                    self.estado = Estado::Carregando(id);
                    return (Some((account_op::LOAD, format!("{{\"id\":{id}}}"))), format!("conta: {} personagem(ns); carregando #{id}", lista.len()));
                }
                let max = v.get("max").and_then(Json::as_u32).unwrap_or(u32::MAX);
                if lista.len() as u32 >= max {
                    self.estado = Estado::Falhou("limite de personagens".into());
                    return (None, format!("conta: \"{quero}\" não existe e a conta já tem {max} personagens"));
                }
                self.estado = Estado::Criando;
                (Some((account_op::CREATE, format!("{{\"name\":{}}}", json_string(quero.trim())))), format!("conta: criando o personagem \"{}\"", quero.trim()))
            }
            (account_op::CREATE, Estado::Criando) => match v.get("character").and_then(|c| c.get("id")).and_then(Json::as_u32) {
                Some(id) => {
                    self.estado = Estado::Carregando(id);
                    (Some((account_op::LOAD, format!("{{\"id\":{id}}}"))), format!("conta: personagem #{id} criado"))
                }
                None => {
                    self.estado = Estado::Falhou("criação sem id".into());
                    (None, "conta: o servidor criou mas não mandou o id".into())
                }
            },
            (account_op::LOAD, Estado::Carregando(id)) => {
                let id = *id;
                let nome = v.get("character").and_then(|c| c.get("name")).and_then(Json::as_str).unwrap_or("?").to_string();
                self.estado = Estado::Pronto(id);
                (None, format!("conta: personagem #{id} \"{nome}\" carregado"))
            }
            _ => (None, format!("conta: resposta {op} fora de hora (ignorada)")),
        }
    }
}

fn json_string(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// JSON mínimo (o cliente não tem dependências): só o que as respostas de conta usam.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn parse(s: &str) -> Option<Json> {
        let b = s.as_bytes();
        let mut i = 0;
        let v = value(b, &mut i, 0)?;
        skip_ws(b, &mut i);
        (i == b.len()).then_some(v)
    }
    pub fn get(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Obj(m) => m.iter().find(|(kk, _)| kk == k).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        if let Json::Bool(b) = self { Some(*b) } else { None }
    }
    pub fn as_str(&self) -> Option<&str> {
        if let Json::Str(s) = self { Some(s) } else { None }
    }
    pub fn as_array(&self) -> Option<&Vec<Json>> {
        if let Json::Arr(a) = self { Some(a) } else { None }
    }
    pub fn as_u32(&self) -> Option<u32> {
        match self {
            Json::Num(n) if *n >= 0.0 && *n <= u32::MAX as f64 && n.fract() == 0.0 => Some(*n as u32),
            _ => None,
        }
    }
}

fn skip_ws(b: &[u8], i: &mut usize) {
    while *i < b.len() && b[*i].is_ascii_whitespace() {
        *i += 1;
    }
}

fn value(b: &[u8], i: &mut usize, depth: u32) -> Option<Json> {
    if depth > 32 {
        return None;
    }
    skip_ws(b, i);
    match *b.get(*i)? {
        b'{' => {
            *i += 1;
            let mut m = Vec::new();
            skip_ws(b, i);
            if b.get(*i) == Some(&b'}') {
                *i += 1;
                return Some(Json::Obj(m));
            }
            loop {
                skip_ws(b, i);
                let Json::Str(k) = string(b, i)? else { return None };
                skip_ws(b, i);
                if b.get(*i) != Some(&b':') {
                    return None;
                }
                *i += 1;
                m.push((k, value(b, i, depth + 1)?));
                skip_ws(b, i);
                match b.get(*i)? {
                    b',' => *i += 1,
                    b'}' => {
                        *i += 1;
                        return Some(Json::Obj(m));
                    }
                    _ => return None,
                }
            }
        }
        b'[' => {
            *i += 1;
            let mut a = Vec::new();
            skip_ws(b, i);
            if b.get(*i) == Some(&b']') {
                *i += 1;
                return Some(Json::Arr(a));
            }
            loop {
                a.push(value(b, i, depth + 1)?);
                skip_ws(b, i);
                match b.get(*i)? {
                    b',' => *i += 1,
                    b']' => {
                        *i += 1;
                        return Some(Json::Arr(a));
                    }
                    _ => return None,
                }
            }
        }
        b'"' => string(b, i),
        b't' if b[*i..].starts_with(b"true") => {
            *i += 4;
            Some(Json::Bool(true))
        }
        b'f' if b[*i..].starts_with(b"false") => {
            *i += 5;
            Some(Json::Bool(false))
        }
        b'n' if b[*i..].starts_with(b"null") => {
            *i += 4;
            Some(Json::Null)
        }
        _ => {
            let start = *i;
            while *i < b.len() && matches!(b[*i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                *i += 1;
            }
            std::str::from_utf8(&b[start..*i]).ok()?.parse::<f64>().ok().map(Json::Num)
        }
    }
}

fn string(b: &[u8], i: &mut usize) -> Option<Json> {
    if b.get(*i) != Some(&b'"') {
        return None;
    }
    *i += 1;
    let mut out: Vec<u8> = Vec::new();
    loop {
        let c = *b.get(*i)?;
        *i += 1;
        match c {
            b'"' => return String::from_utf8(out).ok().map(Json::Str),
            b'\\' => {
                let e = *b.get(*i)?;
                *i += 1;
                match e {
                    b'n' => out.push(b'\n'),
                    b't' => out.push(b'\t'),
                    b'r' => out.push(b'\r'),
                    b'b' | b'f' => out.push(b' '),
                    b'u' => {
                        let hex = std::str::from_utf8(b.get(*i..*i + 4)?).ok()?;
                        *i += 4;
                        let ch = char::from_u32(u32::from_str_radix(hex, 16).ok()?).unwrap_or('?');
                        let mut buf = [0u8; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                    }
                    other => out.push(other),
                }
            }
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_minimo() {
        let v = Json::parse(r#" {"ok":true,"characters":[{"id":3,"name":"Ana \"A\" é"}],"max":5,"x":null,"f":-1.5e2} "#).unwrap();
        assert_eq!(v.get("ok").and_then(Json::as_bool), Some(true));
        let c = &v.get("characters").unwrap().as_array().unwrap()[0];
        assert_eq!(c.get("id").and_then(Json::as_u32), Some(3));
        assert_eq!(c.get("name").and_then(Json::as_str), Some("Ana \"A\" é"));
        assert_eq!(v.get("f"), Some(&Json::Num(-150.0)));
        assert!(Json::parse("{").is_none() && Json::parse("[1,]").is_none() && Json::parse("{} x").is_none());
        assert!(Json::parse(&"[".repeat(100)).is_none());
    }

    #[test]
    fn carrega_o_que_existe() {
        let mut c = Conta::new(Some("Ana Silva".into()));
        assert_eq!(c.conectou(true), Some((account_op::LIST, "{}".into())));
        let (p, _) = c.resposta(account_op::LIST, r#"{"ok":true,"characters":[{"id":1,"name":"Beto"},{"id":7,"name":"ana silva"}],"max":5}"#);
        assert_eq!(p, Some((account_op::LOAD, r#"{"id":7}"#.into())));
        let (p, log) = c.resposta(account_op::LOAD, r#"{"ok":true,"character":{"id":7,"name":"Ana Silva"}}"#);
        assert!(p.is_none() && log.contains("#7") && c.estado == Estado::Pronto(7));
    }

    #[test]
    fn cria_quando_nao_existe() {
        let mut c = Conta::new(Some("Zé \"Novo\"".into()));
        c.conectou(true);
        let (p, _) = c.resposta(account_op::LIST, r#"{"ok":true,"characters":[],"max":3}"#);
        assert_eq!(p, Some((account_op::CREATE, r#"{"name":"Zé \"Novo\""}"#.into())));
        let (p, _) = c.resposta(account_op::CREATE, r#"{"ok":true,"character":{"id":12,"name":"Zé Novo"}}"#);
        assert_eq!(p, Some((account_op::LOAD, r#"{"id":12}"#.into())));
        c.resposta(account_op::LOAD, r#"{"ok":true,"character":{"id":12}}"#);
        assert_eq!(c.estado, Estado::Pronto(12));
    }

    #[test]
    fn sem_licenca_ou_sem_personagem_nao_pede_nada() {
        assert!(Conta::new(Some("Ana".into())).conectou(false).is_none());
        assert!(Conta::new(None).conectou(true).is_none());
        assert!(Conta::new(Some("  ".into())).conectou(true).is_none());
    }

    #[test]
    fn erros_e_limite() {
        let mut c = Conta::new(Some("Ana".into()));
        c.conectou(true);
        let (p, log) = c.resposta(account_op::LIST, r#"{"ok":true,"characters":[{"id":1,"name":"B"}],"max":1}"#);
        assert!(p.is_none() && log.contains("1 personagens"));
        let mut c = Conta::new(Some("Ana".into()));
        c.conectou(true);
        let (p, log) = c.resposta(account_op::LIST, r#"{"ok":false,"error":"Sem licença"}"#);
        assert!(p.is_none() && log.contains("Sem licença") && matches!(c.estado, Estado::Falhou(_)));
        let (p, _) = c.resposta(account_op::LOAD, "lixo");
        assert!(p.is_none());
    }

    #[test]
    fn licenca_e_senha_dos_arquivos() {
        let d = std::env::temp_dir().join(format!("sixm-conta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("LeonidaVIOnline")).unwrap();
        let lic = format!("lv1-{}", "0f".repeat(32));
        std::fs::write(license_path(&d), format!("{lic}\r\n")).unwrap();
        let pw = d.join("sixm-senha.txt");
        std::fs::write(&pw, "segredo\n").unwrap();
        let c = credentials(Some(&d), &pw);
        assert_eq!(c.license, lic);
        assert_eq!(c.password, "segredo");
        assert!(!pw.exists(), "a senha é apagada depois de lida");
        assert_eq!(credentials(Some(&d), &pw).password, "");
        std::fs::write(license_path(&d), "lv1-curta").unwrap();
        assert_eq!(read_license(&license_path(&d)), "");
        let _ = std::fs::remove_dir_all(&d);
    }
}
