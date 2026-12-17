#![cfg_attr(not(windows), allow(dead_code))]
//! Atualização do cliente a partir do GitHub, em duas camadas que usam o mesmo manifesto:
//!
//! * `auto_update` (0/1/2): o cliente se atualiza sozinho. DESLIGADO por padrão (`auto_update = 0`).
//! * `versao_obrigatoria` (padrão 1 = LIGADA, pedido do dono do projeto): o jogo só roda com o `sixm-core.bin` IGUAL ao
//!   do release `core-latest`. Ver `garantir_versao` no fim deste arquivo; quem não consegue ficar na versão oficial
//!   é bloqueado (o cliente fecha o jogo; o `sixm-play` nem abre o jogo). `versao_obrigatoria = 0` no `sixm.ini` desliga
//!   (para desenvolver com um build local).
//!
//! Como funciona (nada disso rodou no Windows ainda; a parte de rede usa WinHTTP e só foi compilada):
//! 1. O workflow `.github/workflows/core.yml` compila o cliente a cada push em `multiplayer/**` e publica dois arquivos
//!    no release `core-latest`: `sixm-core.bin` e `core-update.json` ({build, size, sha256, arquivo}).
//! 2. Com `auto_update >= 1` o cliente, 20 s depois de abrir e depois a cada `auto_update_intervalo` s (padrão 300,
//!    mínimo 60), lê `core-update.json`. Se o SHA-256 do `sixm-core.bin` da pasta `mods` for diferente, baixa o arquivo
//!    novo para `sixm-core.novo`, confere tamanho + SHA-256 + cabeçalho PE x64 + o export `sixm_run`, guarda o antigo em
//!    `sixm-core.anterior.bin` e troca.
//! 3. `auto_update = 1`: só baixa e troca o arquivo (vale na próxima abertura do jogo ou no próximo `N reload`).
//!    `auto_update = 2`: depois de trocar, o cliente pede o reload sozinho (o jogo continua aberto).
//! 4. Proteção: o arquivo novo só é "confirmado" depois de 30 s rodando. Se o jogo cair antes disso, na próxima partida o
//!    cliente devolve o `sixm-core.anterior.bin`, anota o SHA-256 ruim em `sixm-update.json` e não tenta esse de novo.
//!    NÃO cobre um cliente novo que cai antes de chegar a esse código (aí é copiar o arquivo antigo à mão).
//!
//! Confiança: quem consegue publicar no release `core-latest` do repositório decide o que roda no jogo (é a mesma
//! confiança do auto-update do launcher). O SHA-256 vem do mesmo release: protege contra download cortado, não contra
//! conta do GitHub comprometida.
//!
//! O loader (`sixm_client.dll`) NÃO se atualiza por aqui: ele fica carregado a sessão toda.

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Antigo (release `core-latest` do CI). Não é mais a fonte: quem manda é a lista ASSINADA do 6M-Setup.
pub const MANIFESTO_URL: &str = "https://github.com/gustavobraulio723-prog/sixM/releases/download/core-latest/core-update.json";
/// Fonte única da versão oficial: a lista assinada do 6M-Setup (scripts/release.sh). Canal beta: `setup-manifest-beta.json`
/// (o canal vem de `<VODKA>\channel.txt`, gravado pelo 6M-Setup).
pub const HOSTING_URL: &str = "https://raw.githubusercontent.com/gustavobraulio723-prog/sixM/main/hosting/";
/// Chave pública da assinatura (0x04 || X || Y, P-256), a mesma do 6M-Setup (src/setup/setup.cpp).
const CHAVE_RELEASE: &str = "044ed9943b751b37da567e67246a3995e22a627ac47d81899e6f9aab6647a39f661ea791b56576ec3113e81380f04aad1ca3a30b807b49a6ef8afd6adae7b8df45";
const CAMINHO_CORE: &str = "mods/sixm-core.bin";
pub const NOME_CORE: &str = "sixm-core.bin";
const NOME_NOVO: &str = "sixm-core.novo";
const NOME_ANTERIOR: &str = "sixm-core.anterior.bin";
const NOME_ESTADO: &str = "sixm-update.json";
const TAM_MIN: u64 = 1 << 20;
const TAM_MAX: u64 = 256 << 20;
const ESPERA_INICIAL: Duration = Duration::from_secs(20);
const CONFIRMAR_APOS: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub nivel: u8,
    pub intervalo_s: u64,
    /// `versao_obrigatoria`: só joga com a versão oficial (ver `garantir_versao`).
    pub obrigatoria: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config { nivel: 0, intervalo_s: 300, obrigatoria: true }
    }
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) {
        match k {
            "auto_update" => {
                if let Ok(n) = v.parse::<u8>() {
                    self.nivel = n.min(2);
                }
            }
            "auto_update_intervalo" => {
                if let Ok(n) = v.parse::<u64>() {
                    self.intervalo_s = n.clamp(60, 3600);
                }
            }
            "versao_obrigatoria" => self.obrigatoria = !matches!(v.trim(), "0" | "false" | "off" | "nao"),
            _ => {}
        }
    }

    /// Nível de fato: com a versão obrigatória o cliente sempre baixa e recarrega sozinho.
    pub fn nivel_efetivo(&self) -> u8 {
        if self.obrigatoria { 2 } else { self.nivel }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Manifesto {
    pub build: String,
    pub size: u64,
    pub sha256: String,
    pub arquivo: String,
    /// URL do download (lista assinada: baseUrl + caminho + ?v=sha). None = ao lado do manifesto antigo.
    pub url: Option<String>,
    /// Os outros arquivos de `mods/` que saem junto com este core (lista assinada). Ver `Extra`.
    pub extras: Vec<Extra>,
}

/// Um arquivo de `mods/` que precisa andar junto com o core (v114c: o `multisix-nui.exe` mudou o protocolo da memória
/// compartilhada no v113c e quem só trocou o core ficou sem as páginas NUI). Fica fora: `sixm-core.bin` (é o core),
/// `sixm_client.dll` (o loader, carregado a sessão toda) e `sixm.ini` (configuração do jogador).
#[derive(Clone, Debug, PartialEq)]
pub struct Extra {
    pub nome: String,
    pub size: u64,
    pub sha256: String,
    pub url: String,
}

/// Fora da sincronização dos extras.
const NAO_EXTRAS: [&str; 3] = [NOME_CORE, "sixm_client.dll", "sixm.ini"];

fn nome_seguro(n: &str) -> bool {
    !n.is_empty() && n.len() <= 64 && !n.starts_with('.') && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// URL da lista assinada do canal deste PC (`<pasta do VODKA>\channel.txt`; sem arquivo = stable).
pub fn url_da_lista(mods: &Path) -> String {
    let canal = mods.parent().and_then(|v| std::fs::read_to_string(v.join("channel.txt")).ok()).map(|t| t.trim().to_ascii_lowercase());
    match canal.as_deref() {
        Some("beta") => format!("{HOSTING_URL}setup-manifest-beta.json"),
        _ => format!("{HOSTING_URL}setup-manifest.json"),
    }
}

fn de_hex(h: &str) -> Option<Vec<u8>> {
    let h = h.trim();
    if h.len() % 2 != 0 {
        return None;
    }
    (0..h.len()).step_by(2).map(|i| u8::from_str_radix(h.get(i..i + 2)?, 16).ok()).collect()
}

fn chave_publica() -> Vec<u8> {
    #[cfg(test)]
    if let Some(k) = tests::CHAVE_TESTE.with(|c| c.borrow().clone()) {
        return k;
    }
    de_hex(CHAVE_RELEASE).unwrap_or_default()
}

/// Confere a assinatura ECDSA P-256/SHA-256 (r||s em hex, 64 bytes) sobre os bytes exatos da lista.
pub fn assinatura_ok(texto: &str, sig_hex: &str) -> bool {
    let Some(sig) = de_hex(sig_hex) else { return false };
    let chave = chave_publica();
    ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_FIXED, &chave).verify(texto.as_bytes(), &sig).is_ok()
}

/// Lê a lista assinada (como o 6M-Setup) e tira dela o `sixm-core.bin` oficial.
pub fn ler_oficial(http: &dyn Http, lista_url: &str) -> Result<Manifesto, String> {
    let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let texto = http.texto(&format!("{lista_url}?t={agora}"))?;
    let sig = http.texto(&format!("{lista_url}.sig?t={agora}"))?;
    if !assinatura_ok(&texto, &sig) {
        return Err("a lista de arquivos nao tem a assinatura do multiSIX".into());
    }
    parse_lista(&texto)
}

/// A entrada `mods/sixm-core.bin` da lista do 6M-Setup (já conferida).
pub fn parse_lista(texto: &str) -> Result<Manifesto, String> {
    let v: serde_json::Value = serde_json::from_str(texto).map_err(|e| format!("lista nao e JSON: {e}"))?;
    let base = v.get("baseUrl").and_then(|x| x.as_str()).unwrap_or("");
    if !base.starts_with("https://") || !base.ends_with('/') {
        return Err("baseUrl invalida na lista".into());
    }
    let e = v.get("files").and_then(|f| f.as_array()).and_then(|f| f.iter().find(|e| e.get("path").and_then(|p| p.as_str()) == Some(CAMINHO_CORE)))
        .ok_or("a lista nao tem mods/sixm-core.bin")?;
    let sha256 = e.get("sha256").and_then(|x| x.as_str()).unwrap_or("").to_ascii_lowercase();
    let size = e.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
    let build = v.get("version").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let mut m = parse_manifesto(&serde_json::json!({"build": build, "size": size, "sha256": sha256, "arquivo": NOME_CORE}).to_string())?;
    m.url = Some(format!("{base}{CAMINHO_CORE}?v={}", &m.sha256[..16]));
    for e in v.get("files").and_then(|f| f.as_array()).into_iter().flatten() {
        let Some(nome) = e.get("path").and_then(|p| p.as_str()).and_then(|p| p.strip_prefix("mods/")) else { continue };
        if NAO_EXTRAS.iter().any(|x| x.eq_ignore_ascii_case(nome)) {
            continue;
        }
        if !nome_seguro(nome) {
            return Err(format!("nome de arquivo invalido na lista: mods/{nome:?}"));
        }
        let sha256 = e.get("sha256").and_then(|x| x.as_str()).unwrap_or("").to_ascii_lowercase();
        let size = e.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
        if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) || !(1..=TAM_MAX).contains(&size) {
            return Err(format!("entrada invalida na lista: mods/{nome}"));
        }
        let url = format!("{base}mods/{nome}?v={}", &sha256[..16]);
        m.extras.push(Extra { nome: nome.to_string(), size, sha256, url });
    }
    Ok(m)
}

pub fn parse_manifesto(texto: &str) -> Result<Manifesto, String> {
    let v: serde_json::Value = serde_json::from_str(texto).map_err(|e| format!("manifesto nao e JSON: {e}"))?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_string).ok_or_else(|| format!("manifesto sem \"{k}\""));
    let build = s("build")?;
    let sha256 = s("sha256")?.to_ascii_lowercase();
    let arquivo = s("arquivo")?;
    let size = v.get("size").and_then(|x| x.as_u64()).ok_or("manifesto sem \"size\"")?;
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("sha256 do manifesto invalido".into());
    }
    if !(TAM_MIN..=TAM_MAX).contains(&size) {
        return Err(format!("tamanho {size} fora do esperado ({TAM_MIN}..={TAM_MAX})"));
    }
    if arquivo.is_empty() || !arquivo.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')) || arquivo.starts_with('.') {
        return Err(format!("nome de arquivo invalido no manifesto: {arquivo:?}"));
    }
    if build.is_empty() || build.len() > 64 || !build.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("build do manifesto invalido".into());
    }
    Ok(Manifesto { build, size, sha256, arquivo, url: None, extras: Vec::new() })
}

/// URL do arquivo: o mesmo "diretório" do manifesto, com o nome do arquivo.
pub fn url_do_arquivo(manifesto_url: &str, arquivo: &str) -> String {
    match manifesto_url.rfind('/') {
        Some(i) => format!("{}/{arquivo}", &manifesto_url[..i]),
        None => arquivo.to_string(),
    }
}

/// (host, porta, caminho+consulta) de uma URL https.
pub fn dividir_url(url: &str) -> Result<(String, u16, String), String> {
    let resto = url.strip_prefix("https://").ok_or_else(|| format!("so https: {url}"))?;
    let (hostport, caminho) = match resto.find('/') {
        Some(i) => (&resto[..i], &resto[i..]),
        None => (resto, "/"),
    };
    let (host, porta) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| format!("porta invalida em {url}"))?),
        None => (hostport, 443),
    };
    if host.is_empty() {
        return Err(format!("sem host em {url}"));
    }
    Ok((host.to_string(), porta, caminho.to_string()))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Estado {
    /// SHA-256 do último arquivo que ESTE mecanismo colocou.
    pub aplicado: Option<String>,
    pub confirmado: bool,
    /// Quantas vezes o cliente com `aplicado` começou a rodar.
    pub partidas: u32,
    /// SHA-256 que causaram queda e não devem ser tentados de novo.
    pub ruim: Vec<String>,
}

impl Estado {
    pub fn de_texto(t: &str) -> Estado {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(t) else { return Estado { confirmado: true, ..Default::default() } };
        Estado {
            aplicado: v.get("aplicado").and_then(|x| x.as_str()).map(str::to_string),
            confirmado: v.get("confirmado").and_then(|x| x.as_bool()).unwrap_or(true),
            partidas: v.get("partidas").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            ruim: v.get("ruim").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default(),
        }
    }

    pub fn para_texto(&self) -> String {
        serde_json::json!({ "aplicado": self.aplicado, "confirmado": self.confirmado, "partidas": self.partidas, "ruim": self.ruim }).to_string()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Decisao {
    Atual,
    Baixar,
    Ruim,
}

pub fn decidir(local: Option<&str>, m: &Manifesto, est: &Estado) -> Decisao {
    if local == Some(m.sha256.as_str()) {
        Decisao::Atual
    } else if est.ruim.contains(&m.sha256) {
        Decisao::Ruim
    } else {
        Decisao::Baixar
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Partida {
    /// Nada pendente.
    Normal,
    /// Primeira vez que roda o arquivo aplicado: contar e confirmar depois de 30 s.
    Experimentando,
    /// O arquivo aplicado já tinha começado antes e nunca foi confirmado: devolver o anterior.
    Reverter,
}

pub fn na_partida(local: Option<&str>, est: &Estado) -> Partida {
    match (&est.aplicado, local) {
        (Some(a), Some(l)) if a == l && !est.confirmado => {
            if est.partidas >= 1 {
                Partida::Reverter
            } else {
                Partida::Experimentando
            }
        }
        _ => Partida::Normal,
    }
}

pub fn sha256_arquivo(p: &Path) -> Option<String> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(hex(&h.finalize()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Cabeçalho PE x64 e o export `sixm_run` (o loader não consegue usar outra coisa).
pub fn sanidade_core(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < 0x200 || &bytes[..2] != b"MZ" {
        return Err("nao e um executavel do Windows (sem MZ)".into());
    }
    let pe = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    if pe + 6 > bytes.len() || &bytes[pe..pe + 4] != b"PE\0\0" {
        return Err("sem assinatura PE".into());
    }
    if u16::from_le_bytes([bytes[pe + 4], bytes[pe + 5]]) != 0x8664 {
        return Err("nao e x64".into());
    }
    if memchr::memmem::find(bytes, b"sixm_run\0").is_none() {
        return Err("sem o export sixm_run".into());
    }
    Ok(())
}

/// Grava o download em `destino` conferindo tamanho e SHA-256 (e a sanidade do PE) sem guardar o arquivo na memória.
pub struct Gravador {
    destino: PathBuf,
    f: std::fs::File,
    h: Sha256,
    total: u64,
    esperado: Manifesto,
    /// `sixm-core.bin`: confere também o PE x64 + `sixm_run`. Os extras só tamanho + SHA-256.
    core: bool,
}

impl Gravador {
    pub fn novo(destino: &Path, m: &Manifesto) -> Result<Gravador, String> {
        let f = std::fs::File::create(destino).map_err(|e| format!("nao consegui criar {}: {e}", destino.display()))?;
        Ok(Gravador { destino: destino.to_path_buf(), f, h: Sha256::new(), total: 0, esperado: m.clone(), core: true })
    }

    /// Para um extra (sem a conferência de PE do core).
    pub fn extra(destino: &Path, e: &Extra) -> Result<Gravador, String> {
        let m = Manifesto { build: String::new(), size: e.size, sha256: e.sha256.clone(), arquivo: e.nome.clone(), url: None, extras: Vec::new() };
        let mut g = Gravador::novo(destino, &m)?;
        g.core = false;
        Ok(g)
    }

    pub fn escrever(&mut self, p: &[u8]) -> Result<(), String> {
        self.total += p.len() as u64;
        if self.total > self.esperado.size {
            return Err(format!("o servidor mandou mais que {} bytes", self.esperado.size));
        }
        self.h.update(p);
        self.f.write_all(p).map_err(|e| format!("erro ao gravar: {e}"))
    }

    /// Confere tudo. Em qualquer falha o arquivo é apagado.
    pub fn fechar(mut self) -> Result<(), String> {
        let r = (|| {
            self.f.flush().map_err(|e| format!("erro ao gravar: {e}"))?;
            if self.total != self.esperado.size {
                return Err(format!("recebi {} bytes, esperava {}", self.total, self.esperado.size));
            }
            let got = hex(&self.h.clone().finalize());
            if got != self.esperado.sha256 {
                return Err(format!("SHA-256 diferente (recebi {got})"));
            }
            if !self.core {
                return Ok(());
            }
            let bytes = std::fs::read(&self.destino).map_err(|e| format!("nao consegui reler: {e}"))?;
            sanidade_core(&bytes)
        })();
        if r.is_err() {
            drop(self.f);
            let _ = std::fs::remove_file(&self.destino);
        }
        r
    }

    pub fn abortar(self) {
        drop(self.f);
        let _ = std::fs::remove_file(&self.destino);
    }
}

/// Guarda o `sixm-core.bin` atual como anterior e põe `novo` no lugar.
pub fn aplicar(dir: &Path, novo: &Path) -> Result<(), String> {
    let core = dir.join(NOME_CORE);
    if core.is_file() {
        std::fs::copy(&core, dir.join(NOME_ANTERIOR)).map_err(|e| format!("nao consegui guardar o anterior: {e}"))?;
    }
    std::fs::rename(novo, &core).map_err(|e| format!("nao consegui trocar {NOME_CORE}: {e}"))
}

pub fn reverter(dir: &Path) -> Result<(), String> {
    let ant = dir.join(NOME_ANTERIOR);
    if !ant.is_file() {
        return Err(format!("{NOME_ANTERIOR} nao existe"));
    }
    let tmp = dir.join(NOME_NOVO);
    std::fs::copy(&ant, &tmp).map_err(|e| format!("nao consegui copiar o anterior: {e}"))?;
    std::fs::rename(&tmp, dir.join(NOME_CORE)).map_err(|e| format!("nao consegui devolver o anterior: {e}"))
}

fn carregar_estado(dir: &Path) -> Estado {
    std::fs::read_to_string(dir.join(NOME_ESTADO)).map(|t| Estado::de_texto(&t)).unwrap_or(Estado { confirmado: true, ..Default::default() })
}

fn salvar_estado(dir: &Path, e: &Estado) {
    let _ = std::fs::write(dir.join(NOME_ESTADO), e.para_texto());
}

/// Rede: só o que o atualizador precisa. Em teste entra uma versão falsa.
pub trait Http {
    fn texto(&self, url: &str) -> Result<String, String>;
    /// Chama `pedaco` com cada trecho recebido; um erro dele aborta o download.
    fn arquivo(&self, url: &str, pedaco: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<(), String>;
}

/// Uma verificação completa. `Ok(Some(texto))` = o arquivo foi trocado.
/// `forcado` (versão obrigatória): um build marcado como ruim também é baixado; quem manda é o release.
pub fn verificar(http: &dyn Http, dir: &Path, est: &mut Estado, forcado: bool) -> Result<Option<String>, String> {
    let m = ler_oficial(http, &url_da_lista(dir))?;
    let local = sha256_arquivo(&dir.join(NOME_CORE));
    let mut decisao = decidir(local.as_deref(), &m, est);
    if forcado && decisao == Decisao::Ruim {
        decisao = Decisao::Baixar;
    }
    let extras = if decisao == Decisao::Ruim { Vec::new() } else { sincronizar_extras(http, dir, &m)? };
    match decisao {
        Decisao::Atual if extras.is_empty() => Ok(None),
        Decisao::Atual => Ok(Some(format!("arquivos junto do core atualizados: {}", extras.join(", ")))),
        Decisao::Ruim => Err(format!("o build {} ja derrubou o jogo antes; nao tento de novo", m.build)),
        Decisao::Baixar => {
            baixar_e_aplicar(http, dir, &m)?;
            // Com a versão obrigatória não existe "devolver o anterior": o anterior não é mais jogável.
            *est = Estado { aplicado: Some(m.sha256.clone()), confirmado: forcado, partidas: 0, ruim: est.ruim.clone() };
            salvar_estado(dir, est);
            Ok(Some(format!("build {} ({} bytes) baixado e conferido", m.build, m.size)))
        }
    }
}

/// Baixa o arquivo do manifesto para `sixm-core.novo`, confere tamanho + SHA-256 + PE e troca o `sixm-core.bin`.
pub fn baixar_e_aplicar(http: &dyn Http, dir: &Path, m: &Manifesto) -> Result<(), String> {
    let url = m.url.clone().unwrap_or_else(|| url_do_arquivo(MANIFESTO_URL, &m.arquivo));
    let tmp = dir.join(NOME_NOVO);
    let mut g = Gravador::novo(&tmp, m)?;
    let baixou = http.arquivo(&url, &mut |p| g.escrever(p));
    if let Err(e) = baixou {
        g.abortar();
        return Err(e);
    }
    g.fechar()?;
    aplicar(dir, &tmp)
}

/// Põe `novo` no lugar de `alvo` com segurança: rename direto; se o Windows recusar (o arquivo está aberto, ex. o
/// `multisix-nui.exe` rodando ou o `sixm_voice.dll` carregado), o atual vai para `<nome>.velho` (renomear um exe/dll em
/// uso é permitido) e o novo entra. O que já está rodando continua sendo o antigo até reabrir.
pub fn trocar_arquivo(novo: &Path, alvo: &Path) -> Result<(), String> {
    if std::fs::rename(novo, alvo).is_ok() {
        return Ok(());
    }
    let velho = alvo.with_file_name(format!("{}.velho", alvo.file_name().and_then(|n| n.to_str()).unwrap_or("x")));
    let _ = std::fs::remove_file(&velho);
    if alvo.exists() {
        std::fs::rename(alvo, &velho).map_err(|e| format!("nao consegui tirar {} do lugar: {e}", alvo.display()))?;
    }
    std::fs::rename(novo, alvo).map_err(|e| {
        let _ = std::fs::rename(&velho, alvo);
        format!("nao consegui trocar {}: {e}", alvo.display())
    })
}

/// Os extras da pasta que não batem com a lista.
pub fn extras_diferentes<'a>(dir: &Path, m: &'a Manifesto) -> Vec<&'a Extra> {
    m.extras.iter().filter(|e| sha256_arquivo(&dir.join(&e.nome)).as_deref() != Some(e.sha256.as_str())).collect()
}

/// Baixa cada extra que não bate (para `<nome>.novo`, confere tamanho + SHA-256, troca). Devolve os nomes trocados.
/// Para no primeiro erro (o que já foi trocado fica: cada arquivo trocado é o oficial).
pub fn sincronizar_extras(http: &dyn Http, dir: &Path, m: &Manifesto) -> Result<Vec<String>, String> {
    // sobra de uma troca anterior (o processo antigo já fechou)
    for e in &m.extras {
        let _ = std::fs::remove_file(dir.join(format!("{}.velho", e.nome)));
    }
    let mut trocados = Vec::new();
    for e in extras_diferentes(dir, m) {
        let tmp = dir.join(format!("{}.novo", e.nome));
        let mut g = Gravador::extra(&tmp, e)?;
        if let Err(err) = http.arquivo(&e.url, &mut |p| g.escrever(p)) {
            g.abortar();
            return Err(format!("{}: {err}", e.nome));
        }
        g.fechar().map_err(|err| format!("{}: {err}", e.nome))?;
        trocar_arquivo(&tmp, &dir.join(&e.nome)).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })?;
        trocados.push(e.nome.clone());
    }
    Ok(trocados)
}

/// Lê a lista assinada e deixa os extras iguais a ela (usado pelo cliente quando o `multisix-nui.exe` fala outro
/// protocolo). Devolve os nomes trocados.
pub fn atualizar_extras(http: &dyn Http, dir: &Path) -> Result<Vec<String>, String> {
    let m = ler_oficial(http, &url_da_lista(dir))?;
    sincronizar_extras(http, dir, &m)
}

#[derive(Default)]
pub struct Compartilhado {
    parar: AtomicBool,
    reload: AtomicBool,
    log: Mutex<Vec<String>>,
}

impl Compartilhado {
    fn dizer(&self, t: impl Into<String>) {
        if let Ok(mut l) = self.log.lock() {
            if l.len() < 64 {
                l.push(t.into());
            }
        }
    }
}

/// Fica com o cliente que o criou: ao sair (reload, fim do jogo) a thread é avisada para parar.
pub struct Atualizador {
    comp: Arc<Compartilhado>,
}

impl Atualizador {
    pub fn drenar(&self) -> Vec<String> {
        self.comp.log.lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default()
    }

    pub fn reload_pedido(&self) -> bool {
        self.comp.reload.load(Ordering::Acquire)
    }
}

impl Drop for Atualizador {
    fn drop(&mut self) {
        self.comp.parar.store(true, Ordering::Release);
    }
}

fn dormir(comp: &Compartilhado, mut segundos: u64) -> bool {
    while segundos > 0 {
        if comp.parar.load(Ordering::Acquire) {
            return false;
        }
        std::thread::sleep(Duration::from_secs(1));
        segundos -= 1;
    }
    !comp.parar.load(Ordering::Acquire)
}

fn rodar(cfg: Config, dir: PathBuf, http: Box<dyn Http + Send>, comp: Arc<Compartilhado>) {
    let inicio = Instant::now();
    let mut est = carregar_estado(&dir);
    let local = sha256_arquivo(&dir.join(NOME_CORE));
    let mut a_confirmar = false;
    match na_partida(local.as_deref(), &est) {
        Partida::Normal => {}
        Partida::Experimentando => {
            est.partidas += 1;
            salvar_estado(&dir, &est);
            a_confirmar = true;
            comp.dizer("auto_update: cliente novo rodando pela primeira vez; confirmo em 30 s se o jogo seguir de pe");
        }
        Partida::Reverter if cfg.obrigatoria => {
            // O anterior não serve mais: a próxima verificação baixa de novo o build oficial.
            est.confirmado = true;
            salvar_estado(&dir, &est);
            comp.dizer("auto_update: o build oficial nao chegou a ser confirmado (o jogo caiu?); com versao_obrigatoria nao devolvo o anterior");
        }
        Partida::Reverter => {
            let ruim = est.aplicado.take().unwrap_or_default();
            match reverter(&dir) {
                Ok(()) => {
                    est.ruim.push(ruim.clone());
                    est.confirmado = true;
                    salvar_estado(&dir, &est);
                    comp.dizer(format!("auto_update: o cliente {} nao chegou a ser confirmado (o jogo caiu?); devolvi o anterior e nao tento esse de novo", &ruim[..ruim.len().min(12)]));
                    comp.reload.store(true, Ordering::Release);
                }
                Err(e) => comp.dizer(format!("auto_update: PRECISO devolver o cliente anterior mas falhou: {e}")),
            }
            return;
        }
    }
    let mut proxima = ESPERA_INICIAL.as_secs();
    let mut ultima_msg = String::new();
    loop {
        // espera em passos de 1 s: confirma o cliente novo e atende o pedido de parar
        let mut resta = proxima;
        while resta > 0 {
            if !dormir(&comp, 1) {
                return;
            }
            resta -= 1;
            if a_confirmar && inicio.elapsed() >= CONFIRMAR_APOS {
                a_confirmar = false;
                est.confirmado = true;
                salvar_estado(&dir, &est);
                comp.dizer("auto_update: cliente novo confirmado (30 s de pe)");
            }
        }
        proxima = cfg.intervalo_s;
        let msg = match verificar(http.as_ref(), &dir, &mut est, cfg.obrigatoria) {
            Ok(None) => "auto_update: em dia".to_string(),
            Ok(Some(t)) => {
                if cfg.nivel_efetivo() >= 2 {
                    comp.reload.store(true, Ordering::Release);
                    format!("auto_update: {t}; recarregando o cliente agora")
                } else {
                    format!("auto_update: {t}; vale na proxima abertura do jogo ou no proximo N reload")
                }
            }
            Err(e) => format!("auto_update: {e}"),
        };
        if msg != ultima_msg {
            comp.dizer(msg.clone());
            ultima_msg = msg;
        }
        if comp.reload.load(Ordering::Acquire) {
            return;
        }
    }
}

/// Começa a thread de atualização. `None` com `auto_update = 0` (ou fora do Windows).
pub fn iniciar(cfg: &Config, dir: &Path) -> Option<Atualizador> {
    #[cfg(windows)]
    {
        if cfg.nivel_efetivo() == 0 {
            return None;
        }
        let comp = Arc::new(Compartilhado::default());
        comp.dizer(format!(
            "auto_update: nivel {} a cada {} s, versao_obrigatoria {} (WinHTTP: nunca rodou no Windows ate 16/12)",
            cfg.nivel_efetivo(),
            cfg.intervalo_s,
            if cfg.obrigatoria { "LIGADA" } else { "desligada" }
        ));
        let (c, d, k) = (*cfg, dir.to_path_buf(), comp.clone());
        std::thread::Builder::new().name("sixm-update".into()).spawn(move || rodar(c, d, Box::new(winhttp::WinHttp), k)).ok()?;
        Some(Atualizador { comp })
    }
    #[cfg(not(windows))]
    {
        let _ = (cfg, dir);
        None
    }
}

#[cfg(windows)]
pub mod winhttp {
    use super::Http;
    use std::ffi::c_void;

    type H = *mut c_void;

    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> H;
        fn WinHttpSetTimeouts(h: H, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
        fn WinHttpConnect(session: H, server: *const u16, port: u16, reserved: u32) -> H;
        fn WinHttpOpenRequest(connect: H, verb: *const u16, object: *const u16, version: *const u16, referrer: *const u16, accept: *const *const u16, flags: u32) -> H;
        fn WinHttpSendRequest(req: H, headers: *const u16, headers_len: u32, optional: *const c_void, optional_len: u32, total_len: u32, context: usize) -> i32;
        fn WinHttpReceiveResponse(req: H, reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(req: H, level: u32, name: *const u16, buf: *mut c_void, len: *mut u32, index: *mut u32) -> i32;
        fn WinHttpReadData(req: H, buf: *mut c_void, to_read: u32, read: *mut u32) -> i32;
        fn WinHttpCloseHandle(h: H) -> i32;
    }

    const FLAG_SECURE: u32 = 0x0080_0000;
    const QUERY_STATUS_CODE_NUMBER: u32 = 19 | 0x2000_0000;
    const LIMITE_TEXTO: usize = 64 * 1024;

    struct Handle(H);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: handle devolvido por WinHttp* e fechado uma vez só.
                unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub struct WinHttp;

    impl WinHttp {
        fn pedir(&self, url: &str, pedaco: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
            let (host, porta, caminho) = super::dividir_url(url)?;
            let agente = wide("sixm-update/1");
            // SAFETY: todas as strings são UTF-16 terminadas em NUL que vivem até o fim da função; cada handle é fechado por `Handle`.
            unsafe {
                let sessao = Handle(WinHttpOpen(agente.as_ptr(), 0, std::ptr::null(), std::ptr::null(), 0));
                if sessao.0.is_null() {
                    return Err("WinHttpOpen falhou".into());
                }
                WinHttpSetTimeouts(sessao.0, 15_000, 15_000, 30_000, 30_000);
                let h = wide(&host);
                let con = Handle(WinHttpConnect(sessao.0, h.as_ptr(), porta, 0));
                if con.0.is_null() {
                    return Err(format!("nao conectei em {host}"));
                }
                let (verbo, obj) = (wide("GET"), wide(&caminho));
                let req = Handle(WinHttpOpenRequest(con.0, verbo.as_ptr(), obj.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), FLAG_SECURE));
                if req.0.is_null() {
                    return Err("WinHttpOpenRequest falhou".into());
                }
                if WinHttpSendRequest(req.0, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(req.0, std::ptr::null_mut()) == 0 {
                    return Err(format!("sem resposta de {host} (sem internet ou bloqueado)"));
                }
                let mut status = 0u32;
                let mut len = 4u32;
                if WinHttpQueryHeaders(req.0, QUERY_STATUS_CODE_NUMBER, std::ptr::null(), (&mut status as *mut u32).cast(), &mut len, std::ptr::null_mut()) == 0 {
                    return Err("nao li o status HTTP".into());
                }
                if status != 200 {
                    return Err(format!("HTTP {status} em {url}"));
                }
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    let mut lido = 0u32;
                    if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut lido) == 0 {
                        return Err("download interrompido".into());
                    }
                    if lido == 0 {
                        return Ok(());
                    }
                    pedaco(&buf[..lido as usize])?;
                }
            }
        }
    }

    impl Http for WinHttp {
        fn texto(&self, url: &str) -> Result<String, String> {
            let mut out = Vec::new();
            self.pedir(url, &mut |p| {
                if out.len() + p.len() > LIMITE_TEXTO {
                    return Err("manifesto grande demais".into());
                }
                out.extend_from_slice(p);
                Ok(())
            })?;
            String::from_utf8(out).map_err(|_| "manifesto nao e UTF-8".into())
        }

        fn arquivo(&self, url: &str, pedaco: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
            self.pedir(url, pedaco)
        }
    }
}

/// Resultado da conferência de versão obrigatória.
#[derive(Clone, Debug, PartialEq)]
pub enum Gate {
    /// O arquivo que roda é o oficial.
    Liberado { build: String, extras: Vec<String> },
    /// O `sixm-core.bin` da pasta agora é o oficial (`baixou` = foi preciso baixar). Quem chamou ainda roda outro
    /// arquivo: o cliente precisa recarregar, o `sixm-play` pode abrir o jogo.
    Atualizado { build: String, baixou: bool, extras: Vec<String> },
    /// Não deu para ficar na versão oficial (sem internet, GitHub fora, download corrompido...). Quem chamou NÃO deixa jogar.
    Bloqueado(String),
}

fn com_tentativas<T>(n: u32, esperar: &dyn Fn(u32), mut f: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    let n = n.max(1);
    let mut ultimo = String::new();
    for i in 0..n {
        match f() {
            Ok(v) => return Ok(v),
            Err(e) => {
                ultimo = e;
                if i + 1 < n {
                    esperar(i);
                }
            }
        }
    }
    Err(ultimo)
}

/// A regra da versão obrigatória: só joga com o `sixm-core.bin` igual ao do release `core-latest`.
///
/// `rodando` = SHA-256 do arquivo que está EM EXECUÇÃO (o cliente passa o do próprio módulo; o `sixm-play`, que ainda não
/// abriu o jogo, passa `None` e vale o arquivo da pasta). Qualquer falha em saber qual é a versão oficial é `Bloqueado`:
/// sem manifesto não há como provar que a versão está certa.
pub fn garantir_versao(http: &dyn Http, dir: &Path, rodando: Option<&str>, tentativas: u32, esperar: &dyn Fn(u32)) -> Gate {
    // v99c: logo depois de um release o GitHub pode entregar a lista velha junto com o arquivo novo (tamanho nao bate).
    // Cada tentativa le a lista DE NOVO antes de baixar, em vez de repetir o download contra a lista velha.
    let n = tentativas.max(1);
    let mut ultimo = String::new();
    for i in 0..n {
        if i > 0 {
            esperar(i - 1);
        }
        let m = match ler_oficial(http, &url_da_lista(dir)) {
            Ok(m) => m,
            Err(e) => {
                ultimo = format!("nao consegui confirmar a versao oficial no GitHub ({e})");
                continue;
            }
        };
        // v114c: os arquivos que andam junto com o core (multisix-nui.exe, sixm_voice.dll, WebView2Loader.dll) também
        // precisam ser os da lista, senão um core novo conversa com um multisix-nui.exe velho.
        let extras = match sincronizar_extras(http, dir, &m) {
            Ok(x) => x,
            Err(e) => {
                ultimo = format!("nao consegui baixar os arquivos da versao oficial {} ({e})", m.build);
                continue;
            }
        };
        let disco = sha256_arquivo(&dir.join(NOME_CORE));
        let atual = rodando.map(str::to_string).or_else(|| disco.clone());
        if atual.as_deref() == Some(m.sha256.as_str()) {
            return Gate::Liberado { build: m.build, extras };
        }
        if disco.as_deref() == Some(m.sha256.as_str()) {
            return Gate::Atualizado { build: m.build, baixou: false, extras };
        }
        match baixar_e_aplicar(http, dir, &m) {
            Ok(()) => {
                salvar_estado(dir, &Estado { aplicado: Some(m.sha256.clone()), confirmado: true, partidas: 0, ruim: Vec::new() });
                return Gate::Atualizado { build: m.build, baixou: true, extras };
            }
            Err(e) => ultimo = format!("nao consegui baixar a versao oficial {} ({e})", m.build),
        }
    }
    Gate::Bloqueado(ultimo)
}

/// Lê o SHA-256 do arquivo em execução (o módulo carregado) para passar a `garantir_versao`.
pub fn sha_do_arquivo(p: &Path) -> Option<String> {
    sha256_arquivo(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pe_falso(extra: &[u8]) -> Vec<u8> {
        let mut b = vec![0u8; 0x400];
        b[0] = b'M';
        b[1] = b'Z';
        b[0x3C] = 0x80;
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        b[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes());
        b[0x100..0x109].copy_from_slice(b"sixm_run\0");
        b.extend_from_slice(extra);
        b
    }

    fn manifesto_de(bytes: &[u8]) -> Manifesto {
        Manifesto { build: "t1".into(), size: bytes.len() as u64, sha256: hex(&Sha256::digest(bytes)), arquivo: "sixm-core.bin".into(), url: None, extras: Vec::new() }
    }

    fn tmp(nome: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sixm-atualizar-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    struct Falso {
        manifesto: String,
        corpo: Vec<u8>,
        pedidos: std::cell::RefCell<Vec<String>>,
    }
    thread_local! {
        pub static CHAVE_TESTE: std::cell::RefCell<Option<Vec<u8>>> = const { std::cell::RefCell::new(None) };
        static PAR: ring::signature::EcdsaKeyPair = {
            let rng = ring::rand::SystemRandom::new();
            let pk = ring::signature::EcdsaKeyPair::generate_pkcs8(&ring::signature::ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
            ring::signature::EcdsaKeyPair::from_pkcs8(&ring::signature::ECDSA_P256_SHA256_FIXED_SIGNING, pk.as_ref(), &rng).unwrap()
        };
    }
    fn assinar(t: &str) -> String {
        use ring::signature::KeyPair;
        PAR.with(|p| {
            CHAVE_TESTE.with(|c| *c.borrow_mut() = Some(p.public_key().as_ref().to_vec()));
            hex(p.sign(&ring::rand::SystemRandom::new(), t.as_bytes()).unwrap().as_ref())
        })
    }
    impl Http for Falso {
        fn texto(&self, url: &str) -> Result<String, String> {
            self.pedidos.borrow_mut().push(url.to_string());
            if url.split('?').next().unwrap_or("").ends_with(".sig") {
                return Ok(assinar(&self.manifesto));
            }
            Ok(self.manifesto.clone())
        }
        fn arquivo(&self, url: &str, pedaco: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
            self.pedidos.borrow_mut().push(url.to_string());
            for c in self.corpo.chunks(1000) {
                pedaco(c)?;
            }
            Ok(())
        }
    }

    // Lista do 6M-Setup (assinada pelo Falso com a chave de teste).
    fn json_de(m: &Manifesto) -> String {
        serde_json::json!({"manifestVersion": 2, "channel": "stable", "version": m.build, "baseUrl": "https://x.test/setup/",
            "files": [{"path": "mods/sixm-core.bin", "size": m.size, "sha256": m.sha256}]}).to_string()
    }

    #[test]
    fn lista_assinada() {
        let m = manifesto_de(&pe_falso(&[5; 2_000_000]));
        let t = json_de(&m);
        let sig = assinar(&t);
        assert!(assinatura_ok(&t, &sig));
        assert!(!assinatura_ok(&format!("{t} "), &sig), "lista mexida e recusada");
        assert!(!assinatura_ok(&t, "00"));
        let l = parse_lista(&t).unwrap();
        assert_eq!(l.sha256, m.sha256);
        assert_eq!(l.url.as_deref(), Some(format!("https://x.test/setup/mods/sixm-core.bin?v={}", &m.sha256[..16]).as_str()));
        // a chave real do multiSIX confere a lista publicada de verdade
        CHAVE_TESTE.with(|c| *c.borrow_mut() = None);
        let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../hosting");
        if let (Ok(t), Ok(s)) = (std::fs::read_to_string(raiz.join("setup-manifest.json")), std::fs::read_to_string(raiz.join("setup-manifest.json.sig"))) {
            assert!(assinatura_ok(&t, &s), "hosting/setup-manifest.json com a chave real");
        }
        let _ = assinar("x");
    }

    #[test]
    fn config() {
        let mut c = Config::default();
        assert_eq!(c, Config { nivel: 0, intervalo_s: 300, obrigatoria: true });
        c.set("auto_update", "9");
        c.set("auto_update_intervalo", "5");
        assert_eq!(c, Config { nivel: 2, intervalo_s: 60, obrigatoria: true });
        c.set("auto_update_intervalo", "999999");
        assert_eq!(c.intervalo_s, 3600);
    }

    #[test]
    fn manifesto_valido_e_invalidos() {
        let ok = r#"{"build":"20261216-1500-abc1234","size":29000000,"sha256":"EB26CD09BFE55E2C73538009269FB3840AF1A3876907540D89F054D7E1758DA7","arquivo":"sixm-core.bin"}"#;
        let m = parse_manifesto(ok).unwrap();
        assert_eq!(m.sha256, "eb26cd09bfe55e2c73538009269fb3840af1a3876907540d89f054d7e1758da7");
        assert!(parse_manifesto(&ok.replace("29000000", "10")).is_err());
        assert!(parse_manifesto(&ok.replace("sixm-core.bin", "../x")).is_err());
        assert!(parse_manifesto(&ok.replace("sixm-core.bin", "a/b")).is_err());
        assert!(parse_manifesto(&ok.replace("EB26", "ZZ26")).is_err());
        assert!(parse_manifesto("nao json").is_err());
        assert!(parse_manifesto(r#"{"build":"x"}"#).is_err());
    }

    #[test]
    fn urls() {
        assert_eq!(url_do_arquivo(MANIFESTO_URL, "sixm-core.bin"), "https://github.com/gustavobraulio723-prog/sixM/releases/download/core-latest/sixm-core.bin");
        assert_eq!(dividir_url("https://github.com/a/b?x=1").unwrap(), ("github.com".into(), 443, "/a/b?x=1".into()));
        assert_eq!(dividir_url("https://h:8443").unwrap(), ("h".into(), 8443, "/".into()));
        assert!(dividir_url("http://github.com/").is_err());
    }

    #[test]
    fn estado_ida_e_volta() {
        let e = Estado { aplicado: Some("aa".into()), confirmado: false, partidas: 1, ruim: vec!["bb".into()] };
        assert_eq!(Estado::de_texto(&e.para_texto()), e);
        assert!(Estado::de_texto("lixo").confirmado);
    }

    #[test]
    fn decisao_e_partida() {
        let m = manifesto_de(&pe_falso(&[1; 2_000_000]));
        let est = Estado::default();
        assert_eq!(decidir(Some(&m.sha256), &m, &est), Decisao::Atual);
        assert_eq!(decidir(Some("outro"), &m, &est), Decisao::Baixar);
        assert_eq!(decidir(None, &m, &est), Decisao::Baixar);
        let ruim = Estado { ruim: vec![m.sha256.clone()], ..Default::default() };
        assert_eq!(decidir(Some("outro"), &m, &ruim), Decisao::Ruim);
        let novo = Estado { aplicado: Some("aa".into()), confirmado: false, partidas: 0, ruim: vec![] };
        assert_eq!(na_partida(Some("aa"), &novo), Partida::Experimentando);
        assert_eq!(na_partida(Some("aa"), &Estado { partidas: 1, ..novo.clone() }), Partida::Reverter);
        assert_eq!(na_partida(Some("outro"), &novo), Partida::Normal);
        assert_eq!(na_partida(Some("aa"), &Estado { confirmado: true, ..novo }), Partida::Normal);
    }

    #[test]
    fn sanidade() {
        assert!(sanidade_core(&pe_falso(&[])).is_ok());
        assert!(sanidade_core(b"nada").is_err());
        let mut sem_export = pe_falso(&[]);
        sem_export[0x100] = b'X';
        assert!(sanidade_core(&sem_export).unwrap_err().contains("sixm_run"));
        let mut x86 = pe_falso(&[]);
        x86[0x84] = 0x4c;
        x86[0x85] = 0x01;
        assert!(sanidade_core(&x86).unwrap_err().contains("x64"));
    }

    fn gravar(dest: &Path, m: &Manifesto, corpo: &[u8]) -> Result<(), String> {
        let mut g = Gravador::novo(dest, m)?;
        for c in corpo.chunks(1000) {
            g.escrever(c)?;
        }
        g.fechar()
    }

    #[test]
    fn gravar_recusa_download_ruim_e_apaga() {
        let d = tmp("grava");
        let bytes = pe_falso(&[7; 2_000_000]);
        let m = manifesto_de(&bytes);
        let dest = d.join("novo");
        assert!(gravar(&dest, &m, &bytes).is_ok());
        assert_eq!(std::fs::read(&dest).unwrap(), bytes);
        // cortado
        assert!(gravar(&dest, &m, &bytes[..bytes.len() - 10]).unwrap_err().contains("esperava"));
        assert!(!dest.exists());
        // adulterado (mesmo tamanho)
        let mut adulterado = bytes.clone();
        adulterado[500_000] ^= 1;
        assert!(gravar(&dest, &m, &adulterado).unwrap_err().contains("SHA-256"));
        assert!(!dest.exists());
        // maior que o declarado
        let mut maior = bytes.clone();
        maior.push(0);
        assert!(gravar(&dest, &m, &maior).unwrap_err().contains("mais que"));
        let _ = std::fs::remove_file(&dest);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn verificar_baixa_troca_guarda_anterior_e_nao_repete() {
        let d = tmp("ciclo");
        let antigo = pe_falso(&[1; 2_000_000]);
        std::fs::write(d.join(NOME_CORE), &antigo).unwrap();
        let novo = pe_falso(&[2; 2_000_000]);
        let m = manifesto_de(&novo);
        let http = Falso { manifesto: json_de(&m), corpo: novo.clone(), pedidos: Default::default() };
        let mut est = carregar_estado(&d);
        let r = verificar(&http, &d, &mut est, false).unwrap();
        assert!(r.unwrap().contains("baixado e conferido"));
        assert_eq!(std::fs::read(d.join(NOME_CORE)).unwrap(), novo);
        assert_eq!(std::fs::read(d.join(NOME_ANTERIOR)).unwrap(), antigo);
        assert!(!d.join(NOME_NOVO).exists());
        assert_eq!(est.aplicado.as_deref(), Some(m.sha256.as_str()));
        assert!(!est.confirmado);
        assert_eq!(carregar_estado(&d), est);
        assert!(http.pedidos.borrow()[0].starts_with("https://raw.githubusercontent.com/gustavobraulio723-prog/sixM/main/hosting/setup-manifest.json?t="));
        assert!(http.pedidos.borrow()[2].starts_with("https://x.test/setup/mods/sixm-core.bin?v="));
        // segunda verificação: já em dia, não baixa de novo
        let antes = http.pedidos.borrow().len();
        assert_eq!(verificar(&http, &d, &mut est, false).unwrap(), None);
        assert_eq!(http.pedidos.borrow().len(), antes + 2, "lista + assinatura");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn verificar_nao_troca_se_o_download_nao_bate() {
        let d = tmp("ruim");
        let antigo = pe_falso(&[1; 2_000_000]);
        std::fs::write(d.join(NOME_CORE), &antigo).unwrap();
        let novo = pe_falso(&[2; 2_000_000]);
        let m = manifesto_de(&novo);
        let http = Falso { manifesto: json_de(&m), corpo: pe_falso(&[3; 2_000_000]), pedidos: Default::default() };
        let mut est = Estado::default();
        assert!(verificar(&http, &d, &mut est, false).is_err());
        assert_eq!(std::fs::read(d.join(NOME_CORE)).unwrap(), antigo);
        assert!(!d.join(NOME_NOVO).exists() && !d.join(NOME_ANTERIOR).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn reverter_devolve_o_anterior() {
        let d = tmp("reverte");
        std::fs::write(d.join(NOME_CORE), b"novo-ruim").unwrap();
        assert!(reverter(&d).is_err());
        std::fs::write(d.join(NOME_ANTERIOR), b"antigo-bom").unwrap();
        reverter(&d).unwrap();
        assert_eq!(std::fs::read(d.join(NOME_CORE)).unwrap(), b"antigo-bom");
        let _ = std::fs::remove_dir_all(&d);
    }

    struct Quebrado;
    impl Http for Quebrado {
        fn texto(&self, _: &str) -> Result<String, String> {
            Err("sem internet".into())
        }
        fn arquivo(&self, _: &str, _: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
            Err("sem internet".into())
        }
    }

    fn sem_espera(_: u32) {}

    #[test]
    fn verificar_forcado_baixa_ate_build_marcado_ruim_e_nao_deixa_reverter() {
        let d = tmp("forcado");
        std::fs::write(d.join(NOME_CORE), pe_falso(&[1; 2_000_000])).unwrap();
        let novo = pe_falso(&[2; 2_000_000]);
        let m = manifesto_de(&novo);
        let http = Falso { manifesto: json_de(&m), corpo: novo.clone(), pedidos: Default::default() };
        let mut est = Estado { ruim: vec![m.sha256.clone()], confirmado: true, ..Default::default() };
        assert!(verificar(&http, &d, &mut est, false).is_err(), "sem forcar, build ruim nao volta");
        assert!(verificar(&http, &d, &mut est, true).unwrap().is_some(), "forcado baixa");
        assert_eq!(std::fs::read(d.join(NOME_CORE)).unwrap(), novo);
        assert!(est.confirmado, "com versao obrigatoria nunca fica pendente de reverter");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn gate_liberado_quando_roda_o_oficial() {
        let d = tmp("g-ok");
        let oficial = pe_falso(&[7; 2_000_000]);
        let m = manifesto_de(&oficial);
        std::fs::write(d.join(NOME_CORE), &oficial).unwrap();
        let http = Falso { manifesto: json_de(&m), corpo: Vec::new(), pedidos: Default::default() };
        assert_eq!(garantir_versao(&http, &d, Some(&m.sha256), 3, &sem_espera), Gate::Liberado { build: "t1".into(), extras: vec![] });
        // sem saber o arquivo em execucao (sixm-play) vale o da pasta
        assert_eq!(garantir_versao(&http, &d, None, 3, &sem_espera), Gate::Liberado { build: "t1".into(), extras: vec![] });
        assert_eq!(http.pedidos.borrow().len(), 4, "so leu lista + assinatura (2x), nao baixou nada");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn gate_baixa_o_oficial_quando_a_versao_e_outra() {
        let d = tmp("g-baixa");
        let antigo = pe_falso(&[1; 2_000_000]);
        let oficial = pe_falso(&[2; 2_000_000]);
        let m = manifesto_de(&oficial);
        std::fs::write(d.join(NOME_CORE), &antigo).unwrap();
        let http = Falso { manifesto: json_de(&m), corpo: oficial.clone(), pedidos: Default::default() };
        let antigo_sha = hex(&Sha256::digest(&antigo));
        assert_eq!(garantir_versao(&http, &d, Some(&antigo_sha), 3, &sem_espera), Gate::Atualizado { build: "t1".into(), baixou: true, extras: vec![] });
        assert_eq!(std::fs::read(d.join(NOME_CORE)).unwrap(), oficial);
        assert!(carregar_estado(&d).confirmado);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn gate_pede_reload_quando_o_oficial_ja_esta_na_pasta_mas_roda_outro() {
        let d = tmp("g-reload");
        let oficial = pe_falso(&[2; 2_000_000]);
        let m = manifesto_de(&oficial);
        std::fs::write(d.join(NOME_CORE), &oficial).unwrap();
        let http = Falso { manifesto: json_de(&m), corpo: Vec::new(), pedidos: Default::default() };
        assert_eq!(garantir_versao(&http, &d, Some("aa"), 3, &sem_espera), Gate::Atualizado { build: "t1".into(), baixou: false, extras: vec![] });
        assert_eq!(http.pedidos.borrow().len(), 2, "nao baixou de novo");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn gate_bloqueia_sem_internet_com_tentativas() {
        let d = tmp("g-offline");
        std::fs::write(d.join(NOME_CORE), pe_falso(&[1; 2_000_000])).unwrap();
        let esperas = std::cell::Cell::new(0);
        let r = garantir_versao(&Quebrado, &d, None, 3, &|_| esperas.set(esperas.get() + 1));
        assert!(matches!(&r, Gate::Bloqueado(t) if t.contains("sem internet")), "{r:?}");
        assert_eq!(esperas.get(), 2, "3 tentativas = 2 esperas");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn gate_bloqueia_se_o_download_nao_bate_e_nao_troca_o_arquivo() {
        let d = tmp("g-corrompido");
        let antigo = pe_falso(&[1; 2_000_000]);
        std::fs::write(d.join(NOME_CORE), &antigo).unwrap();
        let m = manifesto_de(&pe_falso(&[2; 2_000_000]));
        let http = Falso { manifesto: json_de(&m), corpo: pe_falso(&[3; 2_000_000]), pedidos: Default::default() };
        let r = garantir_versao(&http, &d, None, 2, &sem_espera);
        assert!(matches!(&r, Gate::Bloqueado(t) if t.contains("SHA-256")), "{r:?}");
        assert_eq!(std::fs::read(d.join(NOME_CORE)).unwrap(), antigo);
        assert!(!d.join(NOME_NOVO).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn gate_bloqueia_com_manifesto_invalido() {
        let d = tmp("g-manifesto");
        let http = Falso { manifesto: "{\"build\":\"x\"}".into(), corpo: Vec::new(), pedidos: Default::default() };
        assert!(matches!(garantir_versao(&http, &d, None, 1, &sem_espera), Gate::Bloqueado(_)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn config_versao_obrigatoria() {
        let mut c = Config::default();
        assert!(c.obrigatoria && c.nivel_efetivo() == 2, "padrao LIGADA (pedido do dono)");
        c.set("versao_obrigatoria", "0");
        assert!(!c.obrigatoria && c.nivel_efetivo() == 0);
        c.set("auto_update", "1");
        assert_eq!(c.nivel_efetivo(), 1);
        c.set("versao_obrigatoria", "1");
        assert!(c.obrigatoria);
    }

    /// Http falso com vários arquivos por nome (lista + assinatura + downloads).
    struct Varios {
        lista: String,
        arquivos: Vec<(String, Vec<u8>)>,
        pedidos: std::cell::RefCell<Vec<String>>,
    }
    impl Http for Varios {
        fn texto(&self, url: &str) -> Result<String, String> {
            self.pedidos.borrow_mut().push(url.to_string());
            if url.split('?').next().unwrap_or("").ends_with(".sig") {
                return Ok(assinar(&self.lista));
            }
            Ok(self.lista.clone())
        }
        fn arquivo(&self, url: &str, pedaco: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
            self.pedidos.borrow_mut().push(url.to_string());
            let caminho = url.split('?').next().unwrap_or("");
            let (_, corpo) = self.arquivos.iter().find(|(n, _)| caminho.ends_with(&format!("/mods/{n}"))).ok_or("404")?;
            for c in corpo.chunks(1000) {
                pedaco(c)?;
            }
            Ok(())
        }
    }

    fn lista_com(core: &[u8], extras: &[(&str, &[u8])]) -> String {
        let f = |p: &str, b: &[u8]| serde_json::json!({"path": p, "size": b.len(), "sha256": hex(&Sha256::digest(b))});
        let mut files = vec![f("mods/sixm-core.bin", core), f("mods/sixm_client.dll", b"loader"), f("mods/sixm.ini", b"ini"), f("vodka.exe", b"jogo")];
        files.extend(extras.iter().map(|(n, b)| f(&format!("mods/{n}"), b)));
        serde_json::json!({"manifestVersion": 2, "version": "t1", "baseUrl": "https://x.test/setup/", "files": files}).to_string()
    }

    #[test]
    fn lista_traz_os_extras_e_deixa_loader_e_ini_de_fora() {
        let core = pe_falso(&[1; 2_000_000]);
        let m = parse_lista(&lista_com(&core, &[("multisix-nui.exe", b"nui"), ("sixm_voice.dll", b"voz"), ("WebView2Loader.dll", b"wv")])).unwrap();
        let nomes: Vec<_> = m.extras.iter().map(|e| e.nome.as_str()).collect();
        assert_eq!(nomes, ["multisix-nui.exe", "sixm_voice.dll", "WebView2Loader.dll"]);
        assert!(m.extras[0].url.starts_with("https://x.test/setup/mods/multisix-nui.exe?v="));
        assert!(parse_lista(&lista_com(&core, &[("../x.exe", b"x")])).is_err(), "nome perigoso recusado");
        // a lista publicada de verdade tem os tres
        let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../hosting/setup-manifest.json");
        if let Ok(t) = std::fs::read_to_string(raiz) {
            let m = parse_lista(&t).unwrap();
            for n in ["multisix-nui.exe", "sixm_voice.dll", "WebView2Loader.dll"] {
                assert!(m.extras.iter().any(|e| e.nome == n), "{n} na lista real");
            }
        }
    }

    #[test]
    fn gate_atualiza_o_nui_mesmo_com_o_core_em_dia() {
        // o caso do v113c: core novo, multisix-nui.exe velho
        let d = tmp("g-extras");
        let core = pe_falso(&[7; 2_000_000]);
        std::fs::write(d.join(NOME_CORE), &core).unwrap();
        std::fs::write(d.join("multisix-nui.exe"), b"nui velho").unwrap();
        std::fs::write(d.join("sixm_voice.dll"), b"voz").unwrap();
        let lista = lista_com(&core, &[("multisix-nui.exe", b"nui novo"), ("sixm_voice.dll", b"voz"), ("WebView2Loader.dll", b"wv")]);
        let http = Varios { lista, arquivos: vec![("multisix-nui.exe".into(), b"nui novo".to_vec()), ("WebView2Loader.dll".into(), b"wv".to_vec())], pedidos: Default::default() };
        let sha = hex(&Sha256::digest(&core));
        let r = garantir_versao(&http, &d, Some(&sha), 1, &sem_espera);
        assert_eq!(r, Gate::Liberado { build: "t1".into(), extras: vec!["multisix-nui.exe".into(), "WebView2Loader.dll".into()] });
        assert_eq!(std::fs::read(d.join("multisix-nui.exe")).unwrap(), b"nui novo");
        assert_eq!(std::fs::read(d.join("WebView2Loader.dll")).unwrap(), b"wv");
        assert!(!d.join("multisix-nui.exe.novo").exists());
        // segunda vez: nada a baixar
        let antes = http.pedidos.borrow().len();
        assert_eq!(garantir_versao(&http, &d, Some(&sha), 1, &sem_espera), Gate::Liberado { build: "t1".into(), extras: vec![] });
        assert_eq!(http.pedidos.borrow().len(), antes + 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn extra_corrompido_bloqueia_e_nao_troca() {
        let d = tmp("g-extra-ruim");
        let core = pe_falso(&[7; 2_000_000]);
        std::fs::write(d.join(NOME_CORE), &core).unwrap();
        std::fs::write(d.join("multisix-nui.exe"), b"nui velho").unwrap();
        let lista = lista_com(&core, &[("multisix-nui.exe", b"nui novo")]);
        let http = Varios { lista, arquivos: vec![("multisix-nui.exe".into(), b"nui NOVO".to_vec())], pedidos: Default::default() };
        let r = garantir_versao(&http, &d, None, 2, &sem_espera);
        assert!(matches!(&r, Gate::Bloqueado(t) if t.contains("multisix-nui.exe") && t.contains("SHA-256")), "{r:?}");
        assert_eq!(std::fs::read(d.join("multisix-nui.exe")).unwrap(), b"nui velho");
        assert!(!d.join("multisix-nui.exe.novo").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn verificar_tambem_troca_os_extras() {
        let d = tmp("v-extras");
        let core = pe_falso(&[7; 2_000_000]);
        std::fs::write(d.join(NOME_CORE), &core).unwrap();
        let lista = lista_com(&core, &[("multisix-nui.exe", b"nui novo")]);
        let http = Varios { lista, arquivos: vec![("multisix-nui.exe".into(), b"nui novo".to_vec())], pedidos: Default::default() };
        let mut est = Estado::default();
        assert!(verificar(&http, &d, &mut est, true).unwrap().unwrap().contains("multisix-nui.exe"));
        assert_eq!(verificar(&http, &d, &mut est, true).unwrap(), None);
        assert_eq!(atualizar_extras(&http, &d).unwrap(), Vec::<String>::new());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn trocar_arquivo_substitui() {
        let d = tmp("troca");
        std::fs::write(d.join("a.novo"), b"novo").unwrap();
        std::fs::write(d.join("a"), b"velho").unwrap();
        trocar_arquivo(&d.join("a.novo"), &d.join("a")).unwrap();
        assert_eq!(std::fs::read(d.join("a")).unwrap(), b"novo");
        assert!(!d.join("a.novo").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
