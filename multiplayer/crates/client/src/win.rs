//! Windows side: DLL entry, safe process-memory reads, game image lookup, probe loop.
//! The DLL is loaded by the layer's mods loader before the game image is mapped,
//! so the worker thread waits for the image to appear.

use crate::game::{self, BUILD};
use crate::mem::Mem;
use crate::cmd::{self, Command};
use crate::link::{self, Link};
use crate::{blip, combat, cru, dev, entrada, hook, net, pe, probe, puppet, voz};
use std::ffi::c_void;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

#[repr(C)]
struct Mbi {
    base: usize,
    alloc_base: usize,
    alloc_protect: u32,
    partition: u16,
    _pad: u16,
    size: usize,
    state: u32,
    protect: u32,
    ty: u32,
    _pad2: u32,
}

const MEM_COMMIT: u32 = 0x1000;
const MEM_IMAGE: u32 = 0x100_0000;
const DLL_PROCESS_ATTACH: u32 = 1;
const DLL_PROCESS_DETACH: u32 = 0;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn ReadProcessMemory(p: *mut c_void, addr: *const c_void, buf: *mut c_void, n: usize, got: *mut usize) -> i32;
    fn VirtualQuery(addr: *const c_void, mbi: *mut Mbi, len: usize) -> usize;
    fn GetModuleFileNameW(m: *mut c_void, buf: *mut u16, n: u32) -> u32;
    fn WriteProcessMemory(p: *mut c_void, addr: *mut c_void, buf: *const c_void, n: usize, done: *mut usize) -> i32;
}

static MODULE: AtomicUsize = AtomicUsize::new(0);

/// Reads this process through ReadProcessMemory, so a bad pointer is a failed read, not a crash.
pub(crate) struct SelfMem;

impl Mem for SelfMem {
    fn read(&self, addr: u64, out: &mut [u8]) -> bool {
        let mut got = 0usize;
        // SAFETY: the kernel validates the source range; `out` is a valid buffer of that length.
        let ok = unsafe {
            ReadProcessMemory(GetCurrentProcess(), addr as *const c_void, out.as_mut_ptr().cast(), out.len(), &mut got)
        };
        ok != 0 && got == out.len()
    }
}

/// Personagem freemode / fixo / história (modelo.rs). Lê a lista de modelos de ped no cliente (não no gancho).
fn pedir_jogador(mem: &dyn crate::mem::Mem, base: u64, j: crate::modelo::Jogador, semente: u64) -> String {
    use crate::modelo::{vivo, Jogador, Pedido};
    if let Err(e) = hook::install(base) {
        return format!("script hook failed: {e}");
    }
    match j {
        Jogador::Padrao | Jogador::Historia => {
            vivo::ligar();
            format!("historia ({})", vivo::pedir(Pedido::Voltar))
        }
        Jogador::Fixo(h) => {
            vivo::ligar();
            vivo::pedir(Pedido::Trocar { modelo: h, roupa: Vec::new() })
        }
        Jogador::Auto => {
            let regs = crate::modelo::modelos_ped(mem, base);
            let c = crate::modelo::candidatos_auto(&regs, &[], semente, 16);
            if c.is_empty() {
                return format!("freemode: nenhum modelo de ped lido da lista do jogo ({} lidos); fica o da historia", regs.len());
            }
            vivo::ligar();
            format!("freemode: {} modelos de ped registrados, {} candidatos; {}", regs.len(), c.len(), vivo::pedir(Pedido::Auto(c)))
        }
    }
}

/// Pedidos de câmera dos client_script (camera.rs). Sem `camera = 1` (ou parado) só vira log.
fn pedir_camera(pedidos: &[crate::camera::Pedido], log: &mut Log) {
    for p in pedidos {
        if crate::camera::vivo::pronto() {
            crate::camera::vivo::pedir(p.clone());
        } else if !matches!(p, crate::camera::Pedido::Parar { .. }) {
            log.line(&format!("camera: {} ignorado (camera = 0 ou parado)", p.descrever()));
        }
    }
}

fn dll_path() -> PathBuf {
    let mut buf = [0u16; 1024];
    // SAFETY: valid buffer; MODULE is this DLL's handle from DllMain.
    let n = unsafe { GetModuleFileNameW(MODULE.load(Ordering::Acquire) as *mut c_void, buf.as_mut_ptr(), buf.len() as u32) };
    PathBuf::from(String::from_utf16_lossy(&buf[..n as usize]))
}

fn dll_dir() -> PathBuf {
    dll_path().parent().map(|p| p.to_path_buf()).unwrap_or_default()
}

/// Versão obrigatória (`versao_obrigatoria`, padrão LIGADA; crate `sixm-update`, `garantir_versao`): roda antes de tudo,
/// antes de achar o jogo, de ler qualquer configuração de rede ou de instalar qualquer gancho.
/// `Some(true)` = o arquivo oficial foi posto em `sixm-core.bin`, recarregar. `None` = pode seguir.
/// Se não der para ficar na versão oficial, mostra o aviso e FECHA o jogo (nunca volta).
fn portao_versao(cfg: &sixm_update::Config, dir: &std::path::Path, log: &mut Log) -> Option<bool> {
    if !cfg.obrigatoria {
        log.line("versao: versao_obrigatoria = 0 (desligada no sixm.ini); este cliente NAO e conferido com o oficial");
        return None;
    }
    let rodando = sixm_update::sha_do_arquivo(&dll_path());
    if let Some(sha) = &rodando {
        crate::lv::definir_build(sha);
    }
    let espera = |i: u32| std::thread::sleep(Duration::from_secs([2u64, 4, 8, 15, 30, 30, 30][i.min(6) as usize]));
    let marca = dir.join("sixm-gate.txt");
    let pid = std::process::id();
    match sixm_update::garantir_versao(&sixm_update::winhttp::WinHttp, dir, rodando.as_deref(), 8, &espera) {
        sixm_update::Gate::Liberado { build, extras } => {
            let _ = std::fs::remove_file(&marca);
            log.line(&format!("versao: este cliente e o oficial (build {build})"));
            if !extras.is_empty() {
                log.line(&format!("versao: arquivos que andam com o core atualizados: {}", extras.join(", ")));
            }
            None
        }
        sixm_update::Gate::Atualizado { build, baixou, extras } => {
            if !extras.is_empty() {
                log.line(&format!("versao: arquivos que andam com o core atualizados: {}", extras.join(", ")));
            }
            // Trava contra laço: se depois de 3 recargas ainda roda outro arquivo, o loader não está carregando o novo.
            let n = std::fs::read_to_string(&marca)
                .ok()
                .and_then(|t| {
                    let (p, n) = t.trim().split_once(' ')?;
                    (p.parse::<u32>().ok()? == pid).then(|| n.parse::<u32>().ok()).flatten()
                })
                .unwrap_or(0);
            if n >= 3 {
                bloquear_jogo(dir, log, &format!("o jogo continua rodando um cliente diferente do oficial (build {build}) mesmo depois de {n} recargas"));
            }
            let _ = std::fs::write(&marca, format!("{pid} {}", n + 1));
            log.line(&format!("versao: este cliente NAO e o oficial (build {build}); {}; recarregando", if baixou { "baixei o oficial" } else { "o oficial ja estava na pasta" }));
            Some(true)
        }
        sixm_update::Gate::Bloqueado(motivo) => bloquear_jogo(dir, log, &motivo),
    }
}

/// Aviso na tela e fim do processo do jogo. Não retorna.
fn bloquear_jogo(dir: &std::path::Path, log: &mut Log, motivo: &str) -> ! {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn TerminateProcess(process: *mut c_void, code: u32) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
    }
    log.line(&format!("versao: BLOQUEADO: {motivo}. O jogo sera fechado."));
    let _ = std::fs::write(dir.join("sixm-bloqueio.txt"), format!("{motivo}\r\n"));
    let texto = format!(
        "O 6M so abre com a versao mais nova, e nao consegui deixar o jogo nela.\n\n{motivo}\n\nO jogo vai fechar em 15 segundos. Confira a internet e abra de novo: o 6M baixa a versao certa sozinho."
    );
    let wide = |s: &str| std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    std::thread::spawn(move || {
        let (t, c) = (wide(&texto), wide("6M - versao desatualizada"));
        // SAFETY: strings NUL-terminated and alive for the call; 0x1010 = MB_ICONERROR | MB_SYSTEMMODAL.
        unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), 0x1010) };
    });
    std::thread::sleep(Duration::from_secs(15));
    // SAFETY: GetCurrentProcess is a pseudo handle; TerminateProcess on ourselves ends the game without running detach code that could hang.
    unsafe { TerminateProcess(GetCurrentProcess(), 1) };
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

struct Log {
    file: Option<File>,
    start: Instant,
    /// Lines written so far (perf line: log volume).
    lines: u64,
}

impl Log {
    fn line(&mut self, text: &str) {
        self.lines += 1;
        if let Some(f) = &mut self.file {
            let _ = writeln!(f, "[{:>8.2}s] {}", self.start.elapsed().as_secs_f64(), text);
            let _ = f.flush();
        }
    }
}

enum Found {
    Game(u64),
    /// A large image that looks like a game executable but is another build.
    OtherBuild(u64, (u32, u32)),
    Nothing,
}

fn find_game_image(mem: &SelfMem) -> Found {
    let mut other = Found::Nothing;
    let mut addr = 0x1_0000usize;
    // SAFETY: Mbi matches MEMORY_BASIC_INFORMATION on x64; zeroed is a valid value.
    let mut m: Mbi = unsafe { std::mem::zeroed() };
    while addr < 0x7FFF_FFFF_0000
        && unsafe { VirtualQuery(addr as *const c_void, &mut m, size_of::<Mbi>()) } != 0
    {
        if m.state == MEM_COMMIT && m.ty == MEM_IMAGE && m.base == m.alloc_base {
            if let Some(id) = pe::image_id(mem, m.base as u64) {
                if id == (BUILD.timestamp, BUILD.size_of_image) {
                    return Found::Game(m.base as u64);
                }
                // Same heuristic size floor the layer uses: nothing else it maps is this big.
                if id.1 >= 0x400_0000 && id.1 < 0x1000_0000 {
                    other = Found::OtherBuild(m.base as u64, id);
                }
            }
        }
        let next = m.base.saturating_add(m.size.max(0x1000));
        if next <= addr {
            break;
        }
        addr = next;
    }
    other
}

const SAMPLE_EVERY: Duration = Duration::from_millis(500);
const MAX_SAMPLES: u32 = 240;

/// Hand-over file: first line the process id, then one `cell0 cell1` (hex) line per created ped.
/// A file from another process (an earlier game session) gives nothing.
fn parse_handover(text: &str, pid: u32) -> Vec<(u64, u64)> {
    let mut lines = text.lines();
    if lines.next().and_then(|l| l.trim().parse::<u32>().ok()) != Some(pid) {
        return Vec::new();
    }
    lines
        .filter_map(|l| {
            let (a, b) = l.trim().split_once(' ')?;
            Some((u64::from_str_radix(a, 16).ok()?, u64::from_str_radix(b, 16).ok()?))
        })
        .filter(|e| *e != (0, 0))
        .take(64)
        .collect()
}

/// Returns true when the console asked for a reload (the loader then starts the newest client).
static PLANO_B_GRAVADO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn run(generation: u32) -> bool {
    let dir = dll_dir();
    let path = dir.join("sixm-client.log");
    // The first client of a game session starts a new log; a reloaded one continues it.
    let file = if generation == 0 { File::create(&path).ok() } else { std::fs::OpenOptions::new().create(true).append(true).open(&path).ok() };
    let mut log = Log { file, start: Instant::now(), lines: 0 };
    log.line(&format!(
        "sixm-client {} (load {generation}, built {}) loaded. Expecting game build {}",
        env!("CARGO_PKG_VERSION"),
        option_env!("SIXM_BUILD_TAG").unwrap_or("untagged"),
        BUILD.version
    ));
    let mem = SelfMem;
    // O dono do servidor manda (servidor_cfg.rs): a última config recebida vem DEPOIS do ini do jogador e ganha.
    let ini_jogador = std::fs::read_to_string(dir.join("sixm.ini")).unwrap_or_default();
    let ini_servidor = std::fs::read_to_string(dir.join(crate::servidor_cfg::ARQUIVO)).ok();
    if ini_servidor.is_some() {
        log.line("servidor_cfg: usando a config do dono do servidor (sixm-servidor.ini), por cima do sixm.ini");
    }
    #[allow(unused_mut)]
    let mut cfg = net::parse_ini(&crate::servidor_cfg::juntar(&ini_jogador, ini_servidor.as_deref()));
    // v90c plano B (primeira.rs): a abertura anterior ficou preta sem nunca liberar o jogador.
    let plano_b = dir.join(crate::primeira::PLANO_B_ARQUIVO);
    if plano_b.exists() && cfg.server.is_some() {
        // v189: com servidor o plano B nunca liga (ligava por engano: qualquer tela preta de morte/teleporte depois
        // de 45 s armava o plano B, e a abertura seguinte nunca achava o jogador e nunca conectava)
        let _ = std::fs::remove_file(&plano_b);
        log.line("plano B: arquivo achado e IGNORADO (ha servidor configurado); apagado");
    } else if plano_b.exists() {
        let _ = std::fs::remove_file(&plano_b);
        cfg.proprio.sem_save = false;
        crate::cru::vivo::PORTA_FECHADA.store(true, std::sync::atomic::Ordering::Release);
        log.line("plano B: abertura anterior ficou na tela preta; agora SEM patch sem_save (jogo novo, prologo) e lista branca recusando desde o inicio; arquivo apagado (so esta abertura)");
    }
    if let Some(recarregar) = portao_versao(&cfg.atualizar, &dir, &mut log) {
        return recarregar;
    }
    // Discord Rich Presence (discord.rs): thread própria; o laço só guarda "carregando" e escreve as linhas no log
    log.line(&crate::discord::iniciar(&cfg.discord, cfg.server));

    let deadline = Instant::now() + Duration::from_secs(1800);
    let mut warned_other = false;
    let base = loop {
        match find_game_image(&mem) {
            Found::Game(b) => break b,
            Found::OtherBuild(b, id) if !warned_other => {
                warned_other = true;
                log.line(&format!(
                    "image at {b:#x} has id {:08x}-{:x}, not the supported build {:08x}-{:x}; still waiting",
                    id.0, id.1, BUILD.timestamp, BUILD.size_of_image
                ));
            }
            _ => {}
        }
        if Instant::now() > deadline {
            log.line("game image not found after 30 minutes; giving up");
            return false;
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    log.line(&format!("game image found at {base:#x} (build id matches)"));

    log.line(&format!(
        "config: server {}, name {:?}, protocol {:?}, probe {}, puppets {}, spawn {}, walk {}, combat {}",
        cfg.server.map_or("not set".to_string(), |a| a.to_string()),
        cfg.name,
        cfg.protocol,
        cfg.probe,
        cfg.puppets,
        cfg.spawn,
        cfg.walk,
        cfg.combat
    ));
    puppet::enable_appearance(cfg.look.modelo);
    puppet::enable_calm(cfg.look.calmo);
    puppet::enable_invincible(cfg.look.invencivel);
    puppet::enable_dress(cfg.look.vestir);
    puppet::enable_tags(cfg.look.nomes, cfg.look.nomes_altura);
    puppet::enable_smooth(cfg.look.suave);
    crate::modelo::vivo::configurar(&cfg.modelo);
    if cfg.modelo != crate::modelo::Config::default() {
        log.line(&format!("config: modelo {:?} (modelo.rs; experimental, nunca rodou no jogo)", cfg.modelo));
    }
    log.line(&format!(
        "config: onesync {} (onesync_ocupados {}); perf line every 10 s {}",
        if cfg.onesync.ligado { "on" } else { "off" },
        cfg.onesync.ocupados as u8,
        if cfg.perf { "on" } else { "off (perf = 0)" }
    ));
    if cfg.look != net::LookConfig::default() {
        log.line(&format!("config: aparencia {:?} (look.rs; experimental, never run in the game)", cfg.look));
    }
    for l in &cfg.branco_log {
        log.line(l);
    }
    if cfg.entrada != entrada::Mode::Off {
        log.line(&format!("config: entrada {:?}, entrada_pos {:?} (experimental, never run in the game)", cfg.entrada, cfg.entrada_pos));
    }
    if cfg.entrada_sessao != entrada::SessionMode::Off {
        log.line(&format!("config: entrada_sessao {:?} (measured in the file, not tested in the game)", cfg.entrada_sessao));
    }
    if cfg.probe {
        run_probe(&mem, base, &dir, &mut log);
    }
    if game::PED_POSITION.is_none() {
        log.line("position layout is not set in this build of the client: network sync is off.");
        return false;
    }
    // Peds created by the previous client of this same game process (same pid) are reused.
    let handover = dir.join("sixm-peds.txt");
    let pid = std::process::id();
    if generation > 0 {
        let peds = std::fs::read_to_string(&handover).map(|t| parse_handover(&t, pid)).unwrap_or_default();
        if !peds.is_empty() {
            log.line(&format!("inherited {} created ped(s) from the previous client", peds.len()));
            puppet::inherit(&peds);
        }
    }
    run_sync(&mem, base, &cfg, &dir, &mut log);
    let peds = puppet::created_peds();
    let mut text = format!("{pid}\n");
    for (a, b) in &peds {
        text.push_str(&format!("{a:x} {b:x}\n"));
    }
    if std::fs::write(&handover, text).is_ok() {
        log.line(&format!("reload: handed over {} created ped(s)", peds.len()));
    }
    // Only a reload request ends the sync loop. Leave the game as we found it.
    crate::tela::win::uninstall();
    cru::vivo::ligar(false);
    if let Some(l) = cru::vivo::soltar() {
        log.line(&l);
    }
    blip::vivo::ligar(false);
    crate::icones::vivo::ligar(false);
    crate::historia_save::vivo::parar();
    crate::mundo_vazio::vivo::parar();
    crate::mapa_inteiro::vivo::parar();
    dev::vivo::ligar(false);
    crate::zerado::vivo::ligar(false);
    crate::morte::vivo::ligar(false);
    crate::armas::vivo::ligar(false);
    for l in crate::nomelongo::vivo::restaurar() {
        log.line(&l);
    }
    if let Some(l) = crate::autosave::vivo::restaurar() {
        log.line(&l);
    }
    if let Some(l) = crate::opcoes::vivo::restaurar(&mem) {
        log.line(&l);
    }
    for l in crate::proprio::vivo::restaurar_fade() {
        log.line(&l);
    }
    for l in crate::proprio::vivo::restaurar() {
        log.line(&l);
    }
    if let Some(l) = crate::inimigos::vivo::restaurar(&SelfMem) {
        log.line(&l);
    }
    if let Some(l) = crate::atividades::vivo::restaurar(&SelfMem) {
        log.line(&l);
    }
    if let Some(l) = crate::atividades::vivo::restaurar_blips(&SelfMem) {
        log.line(&l);
    }
    if let Some(l) = crate::atividades::vivo::restaurar_ui(&SelfMem) {
        log.line(&l);
    }
    crate::clima::vivo::ligar(false);
    crate::camera::vivo::ligar(false);
    crate::hud::vivo::ligar(false);
    crate::pausa::vivo::desligar();
    // v155: reload não é queda: a guarda da troca do protagonista sai (o cliente novo leria como "caiu na troca")
    if let Some(l) = crate::protagonista::vivo::soltar_ao_sair("reload") {
        log.line(&l);
    }
    for l in crate::esc::vivo::desligar() {
        log.line(&l);
    }
    puppet::enable(false);
    match hook::uninstall() {
        Ok(()) => log.line("reload: script hook removed; handing over to the new client"),
        Err(e) => log.line(&format!("reload: could not remove the script hook ({e}); the new client will not be able to install its own")),
    }
    std::thread::sleep(Duration::from_millis(300));
    true
}

/// v145: copia cada `saves*/**/SettingsProfileSettings*/vN/0` para `mods/perfil-<pasta>-vN.bin` (uma vez por arquivo).
fn copiar_perfis(raiz: &std::path::Path, dir: &std::path::Path) -> Vec<String> {
    let mut log = Vec::new();
    let Ok(rd) = std::fs::read_dir(raiz) else { return log };
    for s in rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("saves")) {
        let pasta = s.file_name().to_string_lossy().to_string();
        let mut pilha = vec![s.path()];
        let mut n = 0;
        while let Some(p) = pilha.pop() {
            n += 1;
            if n > 200 {
                break;
            }
            let Ok(rd) = std::fs::read_dir(&p) else { continue };
            for e in rd.flatten() {
                let ep = e.path();
                if !ep.is_dir() {
                    continue;
                }
                let nome = e.file_name().to_string_lossy().to_string();
                if nome.starts_with("SettingsProfileSettings") {
                    for v in std::fs::read_dir(&ep).into_iter().flatten().flatten() {
                        let vn = v.file_name().to_string_lossy().to_string();
                        let origem = v.path().join("0");
                        let destino = dir.join(format!("perfil-{pasta}-{vn}.bin"));
                        if origem.is_file() && !destino.exists() {
                            match std::fs::copy(&origem, &destino) {
                                Ok(b) => log.push(format!("perfil: copiei {} ({b} bytes) de {pasta}", destino.display())),
                                Err(er) => log.push(format!("perfil: nao copiei {}: {er}", origem.display())),
                            }
                        }
                    }
                } else {
                    pilha.push(ep);
                }
            }
        }
    }
    log
}

fn run_probe(mem: &SelfMem, base: u64, dir: &std::path::Path, log: &mut Log) {
    let mut out = match File::create(dir.join("sixm-probe.bin")) {
        Ok(f) => f,
        Err(e) => {
            log.line(&format!("cannot create sixm-probe.bin: {e}"));
            return;
        }
    };
    let _ = out.write_all(probe::MAGIC);
    let mut had_player = false;
    let mut taken = 0u32;
    let t0 = Instant::now();
    while taken < MAX_SAMPLES {
        std::thread::sleep(SAMPLE_EVERY);
        match probe::sample(mem, base) {
            Some(s) => {
                if !had_player {
                    had_player = true;
                    log.line(&format!(
                        "probe: local player ped at {:#x}, handle {:#010x}; recording {} samples (2 per second)",
                        s.ped.addr, s.ped.handle, MAX_SAMPLES
                    ));
                }
                let rec = probe::encode(t0.elapsed().as_millis() as u64, &s);
                if out.write_all(&rec).and_then(|_| out.flush()).is_err() {
                    log.line("write to sixm-probe.bin failed; stopping probe");
                    return;
                }
                taken += 1;
            }
            None => had_player = false,
        }
    }
    log.line("probe finished: sixm-probe.bin is complete");
}

const TICK: Duration = Duration::from_millis(50);
const RECONNECT_EVERY: Duration = Duration::from_secs(5);
const SERVER_SILENCE: Duration = Duration::from_secs(8);

/// What the game shows for the local player's combat state, read on a script thread.
/// Uses PLAYER_PED_ID and IS_ENTITY_DEAD (both called live). Health and armour are read only when
/// `game::combat` has them switched on, which it does not until they are measured.
/// The last combat reading taken on a script tick (`combat::vivo`), scaled for the server.
/// Err when there is none or it is older than 3 s (menu, loading, or no script tick).
fn read_combat(server_max_health: i32) -> Result<(combat::Reading, [u64; 2]), String> {
    let Some(b) = combat::vivo::ultima() else {
        return Err("no reading from the script tick yet".into());
    };
    let age = b.at.elapsed();
    if age > Duration::from_secs(3) {
        return Err(format!("the last script-tick reading is {} s old", age.as_secs()));
    }
    let health = match (b.health, b.max, game::combat::HEALTH_DEAD_AT) {
        (Some(raw), Some(max), Some(dead_at)) => combat::to_server_health(raw, max, dead_at, server_max_health),
        _ => None,
    };
    Ok((combat::Reading { dead: Some(b.dead), health, armor: b.armor, weapon: None }, b.ent))
}

/// Reads the local ped position 20 times per second, sends it to the server
/// when one is configured, and logs what it sees. Read-only towards the game.
fn run_sync(mem: &SelfMem, base: u64, cfg: &net::Config, dir: &std::path::Path, log: &mut Log) {
    crate::menu::LIGADO.store(cfg.menu_limpo, Ordering::Release);
    let mut session: Option<Box<dyn Link>> = None;
    let mut next_connect = Instant::now();
    let mut prev: Option<([f64; 3], Instant)> = None;
    let mut had_player = false;
    let mut next_pos_log = Instant::now();
    let started = Instant::now();
    let mut remote_names: Vec<String> = Vec::new();
    // A command file left over from an earlier run must not run again on this start.
    let mut last_seq = std::fs::read_to_string(dir.join("sixm-cmd.txt"))
        .ok()
        .and_then(|t| t.split_whitespace().next().and_then(|s| s.parse::<u64>().ok()))
        .unwrap_or(0);
    log.line(&format!("console ready; commands must have a number above {last_seq}"));
    // Auto-update (atualizar.rs): thread própria; o cliente só lê o log dela e o pedido de reload.
    let atualizador = crate::atualizar::iniciar(&cfg.atualizar, dir);
    // conta: licença do launcher (%APPDATA%), senha de uma vez só do sixm-play, personagem do ini
    let appdata = std::env::var_os("APPDATA").map(std::path::PathBuf::from);
    // v145: copia (só leitura na origem) os saves de configurações do jogo para a pasta mods, para descobrir onde o
    // jogo guarda "brilho já configurado" (comparar a cópia de antes e a de depois). Não muda nada no jogo.
    if let Some(ad) = appdata.as_ref() {
        for l in copiar_perfis(&ad.join("app.skuza.vodka").join("data").join("7952987A"), &dir) {
            log.line(&l);
        }
    }
    let creds = crate::conta::credentials(appdata.as_deref(), &dir.join("sixm-senha.txt"));
    let mut conta = crate::conta::Conta::new(cfg.personagem.clone());
    log.line(&format!(
        "conta: licença {}, senha {}, personagem {}",
        if creds.license.is_empty() { "não encontrada (entre pelo launcher 6M para ter conta)" } else { "lida" },
        if creds.password.is_empty() { "não" } else { "sim" },
        cfg.personagem.as_deref().map(|p| format!("\"{p}\"")).unwrap_or_else(|| "nenhum".into())
    ));
    let mut next_cmd_check = Instant::now();
    let mut hook_failed = false;
    let mut next_puppet_log = Instant::now();
    let mut entry = entrada::Plan::new(cfg.entrada, cfg.entrada_pos);
    let mut next_entry = Instant::now();
    let mut entry_failed = false;
    let mut session_plan = entrada::SessionPlan::new(cfg.entrada_sessao);
    let mut next_session = Instant::now();
    let mut session_seen = false;
    let mut continuar = crate::continuar::Plano::new(cfg.auto_continuar, Instant::now());
    if cfg.auto_continuar {
        log.line("auto_continuar: ligado (aperta SHIFT na tela 'aperte para continuar'; nunca visto no jogo)");
    }
    // "Jogo cru" (cru.rs): checked against the live image here, run from the script hook.
    let mut cru_pronto = false;
    if cfg.cru.cru {
        let (ok, linhas) = cru::vivo::iniciar(&cfg.cru, mem, base);
        cru_pronto = ok;
        for l in linhas {
            log.line(&l);
        }
        if cfg.cru.nivel(cru::Recurso::Transito) > 0 && cfg.puppets && !cfg.spawn {
            log.line("cru: transito tira os pedestres da rua; com puppets = 1 e spawn = 0 nao vai haver pedestre para emprestar. Use spawn = 1.");
        }
    }
    // PvP (pvp.rs): checked against the live image here, run from the script hook. Off by default.
    let (pvp_pronto, linhas) = crate::pvp::vivo::iniciar(&cfg.pvp, mem, base);
    for l in linhas {
        log.line(&l);
    }
    if pvp_pronto && !cfg.combat {
        log.line("combate: combat = 0 no sixm.ini: acertos e dano do servidor nao vao/voltam (so leitura e log)");
    }
    let mut pvp_leitura: Option<crate::pvp::Leitura> = None;
    // v181: objetos (objeto.rs): conferidos aqui, rodam do gancho de scripts.
    let mut objeto_pronto = false;
    if cfg.objetos {
        let (ok, linhas) = crate::objeto::vivo::iniciar(mem, base, dll_dir());
        objeto_pronto = ok;
        for l in linhas {
            log.line(&l);
        }
    }
    // Blips e GPS pedidos pelo servidor (blip.rs): conferidos na imagem aqui, rodam do gancho de scripts.
    let mut blip_pronto = false;
    if cfg.blip.ligado {
        let (ok, linhas) = blip::vivo::iniciar(&cfg.blip, mem, base);
        blip_pronto = ok;
        for l in linhas {
            log.line(&l);
        }
    }
    // Ícones da história (icones.rs): conferidos aqui, escondidos do gancho de scripts.
    let mut icones_pronto = false;
    if cfg.icones.ligado {
        let (ok, linhas) = crate::icones::vivo::iniciar(&cfg.icones, mem, base);
        icones_pronto = ok;
        for l in linhas {
            log.line(&l);
        }
    }
    // Hora e clima do servidor (clima.rs): conferidos na imagem aqui, rodam do gancho de scripts.
    let mut clima_pronto = false;
    let mut clima_tabela: Option<Vec<u32>> = None;
    let mut proxima_tabela = Instant::now();
    if cfg.clima.ligado {
        let (ok, linhas) = crate::clima::vivo::iniciar(&cfg.clima, mem, base);
        clima_pronto = ok;
        for l in linhas {
            log.line(&l);
        }
    }
    // Câmera de script da entrada (camera.rs): conferida na imagem aqui, roda do gancho de scripts.
    let mut camera_pronto = false;
    if cfg.camera.ligado {
        let (ok, linhas) = crate::camera::vivo::iniciar(&cfg.camera, mem, base);
        camera_pronto = ok;
        // v130: com primeira_vez_auto a cutscene da abertura roda por baixo; a câmera de cinema só nasce depois dela
        let esperar = ok && cfg.primeira.ligado && !crate::primeira::jogador_pronto() && !crate::cru::ABERTURA_ENCERRAR.load(Ordering::Acquire);
        crate::camera::ESPERAR_ABERTURA.store(esperar, Ordering::Release);
        for l in linhas {
            log.line(&l);
        }
    } else {
        log.line("camera: camera = 0; pedidos de camera dos scripts so viram linha de log");
    }
    // Animações dos scripts por cenário (cena.rs, v134): conferidas na imagem aqui, rodam do gancho de scripts.
    for l in crate::vida::vivo::iniciar(mem, base) {
        log.line(&l);
    }
    // morte.rs: sempre conferida (SixmRespawn/NetworkResurrectLocalPlayer); morte automática só com morte_instantanea = 1
    for l in crate::morte::vivo::iniciar(&cfg.morte, mem, base) {
        log.line(&l);
    }
    for l in crate::roupa::vivo::iniciar(mem, base) {
        log.line(&l);
    }
    for l in crate::veiculo::vivo::iniciar(mem, base) {
        log.line(&l);
    }
    for l in crate::combustivel::vivo::iniciar(mem, base) {
        log.line(&l);
    }
    for l in crate::painel::vivo::iniciar(mem, base).into_iter().chain(crate::palco::vivo::iniciar(mem, base)) {
        log.line(&l);
    }
    for l in crate::protagonista::vivo::iniciar(mem, base, &dir) {
        log.line(&l);
    }
    for l in crate::npc::vivo::iniciar(mem, base, &dir).into_iter().chain(crate::rostos::iniciar(&dir)) {
        log.line(&l);
    }
    for l in crate::mundo_vazio::vivo::iniciar(&cfg.mundo_vazio, &cfg.cru, mem, base) {
        log.line(&l);
    }
    for l in crate::mapa_inteiro::vivo::iniciar(&cfg.mapa_inteiro, mem, base) {
        log.line(&l);
    }
    for l in crate::historia_save::vivo::iniciar(&cfg.historia_save, mem, base) {
        log.line(&l);
    }
    for l in crate::cena::vivo::iniciar(mem, base) {
        log.line(&l);
    }
    // HUD limpo (hud.rs): conferido na imagem aqui, roda do gancho de scripts.
    let mut hud_pronto = false;
    let mut proxima_hud = Instant::now();
    if cfg.hud.ligado {
        let (ok, linhas) = crate::hud::vivo::iniciar(&cfg.hud, mem, base);
        hud_pronto = ok;
        for l in linhas {
            log.line(&l);
        }
    }
    // Menu de pausa sem parar o mundo (pausa.rs): lê/escreve memória daqui (não depende do gancho de scripts).
    let mut pausa_plano: Option<crate::pausa::Plano> = None;
    let mut proxima_pausa = Instant::now();
    if cfg.pausa.nivel > 0 || cfg.pausa.foco {
        match crate::pausa::conferir(mem, base) {
            Ok(()) => {
                log.line(&format!("pausa: menu_sem_pausa {} foco {} (codigo do jogo conferido)", cfg.pausa.nivel, cfg.pausa.foco as u8));
                pausa_plano = Some(crate::pausa::Plano::new(cfg.pausa));
            }
            Err(e) => log.line(&format!("pausa: PARADO ({e}); nada sera escrito")),
        }
    }
    // Ferramentas de desenvolvedor (dev.rs): só com `dev = 1`; conferidas na imagem aqui, rodam do gancho de scripts.
    let mut dev_pronto = false;
    if cfg.dev.ligado {
        let (ok, linhas) = dev::vivo::iniciar(&cfg.dev, mem, base);
        dev_pronto = ok;
        for l in linhas {
            log.line(&l);
        }
    }
    // Personagem zerado (zerado.rs): só com `zerado = 1`; conferido na imagem aqui, roda do gancho de scripts.
    let mut zerado_pronto = false;
    if cfg.zerado.ligado {
        let (ok, linhas) = crate::zerado::vivo::iniciar(&cfg.zerado, mem, base);
        zerado_pronto = ok;
        for l in linhas {
            log.line(&l);
        }
    }
    // Carros (carro.rs): conferidos na imagem aqui, rodam do gancho de scripts. Desligado por padrão.
    let mut carro_pronto = false;
    if cfg.carro.ligado || cfg.carro.remotos || cfg.carro.jogadores || cfg.carro.corpo || cfg.carro.pulo {
        let (ok, linhas) = crate::carro::vivo::iniciar(&cfg.carro, mem, base);
        carro_pronto = ok;
        for l in linhas {
            log.line(&l);
        }
    }
    // Armas pelo servidor (armas.rs): só com `armas = 1`; conferidas na imagem aqui, rodam do gancho de scripts.
    let mut armas_pronto = false;
    if cfg.armas.ligado {
        let (ok, linhas) = crate::armas::vivo::iniciar(&cfg.armas, mem, base);
        armas_pronto = ok;
        for l in linhas {
            log.line(&l);
        }
    }
    // Todos inimigos (inimigos.rs): só com `combate_todos_inimigos = 1`; confere os bytes antes de escrever.
    if cfg.pvp.todos_inimigos {
        log.line(&crate::inimigos::vivo::aplicar(mem, base));
    }
    // Autosave (autosave.rs): só com `sem_autosave >= 1`; conferido na imagem aqui, roda do gancho de scripts.
    let mut autosave_pronto = false;
    if cfg.autosave.nivel > 0 {
        let (ok, linhas) = crate::autosave::vivo::iniciar(&cfg.autosave, mem, base);
        autosave_pronto = ok;
        for l in linhas {
            log.line(&l);
        }
    }
    // Primeira entrada (primeira.rs): ligado por padrão; conferido na imagem aqui, roda do gancho de scripts.
    let mut atividades_feito = false;
    let mut blips_feito = false;
    let mut ui_feito = false;
    // v106: quando a abertura foi mandada encerrar (cru::ABERTURA_ENCERRAR), para mundo_branco_atividades_cedo.
    let mut abertura_fim: Option<Instant> = None;
    let mut primeira_pronto;
    {
        let (ok, linhas) = crate::primeira::vivo::iniciar(&cfg.primeira, mem, base);
        primeira_pronto = ok;
        for l in linhas {
            log.line(&l);
        }
    }
    // Nosso thread / sem save (proprio.rs): desligados por padrão; config do dono do servidor.
    for l in crate::proprio::vivo::iniciar(&cfg.proprio, mem, base) {
        log.line(&l);
    }
    // Menu do ESC só com Mapa/Configurações (esc.rs): só com `menu_esc_medir = 1` ou `menu_esc_so_mapa_config = 1`.
    let mut esc_pronto = false;
    let esc_guarda = dir.join(crate::esc::GUARDA_ARQUIVO);
    // v128: a guarda velha das abas (`sixm-abas-guarda.txt`) é do corte que tirava abas (v127c). Se ela é mais nova que a guarda do ESC,
    // o jogo caiu pelo corte das abas (no v127c: 0,3 s depois dele, 2 s depois do corte do ESC) e não pelo ESC: as duas são apagadas.
    let abas_velha = dir.join(crate::esc::ABAS_GUARDA_VELHA);
    if let Ok(ma) = std::fs::metadata(&abas_velha).and_then(|m| m.modified()) {
        if std::fs::metadata(&esc_guarda).and_then(|m| m.modified()).is_ok_and(|me| ma >= me) {
            let _ = std::fs::remove_file(&esc_guarda);
            log.line("esc: guarda do ESC apagada: a queda da ultima vez veio do corte antigo das abas (guarda das abas mais nova)");
        }
        let _ = std::fs::remove_file(&abas_velha);
        log.line("esc: guarda antiga das abas (v127c, tirava abas) apagada; o v128 esconde as abas em vez de tirar");
    }
    let esc_guarda_existia = esc_guarda.exists();
    let (mut esc_cfg, esc_aviso) = crate::esc::aplicar_guarda(crate::esc::config(), esc_guarda_existia);
    // v105c guarda das abas do mapa: existe ao abrir = o jogo caiu logo depois de encolher as abas; nesta abertura não encolhe.
    let abas_guarda = dir.join(crate::esc::ABAS_GUARDA);
    // v126: a mesma guarda vale para o corte das abas na fonte (v2).
    if esc_cfg.abas_v2 && abas_guarda.exists() {
        esc_cfg.abas_v2 = false;
        let _ = std::fs::remove_file(&abas_guarda);
        log.line("esc: GUARDA ABAS v2: o jogo caiu logo depois do corte das abas na fonte na ultima vez; nesta abertura as abas ficam. A proxima tenta de novo.");
    }
    let icones_guarda = dir.join(crate::esc::ICONES_GUARDA);
    if icones_guarda.exists() {
        esc_cfg.sem_icones = false;
        let _ = std::fs::remove_file(&icones_guarda);
        log.line("esc: GUARDA ICONES: o jogo caiu logo depois de tirar os icones Tab/Q na ultima vez; nesta abertura eles ficam (as abas continuam escondidas). A proxima tenta de novo.");
    }
    if esc_cfg.abas_v2 && esc_cfg.sem_icones {
        log.line("esc: icones Tab/Q da barra do mapa: tirados na fonte quando o mapa abre (guarda sixm-icones-guarda.txt)");
    }
    if esc_cfg.abas_v2 {
        match esc_cfg.abas_fonte {
            Some((h, n, t)) => log.line(&format!("esc: abas v2 LIGADO: corta na fonte o no {h:#010x} com {n} abas ({t} nos cada; 0 = nao confere), mantem a aba {}", esc_cfg.abas_manter)),
            None => log.line("esc: abas v3 LIGADO: na fonte da barra rage__fwuiTabItemControl as abas que nao sao o MAP ficam vazias (a barra continua com todas; guarda sixm-abas3-guarda.txt)"),
        }
    }
    if esc_cfg.so_map && abas_guarda.exists() {
        esc_cfg.so_map = false;
        let _ = std::fs::remove_file(&abas_guarda);
        log.line("esc: GUARDA ABAS: o jogo caiu logo depois de tirar BRIEF/PROGRESS na ultima vez; nesta abertura as abas ficam. A proxima tenta de novo.");
    }
    if esc_cfg.so_map {
        // v124: a contagem 3 -> 1 (v105c) não mudou o desenho e derrubou o jogo ao FECHAR o mapa (larp+0x76C177; o laço de
        // desmontagem 0x010DA4A0 só solta os filhos até a contagem, os outros ficam pendurados). Desativado de vez.
        esc_cfg.so_map = false;
        log.line("esc: menu_esc_mapa_so_map = 1 IGNORADO: mudar a contagem de abas derrubou o jogo ao fechar o mapa (v105c); as abas so sao lidas");
    }
    if esc_guarda_existia {
        let _ = std::fs::remove_file(&esc_guarda);
    }
    if let Some(l) = esc_aviso {
        log.line(&l);
    }
    if esc_cfg.ligado() {
        let (ok, linhas) = crate::esc::vivo::iniciar(&esc_cfg, mem, base, Some(esc_guarda.clone()));
        esc_pronto = ok;
        for l in linhas {
            log.line(&l);
        }
    }
    let mut mapa_vivo_t0: Option<Instant> = None;
    let mut mapa_vivo_feitos = 0usize;
    let mut mapa_vivo_listas = 0u64;
    // v126: "menu de pausa aberto" = pausadores classe 1 (u32 0x074462F0) > 0. Medido nos logs v104c..v108c: vai a 1 junto com o
    // ESC (`pausadores 1/0` ~0,1 s antes de `lista de pausa VISTA`) e só volta a 0 no `pausa: fim` (fechou o menu/mapa). A classe 2
    // (0x074462F4) são as pausas curtas de carregamento e NÃO conta. Código conferido por `pausa::conferir` antes de ler.
    let menu_sinal_ok = crate::pausa::conferir(mem, base).is_ok();
    let teclas_abas = !esc_cfg.abas_teclas_livres;
    if !menu_sinal_ok {
        log.line("esc: sinal do menu de pausa PARADO (codigo do contador de pausadores nao bate); Tab/Q nao sao bloqueadas");
    }
    let mut menu_prox = Instant::now();
    let mut menu_aberto = false;
    let mut dev_next_keyhook = Instant::now();
    let mut chat = crate::chat::History::default();
    // Telas dentro do jogo (tela.rs): o chat desenhado pelo VODKA do 6M por cima do quadro.
    let mut tela_layer = match crate::tela::win::Layer::open() {
        Ok(l) => Some(l),
        Err(e) => {
            log.line(&format!("tela: memoria compartilhada nao abriu ({e}); chat na tela desligado"));
            None
        }
    };
    let mut tela_chat = crate::tela::Chat::default();
    let mut tela_fonts: Option<crate::tela::Fonts> = None;
    let mut tela_canvas: Option<crate::tela::Canvas> = None;
    let mut tela_seen = 0u64;
    let mut tela_next_hook = Instant::now();
    let mut tela_checked = false;
    let mut tela_tags_area: Option<(u32, u32, u32, u32)> = None;
    // v120c: onde as telas de script (e o cursor) pintaram na última entrega: só isso é limpo e entregue de novo
    let mut tela_ui_area: Option<(u32, u32, u32, u32)> = None;
    let mut carregando_abertura: Option<Instant> = None; // v125c: quando a abertura da história foi encerrada
    let mut carregando_esperou_log = false;
    let mut carregando_camera_log = false;
    let mut carregando_conf_log = false;
    let mut tela_input_publicado = false; // o último "a camada quer teclado/mouse" entregue ao VODKA
    let mut tela_input_logado = false; // v151: o último valor acima que foi para o log
    // v154: tela com foco = vista congelada numa câmera nossa (camera.rs, Pedido::Fixa): a câmera de AFK do jogo não aparece
    let mut fixa_gatilho = crate::camera::Gatilho::default();
    let fixa_t0 = Instant::now();
    let mut tela_canvas_limpa = false; // a imagem só tem pixels dentro das áreas guardadas (chat, nomes, telas)
    let mut look_sent: Option<crate::look::Look> = None;
    let mut look_next = Instant::now();
    let mut roupa_ler = false;
    let mut look_error = String::new();
    let tela_started = Instant::now();
    // Tela de carregamento do servidor dentro do jogo (carregando.rs): o conteúdo vem do info.json do servidor.
    let mut carregando = crate::carregando::Loading::new(Instant::now());
    let carregando_rx = cfg.server.map(|server| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::carregando::fetch(server));
        });
        rx
    });
    let mut carregando_conectou: Option<Instant> = None;
    // Tela de carregamento SÓ se um recurso do servidor declarar `loadscreen` (como no FiveM). Sem isso: nenhuma camada.
    let mut loadscreen: Option<crate::carregando::Loadscreen> = None;
    if cfg.server.is_none() {
        carregando.finish();
    }
    let ja_entrou_antes = dir.join("sixm-ja-entrou.txt").exists();
    let mut ja_entrou = ja_entrou_antes;
    if !ja_entrou_antes {
        log.line("carregando: primeira vez neste PC, tela de carregamento desligada para a tela de configuracao do jogo aparecer");
    }
    let mut carregando_next = Instant::now();
    // Scripts de cliente e telas dos scripts (scripts.rs, nui.rs): baixados do servidor ao conectar.
    let mut scripts = crate::scripts::Scripts::default();
    // NUI em HTML (nui_html.rs): multisix-nui.exe, aberto só quando algum recurso tem ui_page ou loadscreen .html
    let mut html: Option<crate::nui_html::Host> = None;
    let mut html_tentou = false;
    // v114c: multisix-nui.exe de outra versão (protocolo diferente): baixa os arquivos oficiais e reabre UMA vez.
    let mut html_reparo: Option<std::sync::mpsc::Receiver<Result<Vec<String>, String>>> = None;
    let mut html_reparos = 0u32;
    let mut html_proto_ruim = false;
    let mut html_sem_paginas = false;
    let mut html_size = (0u32, 0u32);
    let mut html_dirty = false;
    // v140: o pedaço da página HTML que mudou desde o último desenho; a imagem já tem a página toda desenhada (pode
    // redesenhar só um pedaço); onde a seta do mouse foi desenhada por último
    let mut html_mudou: Option<(u32, u32, u32, u32)> = None;
    let mut html_base = false;
    let mut seta_desenhada: Option<(i32, i32)> = None;
    let mut html_cursor: Option<(i32, i32)> = None;
    let mut html_botao = false; // botão esquerdo apertado (página HTML com o mouse)
    let mut loadscreen_html: Option<String> = None; // recurso do loadscreen HTML aberto no multisix-nui.exe
    let mut loadscreen_rx: Option<std::sync::mpsc::Receiver<Result<crate::scripts::Page, String>>> = None;
    let mut loadscreen_next = Instant::now();
    if cfg.scripts_natives > 0 {
        // Citizen.InvokeNative dos client_script: só a tabela medida (natives_table.rs), pelo mesmo gancho do console.
        scripts.set_natives(
            cfg.scripts_natives,
            std::rc::Rc::new(move |rva: u32, args: &[u64]| hook::run_native(base, rva, args, 1, 1, Duration::from_millis(500)).map(|r| r.results)),
        );
        log.line(&format!("scripts: nativas ligadas (nivel {})", cfg.scripts_natives));
    }
    // v42: depois de esconder a camada, a memória compartilhada ainda tem os pixels antigos (ex.: a tela
    // PERSONAGENS); a próxima publicação tem que ser inteira, senão o T (chat, só a região do chat) mostra o resto velho.
    let mut camada_velha = false;
    // voz 3D: sixm_voice.dll na mesma pasta (voz.rs); sem ele o resto segue igual
    let voz = match voz::Voz::load(dir) {
        Ok(v) => {
            log.line("voz: sixm_voice.dll carregado");
            Some(v)
        }
        Err(e) => {
            log.line(&format!("voz: desligada ({e})"));
            None
        }
    };
    let mut voz_compass = 0.0f32;
    let mut voz_estado: Option<voz::Estado> = None;
    let mut local_combat = combat::Local::default();
    let mut server_tp: Option<([f32; 3], u8)> = None;
    // v157b: teleporte do servidor que chegou com o palco ativo (vale o último; vai quando o palco solta)
    let mut tp_adiado: Option<[f32; 3]> = None;
    let mut ultimo_tp: Option<([f32; 3], u64)> = None;
    // freemode (freemode.rs / modelo.rs): ponto padrão sem teleporte do servidor; personagem genérico
    let mut nascer = crate::freemode::Relogio::default();
    // sem `modelo_jogador` escrito, conectado a um servidor = ped genérico (modelo.rs)
    let mut jogador_modelo = cfg.modelo.jogador.resolver(cfg.server.is_some());
    let mut jogador_pedido = false;
    let mut jogador_trocou = false;
    let mut jogador_desde: Option<Instant> = None;
    log.line(&format!(
        "freemode: personagem {:?}, nascer padrao {} (espera {} s, {} ponto(s)); nada disto rodou no jogo",
        jogador_modelo,
        if cfg.nascer.ativo(cfg.server.is_some()) { "ligado" } else { "desligado" },
        cfg.nascer.espera_s,
        cfg.nascer.lista().len()
    ));
    let mut next_tp = Instant::now();
    // v109 (chao.rs): segura no ponto ate o chao carregar; no limbo pede ao servidor para renascer
    let mut chao = crate::chao::Chao::default();
    let mut chao_sonda_ok: Option<bool> = None;
    let mut next_combat = Instant::now();
    let mut combat_error = String::new();
    let mut server_max_health = 0i32;
    if cfg.combat {
        log.line(&format!(
            "combat on: local death -> server (IS_ENTITY_DEAD), server respawn -> local position; health readable: {}; armour, weapon, shots: not measured, off",
            game::combat::health_readable()
        ));
    }
    let mut perf_next = Instant::now() + Duration::from_secs(10);
    let mut perf_prev = Instant::now();
    let (mut perf_work_ms, mut perf_worst_ms, mut perf_iters) = (0f64, 0f64, 0u64);
    let mut perf_lines = log.lines;
    let mut flash_desenhando = false;
    let mut ui_rapida = false;
    let inicio_ui = std::time::Instant::now();
    let mut opcoes_proximo = Instant::now();
    let mut posicao_enviada = Instant::now();
    let mut tela_modo_log = "";
    let mut tela_publicada: Vec<u8> = Vec::new(); // v136: a última imagem entregue inteira (telas com página HTML)
    let mut carregando_antes: Vec<u8> = Vec::new(); // a última imagem da tela de carregamento entregue (para mandar só o que mudou)
    // v147: tempo de cada etapa da volta; volta de 20 ms ou mais vira uma linha "perf: volta lenta" (no máximo 1 a cada 2 s)
    let mut etapas = crate::tela::Etapas::new(Instant::now());
    let mut etapas_log = Instant::now();
    let mut etapas_caladas = 0u32;
    loop {
        // Main-loop work of the previous iteration = time since its start minus the sleep.
        let t_loop = Instant::now();
        etapas.marca_em("resto", t_loop);
        if cfg.perf {
            if let Some(l) = etapas.resumo(20.0) {
                if t_loop.duration_since(etapas_log) >= Duration::from_secs(2) {
                    etapas_log = t_loop;
                    log.line(&if etapas_caladas > 0 { format!("{l} [+{etapas_caladas} outra(s) lenta(s) sem linha]") } else { l });
                    etapas_caladas = 0;
                } else {
                    etapas_caladas += 1;
                }
            }
        }
        // v131: com o flash da câmera na tela o laço anda a ~100/s para a curva do branco sair suave
        // v136: com qualquer tela nossa na frente (carregamento, telas de script, chat, flash) o laço anda a ~60/s (antes 20/s:
        // passar o mouse num botão e a tela de carregamento andavam a 20 e 10 quadros por segundo). Sem tela, 20/s como antes.
        // v140: com tela nossa na frente o laço anda junto com os quadros do jogo (espera o present do VODKA, no máximo
        // 20 ms) em vez de num relógio próprio; sem tela, 20/s como antes.
        match tela_layer.as_mut() {
            Some(l) if flash_desenhando || ui_rapida => l.esperar_quadro(Duration::from_millis(20)),
            _ => std::thread::sleep(if flash_desenhando { Duration::from_millis(8) } else if ui_rapida { Duration::from_millis(12) } else { TICK }),
        }
        // v157: fotos dos rostos (rostos.rs): o contador de presents do VODKA e a camada escondida durante a foto
        if let Some(l) = tela_layer.as_mut() {
            crate::rostos::anotar_presents(l.presents());
            crate::rostos::anotar_v2(l.leitor_v2());
            l.sincronizar_esconder();
        }
        let now = Instant::now();
        etapas = crate::tela::Etapas::new(now);
        {
            let work = t_loop.duration_since(perf_prev).as_secs_f64() * 1000.0;
            perf_prev = now;
            perf_work_ms += work;
            perf_worst_ms = perf_worst_ms.max(work);
            perf_iters += 1;
        }
        if cfg.perf && now >= perf_next {
            let secs = 10.0 + now.duration_since(perf_next).as_secs_f64();
            perf_next = now + Duration::from_secs(10);
            let (ticks, slots) = hook::perf_take();
            let total: f64 = slots.iter().map(|s| s.1).sum();
            let mut top: Vec<_> = slots.iter().filter(|s| s.1 >= 0.05).collect();
            top.sort_by(|a, b| b.1.total_cmp(&a.1));
            let parts: Vec<String> = top.iter().take(6).map(|(n, ms, max)| format!("{n} {ms:.0}/{max:.1}")).collect();
            log.line(&format!(
                "perf: main loop {:.1} ms avg, {:.0} ms worst ({} iters); script hook {:.0} ticks/s, our work {:.1} ms/s [{}] (total/worst-tick ms); native job pending {}; puppets {}; log {} lines/10s",
                perf_work_ms / perf_iters.max(1) as f64,
                perf_worst_ms,
                perf_iters,
                ticks as f64 / secs,
                total / secs,
                parts.join(", "),
                hook::job_pending(),
                remote_names.len(),
                log.lines - perf_lines,
            ));
            perf_lines = log.lines;
            (perf_work_ms, perf_worst_ms, perf_iters) = (0.0, 0.0, 0);
        }
        if let Some(layer) = tela_layer.as_mut() {
            if now >= tela_next_hook {
                tela_next_hook = now + Duration::from_secs(1);
                let was = crate::tela::win::thread();
                let ok = crate::tela::win::install();
                let tid = crate::tela::win::thread();
                if ok && tid != was {
                    log.line(&format!("tela: gancho de teclado ligado na linha de execucao {tid} da janela do jogo (T abre o chat)"));
                }

            }
            if !tela_checked && now.duration_since(tela_started) > Duration::from_secs(60) {
                tela_checked = true;
                log.line(&if layer.presents() == 0 {
                    "tela: o VODKA nao leu a imagem em 60 s (VODKA sem a camada do 6M?); o chat nao aparece na tela".to_string()
                } else {
                    let (w, h) = layer.output();
                    format!("tela: VODKA desenha a camada do 6M ({w}x{h}), entrega {}", layer.modo())
                });
            }
            for line in chat.since(tela_seen) {
                tela_chat.push(line, now);
            }
            tela_seen = chat.pushed();
            let (mut w, mut h) = layer.output();
            if w == 0 || h == 0 || (w as usize) * (h as usize) > crate::tela::MAX_PIXELS {
                (w, h) = (1920, 1080);
            }
            let vw = w as f32 * 1080.0 / h as f32;
            // ---- NUI em HTML (multisix-nui.exe)
            if let Some(rx) = loadscreen_rx.as_ref() {
                if let Ok(r) = rx.try_recv() {
                    loadscreen_rx = None;
                    match r {
                        Ok(p) if carregando.active() => {
                            log.line(&format!("carregando: loadscreen HTML {}/{} baixado", p.resource, p.page));
                            scripts.html_out.push(serde_json::json!({"op": "create", "res": p.resource, "folder": p.folder.to_string_lossy(), "page": p.page}));
                            loadscreen_html = Some(p.resource);
                        }
                        Ok(_) => {}
                        Err(e) => log.line(&format!("carregando: loadscreen HTML nao baixou ({e}); uso o desenho nativo")),
                    }
                }
            }
            if let Some(rx) = &html_reparo {
                if let Ok(r) = rx.try_recv() {
                    html_reparo = None;
                    match r {
                        Ok(trocados) => {
                            log.line(&format!(
                                "nui: arquivos oficiais conferidos ({}); reabrindo o multisix-nui.exe",
                                if trocados.is_empty() { "nada para trocar".to_string() } else { format!("troquei {}", trocados.join(", ")) }
                            ));
                            html_tentou = false;
                            scripts.html_recriar();
                        }
                        Err(e) => log.line(&format!("nui: ERRO: nao consegui baixar o multisix-nui.exe oficial ({e}); paginas HTML desligadas ate abrir o jogo de novo")),
                    }
                }
            }
            if html.is_none() && !html_tentou && (!scripts.html_out.is_empty() || !scripts.pages.is_empty()) {
                html_tentou = true;
                match crate::nui_html::Host::start(dir, w, h) {
                    Ok(hst) => {
                        log.line("nui: multisix-nui.exe aberto (paginas HTML dos recursos)");
                        html = Some(hst);
                    }
                    Err(e) => log.line(&format!("nui: {e}")),
                }
            }
            if let Some(hst) = html.as_mut() {
                if html_size != (w, h) {
                    html_size = (w, h);
                    hst.send(&serde_json::json!({"op": "size", "w": w, "h": h}));
                }
                for _ in 0..4 {
                    for c in std::mem::take(&mut scripts.html_out) {
                        hst.send(&c);
                    }
                    let evs = hst.events();
                    if evs.is_empty() {
                        break;
                    }
                    for ev in evs {
                        match ev.get("ev").and_then(|v| v.as_str()) {
                            Some("cb") => scripts.html_callback(
                                ev["res"].as_str().unwrap_or(""),
                                ev["name"].as_str().unwrap_or(""),
                                ev["body"].as_str().unwrap_or(""),
                                ev["id"].as_i64().unwrap_or(0),
                            ),
                            Some("log") => log.line(&format!("nui: {}", ev["text"].as_str().unwrap_or(""))),
                            Some("ready") if crate::nui_html::proto_ok(&ev, None) => log.line("nui: WebView2 pronto"),
                            Some("ready") => {
                                let veio = crate::nui_html::proto_anunciado(&ev, None).map_or("nenhum (exe antigo)".to_string(), |p| p.to_string());
                                log.line(&format!(
                                    "nui: ERRO DE VERSAO: o multisix-nui.exe fala o protocolo {veio}, este cliente fala {}. O multisix-nui.exe e o sixm-core.bin sao de versoes diferentes: as paginas NUI nao apareceriam.",
                                    crate::nui_html::PROTO
                                ));
                                html_proto_ruim = true;
                            }
                            _ => {}
                        }
                    }
                }
                if let Some(r) = hst.poll_frame() {
                    etapas.nota(format!("pagina mudou {}x{}", r.2, r.3));
                    html_dirty = true;
                    html_mudou = crate::tela::union(html_mudou, Some(r));
                }
                if let Some((_, true)) = scripts.html_focus {
                    // o jogo prende e esconde o cursor do Windows: solta a cada volta e desenha a nossa seta (tela.rs)
                    crate::tela::win::soltar_cursor();
                    if let Some((fx, fy)) = crate::tela::win::cursor() {
                        let c = ((fx * w as f32) as i32, (fy * h as f32) as i32);
                        if html_cursor != Some(c) {
                            html_cursor = Some(c);
                            html_dirty = true; // redesenha a seta
                            hst.send(&serde_json::json!({"op": "mouse", "kind": "move", "x": c.0, "y": c.1}));
                        }
                    }
                    // clique lido direto do Windows (a mensagem pode ir para outra janela do VODKA)
                    let apertado = crate::tela::win::mouse_esquerdo();
                    if apertado != html_botao {
                        html_botao = apertado;
                        let (cx, cy) = html_cursor.unwrap_or((0, 0));
                        let kind = if apertado { "down" } else { "up" };
                        hst.send(&serde_json::json!({"op": "mouse", "kind": kind, "x": cx, "y": cy, "button": 0}));
                    }
                } else if html_cursor.take().is_some() {
                    html_dirty = true; // tira a seta
                    html_botao = false;
                }
                if let Some(res) = loadscreen_html.clone() {
                    if !carregando.active() {
                        hst.send(&serde_json::json!({"op": "destroy", "res": res}));
                        loadscreen_html = None;
                        // v121c: sem outra página HTML, o multisix-nui.exe para de mandar imagem e a última (a do
                        // carregamento) ficava na tela para sempre. Fecha o processo; uma página nova reabre.
                        if scripts.pages.is_empty() && scripts.html_out.iter().all(|o| o["op"] != "create") {
                            html_sem_paginas = true;
                        }
                    } else if now >= loadscreen_next {
                        loadscreen_next = now + Duration::from_millis(500);
                        let m = serde_json::json!({"eventName": "loadProgress", "loadFraction": carregando.progresso()});
                        hst.send(&serde_json::json!({"op": "send", "res": res, "json": m.to_string()}));
                    }
                }
                if html_sem_paginas {
                    html_sem_paginas = false;
                    html = None; // Drop fecha o processo e some com o último quadro
                    html_tentou = false;
                    html_dirty = true;
                    log.line("nui: carregamento acabou e nenhum recurso tem pagina HTML: multisix-nui.exe fechado (a imagem do carregamento sai da tela)");
                } else if html_proto_ruim {
                    html_proto_ruim = false;
                    html = None; // Drop fecha o processo, liberando o arquivo para a troca
                    if html_reparos == 0 {
                        html_reparos += 1;
                        log.line("nui: fechei o multisix-nui.exe; baixando os arquivos oficiais da lista assinada e reabrindo");
                        let (tx, rx) = std::sync::mpsc::channel();
                        let d = dir.to_path_buf();
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(500)); // o processo antigo terminar de sair
                            let _ = tx.send(sixm_update::atualizar_extras(&sixm_update::winhttp::WinHttp, &d));
                        });
                        html_reparo = Some(rx);
                    } else {
                        log.line("nui: ERRO: o multisix-nui.exe continua de outra versao depois de atualizar; paginas HTML desligadas (reinstale pelo multiSIX-Setup)");
                    }
                } else if !hst.alive() {
                    log.line("nui: multisix-nui.exe fechou; paginas HTML desligadas");
                    html = None;
                }
            } else {
                scripts.html_out.clear();
            }
            etapas.marca("html");
            if scripts.screens.focus_mouse {
                if let Some((fx, fy)) = crate::tela::win::cursor() {
                    let (x, y) = (fx * vw, fy * 1080.0);
                    if scripts.screens.cursor != Some((x, y)) {
                        scripts.screens.mouse_move(x, y, vw, tela_fonts.get_or_insert_with(crate::tela::Fonts::load));
                    }
                }
            }
            for key in crate::tela::win::take_keys() {
                // página HTML com o foco: teclado e cliques vão para ela
                if let (Some(hst), Some((_, mouse))) = (html.as_mut(), scripts.html_focus.clone()) {
                    use crate::tela::Key;
                    let (cx, cy) = html_cursor.unwrap_or((0, 0));
                    let vk = |v: u16| {
                        [serde_json::json!({"op": "key", "kind": "down", "vk": v}), serde_json::json!({"op": "key", "kind": "up", "vk": v})]
                    };
                    let cmds: Vec<serde_json::Value> = match key {
                        Key::Char(c) => vec![serde_json::json!({"op": "key", "kind": "char", "ch": c.to_string()})],
                        Key::Backspace => vk(8).to_vec(),
                        Key::Enter => vk(13).to_vec(),
                        Key::Escape => vk(27).to_vec(),
                        Key::Up => vk(38).to_vec(),
                        Key::Down => vk(40).to_vec(),
                        Key::Tab => vk(9).to_vec(),
                        Key::MouseLeft if mouse => continue, // o clique já foi pelo GetAsyncKeyState (acima)
                        Key::Wheel(n) if mouse => vec![serde_json::json!({"op": "mouse", "kind": "wheel", "x": cx, "y": cy, "delta": n * 120})],
                        _ => Vec::new(),
                    };
                    if !cmds.is_empty() {
                        for c in &cmds {
                            hst.send(c);
                        }
                        continue;
                    }
                }
                if scripts.input(&key, tela_chat.open, vw, tela_fonts.get_or_insert_with(crate::tela::Fonts::load)) {
                    continue;
                }
                if let Some(text) = tela_chat.key(key) {
                    if text.starts_with('/') && scripts.run_command(&text) {
                        chat.push(format!("> {text}"));
                        continue;
                    }
                    let sent = session.as_mut().is_some_and(|s| s.send_chat(&text));
                    log.line(&format!("tela: chat {}", if sent { "enviado" } else { "nao enviado (sem conexao)" }));
                    if sent && text.starts_with('/') {
                        chat.push(format!("> {text}"));
                        let _ = write_output(dir, "sixm-chat.txt", chat.render().as_bytes());
                    }
                }
            }
            // v189: o jogo saiu da frente: o soltar das teclas não chega; solta os `+comando` segurados (`-comando`)
            if !crate::tela::win::focused() {
                scripts.soltar_teclas();
            }
            crate::tela::win::set_open(tela_chat.open);
            etapas.marca("entrada");
            if let Some(rx) = carregando_rx.as_ref() {
                if let Ok((info, image, linhas, ls)) = rx.try_recv() {
                    for l in linhas {
                        log.line(&l);
                    }
                    carregando.set_server(info, image);
                    if let (Some(l), Some(server)) = (ls.as_ref().filter(|l| l.file.ends_with(".html") || l.file.ends_with(".htm")), cfg.server) {
                        // loadscreen HTML: baixa os arquivos do recurso (SHA-256) e abre no multisix-nui.exe
                        let (tx, rx) = std::sync::mpsc::channel();
                        let (l, cache) = (l.clone(), dir.join("sixm-cache"));
                        std::thread::spawn(move || {
                            let mut get = |p: &str, max: u64| crate::scripts::http_get(server, p, max);
                            let r = get("/resources.json", 4 << 20)
                                .and_then(|b| crate::scripts::parse_index(&String::from_utf8_lossy(&b)))
                                .and_then(|idx| idx.into_iter().find(|r| r.name == l.resource).ok_or_else(|| "recurso do loadscreen sumiu do índice".to_string()))
                                .and_then(|r| crate::scripts::sync_files(&mut get, &cache, &r, &mut Vec::new()))
                                .map(|folder| crate::scripts::Page { resource: l.resource.clone(), folder, page: l.file.clone() });
                            let _ = tx.send(r);
                        });
                        loadscreen_rx = Some(rx);
                    }
                    loadscreen = ls;
                    if loadscreen.is_none() && carregando.active() {
                        carregando.finish();
                        layer.publish(None, false, None);
 carregando_antes.clear();
                        camada_velha = true;
                    }
                }
            }
            if carregando.active() {
                // etapas: mapa -> conectando (jogador existe) -> personagem (conectou) -> pronto
                // (conectado ha 3 s e sem teleporte do servidor pendente; ou 90 s depois de conectar)
                use crate::carregando::Stage;
                if had_player {
                    carregando.advance(Stage::Conectando, now);
                }
                if session.is_some() {
                    let t = *carregando_conectou.get_or_insert(now);
                    carregando.advance(Stage::Personagem, now);
                    let since = now.duration_since(t);
                    // loadscreen_manual_shutdown: espera ShutdownLoadingScreenNui() (no máximo 120 s, para nunca prender o jogador)
                    let manual = loadscreen.as_ref().is_some_and(|l| l.manual);
                    // v190: manual só segura os 120 s se algum script do servidor já está rodando para fechar a tela;
                    // sem nenhum (ainda baixando pela internet), no máximo 30 s, para o jogador não ficar cego no servidor.
                    let pronto = if manual && scripts.rodando() {
                        since > Duration::from_secs(120)
                    } else if manual {
                        since > Duration::from_secs(30)
                    } else { (since > Duration::from_secs(3) && server_tp.is_none()) || since > Duration::from_secs(90) };
                    // v125c: a cutscene da abertura da história ("... years ago in VC") roda por baixo até a primeira.rs
                    // encerrar (~5 s depois do resto ficar pronto): a tela de carregamento espera ela sair e mais 10 s (pedido do dono).
                    // Sem primeira_vez_auto, ou jogador já livre, não espera. Limite: 45 s depois de conectar.
                    let abertura_ok = !cfg.primeira.ligado
                        || crate::primeira::jogador_pronto()
                        || since > Duration::from_secs(45)
                        || {
                            if crate::cru::ABERTURA_ENCERRAR.load(Ordering::Acquire) {
                                // v158b: 10 s de novo (pedido do dono, v125c; o v157b tinha baixado para 1,5 s). Esses 10 s não são
                                // perdidos: a tela de personagem (palco, corpo, roupa, hora, câmera, véu) fica pronta por baixo deles
                                now.duration_since(*carregando_abertura.get_or_insert(now)) > Duration::from_secs(10)
                            } else {
                                false
                            }
                        };
                    // v130: com câmera de cinema pedida (tela de personagem), a tela de carregamento só sai com a NOSSA câmera
                    // conferida na tela; senão a tela de personagem aparecia em cima da câmera do jogo (a história).
                    // Limite: 20 s depois da abertura sair, ou 70 s depois de conectar.
                    let cinema = crate::camera::CINEMA_PEDIDA.load(Ordering::Acquire);
                    let na_tela = crate::camera::NA_TELA.load(Ordering::Acquire);
                    let cam_desistiu = carregando_abertura.is_some_and(|t| now.duration_since(t) > Duration::from_secs(20)) || since > Duration::from_secs(70);
                    let camera_ok = !cinema || na_tela || cam_desistiu;
                    if abertura_ok && !camera_ok && (pronto || scripts.loadscreen_shutdown) && !carregando_camera_log {
                        carregando_camera_log = true;
                        log.line("carregando: pronto, mas a camera de cinema ainda nao esta na tela; a tela fica ate ela aparecer");
                    }
                    let liberar = abertura_ok && camera_ok;
                    if liberar && (pronto || scripts.loadscreen_shutdown) && !carregando_conf_log {
                        carregando_conf_log = true;
                        log.line(&format!(
                            "entrada: conferido antes de tirar a tela de carregamento: jogador ok, conectado ok, cutscene da abertura {}, camera de cinema {}, ganchos {}",
                            if crate::primeira::jogador_pronto() || crate::cru::ABERTURA_ENCERRAR.load(Ordering::Acquire) { "fora" } else if !cfg.primeira.ligado { "nao vigiada" } else { "PASSOU DO LIMITE" },
                            if !cinema { "nao pedida" } else if na_tela { "NA TELA" } else { "NAO (passou do limite)" },
                            if hook::installed() { "ok" } else { "FALTANDO" },
                        ));
                    }
                    if !abertura_ok && (pronto || scripts.loadscreen_shutdown) && !carregando_esperou_log {
                        carregando_esperou_log = true;
                        log.line("carregando: pronto, mas a cutscene da abertura ainda roda por baixo; a tela fica ate ela sair");
                    }
                    if liberar && (pronto || std::mem::take(&mut scripts.loadscreen_shutdown)) {
                        carregando.advance(Stage::Pronto, now);
                    }
                } else if cfg.server.is_none() && had_player {
                    carregando.advance(Stage::Pronto, now);
                }
                crate::carregando::NA_TELA.store(carregando.active(), Ordering::Release);
                if carregando.tick(now) {
                    log.line("carregando: tela de carregamento saiu, jogador no servidor");
                    tela_chat.dirty = true;
                }
                // O jogo pede "aperte para continuar" logo depois de abrir; a tela só aparece
                // depois da primeira tecla/clique (ou se o jogador já existe, ou depois de 3 min).
                // Primeira vez neste PC (sem `sixm-ja-entrou.txt`): o jogo abre a tela de brilho/configuracao
                // da primeira execucao e a tela de carregamento a esconderia. Entao so mostramos a tela
                // depois que o jogador ja entrou no mundo uma vez.
                if had_player && !ja_entrou {
                    ja_entrou = true;
                    let _ = write_output(dir, "sixm-ja-entrou.txt", b"1");
                    log.line("carregando: primeira entrada neste PC registrada (proxima vez a tela aparece)");
                }
                // Só desenha com loadscreen de recurso do servidor, e nunca na primeira vez neste PC (calibração do jogo).
                let mostrar = loadscreen.is_some() && ja_entrou_antes && (crate::tela::win::any_input() || had_player || now.duration_since(tela_started) > Duration::from_secs(180));
                if carregando.active() && !mostrar && now >= carregando_next {
                    carregando_next = now + Duration::from_millis(500);
                    layer.publish(None, false, None);
 carregando_antes.clear();
                    camada_velha = true;
                }
                if carregando.active() && mostrar && now >= carregando_next {
                    carregando_next = now + Duration::from_millis(16); // v136: 60/s (antes 10/s)
                    let cv = match tela_canvas.as_mut() {
                        Some(c) if c.w == w && c.h == h => c,
                        _ => tela_canvas.insert(crate::tela::Canvas::new(w, h)),
                    };
                    let fonts = tela_fonts.get_or_insert_with(crate::tela::Fonts::load);
                    html_base = false;
                    match (loadscreen_html.as_ref(), html.as_ref().and_then(|x| x.frame())) {
                        (Some(_), Some((fw, fh, px))) => {
                            // loadscreen HTML do servidor (a página desenha o fundo inteiro). v140: só o pedaço que a
                            // página mudou (vem do multisix-nui.exe); a primeira vez (ou depois de esconder), tudo.
                            // `carregando_antes` aqui só marca "a imagem já tem a página" (antes: cópia de 20 MB).
                            let r = if carregando_antes.is_empty() { Some((0, 0, cv.w, cv.h)) } else { html_mudou };
                            html_mudou = None;
                            if let Some(r) = r {
                                // v147: a página pinta a imagem toda: copia as linhas (antes: limpar + misturar pixel a pixel)
                                crate::nui_html::copy_rect(&mut cv.px, cv.w, cv.h, px, fw, fh, r);
                                etapas.marca("carregando");
                                layer.publish(Some(cv), false, Some(r));
                                etapas.marca("entrega");
                                etapas.nota(format!("carregamento {}x{}", r.2, r.3));
                            }
                            if carregando_antes.is_empty() {
                                carregando_antes.push(1);
                            }
                        }
                        _ => {
                            // v137: a parte parada fica guardada; a cada quadro só a barra, a % e o relógio (bem pequenos)
                            carregando_antes.clear();
                            if let Some(r) = carregando.draw_rapido(cv, fonts, now) {
                                layer.publish(Some(cv), false, Some(r));
                            }
                        }
                    }
                    tela_canvas_limpa = false; // a tela de carregamento pinta a imagem inteira
                }
            }
            etapas.marca("carregando");
            // primeira_vez_auto: antes do jogador existir (tela de brilho/calibração do jogo) nenhuma tela nossa
            // segura teclado ou mouse; a entrada vai toda para o jogo.
            let nui_livre = !cfg.primeira.ligado || had_player;
            crate::tela::win::set_nui(nui_livre && scripts.screens.focus_keys && !tela_chat.open, nui_livre && scripts.screens.focus_mouse);
            crate::tela::win::set_watch(&scripts.watched_keys());
            let resized = tela_canvas.as_ref().is_some_and(|c| c.w != w || c.h != h);
            if resized {
                scripts.screens.invalidate();
            }
            // Nomes em cima dos bonecos (`nomes = 1`): posição na tela vinda do tick de script.
            let tags: Vec<crate::tela::Tag> = if cfg.look.nomes && !carregando.active() {
                puppet::screen_tags()
                    .into_iter()
                    .filter_map(|t| {
                        let (x, y) = crate::look::tag_pixels(true, t.sx, t.sy, w, h)?;
                        let px = crate::look::tag_px(t.dist, 80.0)?;
                        Some(crate::tela::Tag { name: t.name, x, y, px: (u32::from(px) * h / 1080).clamp(10, 60) as u16 })
                    })
                    .collect()
            } else {
                Vec::new()
            };
            // v136: o laço anda rápido enquanto há tela que o jogador está olhando/mexendo (ver o sleep no começo do laço)
            // v140: página HTML na tela (mesmo sem foco) também: ela pode estar animando
            // v156b: relógio das animações das telas (velocímetro entrando/saindo); animando = laço rápido e redesenho
            scripts.screens.tempo_ms = inicio_ui.elapsed().as_millis() as u64;
            // v159b: a cada volta (antes só dentro do `if carregando.active()`: o último valor guardado era `true`, de antes do
            // tick que tirou a tela; SixmLoadingScreenActive ficava true para sempre e o véu com o logotipo nunca saía)
            crate::carregando::NA_TELA.store(carregando.active(), Ordering::Release);
            crate::discord::set_carregando(carregando.active());
            for l in crate::discord::drenar() {
                log.line(&l);
            }
            ui_rapida = carregando.active()
                || scripts.screens.animando()
                || scripts.screens.focused()
                || tela_chat.open
                || scripts.html_focus.is_some()
                || html.as_ref().is_some_and(|x| x.frame().is_some());
            // v131: flash da troca para a câmera do personagem (camera.rs pede, aqui desenha por cima de tudo)
            let flash_t = crate::camera::FLASH_DESDE.lock().ok().and_then(|f| *f).map(|t| now.saturating_duration_since(t).as_millis() as u64);
            match flash_t {
                Some(ft) if ft < crate::camera::FLASH_MS && !carregando.active() => {
                    let cv = match tela_canvas.as_mut() {
                        Some(c) if c.w == w && c.h == h => c,
                        _ => tela_canvas.insert(crate::tela::Canvas::new(w, h)),
                    };
                    cv.set_clip(None);
                    cv.fill(crate::tela::Rgba(255, 249, 238, crate::camera::flash_alfa(ft)));
                    layer.publish(Some(cv), false, None);
                    carregando_antes.clear();
                    if !flash_desenhando {
                        log.line("camera: flash na tela");
                    }
                    flash_desenhando = true;
                    camada_velha = true;
                    tela_canvas_limpa = false;
                }
                Some(_) => {
                    if let Ok(mut f) = crate::camera::FLASH_DESDE.lock() {
                        *f = None;
                    }
                    if flash_desenhando {
                        if let Some(cv) = tela_canvas.as_mut() {
                            cv.clear();
                        }
                        layer.publish(None, false, None);
 carregando_antes.clear();
                        scripts.screens.invalidate();
                        tela_chat.dirty = true;
                    }
                    flash_desenhando = false;
                    camada_velha = true;
                }
                None => {}
            }
            if !flash_desenhando && !carregando.active() && (resized || tela_chat.needs_draw(now) || !tags.is_empty() || tela_tags_area.is_some() || scripts.screens.dirty || scripts.screens.animando() || html_dirty) {
                html_dirty = false;
                let novo = !matches!(tela_canvas.as_ref(), Some(c) if c.w == w && c.h == h);
                let cv = match tela_canvas.as_mut() {
                    Some(c) if c.w == w && c.h == h => c,
                    _ => tela_canvas.insert(crate::tela::Canvas::new(w, h)),
                };
                let fonts = tela_fonts.get_or_insert_with(crate::tela::Fonts::load);
                let com_html = html.as_ref().is_some_and(|x| x.frame().is_some());
                // v140: só a página HTML e/ou a seta do mouse mudaram (o resto da imagem está igual): limpa, redesenha e
                // entrega só esse pedaço (antes: imagem inteira refeita, comparada e copiada, 4 x 20 MB por quadro)
                let seta_agora = match (scripts.html_focus.as_ref(), html_cursor) {
                    (Some((_, true)), Some(c)) => Some(c),
                    _ => None,
                };
                let escala = (h as f32 / 1080.0).max(0.75);
                let seta_ret = |c: Option<(i32, i32)>| {
                    c.map(|(x, y)| {
                        let x0 = (x as f32 - 3.0 * escala).max(0.0) as u32;
                        let y0 = (y as f32 - 3.0 * escala).max(0.0) as u32;
                        (x0.min(w), y0.min(h), ((20.0 * escala) as u32 + 2).min(w - x0.min(w)), ((28.0 * escala) as u32 + 2).min(h - y0.min(h)))
                    })
                };
                let quer_input_agora = tela_chat.open || scripts.screens.focused();
                let so_html = html_base
                    && com_html
                    && !novo
                    && !resized
                    && !camada_velha
                    && tags.is_empty()
                    && tela_tags_area.is_none()
                    && !scripts.screens.dirty
                    && !scripts.screens.animando()
                    && !tela_chat.needs_draw(now)
                    && quer_input_agora == tela_input_publicado;
                if so_html {
                    html_dirty = false;
                    let r = crate::tela::union(crate::tela::union(html_mudou.take(), seta_ret(seta_desenhada)), seta_ret(seta_agora));
                    if let (Some(r), Some((fw, fh, px))) = (r, html.as_ref().and_then(|x| x.frame())) {
                        cv.clear_rect(r);
                        cv.set_clip(Some(r));
                        tela_chat.draw(cv, fonts, now);
                        scripts.screens.draw(cv, fonts);
                        crate::nui_html::composite_rect(&mut cv.px, cv.w, cv.h, px, fw, fh, r);
                        if let Some((cx, cy)) = seta_agora {
                            cv.cursor(cx as f32, cy as f32, escala);
                        }
                        cv.set_clip(None);
                        etapas.marca("desenho");
                        layer.publish(Some(cv), quer_input_agora, Some(r));
                        etapas.marca("entrega");
                        etapas.nota(format!("html {}x{}", r.2, r.3));
                        tela_publicada.clear();
                    }
                    seta_desenhada = seta_agora;
                } else {
                // v120c: a imagem tem 3440x1440 = 20 MB. Limpar e entregar ela inteira a cada mexida do mouse
                // travava o jogo. Tudo que se pinta fica no chat, nos nomes ou na área das telas: só isso é limpo
                // (o que tinha antes) e entregue (o que tinha antes + o que tem agora). Página HTML: tudo, como antes.
                let parcial = !novo && !resized && !camada_velha && !com_html && tela_canvas_limpa;
                // v136: com página HTML a imagem é refeita inteira; entrega só o retângulo que mudou desde a última entrega inteira
                let pode_diff = !novo && !resized && !camada_velha;
                let antes = crate::tela::union(crate::tela::union(Some(crate::tela::Chat::region(w, h)), tela_tags_area), tela_ui_area);
                // sempre: guarda o estado das telas para a próxima comparação
                let ui_mudou = scripts.screens.damage(w, h, fonts);
                let ui_area = scripts.screens.area(w, h, fonts);
                // sem nomes de jogadores na tela: redesenha SÓ o que mudou (a tela que mexeu, o cursor, o chat)
                let sem_nomes = tags.is_empty() && tela_tags_area.is_none();
                let recorte = (parcial && sem_nomes)
                    .then(|| crate::tela::union(tela_chat.needs_draw(now).then(|| crate::tela::Chat::region(w, h)), ui_mudou))
                    .flatten();
                match (recorte, parcial) {
                    (Some(r), _) => {
                        cv.clear_rect(r);
                        cv.set_clip(Some(r));
                    }
                    // nada mudou de verdade (ex.: o mouse parado): não pinta nem entrega nada
                    (None, true) if sem_nomes => cv.set_clip(Some((0, 0, 0, 0))), // (só o pedido de teclado pode ter mudado)
                    (None, true) => {
                        if let Some(r) = antes {
                            cv.clear_rect(r);
                        }
                    }
                    (None, false) => cv.clear(),
                }
                let quer_input = tela_chat.open || scripts.screens.focused();
                let nada = parcial && sem_nomes && recorte.is_none() && quer_input == tela_input_publicado;
                tela_chat.draw(cv, fonts, now);
                let area = crate::tela::draw_tags(cv, fonts, &tags);
                scripts.screens.draw(cv, fonts);
                cv.set_clip(None);
                let html_frame = html.as_ref().and_then(|x| x.frame());
                if let Some((fw, fh, px)) = html_frame {
                    crate::nui_html::composite(&mut cv.px, cv.w, cv.h, px, fw, fh);
                }
                if let (Some((_, true)), Some((cx, cy))) = (scripts.html_focus.as_ref(), html_cursor) {
                    cv.cursor(cx as f32, cy as f32, (h as f32 / 1080.0).max(0.75));
                }
                tela_canvas_limpa = !com_html && scripts.html_focus.is_none();
                let ui_now = !scripts.screens.is_empty() || scripts.screens.focused() || html_frame.is_some();
                if nada {
                    // a camada já mostra exatamente isto
                } else if tela_chat.visible(now) || area.is_some() || ui_now {
                    let part = match (recorte, parcial) {
                        (Some(r), _) => Some(r),
                        (None, true) => crate::tela::union(crate::tela::union(antes, area), ui_area),
                        (None, false) => None,
                    };
                    // nada pintado mas o pedido de teclado mudou: entrega 1 pixel (igual ao que já estava) só para avisar
                    let part = if recorte.is_none() && parcial && sem_nomes { Some((0, 0, 1, 1)) } else { part };
                    let part = match part {
                        Some(r) => {
                            tela_publicada.clear(); // entrega parcial: a cópia da entrega inteira fica velha
                            Some(r)
                        }
                        None => {
                            let r = if pode_diff && !tela_publicada.is_empty() {
                                cv.diferenca(&tela_publicada).or((quer_input != tela_input_publicado).then_some((0, 0, 1, 1)))
                            } else {
                                Some((0, 0, cv.w, cv.h))
                            };
                            tela_publicada.clear();
                            tela_publicada.extend_from_slice(&cv.px);
                            r
                        }
                    };
                    if let Some(r) = part {
                        etapas.marca("desenho");
                        layer.publish(Some(cv), quer_input, Some(r));
                        etapas.marca("entrega");
                        etapas.nota(format!("tela {}x{}", r.2, r.3));
                    }
                    tela_input_publicado = quer_input;
                    camada_velha = false;
                } else {
                    layer.publish(None, false, None);
 carregando_antes.clear();
                    tela_input_publicado = false;
                    camada_velha = true;
                }
                tela_ui_area = ui_area;
                tela_tags_area = area;
                // v140: a imagem agora tem a página inteira e a seta onde ela está
                html_base = com_html && !camada_velha;
                html_mudou = None;
                seta_desenhada = seta_agora;
                }
            }
            etapas.marca("desenho");
            // v151: com o pedido ligado o VODKA não passa ao jogo teclas, cliques nem o mouse da câmera
            // (o VODKA loga "6M overlay: the mod takes the input" quando lê)
            if tela_input_publicado != tela_input_logado {
                tela_input_logado = tela_input_publicado;
                log.line(&format!(
                    "tela: pedido de teclado/mouse ao VODKA {} (chat {}, tela com foco {}, pagina {})",
                    if tela_input_logado { "LIGADO: jogo sem teclas, cliques e camera do mouse" } else { "desligado" },
                    tela_chat.open as u8,
                    scripts.screens.focused() as u8,
                    scripts.html_focus.as_ref().map_or("-", |(n, _)| n.as_str())
                ));
            }
            // v154: a tela pegou o foco faz FIXA_ESPERA_MS -> congela a vista; soltou -> solta (só com camera = 1 conferida)
            if let Some(p) = fixa_gatilho.passo(tela_input_publicado, fixa_t0.elapsed().as_millis() as u64) {
                if crate::camera::vivo::pronto() {
                    log.line(&format!("camera: tela {} -> {}", if tela_input_publicado { "com foco" } else { "sem foco" }, p.descrever()));
                    crate::camera::vivo::pedir(p);
                }
            }
            // v140: o ritmo da imagem única (VODKA antigo) segurou uma entrega: vai agora, com a imagem como está
            if layer.pendente() {
                if let Some(cv) = tela_canvas.as_ref() {
                    layer.reenviar(cv);
                }
            }
            let modo = layer.modo();
            if layer.presents() > 0 && tela_modo_log != modo {
                tela_modo_log = modo;
                log.line(&match modo {
                    "v2" => "tela: entrega v2 (troca tripla): o VODKA pega sempre a imagem inteira, sem piscar".to_string(),
                    m => format!("tela: entrega {m} (VODKA sem a troca tripla): no maximo uma escrita por quadro do jogo"),
                });
            }
            etapas.marca("camada");
        }

        if crate::servidor_cfg::RECARREGAR.swap(false, Ordering::AcqRel) {
            log.line("servidor_cfg: recarregando o cliente AGORA para ligar a config do dono nesta sessao");
            if let Some(s) = session.as_mut() {
                s.close();
            }
            return;
        }
        if let Some(a) = atualizador.as_ref() {
            for l in a.drenar() {
                log.line(&l);
            }
            if a.reload_pedido() {
                log.line("auto_update: reload pedido pelo atualizador");
                if let Some(s) = session.as_mut() {
                    s.close();
                }
                return;
            }
        }

        if now >= next_cmd_check {
            next_cmd_check = now + Duration::from_millis(500);
            if let Some((seq, command)) = std::fs::read_to_string(dir.join("sixm-cmd.txt")).ok().and_then(|t| cmd::parse(t.lines().next().unwrap_or("")))
            {
                if seq > last_seq {
                    last_seq = seq;
                    if command == Command::Reload {
                        log.line(&format!("cmd {seq} Reload"));
                        if let Some(s) = session.as_mut() {
                            s.close();
                        }
                        return;
                    }
                    if let Command::Say { text } = &command {
                        let sent = session.as_mut().is_some_and(|s| s.send_chat(text));
                        log.line(&format!("cmd {seq} say: {}", if sent { "sent" } else { "not sent (not connected or protocol without chat)" }));
                        if sent && text.starts_with('/') {
                            // plain lines come back from the server with our name; commands do not
                            chat.push(format!("> {text}"));
                            let _ = write_output(dir, "sixm-chat.txt", chat.render().as_bytes());
                        }
                    } else {
                        let t_cmd = Instant::now();
                        let summary = execute(mem, base, seq, &command, dir);
                        log.line(&format!("cmd {seq} {command:?}: {summary} ({} ms)", t_cmd.elapsed().as_millis()));
                    }
                }
            }
        }

        for event in puppet::drain_report() {
            log.line(&event);
        }
        for l in crate::modelo::vivo::drenar_log() {
            log.line(&l);
        }
        if now >= next_puppet_log {
            next_puppet_log = now + Duration::from_secs(10);
            if let Some(line) = puppet::status() {
                log.line(&line);
            }
        }
        let ped = game::local_ped(mem, base);
        let pos = ped.and_then(|ped| game::read_position(mem, base, &ped));
        let heading = ped.and_then(|ped| game::read_heading_deg(mem, base, &ped));
        if pos.is_some() != had_player {
            had_player = pos.is_some();
            crate::mapa_inteiro::vivo::jogador(had_player);
            log.line(if had_player { "local player position available" } else { "local player not available (menu or loading)" });
        }
        if let Some(p) = pos {
            if now >= next_pos_log {
                log.line(&format!("pos x={:.2} y={:.2} z={:.2} heading={}", p[0], p[1], p[2], heading.map_or("?".to_string(), |h| format!("{h:.0}"))));
                // every second for the first 5 minutes, then every 10 s
                next_pos_log = now + Duration::from_secs(if started.elapsed() < Duration::from_secs(300) { 1 } else { 10 });
            }
        }

        if cru_pronto {
            if pos.is_some() && !hook::installed() {
                match hook::install(base) {
                    Ok(()) => log.line("cru: script hook installed"),
                    Err(e) => {
                        cru_pronto = false;
                        log.line(&format!("cru: PARADO (script hook failed: {e})"));
                    }
                }
            }
            // mundo_branco: take the start slot before the player exists (branco.rs).
            if cfg.branco.ligado && cfg.branco.cedo >= 1 {
                if let Some(l) = cru::vivo::largada_cedo(base, cfg.branco.cedo >= 2) {
                    log.line(&l);
                }
            }
            // Only while the local player exists: nothing is called in menus or loading.
            cru::vivo::ligar(cru_pronto && pos.is_some() && hook::installed());
            for l in cru::vivo::drenar() {
                log.line(&l);
            }
        }

        if pvp_pronto {
            if pos.is_some() && !hook::installed() {
                if let Err(e) = hook::install(base) {
                    log.line(&format!("combate: script hook failed: {e}"));
                }
            }
            crate::pvp::vivo::ligar(pos.is_some() && hook::installed());
        }

        if objeto_pronto {
            if pos.is_some() && !hook::installed() {
                if let Err(e) = hook::install(base) {
                    objeto_pronto = false;
                    log.line(&format!("objeto: PARADO (script hook failed: {e})"));
                }
            }
            crate::objeto::vivo::ligar(objeto_pronto && pos.is_some() && hook::installed());
            for l in crate::objeto::vivo::drenar() {
                log.line(&l);
            }
        }

        if blip_pronto {
            if pos.is_some() && !hook::installed() {
                if let Err(e) = hook::install(base) {
                    blip_pronto = false;
                    log.line(&format!("blip: PARADO (script hook failed: {e})"));
                }
            }
            blip::vivo::ligar(blip_pronto && pos.is_some() && hook::installed());
            for l in blip::vivo::drenar() {
                log.line(&l);
            }
        }

        if icones_pronto {
            if pos.is_some() && !hook::installed() {
                if let Err(e) = hook::install(base) {
                    icones_pronto = false;
                    log.line(&format!("icones: PARADO (script hook failed: {e})"));
                }
            }
            crate::icones::vivo::ligar(icones_pronto && pos.is_some() && hook::installed());
            for l in crate::icones::vivo::drenar() {
                log.line(&l);
            }
        }

        if clima_pronto {
            if pos.is_some() && !hook::installed() {
                if let Err(e) = hook::install(base) {
                    clima_pronto = false;
                    log.line(&format!("clima: PARADO (script hook failed: {e})"));
                }
            }
            crate::clima::vivo::ligar(clima_pronto && pos.is_some() && hook::installed());
            if Instant::now() >= proxima_tabela {
                proxima_tabela = Instant::now() + Duration::from_secs(10);
                if let Some((t, apelidos)) = crate::clima::ler_tabela(mem, base) {
                    let mut todos = t.clone();
                    todos.extend(apelidos.iter().copied());
                    if clima_tabela.as_ref() != Some(&todos) {
                        let nomes: Vec<String> = t.iter().map(|h| crate::clima::descrever_hash(*h)).collect();
                        log.line(&format!("clima: tabela de climas do jogo ({}): {}; apelidos {}", t.len(), nomes.join(", "), apelidos.len()));
                        crate::clima::vivo::set_tabela(todos.clone());
                        clima_tabela = Some(todos);
                    }
                }
            }
            for l in crate::clima::vivo::drenar() {
                log.line(&l);
            }
        }

        // v135: a câmera pediu um toque de S/W (cinematográfico do save depois da descida); só com a janela do jogo na frente
        if crate::camera::CUTUCAR.swap(false, Ordering::AcqRel) {
            if game_window_in_front() {
                let ok = press_key(0x53, 0x1F, 70) && press_key(0x57, 0x11, 70);
                log.line(&format!("camera: toque de S e W mandado ({})", if ok { "ok" } else { "SendInput falhou" }));
            } else {
                log.line("camera: toque de S/W pulado: a janela do jogo nao esta na frente");
            }
        }
        for l in crate::vida::vivo::drenar() {
            log.line(&l);
        }
        for l in crate::combustivel::vivo::drenar().into_iter().chain(crate::veiculo::vivo::drenar()).chain(crate::painel::vivo::drenar()).chain(crate::palco::vivo::drenar()) {
            log.line(&l);
        }
        for l in crate::roupa::drenar() {
            log.line(&l);
        }
        for l in crate::protagonista::vivo::drenar() {
            log.line(&l);
        }
        for l in crate::npc::vivo::drenar().into_iter().chain(crate::rostos::drenar()) {
            log.line(&l);
        }
        for l in crate::mundo_vazio::vivo::drenar() {
            log.line(&l);
        }
        for l in crate::mapa_inteiro::vivo::drenar() {
            log.line(&l);
        }
        for l in crate::historia_save::vivo::drenar() {
            log.line(&l);
        }
        for l in crate::cena::vivo::drenar() {
            log.line(&l);
        }
        if camera_pronto {
            if pos.is_some() && !hook::installed() {
                if let Err(e) = hook::install(base) {
                    camera_pronto = false;
                    log.line(&format!("camera: PARADO (script hook failed: {e})"));
                }
            }
            crate::camera::vivo::ligar(camera_pronto && pos.is_some() && hook::installed());
            // v130: a cutscene da abertura saiu (ou o jogador já está livre, ou 45 s depois de conectar): a câmera de cinema pode nascer
            if crate::camera::ESPERAR_ABERTURA.load(Ordering::Acquire)
                && (crate::primeira::jogador_pronto()
                    || crate::cru::ABERTURA_ENCERRAR.load(Ordering::Acquire)
                    || carregando_conectou.is_some_and(|t| now.duration_since(t) > Duration::from_secs(45)))
            {
                crate::camera::ESPERAR_ABERTURA.store(false, Ordering::Release);
                log.line("entrada: a cutscene da abertura saiu; a camera de cinema ja pode nascer");
            }
            for l in crate::camera::vivo::drenar() {
                log.line(&l);
            }
        }

        if menu_sinal_ok && now >= menu_prox {
            menu_prox = now + Duration::from_millis(100);
            // v127: lista compacta do parser (só leitura), regravada no máx. a cada 100 ms quando cresce.
            if let Some(t) = crate::esc::vivo::assinaturas_novas() {
                let _ = write_output(dir, "sixm-out-mapa-fonte-lista.txt", t.as_bytes());
            }
            let aberto = mem.u32(base + crate::pausa::CONT1 as u64).is_some_and(|c| c > 0);
            if aberto != menu_aberto {
                menu_aberto = aberto;
                crate::esc::vivo::MENU_ABERTO.store(aberto, std::sync::atomic::Ordering::Release);
                if teclas_abas {
                    crate::tela::win::set_bloquear_abas(aberto);
                }
                if aberto {
                    log.line(&format!("esc: menu de pausa ABERTO (pausadores classe 1 > 0); Tab/Q {}", if teclas_abas { "bloqueadas" } else { "livres (menu_esc_abas_teclas = 0)" }));
                } else {
                    crate::esc::vivo::MAPA_APP.store(false, std::sync::atomic::Ordering::Release);
                    let n = crate::tela::win::abas_engolidas();
                    log.line(&format!("esc: menu de pausa FECHADO; Tab/Q apagadas {n} vez(es) enquanto aberto"));
                }
            }
        }

        if let Some(p) = pausa_plano.as_mut() {
            if now >= proxima_pausa {
                proxima_pausa = now + Duration::from_millis(20);
                if let Some(l) = crate::pausa::ler(mem, base) {
                    let mut linhas = Vec::new();
                    let ticks = hook::TICKS.load(std::sync::atomic::Ordering::Relaxed);
                    let ms = log.start.elapsed().as_millis() as u64;
                    let acoes = p.passo(&l, ticks, ms, &mut linhas);
                    crate::pausa::vivo::aplicar(base, &acoes, p.travando());
                    for x in linhas {
                        log.line(&x);
                    }
                }
            }
        }

        if hud_pronto {
            if pos.is_some() && !hook::installed() {
                if let Err(e) = hook::install(base) {
                    hud_pronto = false;
                    log.line(&format!("hud: PARADO (script hook failed: {e})"));
                }
            }
            crate::hud::vivo::ligar(hud_pronto && pos.is_some() && hook::installed());
            if Instant::now() >= proxima_hud {
                proxima_hud = Instant::now() + Duration::from_millis(200);
                if let Some(t) = crate::hud::ler_tipos(mem, base) {
                    crate::hud::vivo::set_tipos(t);
                }
                crate::hud::vivo::set_conversa_mgr(crate::hud::ler_conversa_mgr(mem, base));
            }
            for l in crate::hud::vivo::drenar() {
                log.line(&l);
            }
        }

        if dev_pronto {
            if pos.is_some() && !hook::installed() {
                if let Err(e) = hook::install(base) {
                    dev_pronto = false;
                    log.line(&format!("dev: PARADO (script hook failed: {e})"));
                }
            }
            dev::vivo::ligar(dev_pronto && pos.is_some() && hook::installed());
            // a tecla do noclip vem do gancho de teclado da tela; sem a camada da tela ele não é ligado lá
            if tela_layer.is_none() && now >= dev_next_keyhook {
                dev_next_keyhook = now + Duration::from_secs(1);
                crate::tela::win::install();
            }
            for l in dev::vivo::drenar() {
                log.line(&l);
            }
        }

        if zerado_pronto {
            if pos.is_some() && !hook::installed() {
                if let Err(e) = hook::install(base) {
                    zerado_pronto = false;
                    log.line(&format!("zerado: PARADO (script hook failed: {e})"));
                }
            }
            crate::zerado::vivo::ligar(zerado_pronto && pos.is_some() && hook::installed());
            for l in crate::zerado::vivo::drenar() {
                log.line(&l);
            }
        }

        if armas_pronto {
            if pos.is_some() && !hook::installed() {
                if let Err(e) = hook::install(base) {
                    armas_pronto = false;
                    log.line(&format!("armas: PARADO (script hook failed: {e})"));
                }
            }
            crate::armas::vivo::ligar(armas_pronto && pos.is_some() && hook::installed());
            for l in crate::esquiva::drenar() {
                log.line(&l);
            }
            for l in crate::armas::vivo::drenar() {
                log.line(&l);
            }
        }

        // v137: HUD do jogo desligado pelas opções de interface (barra de vida, avisos da história, marcadores...)
        if pos.is_some() && now >= opcoes_proximo {
            opcoes_proximo = now + Duration::from_millis(250);
            for l in crate::opcoes::vivo::tick(mem, base) {
                log.line(&l);
            }
        }
        if autosave_pronto {
            if pos.is_some() && !hook::installed() {
                if let Err(e) = hook::install(base) {
                    autosave_pronto = false;
                    log.line(&format!("autosave: PARADO (script hook failed: {e})"));
                }
            }
            crate::autosave::vivo::ligar(autosave_pronto && pos.is_some() && hook::installed());
            for l in crate::autosave::vivo::drenar() {
                log.line(&l);
            }
        }

        if cfg.branco.ligado {
            if let Some(l) = crate::proprio::vivo::rotear_motor(mem, base) {
                log.line(&l);
            }
        }
        if cfg.proprio.thread && pos.is_some() && !hook::installed() {
            if let Err(e) = hook::install(base) {
                log.line(&format!("thread_proprio: gancho falhou ({e})"));
            }
        }
        if let Some(l) = crate::proprio::vivo::continuar_tarde(mem, base) {
            log.line(&l);
        }
        for l in crate::proprio::vivo::drenar() {
            log.line(&l);
        }
        if primeira_pronto {
            if pos.is_some() && !hook::installed() {
                if let Err(e) = hook::install(base) {
                    primeira_pronto = false;
                    log.line(&format!("primeira_vez: PARADO (script hook failed: {e})"));
                }
            }
            crate::primeira::vivo::ligar(primeira_pronto && pos.is_some() && hook::installed());
            for l in crate::primeira::vivo::drenar() {
                log.line(&l);
            }
            let plano_b_novo = crate::primeira::PLANO_B.load(std::sync::atomic::Ordering::Acquire) && !PLANO_B_GRAVADO.swap(true, std::sync::atomic::Ordering::AcqRel);
            if plano_b_novo && cfg.server.is_some() {
                // v189: com servidor nunca grava o plano B (ver o comentario no inicio de run())
                log.line("plano B: armado, mas NAO gravado (ha servidor configurado)");
            } else if plano_b_novo {
                let _ = std::fs::write(dir.join(crate::primeira::PLANO_B_ARQUIVO), b"1");
                chat.push("[6M] Tela preta: reabra o jogo (a proxima abertura usa outro caminho).".into());
                log.line("plano B: gravado; chat: reabra o jogo");
            }
        }

        // v102c medição do mapa (só leitura, `menu_esc_medir = 1`). v101c: a leitura completa levava 90 s (17 GB) e o jogador já
        // tinha saído do mapa. Agora: 1 varredura completa em segundo plano logo que o jogador existe, que guarda só os blocos de
        // 1 MiB onde há widgets; depois do ESC, a cada 5 s por 60 s, leitura RÁPIDA só nesses blocos (tempo no log e no arquivo).
        if esc_pronto && (esc_cfg.medir || esc_cfg.so_map) {
            if pos.is_some() && !MAPA_APRENDER.swap(true, Ordering::AcqRel) {
                log.line("esc: aprendendo onde ficam os widgets da tela (1 varredura em segundo plano, ate ~90 s)");
                std::thread::spawn(move || {
                    let t = Instant::now();
                    let r = std::panic::catch_unwind(|| {
                        let reg = regioes_legiveis();
                        let w = crate::esc::achar_widgets(&SelfMem, base, &reg);
                        (w.len(), crate::esc::blocos_de_widgets(&w, &reg))
                    });
                    let linha = match r {
                        Ok((n, b)) => {
                            let mb: usize = b.iter().map(|x| x.1).sum::<usize>() >> 20;
                            let l = format!("esc: {n} widgets achados em {} ms; leitura rapida vai varrer {} bloco(s), {mb} MiB", t.elapsed().as_millis(), b.len());
                            if let Ok(mut g) = MAPA_BLOCOS.lock() {
                                *g = Some(b);
                            }
                            l
                        }
                        Err(_) => "esc: aprender falhou (panic contido)".into(),
                    };
                    if let Ok(mut g) = MAPA_LOG.lock() {
                        g.push(linha);
                    }
                });
            }
            if let Ok(mut g) = MAPA_LOG.try_lock() {
                for l in g.drain(..) {
                    log.line(&l);
                }
            }
            if crate::esc::vivo::listas_vistas() > mapa_vivo_listas {
                mapa_vivo_listas = crate::esc::vivo::listas_vistas();
                // v127: toda abertura nova do ESC recomeça as leituras (no v125 a 2ª abertura, a do mapa, não recomeçou: as leituras
                // seguiram com os blocos aprendidos ANTES do mapa abrir e a barra nunca foi achada).
                if true {
                    mapa_vivo_t0 = Some(Instant::now());
                    mapa_vivo_feitos = 0;
                    log.line("esc: ESC visto; abra o Mapa e fique nele 2 minutos (MAP, BRIEF, PROGRESS): leitura a cada 5 s por 120 s");
                    // v104c: os widgets do mapa nascem quando o mapa abre (v102c/v103c: fora dos blocos aprendidos antes).
                    // Varredura completa de novo 10 s depois do ESC (com o mapa já aberto); os blocos novos substituem os antigos.
                    let procurar_textos = !esc_cfg.sem_textos && MAPA_TEXTOS_FEITOS.load(Ordering::Acquire) < 2;
                    let d_textos = dir.to_path_buf();
                    if !MAPA_RESCAN.swap(true, Ordering::AcqRel) {
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_secs(4));
                            let t = Instant::now();
                            let r = std::panic::catch_unwind(|| {
                                let reg = regioes_legiveis();
                                let w = crate::esc::achar_widgets(&SelfMem, base, &reg);
                                (w.len(), crate::esc::blocos_de_widgets(&w, &reg))
                            });
                            let linha = match r {
                                Ok((n, b)) => {
                                    // troca (não junta): blocos sobrepostos dariam ponteiros repetidos e listas falsas.
                                    let mut g = MAPA_BLOCOS.lock().unwrap_or_else(|e| e.into_inner());
                                    let todos = b;
                                    let mb: usize = todos.iter().map(|x| x.1).sum::<usize>() >> 20;
                                    let l = format!("esc: varredura com o mapa aberto: {n} widgets em {} ms; agora {} bloco(s), {mb} MiB", t.elapsed().as_millis(), todos.len());
                                    *g = Some(todos);
                                    l
                                }
                                Err(_) => "esc: varredura com o mapa aberto falhou (panic contido)".into(),
                            };
                            if let Ok(mut g) = MAPA_LOG.lock() {
                                g.push(linha);
                            }
                            // v124 (só leitura): com o mapa aberto, procura "year(s) ago" (ASCII/UTF-16) na memória toda e quem aponta
                            // para esses textos nos blocos dos widgets; e despeja o uiConditionStore (condições por nome da UI).
                            if procurar_textos {
                                let n = MAPA_TEXTOS_FEITOS.fetch_add(1, Ordering::AcqRel) + 1;
                                let linhas = std::panic::catch_unwind(|| mapa_textos(base, &d_textos, n))
                                    .unwrap_or_else(|_| vec!["esc: textos do mapa: procura falhou (panic contido)".into()]);
                                if let Ok(mut g) = MAPA_LOG.lock() {
                                    g.extend(linhas);
                                }
                            }
                            MAPA_RESCAN.store(false, Ordering::Release);
                        });
                    }
                }
            }
            let blocos = MAPA_BLOCOS.try_lock().ok().and_then(|g| g.clone());
            if let (Some(t0), Some(blocos)) = (mapa_vivo_t0, blocos) {
                if mapa_vivo_feitos < MAPA_VIVO_N && t0.elapsed().as_secs() >= 5 * (mapa_vivo_feitos as u64 + 1) && !MAPA_VIVO_RODANDO.swap(true, Ordering::AcqRel) {
                    mapa_vivo_feitos += 1;
                    MAPA_VIVO_SEQ.fetch_add(1, Ordering::AcqRel);
                    let k = MAPA_VIVO_SEQ.load(Ordering::Acquire);
                    let d = dir.to_path_buf();
                    let seg = t0.elapsed().as_secs();
                    let mapa_vivo_feitos_agora = mapa_vivo_feitos;
                    std::thread::spawn(move || {
                        let t = Instant::now();
                        let r = std::panic::catch_unwind(|| {
                            let tt = Instant::now();
                            let agora = move || tt.elapsed().as_millis() as u64;
                            crate::esc::medir_widgets(&SelfMem, base, &blocos, &agora, 3_000)
                        });
                        let ms = t.elapsed().as_millis();
                        // v124: a barra de abas é só LIDA (o corte 3 -> 1 do v105c derrubou o jogo ao fechar o mapa). Resumo no log
                        // nas 3 primeiras leituras de cada ESC (abas achadas + campos que mudam entre elas).
                        if let Ok(m) = &r {
                            if mapa_vivo_feitos_agora <= 3 {
                                if let Ok(mut g) = MAPA_LOG.lock() {
                                    if m.abas.is_empty() {
                                        g.push(format!("esc: abas do mapa: barra NAO achada na leitura {k} (mapa fechado ou forma diferente)"));
                                    }
                                    g.extend(m.resumo.iter().cloned());
                                }
                            }
                        }
                        let (texto, linha) = match r {
                            Ok(m) => (
                                format!("# leitura {k}: {seg} s depois do ESC; {} linha(s) de widget, {} lista(s) em {ms} ms\n{}", m.linhas, m.listas, m.texto),
                                format!("esc: leitura {k} ({seg} s depois do ESC): {} listas em {ms} ms -> sixm-out-mapa-vivo-{k}.txt", m.listas),
                            ),
                            Err(_) => ("leitura falhou (panic contido)\n".into(), format!("esc: leitura {k} falhou")),
                        };
                        let _ = write_output(&d, &format!("sixm-out-mapa-vivo-{k}.txt"), texto.as_bytes());
                        if let Ok(mut g) = MAPA_LOG.lock() {
                            g.push(linha);
                        }
                        MAPA_VIVO_RODANDO.store(false, Ordering::Release);
                    });
                }
            }
        }

        if esc_pronto {
            let (linhas, arquivos) = crate::esc::vivo::drenar();
            for l in linhas {
                log.line(&l);
            }
            for (nome, texto) in arquivos {
                let _ = write_output(dir, &nome, texto.as_bytes());
            }
        }

        if carro_pronto {
            if pos.is_some() && !hook::installed() {
                if let Err(e) = hook::install(base) {
                    carro_pronto = false;
                    log.line(&format!("carro: PARADO (script hook failed: {e})"));
                }
            }
            crate::carro::vivo::ligar(carro_pronto && pos.is_some() && hook::installed());
            for l in crate::carro::vivo::drenar() {
                log.line(&l);
            }
        }

        if entry.mode != entrada::Mode::Off && !entry_failed && now >= next_entry {
            next_entry = now + Duration::from_millis(500);
            if let Err(e) = entry_tick(base, &mut entry, pos.is_some(), log) {
                entry_failed = true;
                log.line(&format!("entrada: stopped ({e})"));
            }
        }

        if continuar.ligado && continuar.acabou.is_none() {
            if continuar.passo(now, pos.is_some(), game_window_in_front()) {
                let ok = press_shift();
                if continuar.toques == 1 || !ok {
                    log.line(&format!("auto_continuar: SHIFT {} (toque {})", if ok { "mandado" } else { "recusado pelo Windows" }, continuar.toques));
                }
            }
            if let Some(why) = continuar.acabou {
                log.line(&format!("auto_continuar: parou ({why}) depois de {} toques", continuar.toques));
            }
        }

        if session_plan.mode != entrada::SessionMode::Off && now >= next_session {
            next_session = now + Duration::from_millis(500);
            session_tick(mem, base, &mut session_plan, pos.is_some(), &mut session_seen, log);
        }

        // v189: a volta lenta dizia só "resto" (tudo depois da camada); agora módulos/conexão/voz/rede/scripts separados
        etapas.marca("modulos");
        let Some(server) = cfg.server else { continue };
        if let Some(why) = session.as_ref().and_then(|s| s.closed().map(str::to_owned)) {
            log.line(&format!("server closed the connection: {why}"));
            session = None;
        }
        if session.as_ref().is_some_and(|s| now.duration_since(s.last_rx()) > SERVER_SILENCE) {
            log.line("server went silent; reconnecting");
            session = None;
        }
        if session.is_none() && pos.is_some() && now >= next_connect {
            next_connect = now + RECONNECT_EVERY;
            match link::connect(cfg.protocol, server, &cfg.name, &creds, Duration::from_millis(1200)) {
                Ok(mut s) => {
                    carregando.servidor_diz.clear();
                    log.line(&format!("connected to {server}: {}", s.label()));
                    if let Some((op, json)) = conta.conectou(!creds.license.is_empty()) {
                        s.send_account(op, &json);
                    }
                    if cfg.protocol == link::Protocol::Lv {
                        scripts.start_download(server, dir.join("sixm-cache"));
                        log.line("scripts: baixando os scripts de cliente do servidor");
                    }
                    session = Some(s);
                    look_sent = None;
                    local_combat = combat::Local::default();
                    remote_names.clear();
                    prev = None;
                }
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => log.line(&format!("{server}: {e}")),
                Err(_) => {
                    // deferrals.update do servidor: no log (o launcher lê "servidor diz:") e na tela de carregamento
                    let t = crate::lv::CONNECT_TEXT.lock().map(|t| t.clone()).unwrap_or_default();
                    if !t.is_empty() && t != carregando.servidor_diz {
                        log.line(&format!("servidor diz: {t}"));
                        carregando.servidor_diz = t;
                    }
                }
            }
        }
        etapas.marca("conexao");
        if let Some(v) = voz.as_ref() {
            if let Some(h) = heading {
                voz_compass = voz::compass_from_game(h);
            }
            if let Some(p) = pos {
                v.listener([p[0] as f32, p[1] as f32, p[2] as f32], voz_compass);
            }
            v.update(session.is_some());
            // HUD: estado da voz vira o evento local `6m:voz` dos scripts quando muda
            let e = v.estado();
            if e != voz_estado {
                voz_estado = e;
                if let Some(e) = e {
                    // v156: vira o evento local `6m:voz` dos scripts (o HUD do RP mostra o alcance e quem fala)
                    log.line(&format!("voz: estado 6m:voz {}", e.evento_json()));
                    scripts.local_event("6m:voz", &e.evento_json());
                }
            }
            let mut notes = false;
            while let Some(n) = v.note() {
                log.line(&n);
                chat.push(n);
                notes = true;
            }
            if notes {
                let _ = write_output(dir, "sixm-chat.txt", chat.render().as_bytes());
            }
        }
        etapas.marca("voz");
        if session.is_none() && scripts.active() {
            scripts.stop_all();
        }
        let Some(s) = session.as_mut() else {
            let out = scripts.poll();
            for l in &out.logs {
                log.line(l);
            }
            pedir_camera(&out.camera, log);
            etapas.marca("scripts");
            continue;
        };
        // Morte instantânea (morte.rs): roda no gancho; aqui só log, eventos aos scripts e o aviso ao servidor.
        if crate::morte::vivo::pronto() {
            if pos.is_some() && !hook::installed() && !hook_failed {
                if let Err(e) = hook::install(base) {
                    hook_failed = true;
                    log.line(&format!("morte: script hook failed: {e}"));
                }
            }
            crate::morte::vivo::ligar(pos.is_some() && hook::installed());
            for l in crate::morte::vivo::drenar() {
                log.line(&l);
            }
            for (nome, args) in crate::morte::vivo::eventos() {
                scripts.local_event(&nome, &args);
            }
            if crate::morte::vivo::tirar_aviso() {
                // morte que o servidor não decidiu (queda, script): vida 0 no Loadout = o servidor mata e manda o ponto
                s.send_loadout(&combat::Loadout { weapon: combat::WEAPON_UNKNOWN, health: 0, armor: -1 });
                log.line("morte: servidor avisado (Loadout vida 0)");
            }
        }
        if let Some(v) = voz.as_ref() {
            for _ in 0..20 {
                let Some((seq, range, opus)) = v.take() else { break };
                s.send_voice(seq, range, &opus);
            }
        }
        if let Some(p) = pos {
            let vel = match prev {
                Some((pp, t)) if now.duration_since(t).as_secs_f64() > 0.001 => {
                    let dt = now.duration_since(t).as_secs_f64();
                    [(p[0] - pp[0]) / dt, (p[1] - pp[1]) / dt, (p[2] - pp[2]) / dt]
                }
                _ => [0.0; 3],
            };
            if carro_pronto {
                if let Some(ext) = crate::carro::vivo::ext_local() {
                    s.set_ext(&ext);
                }
            }
            // v130: MEDIDO no v130c: o jogador aparece em (0,0,0) antes do jogo pôr ele no mundo; essa posição ia para o servidor,
            // virava a "última posição boa" e o resgate "preso nas correções" mandou o jogador para (0,0,0) (no mar). Nunca manda.
            // v136: no máximo a cada 45 ms (o laço anda a 60/s com tela aberta; a posição continua a ~20/s)
            if crate::combat::posicao_de_verdade([p[0] as f32, p[1] as f32, p[2] as f32]) && now.duration_since(posicao_enviada) >= Duration::from_millis(45) {
                posicao_enviada = now;
                s.send_position(p, vel, heading);
            }
            prev = Some((p, now));
        }
        // Our model + outfit for the other players' puppets (`aparencia_ler = 1`, look.rs).
        // v140: a roupa mudou por SixmWearItem/SixmRemoveItem (roupa.rs): lê de novo em 1,5 s (o jogo troca a peça
        // alguns quadros depois) e manda; a leitura também alimenta SixmGetWornItems (mesmo sem aparencia_ler).
        if crate::roupa::tirar_mudou() {
            look_next = now + Duration::from_millis(1500);
            roupa_ler = true;
        }
        if (cfg.look.ler || roupa_ler) && pos.is_some() && now >= look_next {
            look_next = now + Duration::from_secs(10);
            roupa_ler = false;
            let read = if hook::installed() { Ok(()) } else { hook::install(base).map_err(|e| e.to_string()) }.and_then(|()| read_local_look(mem, base));
            match read {
                Ok(look) => {
                    look_error.clear();
                    crate::roupa::guardar_usando(&look.items);
                    if cfg.look.ler && look_sent.as_ref() != Some(&look) {
                        let sent = s.send_event(crate::look::EVENT, &crate::look::encode_args(&look));
                        log.line(&format!("aparencia: {} {}", look.summary(), if sent { "enviada ao servidor" } else { "NAO enviada (protocolo sem eventos)" }));
                        if sent {
                            look_sent = Some(look);
                        }
                    }
                }
                Err(e) => {
                    if e != look_error {
                        log.line(&format!("aparencia: nao consegui ler a roupa ({e})"));
                        look_error = e;
                    }
                }
            }
        }
        let mut events = s.poll();
        etapas.marca("rede");
        // Server vehicles (lv EntityKind::Vehicle) go to carro.rs; only players stay in `remotes`.
        if let Some(all) = events.remotes.take() {
            let (players, vehicles) = crate::link::split_world(all);
            if carro_pronto {
                let lista: Vec<crate::carro::VeiculoServidor> = vehicles
                    .iter()
                    .map(|r| crate::carro::VeiculoServidor { id: r.id, modelo: r.name.clone(), pos: r.pos, heading_deg: r.heading_deg })
                    .collect();
                crate::carro::vivo::servidor(&lista);
                let jog: Vec<(u16, Option<crate::estado::Ext>)> = players.iter().map(|r| (r.id, r.ext)).collect();
                crate::carro::vivo::jogadores(&jog);
            }
            events.remotes = Some(players);
        }
        if let Some(v) = voz.as_ref() {
            for pkt in &events.voice {
                v.incoming(pkt);
            }
            for (name, args) in &events.server_events {
                if name == "__lv:radio" {
                    if let Some((id, on)) = voz::radio_evento(args) {
                        log.line(&format!("voz: jogador {id} {} no radio", if on { "falando" } else { "parou de falar" }));
                    }
                }
                if name == "__lv:voice" {
                    if let Some((enabled, ranges)) = voz::parse_server_voice(args) {
                        v.server(enabled, &ranges);
                        log.line(&format!("voz: servidor {} alcances {ranges:?}", if enabled { "liga" } else { "desliga" }));
                    }
                }
            }
            if let Some(remotes) = &events.remotes {
                for r in remotes {
                    // v193: voz pelo rádio vem do meu lado (volume cheio), não de onde ele está
                    let p = match pos.filter(|_| voz::no_radio(r.id)) {
                        Some(p) => [p[0] as f32, p[1] as f32, p[2] as f32],
                        None => r.pos,
                    };
                    v.speaker(r.id, p);
                }
                // quem fala no rádio de longe (fora do snapshot) também é ouvido
                if let Some(p) = pos {
                    for id in voz::radio_ids() {
                        if !remotes.iter().any(|r| r.id == id) {
                            v.speaker(id, [p[0] as f32, p[1] as f32, p[2] as f32]);
                        }
                    }
                }
            }
        }
        for (op, json) in &events.account {
            let (next, line) = conta.resposta(*op, json);
            log.line(&line);
            if let Some((op, json)) = next {
                s.send_account(op, &json);
            }
        }
        if !events.chat.is_empty() {
            for line in events.chat {
                log.line(&format!("chat {line}"));
                chat.push(line);
            }
            let _ = write_output(dir, "sixm-chat.txt", chat.render().as_bytes());
        }
        // Server teleport (spawn point, saved position, /tp): applied to the local player with the call
        // that was measured moving it. Kept until the player exists and the script hook answers.
        for (name, args) in &events.server_events {
            if let Some((to, _heading)) = combat::parse_teleport(name, args) {
                if combat::posicao_de_verdade(to) {
                    nascer.servidor_mandou();
                    let agora_ms = now.duration_since(started).as_millis() as u64;
                    if crate::chao::teleporte_repetido(ultimo_tp, to, agora_ms) && server_tp.is_none() {
                        log.line(&format!("server teleport: repetido ({:.1}, {:.1}, {:.1}); ja aplicado, ignorado", to[0], to[1], to[2]));
                    } else if crate::palco::teleporte_liberado(to) {
                        server_tp = Some((to, 0u8));
                        tp_adiado = None;
                    } else {
                        // v157b: palco da tela de personagem ativo: o teleporte para longe dele espera o palco soltar
                        if tp_adiado.is_none() {
                            log.line(&format!("server teleport: adiado ate o palco soltar ({:.1}, {:.1}, {:.1})", to[0], to[1], to[2]));
                        }
                        tp_adiado = Some(to);
                    }
                } else {
                    log.line(&format!("server teleport: RECUSADO para ({:.1}, {:.1}, {:.1}): e a origem do mapa (posicao que o servidor guardou antes do jogador existir)", to[0], to[1], to[2]));
                }
            }
            if name == "__lv:respawn" {
                nascer.servidor_mandou();
            }
            // morte.rs: a nossa morte vira morte falsa; o respawn do servidor leva ao ponto com vida cheia (mesmo com combat = 0)
            if crate::morte::vivo::pronto() {
                match (combat::parse_event(name, args), s.my_id()) {
                    (Some(combat::ServerEvent::Death { victim, killer, weapon, .. }), Some(me)) if victim == me && crate::morte::ligada() => {
                        crate::morte::vivo::morte_do_servidor((killer != combat::NO_TARGET).then_some(killer), weapon);
                    }
                    (Some(combat::ServerEvent::Respawn { pos, heading, .. }), _) if crate::morte::ligada() => {
                        crate::morte::vivo::ponto(Some(pos), Some(heading));
                    }
                    _ => {}
                }
            }
            if let Some(j) = crate::modelo::parse_evento(name, args) {
                log.line(&format!("modelo: servidor pediu personagem {j:?}"));
                jogador_modelo = j.resolver(true);
                jogador_pedido = false;
            }
            if let Some((id, look)) = crate::look::parse_server(name, args) {
                if Some(id) != s.my_id() {
                    log.line(&format!("aparencia: jogador {id}: {}", look.summary()));
                    puppet::set_look(id, &look);
                }
            }
            if let Some(l) = crate::cru::evento_transito(name, args) {
                log.line(&l);
            }
            if let Some(l) = crate::cru::evento_procurado(name, args) {
                log.line(&l);
            }
            if let Some(linhas) = crate::servidor_cfg::parse_evento(name, args) {
                let texto = crate::servidor_cfg::arquivo(&linhas);
                let antes = std::fs::read_to_string(dir.join(crate::servidor_cfg::ARQUIVO)).unwrap_or_default();
                let _ = write_output(dir, crate::servidor_cfg::ARQUIVO, texto.as_bytes());
                for l in crate::servidor_cfg::aplicar_ao_vivo(&linhas) {
                    log.line(&l);
                }
                for l in crate::servidor_cfg::decidir(&antes, &texto) {
                    log.line(&l);
                }
                // personagem: vale na hora (as outras chaves valem pela recarga do cliente, servidor_cfg::decidir)
                if let Some(j) = linhas.iter().find(|(k, _)| k == "modelo_jogador").and_then(|(_, v)| crate::modelo::Jogador::parse(v)) {
                    if j != jogador_modelo {
                        log.line(&format!("modelo: servidor (config) pediu personagem {j:?}"));
                        jogador_modelo = j;
                        jogador_pedido = false;
                    }
                }
            }
            if let Some(p) = crate::armas::parse_evento(name, args) {
                if armas_pronto {
                    log.line(&format!("armas: servidor {name} {args}: {}", crate::armas::vivo::pedir(p)));
                } else {
                    log.line(&format!("armas: {name} ignorado (armas = 0 ou parado)"));
                }
            }
            if let Some(p) = crate::clima::parse_evento(name, args) {
                if clima_pronto {
                    crate::clima::vivo::pedir(p);
                } else {
                    log.line(&format!("clima: {name} ignorado (clima = 0 ou parado)"));
                }
            }
            // Personagem do base-6m escolhido: modelo por sexo (só com modelo = 1 e modelo_por_sexo = 1).
            if name == "base6m:identidade" {
                if let Some(sexo) = crate::modelo::sexo_de_identidade(args) {
                    match cfg.modelo.para_sexo(sexo) {
                        Some((modelo, roupa)) => {
                            let r = match hook::install(base) {
                                Ok(()) => crate::modelo::vivo::pedir(crate::modelo::Pedido::Trocar { modelo, roupa }),
                                Err(e) => format!("script hook failed: {e}"),
                            };
                            log.line(&format!("modelo: personagem sexo {sexo} -> {modelo:#x}: {r}"));
                        }
                        None => log.line(&format!("modelo: personagem sexo {sexo}; modelo_por_sexo desligado ou sem modelo_{}", sexo.to_ascii_lowercase())),
                    }
                }
            }
            if let Some(p) = blip::parse_evento(name, args) {
                if blip_pronto {
                    blip::vivo::pedir(p);
                } else if name.starts_with("__lv:blip") || name == "__lv:waypoint" {
                    log.line(&format!("blip: {name} ignorado (blips = 0 ou parado)"));
                }
            }
            // Messages scripts send to this player (FiveM-style chat:addMessage) go to the chat history too.
            if name == "chat:addMessage" {
                if let Some(line) = crate::chat::from_add_message(args) {
                    log.line(&format!("chat {line}"));
                    chat.push(line);
                    let _ = write_output(dir, "sixm-chat.txt", chat.render().as_bytes());
                }
            }
        }
        // scripts de cliente: eventos do servidor, posições, timers; o que pediram vai ao servidor e ao chat
        {
            let mut w = scripts.world.borrow_mut();
            w.my_id = s.my_id().unwrap_or(0);
            w.my_name = cfg.name.clone();
            if let Some(p) = pos {
                w.pos = [p[0] as f32, p[1] as f32, p[2] as f32];
            }
            if let Some(hd) = heading {
                w.heading = hd;
            }
            if let Some(remotes) = &events.remotes {
                w.players = remotes.iter().map(|r| (r.id, r.name.clone(), r.pos)).collect();
            }
        }
        for (name, args) in &events.server_events {
            if !name.starts_with("__lv:") {
                scripts.server_event(name, args);
            }
        }
        let out = scripts.poll();
        etapas.marca("scripts");
        for l in &out.logs {
            log.line(l);
        }
        pedir_camera(&out.camera, log);
        for (name, args) in &out.server_events {
            s.send_event(name, args);
        }
        for c in &out.server_commands {
            s.send_chat(c);
        }
        if !out.chat.is_empty() {
            for l in out.chat {
                chat.push(l);
            }
            let _ = write_output(dir, "sixm-chat.txt", chat.render().as_bytes());
        }
        // freemode: personagem (2 s depois de o jogador existir) e ponto padrão (sem teleporte do servidor)
        // Espera o sinal da primeira entrada (primeira.rs: jogador com controle e tela livre); sem ele, 60 s.
        if pos.is_some() {
            let desde = *jogador_desde.get_or_insert(now);
            let pronto = crate::primeira::jogador_pronto() || !cfg.primeira.ligado || now.duration_since(desde) > Duration::from_secs(60);
            if abertura_fim.is_none() && crate::cru::ABERTURA_ENCERRAR.load(std::sync::atomic::Ordering::Acquire) {
                abertura_fim = Some(now);
                if cfg.branco.ligado && cfg.branco.cedo_atividades == 1 {
                    log.line("mundo_branco: abertura encerrada; atividades/blips da historia entram em 3 s (mundo_branco_atividades_cedo)");
                }
            }
            // v106: com mundo_branco_atividades_cedo, 3 s depois de a abertura ser encerrada (ela sai em ~0.2 s, v97c..v105c).
            let cedo_ok = cfg.branco.cedo_atividades == 1 && abertura_fim.is_some_and(|t| now.duration_since(t) > Duration::from_secs(3));
            let pronto_atv = pronto || cedo_ok;
            // v108: UI da história no mesmo instante em que a abertura é encerrada (o tutorial WASD/Mouse vem logo depois).
            if !ui_feito && cfg.branco.ligado && cfg.branco.ui_historia == 1 && (abertura_fim.is_some() || pronto) {
                ui_feito = true;
                log.line(&format!("{} (t {:.1} s com jogador)", crate::atividades::vivo::aplicar_ui(mem, base), now.duration_since(desde).as_secs_f32()));
            }
            if pronto_atv && !atividades_feito && cfg.branco.ligado && cfg.branco.atividades == 1 && now.duration_since(desde) > Duration::from_secs(2) {
                atividades_feito = true;
                log.line(&format!("{} (t {:.1} s com jogador)", crate::atividades::vivo::aplicar(mem, base), now.duration_since(desde).as_secs_f32()));
            }
            if pronto_atv && !blips_feito && cfg.branco.ligado && cfg.branco.blips == 1 && now.duration_since(desde) > Duration::from_secs(2) {
                blips_feito = true;
                log.line(&format!("{} (t {:.1} s com jogador)", crate::atividades::vivo::aplicar_blips(mem, base), now.duration_since(desde).as_secs_f32()));
            }
            if pronto && !jogador_pedido && now.duration_since(desde) > Duration::from_secs(2) {
                jogador_pedido = true;
                let ja_trocou = jogador_trocou;
                jogador_trocou |= !matches!(jogador_modelo, crate::modelo::Jogador::Historia | crate::modelo::Jogador::Padrao);
                let semente = crate::modelo::model_hash(&cfg.name) ^ (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64));
                if jogador_trocou || ja_trocou {
                    let r = pedir_jogador(mem, base, jogador_modelo, semente);
                    log.line(&format!("modelo: personagem {jogador_modelo:?}: {r}"));
                }
            }
            let semente = crate::modelo::model_hash(&cfg.name) ^ (std::process::id() as u64) << 20;
            let ms = now.duration_since(started).as_millis() as u64;
            if let Some(p) = nascer.tick(&cfg.nascer, cfg.server.is_some(), pronto, ms, semente).filter(|_| !crate::palco::ativo_agora()) {
                log.line(&format!("freemode: servidor nao mandou ponto em {} s; nascendo em {:.1} {:.1} {:.1}", cfg.nascer.espera_s, p[0], p[1], p[2]));
                if server_tp.is_none() {
                    server_tp = Some(([p[0], p[1], p[2]], 0u8));
                }
            }
        } else {
            jogador_desde = None;
        }
        if let Some(to) = tp_adiado.filter(|t| crate::palco::teleporte_liberado(*t)) {
            log.line(&format!("server teleport: palco solto; aplicando o adiado ({:.1}, {:.1}, {:.1})", to[0], to[1], to[2]));
            server_tp = Some((to, 0u8));
            tp_adiado = None;
        }
        if let (Some((to, tries)), true) = (server_tp, pos.is_some()) {
            if now >= next_tp {
                next_tp = now + Duration::from_secs(1);
                let moved = if hook::installed() { Ok(()) } else { hook::install(base).map_err(|e| e.to_string()) }.and_then(|()| {
                    let wait = Duration::from_millis(250);
                    let me = hook::run_native(base, game::native::PLAYER_PED_ID, &[], 1, 1, wait)?.results;
                    if me[0] == 0 && me[1] == 0 {
                        return Err("PLAYER_PED_ID returned no entity".to_string());
                    }
                    let c0 = to[0].to_bits() as u64 | (to[1].to_bits() as u64) << 32;
                    let args = [me[0], me[1], c0, to[2].to_bits() as u64, 0, 1, 1, (-1.0f32).to_bits() as u64];
                    hook::run_native(base, game::native::SET_ENTITY_COORDS_NO_OFFSET_DEFERRED, &args, 1, 1, wait).map(|_| ())
                });
                match moved {
                    Ok(()) => {
                        log.line(&format!("server teleport: moved to {:.1} {:.1} {:.1}", to[0], to[1], to[2]));
                        server_tp = None;
                        ultimo_tp = Some((to, now.duration_since(started).as_millis() as u64));
                        chao.teleportado(to, now.duration_since(started).as_millis() as u64);
                    }
                    Err(e) if tries >= 10 => {
                        log.line(&format!("server teleport: gave up after 10 tries ({e})"));
                        server_tp = None;
                    }
                    Err(e) => {
                        if tries == 0 {
                            log.line(&format!("server teleport: waiting ({e})"));
                        }
                        server_tp = Some((to, tries + 1));
                    }
                }
            }
        }
        // v157b: com o palco ativo a segurada do chão não age (o personagem está parado de propósito)
        if cfg.server.is_some() && server_tp.is_none() && !crate::palco::ativo_agora() {
            let ok_sonda = *chao_sonda_ok.get_or_insert_with(|| {
                let ok = crate::cru::conferir_hash(mem, base, crate::dev::GET_GROUND_Z.rva, crate::dev::GET_GROUND_Z.hash);
                log.line(&format!("chao: sonda do chao (GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD) {}", if ok { "conferida" } else { "NAO bate com o exe: so segura no ponto" }));
                ok
            });
            let agora = now.duration_since(started).as_millis() as u64;
            let p32 = pos.map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]);
            let acao = chao.passo(agora, p32);
            let wait = Duration::from_millis(250);
            let mover = |to: [f32; 3]| -> Result<(), String> {
                let me = hook::run_native(base, game::native::PLAYER_PED_ID, &[], 1, 1, wait)?.results;
                if me[0] == 0 && me[1] == 0 {
                    return Err("PLAYER_PED_ID returned no entity".to_string());
                }
                let c0 = to[0].to_bits() as u64 | (to[1].to_bits() as u64) << 32;
                let args = [me[0], me[1], c0, to[2].to_bits() as u64, 0, 1, 1, (-1.0f32).to_bits() as u64];
                hook::run_native(base, game::native::SET_ENTITY_COORDS_NO_OFFSET_DEFERRED, &args, 1, 1, wait).map(|_| ())
            };
            match acao {
                crate::chao::Acao::Segurar(to) if hook::installed() => {
                    if let Err(e) = mover(to) {
                        log.line(&format!("chao: segurar falhou ({e})"));
                    }
                }
                crate::chao::Acao::Sondar(p) if hook::installed() => {
                    if ok_sonda {
                        // buffers que vivem para sempre: a chamada roda na thread de script
                        static SAIDA: std::sync::Mutex<usize> = std::sync::Mutex::new(0);
                        let buf = {
                            let mut g = SAIDA.lock().unwrap_or_else(|e| e.into_inner());
                            if *g == 0 {
                                *g = Box::leak(Box::new([0f32; 12])).as_mut_ptr() as usize;
                            }
                            *g as *mut f32
                        };
                        // SAFETY: buffer vazado (12 f32): z em [0], normal em [4..]
                        unsafe { *buf = f32::NAN };
                        let c0 = p[0].to_bits() as u64 | (p[1].to_bits() as u64) << 32;
                        let r = hook::run_native(base, crate::dev::GET_GROUND_Z.rva, &[c0, p[2].to_bits() as u64, buf as u64, buf as u64 + 16], 1, 1, wait);
                        let z = match r {
                            // SAFETY: mesmo buffer vazado acima
                            Ok(j) if j.results.first().is_some_and(|v| v & 0xFF != 0) => Some(unsafe { *buf }),
                            _ => None,
                        };
                        if let Some(up) = chao.sonda(z) {
                            let _ = mover(up);
                        }
                    }
                }
                crate::chao::Acao::PedirVoid => {
                    s.send_event(crate::chao::EVENTO_VOID, "[]");
                }
                _ => {}
            }
            for l in chao.log.drain(..) {
                log.line(&l);
            }
        }
        if cfg.combat {
            if let Some(me) = s.my_id() {
                local_combat.on_vitals(me, &events.vitals);
                crate::armas::bonecos_vitals(me, &events.vitals);
                crate::estado::vitals_mortos(me, &events.vitals);
                crate::estado::guardar_vitais(&events.vitals);
                if let Some(v) = local_combat.server {
                    server_max_health = server_max_health.max(v.health as i32);
                }
                if pvp_pronto {
                    crate::pvp::vivo::vitals(me, &events.vitals);
                    let (linhas, acertos, leitura) = crate::pvp::vivo::drenar();
                    for l in linhas {
                        log.line(&l);
                    }
                    for a in acertos {
                        if a.alvo == me {
                            continue; // nunca dano em si mesmo
                        }
                        if a.alvo == u16::MAX {
                            log.line(&format!("combate: acerto no boneco de teste ({}); nao vai ao servidor", a.como));
                            continue;
                        }
                        // v190: o servidor recusa tiro com arma diferente da do ultimo loadout: manda o loadout antes
                        if let Some(l) = local_combat.arma_do_tiro(a.shot().weapon, now) {
                            s.send_loadout(&l);
                        }
                        let seq = s.send_shot(&a.shot());
                        log.line(&format!("combate: tiro ao servidor: alvo {} ({}), seq {:?}", a.alvo, a.como, seq));
                    }
                    if leitura.is_some() {
                        pvp_leitura = leitura;
                    }
                }
                for (name, args) in &events.server_events {
                    let Some(ev) = combat::parse_event(name, args) else { continue };
                    if let Some(line) = local_combat.on_event(me, &ev) {
                        log.line(&line);
                    }
                    // v190 `combate_evento_fivem`: hitmarker/kill feed dos scripts do FiveM (gameEventTriggered)
                    if cfg.pvp.evento_fivem {
                        if let Some(args) = crate::pvp::evento_fivem(&ev, me) {
                            scripts.local_event("gameEventTriggered", &args);
                        }
                    }
                    // morte instantânea (morte.rs): a nossa morte e o dano que zera a vida não vão ao jogo (morte falsa)
                    if pvp_pronto && !crate::morte::engolir(&ev, me) {
                        // old path (combate_aplicar) and new path (combate_dano): decided in pvp.rs
                        crate::pvp::vivo::evento(&ev, me, server_max_health);
                    }
                }
                if !hook::installed() && pos.is_some() && !hook_failed {
                    if let Err(e) = hook::install(base) {
                        log.line(&format!("combat: script hook failed: {e}"));
                        hook_failed = true;
                    }
                }
                combat::vivo::ligar(pos.is_some() && hook::installed());
                for l in combat::vivo::drenar() {
                    log.line(&l);
                }
                if pos.is_some() && now >= next_combat {
                    next_combat = now + combat::LOADOUT_EVERY;
                    match read_combat(server_max_health) {
                        Ok((mut reading, _ent)) => {
                            if !combat_error.is_empty() {
                                log.line("combat: reading the local player again");
                            }
                            combat_error.clear();
                            // pvp.rs readings (cells read from the handlers; values not yet seen in the game)
                            if let (true, Some(l)) = (cfg.pvp.ler, pvp_leitura) {
                                reading.weapon = Some(l.arma);
                                if let Some(m) = cfg.pvp.morto_em {
                                    reading.health = combat::to_server_health(l.vida, l.vida_max, m, server_max_health).or(reading.health);
                                }
                            }
                            if let Some(l) = local_combat.loadout(&reading, now) {
                                s.send_loadout(&l);
                            }
                            if let Some((to, _heading)) = local_combat.take_spawn(&reading).filter(|_| !crate::morte::ligada()) {
                                // Same call that was measured moving the player, now done on the next script tick.
                                // (morte instantânea: morte.rs leva ao ponto, com o rumo, no lugar deste)
                                combat::vivo::mover(to);
                                log.line(&format!("combat: respawn point {:.1} {:.1} {:.1} queued for the script tick", to[0], to[1], to[2]));
                            }
                        }
                        Err(e) => {
                            // No fresh reading (menu, loading): log each new reason once, no tick counts (log volume).
                            next_combat = now + Duration::from_secs(2);
                            if e != combat_error {
                                log.line(&format!("combat: cannot read the local player: {e}"));
                                combat_error = e;
                            }
                        }
                    }
                }
            }
        }
        if let Some(remotes) = events.remotes {
            let mut names: Vec<String> = remotes.iter().map(|r| if r.name.is_empty() { format!("#{}", r.id) } else { r.name.clone() }).collect();
            names.sort();
            if names != remote_names {
                log.line(&format!("{} other player(s) in view: {}", names.len(), names.join(", ")));
                remote_names = names;
            }
            if cfg.puppets {
                if cfg.spawn {
                    puppet::enable_spawn(true);
                }
                puppet::enable_walk(cfg.walk);
                puppet::update_remotes(&remotes);
                if !remotes.is_empty() && !hook::installed() && !hook_failed {
                    match hook::install(base) {
                        Ok(()) => {
                            puppet::enable(true);
                            log.line("script hook installed; puppets on");
                        }
                        Err(e) => {
                            hook_failed = true;
                            log.line(&format!("script hook failed: {e}; puppets off"));
                        }
                    }
                } else if hook::installed() {
                    puppet::enable(true);
                }
            }
        }
    }
}

/// One reading of the entry state through the script hook, then the planned actions.
/// Natives and RVAs: `game::entry`; none of them has been run in the game by us.
fn entry_tick(base: u64, plan: &mut entrada::Plan, player: bool, log: &mut Log) -> Result<(), String> {
    use game::entry as n;
    // After the first unanswered call the rest are skipped, so a game with no script tick
    // (loading) costs this thread 300 ms per reading, not 300 ms per native.
    let silent = std::cell::Cell::new(false);
    let ask = |rva: u32| -> Option<bool> {
        if silent.get() {
            return None;
        }
        let r = hook::run_native(base, rva, &[], 1, 1, Duration::from_millis(300)).ok().map(|r| r.results[0] & 0xff != 0);
        silent.set(r.is_none());
        r
    };
    let obs = entrada::Obs {
        loading_screen: ask(n::GET_IS_LOADING_SCREEN_ACTIVE),
        initial_loading_screen: ask(n::GET_IS_INITIAL_LOADING_SCREEN_ACTIVE),
        cutscene: ask(n::IS_CUTSCENE_PLAYING),
        faded_in: ask(n::IS_SCREEN_FADED_IN),
        faded_out: ask(n::IS_SCREEN_FADED_OUT),
        switch_in_progress: ask(n::IS_PLAYER_SWITCH_IN_PROGRESS),
        load_scene_loaded: ask(n::IS_LOAD_SCENE_LOADED),
        first_session: ask(n::IS_FIRST_GAME_SESSION),
        player_position: player,
    };
    if let Some(line) = plan.changed(&obs) {
        log.line(&line);
    }
    for action in plan.step(&obs) {
        let t = Duration::from_millis(500);
        let r = match action {
            entrada::Action::ShutdownLoadingScreen => hook::run_native(base, n::SHUTDOWN_LOADING_SCREEN, &[], 1, 1, t).map(|_| ()),
            entrada::Action::StopPlayerSwitch => hook::run_native(base, n::STOP_PLAYER_SWITCH, &[], 1, 1, t).map(|_| ()),
            entrada::Action::Teleport(p) => hook::run_native(base, game::native::PLAYER_PED_ID, &[], 1, 1, t).and_then(|me| {
                let f = |v: f32| v.to_bits() as u64;
                let args = [me.results[0], me.results[1], f(p[0]) | (f(p[1]) << 32), f(p[2]), 0, 1, 1, f(-1.0)];
                hook::run_native(base, game::native::SET_ENTITY_COORDS_NO_OFFSET_DEFERRED, &args, 1, 1, t).map(|_| ())
            }),
        };
        log.line(&format!("entrada: {action:?} -> {}", r.as_ref().map_or_else(|e| e.clone(), |_| "called".into())));
        r?;
    }
    Ok(())
}

/// `entrada_sessao`: reads the session state from memory (`game::session`), logs changes, and in
/// modes 2/3 calls `_START_NEW_STORY_MODE` once when `entrada::SessionPlan` allows it.
/// Measured in the file, not tested in the game.
fn session_tick(mem: &SelfMem, base: u64, plan: &mut entrada::SessionPlan, player: bool, seen: &mut bool, log: &mut Log) {
    let Some(state) = game::session::read_state(mem, base) else {
        if *seen {
            *seen = false;
            log.line("sessao: state not readable (managers gone or a value out of range)");
        }
        return;
    };
    *seen = true;
    if let Some(line) = plan.changed(&state) {
        log.line(&line);
    }
    let (call, note) = plan.step(&state, player);
    if let Some(note) = note {
        log.line(&note);
    }
    if call {
        let r = hook::run_native(base, game::session::START_NEW_STORY_MODE, &[], 1, 1, Duration::from_millis(2000));
        log.line(&format!("sessao: _START_NEW_STORY_MODE -> {}", r.map_or_else(|e| format!("not run ({e})"), |_| "called".into())));
    }
}

/// Writes `data` to `<name>` through a temporary file, so a reader never sees half a file.
/// A janela da frente é deste processo (o jogo).
fn game_window_in_front() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
    }
    // SAFETY: chamadas simples do Win32.
    unsafe {
        let w = GetForegroundWindow();
        let mut pid = 0u32;
        w != 0 && GetWindowThreadProcessId(w, &mut pid) != 0 && pid == GetCurrentProcessId()
    }
}

/// Um toque de SHIFT esquerdo (descer e subir) pelo `SendInput`, com o código de varredura (0x2A),
/// para chegar igual pela entrada crua e pelo `GetAsyncKeyState`.
fn press_shift() -> bool {
    press_key(0xA0, 0x2A, 60)
}

/// Um toque de tecla (descer, esperar `ms`, subir) pelo `SendInput`, com vk e código de varredura.
fn press_key(vk_: u16, scan_: u16, ms: u64) -> bool {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeybdInput {
        kind: u32,
        _p0: u32,
        vk: u16,
        scan: u16,
        flags: u32,
        time: u32,
        extra: usize,
        _pad: [u8; 8],
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SendInput(n: u32, inputs: *const KeybdInput, size: i32) -> u32;
    }
    const INPUT_KEYBOARD: u32 = 1;
    const KEYEVENTF_KEYUP: u32 = 2;
    let down = KeybdInput { kind: INPUT_KEYBOARD, _p0: 0, vk: vk_, scan: scan_, flags: 0, time: 0, extra: 0, _pad: [0; 8] };
    const _: () = assert!(std::mem::size_of::<KeybdInput>() == 40);
    let up = KeybdInput { flags: KEYEVENTF_KEYUP, ..down };
    // SAFETY: estruturas INPUT (40 bytes em x64) montadas acima.
    let a = unsafe { SendInput(1, &down, std::mem::size_of::<KeybdInput>() as i32) };
    std::thread::sleep(Duration::from_millis(ms));
    let b = unsafe { SendInput(1, &up, std::mem::size_of::<KeybdInput>() as i32) };
    a == 1 && b == 1
}

static DESPEJANDO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Regiões que dá para ler: COMMIT, sem GUARD/NOACCESS/só-execução, fora das imagens (exe/dll).
const MAPA_VIVO_N: usize = 24;

static MAPA_TEXTOS_FEITOS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// v124 (só leitura, `menu_esc_medir = 1` e `menu_esc_mapa_textos` != 0): roda com o mapa aberto, no máx. 2 vezes por sessão.
/// 1) procura "year(s) ago" / "ago in" (ASCII e UTF-16) em toda a memória legível (até 180 s); 2) quem aponta para esses textos nos blocos
/// dos widgets da tela (e de que widget é); 3) despeja o uiConditionStore e marca as entradas cujo hash é joaat de um nome de aba.
/// Tudo vai para `sixm-out-mapa-textos-N.txt`; o resumo volta como linhas de log.
fn mapa_textos(base: u64, dir: &std::path::Path, n: usize) -> Vec<String> {
    let mut log = Vec::new();
    let t0 = Instant::now();
    let reg = regioes_legiveis();
    let achados = crate::esc::achar_textos(&SelfMem, &reg, &|| t0.elapsed().as_secs() > 180);
    let mut f = format!("# textos do mapa {n}: {} achado(s) em {} ms (procura: {:?})\n", achados.len(), t0.elapsed().as_millis(), crate::esc::TEXTOS_ANOS);
    for (i, a) in achados.iter().enumerate() {
        f.push_str(&format!("texto {i} em {:#x} (+copias {:x?}) {}: {:?}\n", a.inicio, a.outros, if a.utf16 { "utf16" } else { "ascii" }, a.texto));
    }
    log.push(format!("esc: textos do mapa: {} texto(s) com \"year(s) ago\"/\"ago in\" na memoria ({} ms) -> sixm-out-mapa-textos-{n}.txt", achados.len(), t0.elapsed().as_millis()));
    for a in achados.iter().take(6) {
        let curto: String = a.texto.chars().take(90).collect();
        log.push(format!("esc: texto achado {:#x} {}: {curto:?}", a.inicio, if a.utf16 { "utf16" } else { "ascii" }));
    }
    let blocos = MAPA_BLOCOS.lock().ok().and_then(|g| g.clone()).unwrap_or_default();
    if !achados.is_empty() && !blocos.is_empty() {
        let refs = crate::esc::quem_aponta_textos(&SelfMem, base, &blocos, &achados);
        f.push_str(&format!("\n# ponteiros para esses textos nos blocos dos widgets: {}\n", refs.len()));
        for (i, a, dono) in &refs {
            let d = dono.map_or("sem widget conhecido perto".into(), |(w, vt)| format!("widget {w:#x} vt {vt:#x} (+{:#x})", a - w));
            f.push_str(&format!("texto {i} <- {a:#x}: {d}\n"));
        }
        let com_widget = refs.iter().filter(|r| r.2.is_some()).count();
        log.push(format!("esc: textos do mapa: {} ponteiro(s) para eles nos widgets da tela, {com_widget} dentro de widget conhecido", refs.len()));
    }
    // uiConditionStore (menu.rs): só leitura, e só se o código conferido bate.
    match crate::menu::conferir(&SelfMem, base).and_then(|_| crate::menu::ler(&SelfMem, base)) {
        Ok(v) => {
            let nomes = crate::esc::NOMES_ABAS;
            let marcas: Vec<String> = v
                .iter()
                .filter_map(|e| nomes.iter().find(|n| crate::cru::joaat(n) == e.hash).map(|n| format!("{}={n}", e.indice)))
                .collect();
            f.push_str(&format!("\n{}", crate::menu::texto(&SelfMem, base, &v)));
            f.push_str(&format!("# nomes de aba conferidos (joaat): {nomes:?}\n# casaram: {marcas:?}\n"));
            log.push(format!("esc: uiConditionStore: {} condicoes lidas; nomes de aba que casaram: {:?}", v.len(), marcas));
        }
        Err(e) => log.push(format!("esc: uiConditionStore nao lido ({e})")),
    }
    let _ = write_output(dir, &format!("sixm-out-mapa-textos-{n}.txt"), f.as_bytes());
    log
}
static MAPA_RESCAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static MAPA_APRENDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static MAPA_VIVO_SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static MAPA_BLOCOS: std::sync::Mutex<Option<Vec<(u64, usize)>>> = std::sync::Mutex::new(None);
static MAPA_LOG: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static MAPA_VIVO_RODANDO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn regioes_legiveis() -> Vec<(u64, usize)> {
    let mut v = Vec::new();
    let mut addr = 0x1_0000usize;
    // SAFETY: Mbi bate com MEMORY_BASIC_INFORMATION em x64; zerado é válido.
    let mut m: Mbi = unsafe { std::mem::zeroed() };
    while addr < 0x7FFF_FFFF_0000 && unsafe { VirtualQuery(addr as *const c_void, &mut m, size_of::<Mbi>()) } != 0 {
        let p = m.protect & 0xFF;
        let legivel = matches!(p, 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80) && m.protect & 0x100 == 0;
        if m.state == MEM_COMMIT && m.ty != MEM_IMAGE && legivel {
            v.push((m.base as u64, m.size));
        }
        let next = m.base.saturating_add(m.size.max(0x1000));
        if next <= addr {
            break;
        }
        addr = next;
    }
    v
}

/// [file] Corpo de 0x01CD5270 (DOES_TEXT_LABEL_EXIST): trava 0x0AB444B8 (0x00004B40), ctx = 0xFFFFFFFF00000000,
/// 0x0375D280(&ctx, hash, 1) -> ponteiro (não nulo = existe), destrava (0x04D9DAB0). Conferido byte a byte.
const TEXTO_EXISTE_RVA: u64 = 0x01CD_5270;
const TEXTO_EXISTE_BYTES: [u8; 0x4C] = [
    0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x8D, 0x3D, 0x3A, 0xF2, 0xE6, 0x08, 0x89, 0xCE, 0x48, 0x89, 0xF9, 0xE8,
    0xB8, 0xF8, 0x32, 0xFE, 0x48, 0xB8, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x48, 0x8D, 0x4C, 0x24, 0x28, 0x89,
    0xF2, 0x41, 0xB0, 0x01, 0x48, 0x89, 0x01, 0xE8, 0xDC, 0x7F, 0xA8, 0x01, 0x48, 0x85, 0xC0, 0x48, 0x89, 0xF9, 0x0F, 0x95,
    0xC3, 0xE8, 0xFE, 0x87, 0x0C, 0x03, 0x89, 0xD8, 0x48, 0x83, 0xC4, 0x30, 0x5B, 0x5F, 0x5E, 0xC3,
];

fn texto_hash(mem: &SelfMem, base: u64, hash: u32) -> String {
    if mem.bytes(base + TEXTO_EXISTE_RVA, TEXTO_EXISTE_BYTES.len()).as_deref() != Some(&TEXTO_EXISTE_BYTES[..]) {
        return "textohash: PARADO, bytes de 0x01CD5270 nao sao os do arquivo".into();
    }
    let trava = base + 0x0AB4_44B8;
    // SAFETY: as três funções e a trava são as que 0x01CD5270 usa (bytes conferidos acima), na mesma ordem.
    let p = unsafe {
        let entrar: unsafe extern "system" fn(u64) = std::mem::transmute((base + 0x4B40) as usize);
        let achar: unsafe extern "system" fn(*mut u64, u32, u8) -> u64 = std::mem::transmute((base + 0x0375_D280) as usize);
        let sair: unsafe extern "system" fn(u64) = std::mem::transmute((base + 0x04D9_DAB0) as usize);
        let mut ctx: u64 = 0xFFFF_FFFF_0000_0000;
        entrar(trava);
        let p = achar(&mut ctx, hash, 1);
        sair(trava);
        p
    };
    let mut s = format!("textohash {hash:#010x}: ponteiro {p:#x}");
    if p != 0 {
        if let Some(b) = mem.bytes(p, 0x80) {
            let fim = b.iter().position(|c| *c == 0).unwrap_or(b.len());
            s.push_str(&format!(" utf8 {:?}", String::from_utf8_lossy(&b[..fim])));
            let w: Vec<u16> = b.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
            s.push_str(&format!(" utf16 {:?} bytes", String::from_utf16_lossy(&w)));
            for x in &b[..0x40] {
                s.push_str(&format!(" {x:02x}"));
            }
        }
    }
    s
}

/// [file] 0x0375D280 chama 0x037580D0(&ctx, hash, 1, 0) -> objeto (valor da entrada da tabela, +8), e depois a
/// vtable +0x8 dele escreve o texto em saída+0x18. Aqui só o objeto e a vtable, sob a mesma trava.
fn texto_obj(mem: &SelfMem, base: u64, hash: u32) -> String {
    if mem.bytes(base + TEXTO_EXISTE_RVA, TEXTO_EXISTE_BYTES.len()).as_deref() != Some(&TEXTO_EXISTE_BYTES[..]) {
        return "textoobj: PARADO, bytes de 0x01CD5270 nao sao os do arquivo".into();
    }
    // 0x0375D280 começa com `xor r9d,r9d ; xor esi,esi ; call 0x037580D0` (conferido no arquivo).
    if mem.bytes(base + 0x0375_D287, 10).as_deref() != Some(&[0x45, 0x31, 0xC9, 0x31, 0xF6, 0xE8, 0x3F, 0xAE, 0xFF, 0xFF][..]) {
        return "textoobj: PARADO, 0x0375D280 nao bate".into();
    }
    let trava = base + 0x0AB4_44B8;
    // SAFETY: mesma trava e mesmos argumentos que 0x0375D280 usa para 0x037580D0.
    let o = unsafe {
        let entrar: unsafe extern "system" fn(u64) = std::mem::transmute((base + 0x4B40) as usize);
        let achar: unsafe extern "system" fn(*mut u64, u32, u8, u64) -> u64 = std::mem::transmute((base + 0x0375_80D0) as usize);
        let sair: unsafe extern "system" fn(u64) = std::mem::transmute((base + 0x04D9_DAB0) as usize);
        let mut ctx: u64 = 0xFFFF_FFFF_0000_0000;
        entrar(trava);
        let o = achar(&mut ctx, hash, 1, 0);
        sair(trava);
        o
    };
    let mut s = format!("textoobj {hash:#010x}: objeto {o:#x}");
    if let Some(b) = (o != 0).then(|| mem.bytes(o, 0x60)).flatten() {
        let vt = u64::from_le_bytes(b[0..8].try_into().unwrap());
        s.push_str(&format!(" vtable rva {:#x} slots", vt.wrapping_sub(base)));
        for k in 0..6u64 {
            s.push_str(&format!(" {:#x}", mem.u64(vt + k * 8).unwrap_or(0).wrapping_sub(base)));
        }
        s.push_str(" bytes");
        for w in b.chunks(8) {
            s.push_str(&format!(" {:016x}", u64::from_le_bytes(w.try_into().unwrap())));
        }
    }
    s
}

/// 4 bytes num blip do 6M (offset já filtrado por `icones::campo_permitido`).
fn blip_escrever(mem: &SelfMem, base: u64, handle: i32, off: u32, valor: u32) -> String {
    if !crate::icones::campo_permitido(off) {
        return format!("blipcampo: +{off:#x} nao permitido");
    }
    if !blip::vivo::handles().contains(&handle) {
        return "blipcampo: so blips criados pelo 6M (ver N blips, marca (6M))".to_string();
    }
    match crate::icones::ler(mem, base).ok().and_then(|v| v.into_iter().find(|i| i.handle == handle)) {
        None => "blipcampo: handle nao esta no pool".to_string(),
        Some(it) => {
            let a = it.addr + off as u64;
            let antes = mem.u32(a).unwrap_or(0);
            // SAFETY: blip vivo do pool, nosso, offset dentro do item (0x150), alinhado, não é ponteiro nem handle.
            let w = unsafe { &*(a as *const std::sync::atomic::AtomicU32) };
            w.store(valor, Ordering::SeqCst);
            format!("blipcampo {handle:#x} +{off:#x}: {antes:#010x} -> {valor:#010x}")
        }
    }
}

/// Originais do `textohashtroca`: hash -> (ponteiro, bytes originais com o 0).
static TEXTO_HASH_ORIG: std::sync::Mutex<Vec<(u32, u64, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());

fn texto_hash_ptr(mem: &SelfMem, base: u64, hash: u32) -> Result<u64, String> {
    if mem.bytes(base + TEXTO_EXISTE_RVA, TEXTO_EXISTE_BYTES.len()).as_deref() != Some(&TEXTO_EXISTE_BYTES[..]) {
        return Err("bytes de 0x01CD5270 nao sao os do arquivo".into());
    }
    let trava = base + 0x0AB4_44B8;
    // SAFETY: mesmo caminho do `texto_hash` (bytes conferidos acima).
    let p = unsafe {
        let entrar: unsafe extern "system" fn(u64) = std::mem::transmute((base + 0x4B40) as usize);
        let achar: unsafe extern "system" fn(*mut u64, u32, u8) -> u64 = std::mem::transmute((base + 0x0375_D280) as usize);
        let sair: unsafe extern "system" fn(u64) = std::mem::transmute((base + 0x04D9_DAB0) as usize);
        let mut ctx: u64 = 0xFFFF_FFFF_0000_0000;
        entrar(trava);
        let p = achar(&mut ctx, hash, 1);
        sair(trava);
        p
    };
    if p == 0 { Err("o jogo nao tem texto para esse hash".into()) } else { Ok(p) }
}

/// [jogo, v68i] o ponteiro de `textohash` é o próprio texto UTF-8 (num bloco de textos colados). Troca no lugar.
fn texto_hash_troca(mem: &SelfMem, base: u64, hash: u32, novo: &str) -> String {
    if crate::nomelongo::vivo::ativo(hash) {
        // já está por ponteiro (nomelongo.rs): escrever no lugar cairia no buffer nosso, então segue por ponteiro.
        return crate::nomelongo::vivo::trocar(base, hash, novo);
    }
    let p = match texto_hash_ptr(mem, base, hash) {
        Ok(p) => p,
        Err(e) => return format!("textohashtroca: {e}"),
    };
    let Some(b) = mem.bytes(p, 512) else { return "textohashtroca: texto ilegivel".into() };
    let Some(fim) = b.iter().position(|c| *c == 0) else { return "textohashtroca: texto sem fim em 512 bytes".into() };
    if novo.len() > fim {
        if crate::nomelongo::ligado() {
            // não cabe no lugar: aponta a entrada para um buffer nosso (nomelongo.rs); o texto original não é tocado.
            return crate::nomelongo::vivo::trocar(base, hash, novo);
        }
        return format!("textohashtroca: texto novo tem {} bytes, cabem {fim} (com blip_nome_longo = 1 no sixm.ini o jogo passa a apontar para um buffer nosso)", novo.len());
    }
    let orig = b[..=fim].to_vec();
    let mut nb = novo.as_bytes().to_vec();
    nb.resize(fim + 1, 0);
    let mut written = 0usize;
    // SAFETY: o kernel valida o destino; tamanho = texto original + 0, relido agora.
    let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), p as *mut c_void, nb.as_ptr().cast(), nb.len(), &mut written) };
    if ok == 0 || written != nb.len() {
        return "textohashtroca: escrita falhou (pagina so leitura?)".into();
    }
    if let Ok(mut g) = TEXTO_HASH_ORIG.lock() {
        if !g.iter().any(|x| x.0 == hash) {
            g.push((hash, p, orig.clone()));
        }
    }
    format!("textohashtroca {hash:#010x} em {p:#x}: {:?} -> {novo:?}", String::from_utf8_lossy(&orig[..fim]))
}

fn texto_hash_volta(base: u64, hash: u32) -> String {
    // troca por ponteiro (nomelongo.rs), se houve
    let ponteiro = crate::nomelongo::vivo::voltar(base, hash);
    let Ok(mut g) = TEXTO_HASH_ORIG.lock() else { return "textohashvolta: erro interno".into() };
    let Some(i) = g.iter().position(|x| x.0 == hash) else {
        return match ponteiro {
            Ok(m) => format!("textohashvolta {hash:#010x}: {m}"),
            Err(e) => format!("textohashvolta: nada trocado para esse hash ({e})"),
        };
    };
    let (_, p, orig) = g.remove(i);
    let mut written = 0usize;
    // SAFETY: mesmo endereço e tamanho que o `textohashtroca` escreveu.
    let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), p as *mut c_void, orig.as_ptr().cast(), orig.len(), &mut written) };
    if ok != 0 && written == orig.len() { format!("textohashvolta {hash:#010x}: texto original de volta") } else { "textohashvolta: escrita falhou".into() }
}

/// Achados do último `textoachar`: (endereço, bytes originais com o terminador, é UTF-16).
static TEXTOS_ACHADOS: std::sync::Mutex<Vec<(u64, Vec<u8>, bool)>> = std::sync::Mutex::new(Vec::new());

fn texto_utf16(t: &str) -> Vec<u8> {
    t.encode_utf16().flat_map(|c| c.to_le_bytes()).collect()
}

/// Procura o texto exato (terminado em 0) em UTF-8 e UTF-16LE, em segundo plano; até 64 achados.
fn texto_achar(t: String, seq: u64, dir: &std::path::Path) -> String {
    if DESPEJANDO.swap(true, Ordering::AcqRel) {
        return "textoachar: ja tem uma varredura rodando, espere".to_string();
    }
    let dir = dir.to_path_buf();
    std::thread::spawn(move || {
        let mem = SelfMem;
        let mut alvo8 = t.as_bytes().to_vec();
        alvo8.push(0);
        let mut alvo16 = texto_utf16(&t);
        alvo16.extend_from_slice(&[0, 0]);
        let mut achados: Vec<(u64, Vec<u8>, bool)> = Vec::new();
        // Pedaços pequenos e uma pausa entre eles: ler GBs de uma vez com ReadProcessMemory deixava as outras
        // leituras do cliente (laço principal, console) esperando minutos (v66i no jogo).
        const PEDACO: usize = 1024 * 1024;
        let mut buf = Vec::new();
        'fora: for (base, tam) in regioes_legiveis() {
            let mut o = 0usize;
            while o < tam {
                let n = (tam - o).min(PEDACO);
                buf.resize(n, 0);
                if mem.read(base + o as u64, &mut buf) {
                    for (alvo, u16) in [(&alvo8, false), (&alvo16, true)] {
                        let mut i = 0;
                        while let Some(p) = buf[i..].windows(alvo.len()).position(|w| w == alvo.as_slice()) {
                            let at = i + p;
                            // Começo de string: byte anterior 0 (ou início do pedaço).
                            let ok = at == 0 || buf[at - 1] == 0;
                            if ok {
                                achados.push((base + (o + at) as u64, alvo.clone(), u16));
                                if achados.len() >= 64 {
                                    break 'fora;
                                }
                            }
                            i = at + 1;
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(1));
                if o + n >= tam {
                    break;
                }
                o += n - 1024;
            }
        }
        let mut s = format!("textoachar {t:?}: {} achados\n", achados.len());
        for (a, _, u) in &achados {
            s.push_str(&format!("{a:#x} {}\n", if *u { "utf16" } else { "utf8" }));
        }
        let _ = write_output(&dir, &format!("sixm-out-{seq}.txt"), s.as_bytes());
        // Soma aos achados anteriores (a troca sempre relê e confere os bytes antes de escrever).
        if let Ok(mut g) = TEXTOS_ACHADOS.lock() {
            for a in achados {
                if !g.iter().any(|x| x.0 == a.0) {
                    g.push(a);
                }
            }
            let n = g.len();
            if n > 512 {
                g.drain(..n - 512);
            }
        }
        DESPEJANDO.store(false, Ordering::Release);
    });
    format!("textoachar: procurando em segundo plano, resultado em sixm-out-{seq}.txt")
}

/// v196: textos ASCII (terminados em zero, 4..160 letras imprimíveis) que contêm `parte` (sem diferença de
/// maiúscula). Só leitura. Únicos, no máximo 4000, em `sixm-out-<seq>.txt`.
fn texto_parte(parte: String, seq: u64, dir: &std::path::Path) -> String {
    if DESPEJANDO.swap(true, Ordering::AcqRel) {
        return "textoparte: ja tem uma varredura rodando, espere".to_string();
    }
    let dir = dir.to_path_buf();
    std::thread::spawn(move || {
        let mem = SelfMem;
        let alvo = parte.as_bytes().to_vec();
        let mut achados: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        const PEDACO: usize = 1024 * 1024;
        let mut buf = Vec::new();
        let inicio = Instant::now();
        'fora: for (base, tam) in regioes_legiveis() {
            let mut o = 0usize;
            while o < tam {
                let n = (tam - o).min(PEDACO);
                buf.resize(n, 0);
                if mem.read(base + o as u64, &mut buf) {
                    let mut i = 0;
                    while i + alvo.len() <= buf.len() {
                        let Some(p) = buf[i..].windows(alvo.len()).position(|w| w.eq_ignore_ascii_case(&alvo)) else { break };
                        let at = i + p;
                        // volta até o começo do texto e vai até o zero
                        let mut a = at;
                        while a > 0 && at - a < 160 && (0x20..0x7f).contains(&buf[a - 1]) {
                            a -= 1;
                        }
                        let mut b = at + alvo.len();
                        while b < buf.len() && b - a < 161 && (0x20..0x7f).contains(&buf[b]) {
                            b += 1;
                        }
                        let fim_zero = b < buf.len() && buf[b] == 0;
                        let comeco_zero = a == 0 || buf[a - 1] == 0;
                        if fim_zero && comeco_zero && b - a >= 4 && b - a <= 160 {
                            achados.insert(String::from_utf8_lossy(&buf[a..b]).into_owned());
                            if achados.len() >= 4000 {
                                break 'fora;
                            }
                        }
                        i = at + 1;
                    }
                }
                std::thread::sleep(Duration::from_millis(1));
                if o + n >= tam {
                    break;
                }
                o += n - 256;
            }
            if inicio.elapsed() > Duration::from_secs(600) {
                break;
            }
        }
        let mut s = format!("textoparte {parte:?}: {} textos unicos ({:.0} s)\n", achados.len(), inicio.elapsed().as_secs_f32());
        for a in &achados {
            s.push_str(a);
            s.push('\n');
        }
        let _ = write_output(&dir, &format!("sixm-out-{seq}.txt"), s.as_bytes());
        DESPEJANDO.store(false, Ordering::Release);
    });
    format!("textoparte: procurando em segundo plano, resultado em sixm-out-{seq}.txt")
}

/// Troca um texto achado: confere que os bytes ainda são os originais e que o novo cabe; completa com 0.
fn texto_troca(addr: u64, novo: &str) -> String {
    let Ok(g) = TEXTOS_ACHADOS.lock() else { return "textotroca: erro interno".into() };
    let Some((_, orig, u16)) = g.iter().find(|(a, _, _)| *a == addr).cloned() else {
        return "textotroca: endereco nao veio de nenhum textoachar".into();
    };
    drop(g);
    let mut novo_b = if u16 { texto_utf16(novo) } else { novo.as_bytes().to_vec() };
    if novo_b.len() + if u16 { 2 } else { 1 } > orig.len() {
        return format!("textotroca: texto novo maior que o original ({} bytes cabem)", orig.len() - if u16 { 2 } else { 1 });
    }
    let agora = SelfMem.bytes(addr, orig.len());
    if agora.as_deref() != Some(orig.as_slice()) {
        return "textotroca: o texto no endereco mudou, nada escrito (rode textoachar de novo)".into();
    }
    novo_b.resize(orig.len(), 0);
    let mut written = 0usize;
    // SAFETY: o kernel valida o destino; endereço e tamanho vêm de um texto que acabamos de reler.
    let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), addr as *mut c_void, novo_b.as_ptr().cast(), novo_b.len(), &mut written) };
    if ok != 0 && written == novo_b.len() {
        format!("textotroca {addr:#x}: trocado ({} bytes)", written)
    } else {
        "textotroca: escrita falhou (pagina so leitura?)".into()
    }
}

/// v49d: varre a memória numa linha própria (só leitura, por ReadProcessMemory) e grava os arquivos em mods\.
fn despejar(tipo: crate::despejo::Tipo, dir: &std::path::Path) -> String {
    use crate::despejo::{Despejo, Tipo};
    if DESPEJANDO.swap(true, Ordering::AcqRel) {
        return "despejo: ja tem um rodando, espere".to_string();
    }
    let dir = dir.to_path_buf();
    let nome = match tipo {
        Tipo::Scripts => "multisix-scripts.txt",
        Tipo::Ui => "multisix-ui.txt",
        Tipo::Arquivos => "multisix-data-files.txt",
    };
    std::thread::spawn(move || {
        let t0 = Instant::now();
        let mem = SelfMem;
        let mut d = Despejo::novo(tipo);
        // 4 MB por vez + pausa: pedaços de 64 MB travavam as leituras do laço principal (console minutos atrasado).
        const PEDACO: usize = 4 * 1024 * 1024;
        const SOBRA: usize = 512 * 1024;
        let mut buf = Vec::new();
        for (base, tam) in regioes_legiveis() {
            d.regioes += 1;
            let mut o = 0usize;
            while o < tam {
                let n = (tam - o).min(PEDACO);
                buf.resize(n, 0);
                // Página que sumiu no meio: leitura falha e o pedaço é pulado (sem crash).
                if mem.read(base + o as u64, &mut buf) {
                    d.pedaco(base + o as u64, &buf);
                }
                std::thread::sleep(Duration::from_millis(1));
                if o + n >= tam {
                    break;
                }
                o += n - SOBRA;
            }
        }
        let texto = match tipo {
            Tipo::Scripts => d.texto_scripts(),
            Tipo::Ui => d.texto_ui(),
            Tipo::Arquivos => d.texto_arquivos(),
        };
        let seg = t0.elapsed().as_secs_f64();
        let fim = match texto {
            Ok(t) => {
                if tipo == Tipo::Ui {
                    for (i, (_, b)) in d.bins.iter().enumerate() {
                        let _ = write_output(&dir, &format!("multisix-ui-{i}.bin"), b);
                    }
                }
                let t = format!("{t}# fim em {seg:.1}s\n");
                match write_output(&dir, nome, t.as_bytes()) {
                    Ok(()) => format!("ok: {nome} {} bytes, {} MB lidos, {seg:.1}s\n", t.len(), d.bytes_lidos >> 20),
                    Err(e) => format!("erro ao gravar {nome}: {e}\n"),
                }
            }
            Err(e) => format!("RECUSADO: {e} ({seg:.1}s)\n"),
        };
        let _ = write_output(&dir, "multisix-dump-status.txt", fim.as_bytes());
        DESPEJANDO.store(false, Ordering::Release);
    });
    format!("despejo comecou em segundo plano -> mods\\{nome}; resultado em mods\\multisix-dump-status.txt")
}

fn write_output(dir: &std::path::Path, name: &str, data: &[u8]) -> std::io::Result<()> {
    let tmp = dir.join(format!("{name}.tmp"));
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, dir.join(name))
}

/// Runs one console command. Returns a one-line summary for the log.
fn execute(mem: &SelfMem, base: u64, seq: u64, command: &Command, dir: &std::path::Path) -> String {
    let done = |name: String, data: &[u8]| match write_output(dir, &name, data) {
        Ok(()) => format!("ok, {} bytes in {name}", data.len()),
        Err(e) => format!("could not write {name}: {e}"),
    };
    match command {
        Command::Read { addr, len } => match mem.bytes(*addr, *len as usize) {
            Some(b) => done(format!("sixm-out-{seq}.bin"), &b),
            None => "unreadable".to_string(),
        },
        Command::Rva { rva, len } => match mem.bytes(base + rva, *len as usize) {
            Some(b) => done(format!("sixm-out-{seq}.bin"), &b),
            None => "unreadable".to_string(),
        },
        Command::Peds => {
            let local = game::local_ped(mem, base);
            let mut text = format!("base {base:#x}\nlocal {}\n", local.map_or("none".to_string(), |p| format!("{:#x}", p.addr)));
            let peds = game::all_peds(mem, base, 4096);
            for (idx, ped) in &peds {
                let pos = game::read_position(mem, base, ped);
                let heading = game::read_heading_deg(mem, base, ped);
                text.push_str(&format!(
                    "{idx} addr={:#x} handle={:#010x} pos={} heading={}\n",
                    ped.addr,
                    ped.handle,
                    pos.map_or("?".to_string(), |p| format!("{:.2},{:.2},{:.2}", p[0], p[1], p[2])),
                    heading.map_or("?".to_string(), |h| format!("{h:.0}")),
                ));
            }
            text.push_str(&format!("count {}\n", peds.len()));
            done(format!("sixm-out-{seq}.txt"), text.as_bytes())
        }
        Command::Comps { handle } => {
            let mut text = String::new();
            for c in game::ped_components(mem, base, *handle) {
                text.push_str(&format!("{:#04x} addr={:#x} size={:#x}\n", c.id, c.addr, c.size));
            }
            done(format!("sixm-out-{seq}.txt"), text.as_bytes())
        }
        Command::Probe { seconds, hz } => {
            let mut data = probe::MAGIC.to_vec();
            let t0 = Instant::now();
            let every = Duration::from_millis(1000 / *hz as u64);
            let mut taken = 0u32;
            while t0.elapsed() < Duration::from_secs(*seconds as u64) && data.len() < 64 * 1024 * 1024 {
                if let Some(s) = probe::sample(mem, base) {
                    data.extend_from_slice(&probe::encode(t0.elapsed().as_millis() as u64, &s));
                    taken += 1;
                }
                std::thread::sleep(every);
            }
            format!("{taken} samples; {}", done(format!("sixm-out-{seq}.bin"), &data))
        }
        Command::Spawn => match hook::install(base) {
            Ok(()) => {
                puppet::enable(true);
                puppet::add_test_remote()
            }
            Err(e) => format!("script hook failed: {e}"),
        },
        Command::PvpTeste(modo) => {
            let r = crate::pvp::vivo::teste(*modo);
            if r.starts_with("pvpteste") && !matches!(modo, crate::pvp::ModoTeste::Mira) && puppet::entidades().is_empty() {
                match hook::install(base) {
                    Ok(()) => {
                        puppet::enable(true);
                        format!("{r}; {}", puppet::add_test_remote())
                    }
                    Err(e) => format!("{r}; script hook failed: {e}"),
                }
            } else {
                r
            }
        }
        Command::Reload | Command::Say { .. } => "handled by the main loop".to_string(),
        Command::Scripts => cru::vivo::listar(base),
        Command::Permitir(v) => cru::vivo::permitir(v),
        Command::Despejo(crate::despejo::Tipo::Scripts) => {
            let (txt, res) = match crate::despejo::registro::ler(mem, base) {
                Ok(v) => {
                    let t = crate::despejo::registro::texto(&v);
                    let r = done("multisix-scripts.txt".to_string(), t.as_bytes());
                    (format!("ok: {} scripts no registro; {r}\n", v.len()), r)
                }
                Err(e) => (format!("RECUSADO: registro de scripts: {e}\n"), e),
            };
            let _ = write_output(dir, "multisix-dump-status.txt", txt.as_bytes());
            format!("dumpscripts: {res}")
        }
        Command::Despejo(tipo) => despejar(*tipo, dir),
        Command::DumpScript(h) => match crate::proprio::despejar_programa(mem, base, *h) {
            Ok(t) => format!("dumpscript: {}", done(format!("dumpscript-{h:08x}.txt"), t.as_bytes())),
            Err(e) => format!("dumpscript: RECUSADO ({e})"),
        },
        Command::TextoHash(h) => texto_hash(mem, base, *h),
        Command::TextoObj(h) => texto_obj(mem, base, *h),
        Command::TextoAchar(t) => texto_achar(t.clone(), seq, dir),
        Command::TextoParte(t) => texto_parte(t.clone(), seq, dir),
        Command::TextoTroca { addr, novo } => texto_troca(*addr, novo),
        Command::Ticks => format!("{} script ticks seen", hook::TICKS.load(std::sync::atomic::Ordering::Relaxed)),
        Command::Native { rva, runs, hz, args } => {
            let timeout = Duration::from_secs(5 + (*runs as u64) / (*hz as u64).max(1) * 2);
            let text = match hook::run_native(base, *rva, args, *runs, *hz, timeout) {
                Ok(r) => format!(
                    "ok runs={} script_thread={:#x} os_thread={} results={:#018x} {:#018x} {:#018x} {:#018x}\n",
                    r.runs, r.script_thread, r.os_thread, r.results[0], r.results[1], r.results[2], r.results[3]
                ),
                Err(e) => format!("error {e}\n"),
            };
            let _ = write_output(dir, &format!("sixm-out-{seq}.txt"), text.as_bytes());
            text.trim_end().to_string()
        }
        Command::Hud(p) => crate::hud::vivo::pedir(p.clone()),
        Command::Clima(p) => {
            if crate::clima::vivo::pronto() {
                crate::clima::vivo::pedir(p.clone());
                "pedido feito (ver linhas clima:)".to_string()
            } else {
                "clima = 0 ou parado: nada feito".to_string()
            }
        }
        Command::Modelo(p) => match hook::install(base) {
            Ok(()) => crate::modelo::vivo::pedir(p.clone()),
            Err(e) => format!("script hook failed: {e}"),
        },
        Command::Estilo(h) => {
            let text = crate::icones::estilo(mem, base, *h);
            let _ = write_output(dir, &format!("sixm-out-{seq}.txt"), text.as_bytes());
            text.lines().next().unwrap_or("").to_string()
        }
        Command::BlipDump(hs) => {
            let itens = crate::icones::ler(mem, base).unwrap_or_default();
            let text = crate::icones::blipdump(mem, base, &itens, hs);
            let _ = write_output(dir, &format!("sixm-out-{seq}.txt"), text.as_bytes());
            text.lines().next().unwrap_or("").to_string()
        }
        Command::BlipCampo { handle, off, valor } => blip_escrever(mem, base, *handle, *off, *valor),
        Command::BlipMundo { raio } => {
            let pos = game::local_ped(mem, base).and_then(|p| game::read_position(mem, base, &p));
            match pos {
                Some(p) if blip::vivo::pronto() => {
                    crate::canais::vivo::pedir_medir([p[0] as f32, p[1] as f32, p[2] as f32], *raio);
                    "blipmundo: pedido na fila (ver linhas blipmundo: no log)".to_string()
                }
                Some(_) => "blips = 0 ou parado: nada feito".to_string(),
                None => "posicao do jogador ilegivel".to_string(),
            }
        }
        Command::BlipCanal { handle, canais } => {
            if blip::vivo::pronto() {
                crate::canais::vivo::pedir_canal(*handle, *canais);
                "blipcanal: pedido na fila (ver linhas blipcanal: no log)".to_string()
            } else {
                "blips = 0 ou parado: nada feito".to_string()
            }
        }
        Command::BlipCanalTeste { seg } => {
            if blip::vivo::pronto() {
                crate::canais::vivo::pedir_teste(*seg);
                "blipcanalteste: comecou (ver linhas blipcanalteste: no log)".to_string()
            } else {
                "blips = 0 ou parado: nada feito".to_string()
            }
        }
        Command::BlipCor { handle, icone, fundo } => {
            let a = blip_escrever(mem, base, *handle, 0xF0, crate::icones::rgba_para_u32(*icone));
            let b = blip_escrever(mem, base, *handle, 0xF4, crate::icones::rgba_para_u32(*fundo));
            format!("{a}; {b}")
        }
        Command::TextoHashTroca { hash, novo } => texto_hash_troca(mem, base, *hash, novo),
        Command::TextoHashVolta(h) => texto_hash_volta(base, *h),
        Command::TextoLayout { hash, teste } => crate::nomelongo::vivo::layout(base, *hash, *teste),
        Command::Estilos => {
            let itens = crate::icones::ler(mem, base).unwrap_or_default();
            let text = crate::icones::estilos(mem, base, &itens);
            let _ = write_output(dir, &format!("sixm-out-{seq}.txt"), text.as_bytes());
            text.lines().next().unwrap_or("").to_string()
        }
        Command::Blips => {
            let text = match crate::icones::conferir(mem, base).and_then(|_| crate::icones::ler(mem, base)) {
                Ok(v) => format!("{}\n{}{}", crate::icones::diagnostico(mem, base), crate::icones::listar(&v, &blip::vivo::handles()), crate::icones::despejo(mem, &v, 10)),
                Err(e) => format!("icones: nao li o pool: {e}\n"),
            };
            let _ = write_output(dir, &format!("sixm-out-{seq}.txt"), text.as_bytes());
            text.trim_end().to_string()
        }
        Command::BlipAqui { id, estilo, sprite, nome, cores } => {
            let pos = game::local_ped(mem, base).and_then(|p| game::read_position(mem, base, &p));
            match pos {
                Some(p) if blip::vivo::pronto() => {
                    let b = blip::Blip { pos: [p[0] as f32, p[1] as f32, p[2] as f32], sprite: *sprite, cor: None, escala: None, estilo: Some(*estilo), nome: *nome, cores: *cores };
                    blip::vivo::pedir(blip::Pedido::Por(*id, b));
                    format!("blip {id} em {:.1} {:.1} {:.1} estilo {estilo:#010x} sprite {sprite:#010x}: pedido na fila (ver linhas blip:)", p[0], p[1], p[2])
                }
                Some(_) => "blips = 0 ou parado: nada feito".to_string(),
                None => "posicao do jogador ilegivel".to_string(),
            }
        }
        Command::Blip(p) => {
            if blip::vivo::pronto() {
                blip::vivo::pedir(p.clone());
                "pedido na fila (ver linhas blip:)".to_string()
            } else {
                "blips = 0 ou parado: nada feito".to_string()
            }
        }
        Command::Zerar => {
            if crate::zerado::vivo::pronto() {
                crate::zerado::vivo::forcar();
                "pedido (ver linhas zerado:)".to_string()
            } else {
                "zerado = 0 no sixm.ini (ou parado): nada feito".to_string()
            }
        }
        Command::Dev(p) => {
            if dev::vivo::pronto() {
                dev::vivo::pedir(*p);
                "pedido (ver linhas dev:)".to_string()
            } else {
                "dev = 0 no sixm.ini (ou parado): nada feito".to_string()
            }
        }
        Command::Arma(p) => {
            if crate::armas::vivo::pronto() {
                crate::armas::vivo::pedir(p.clone())
            } else {
                "armas = 0 no sixm.ini (ou parado): nada feito".to_string()
            }
        }
        Command::Carro(p) => {
            if crate::carro::vivo::pronto() {
                crate::carro::vivo::pedir(p.clone())
            } else {
                "carros = 0 no sixm.ini (ou parado): nada feito".to_string()
            }
        }
        Command::Esc(p) => {
            let text = esc_cmd(mem, base, p);
            let _ = write_output(dir, &format!("sixm-out-{seq}.txt"), text.as_bytes());
            text.lines().next().unwrap_or("").to_string()
        }
        Command::Menu(p) => {
            let text = menu_cmd(mem, base, p);
            let _ = write_output(dir, &format!("sixm-out-{seq}.txt"), text.as_bytes());
            text.lines().next().unwrap_or("").to_string()
        }
        Command::Write { addr, bytes } => {
            let mut written = 0usize;
            // SAFETY: the kernel validates the destination; a bad address is a failed call, not a crash here.
            let ok = unsafe {
                WriteProcessMemory(GetCurrentProcess(), *addr as *mut c_void, bytes.as_ptr().cast(), bytes.len(), &mut written)
            };
            if ok != 0 && written == bytes.len() { format!("wrote {written} bytes") } else { "write failed".to_string() }
        }
    }
}

/// `N esc` / `N esc volta` (esc.rs). Sem ini ligado, `esc` só LÊ; `esc volta` só devolve ponteiros que nós escrevemos.
fn esc_cmd(mem: &SelfMem, base: u64, p: &crate::esc::Pedido) -> String {
    use crate::esc;
    match p {
        esc::Pedido::Estado => format!("{}\n", esc::vivo::estado_texto()),
        esc::Pedido::Volta => {
            let mut t = esc::vivo::estado_texto();
            t.push('\n');
            for l in esc::vivo::devolver() {
                t.push_str(&l);
                t.push('\n');
            }
            t
        }
        esc::Pedido::Ler => {
            if let Err(e) = esc::conferir_sem_parser(mem, base) {
                return format!("esc: PARADO, {e}\n");
            }
            let t0 = Instant::now();
            let agora = move || t0.elapsed().as_millis() as u64;
            let m = esc::medir_widgets(mem, base, &regioes_legiveis(), &agora, 90_000);
            format!("esc: {} linha(s) de widget, {} lista(s) em {} ms; {}\n{}", m.linhas, m.listas, t0.elapsed().as_millis(), esc::vivo::estado_texto(), m.texto)
        }
    }
}

/// Ponteiros originais do uiConditionStore mexidos por `menutroca`/`menucopia` (para `menuvolta`).
static MENU_ORIGINAIS: std::sync::Mutex<Vec<(u64, u64)>> = std::sync::Mutex::new(Vec::new());

fn menu_cmd(mem: &SelfMem, base: u64, p: &crate::menu::Pedido) -> String {
    use crate::menu;
    if !menu::LIGADO.load(Ordering::Acquire) {
        return "menu: menu_limpo = 0 no sixm.ini: nada feito\n".into();
    }
    if let Err(e) = menu::conferir(mem, base) {
        return format!("menu: PARADO, {e}\n");
    }
    let v = match menu::ler(mem, base) {
        Ok(v) => v,
        Err(e) => return format!("menu: nao li o store: {e}\n"),
    };
    let mut orig = MENU_ORIGINAIS.lock().unwrap_or_else(|e| e.into_inner());
    let escritas = match menu::plano(&v, p, &orig) {
        Ok(w) => w,
        Err(e) => return format!("menu: recusado: {e}\n"),
    };
    let mut falhas = 0;
    for (campo, novo) in &escritas {
        if *p != menu::Pedido::Volta && !orig.iter().any(|(c, _)| c == campo) {
            if let Some(atual) = mem.u64(*campo) {
                orig.push((*campo, atual));
            }
        }
        let b = novo.to_le_bytes();
        let mut w = 0usize;
        // SAFETY: WriteProcessMemory valida o destino; o campo acabou de ser lido do vetor do store.
        let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), *campo as *mut c_void, b.as_ptr().cast(), 8, &mut w) };
        if ok == 0 || w != 8 {
            falhas += 1;
        }
    }
    if *p == menu::Pedido::Volta {
        orig.clear();
    }
    let mut t = format!("menu: {:?} ok, {} escritas, {} falhas, {} entradas\n", p, escritas.len(), falhas, v.len());
    if *p == menu::Pedido::Ler {
        t.push_str(&menu::texto(mem, base, &v));
    }
    t
}

/// Entry called by the loader (`sixm_client.dll`) on its own thread. Runs until the client
/// stops; returns 1 when a newer client should be loaded.
#[unsafe(no_mangle)]
pub extern "system" fn sixm_run(generation: u32) -> u32 {
    let r = run(generation);
    crate::discord::parar(); // a thread da presença limpa e sai (um cliente novo abre a sua)
    r as u32
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(module: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        MODULE.store(module as usize, Ordering::Release);
    }
    // v155: o processo fechando normal (ExitProcess chama DLL_PROCESS_DETACH; uma queda que termina o processo não
    // chama) apaga a guarda da troca do protagonista se a troca já terminou. NÃO MEDIDO: se o GTA VI fecha por
    // ExitProcess (DETACH) ou por TerminateProcess (sem DETACH: a guarda fica e conta 1 queda suspeita).
    if reason == DLL_PROCESS_DETACH {
        let _ = crate::protagonista::vivo::soltar_ao_sair("jogo fechando");
    }
    1
}

/// Reads the local player's model and worn outfit: GET_ENTITY_MODEL, then a temporary outfit
/// collection filled with _COPY_PED_OUTFIT_TO_COLLECTION and read from the collection pool
/// (game.rs `look`), then released. All calls [file]-measured; never run in the game yet.
fn read_local_look(mem: &dyn crate::mem::Mem, base: u64) -> Result<crate::look::Look, String> {
    use game::look as g;
    let wait = Duration::from_millis(250);
    let me = hook::run_native(base, game::native::PLAYER_PED_ID, &[], 1, 1, wait)?.results;
    if me[0] == 0 && me[1] == 0 {
        return Err("PLAYER_PED_ID returned no entity".into());
    }
    let model = hook::run_native(base, game::native::GET_ENTITY_MODEL, &[me[0], me[1]], 1, 1, wait)?.results[0];
    if model == 0 {
        return Err("GET_ENTITY_MODEL returned 0".into());
    }
    let coll = hook::run_native(base, g::REQUEST_OUTFIT_COLLECTION, &[], 1, 1, wait)?.results[0] as u32;
    if coll == 0 || coll & 0xFFFF == 0xFFFF {
        return Err(format!("no free outfit collection ({coll:#x})"));
    }
    let copied = hook::run_native(base, g::COPY_PED_OUTFIT_TO_COLLECTION, &[me[0], me[1], coll as u64], 1, 1, wait).map(|r| r.results[0] & 1 != 0);
    let items = crate::look::read_collection(mem, base, coll);
    let _ = hook::run_native(base, g::RELEASE_OUTFIT_COLLECTION, &[coll as u64], 1, 1, wait);
    match (copied?, items) {
        (true, Some(items)) => Ok(crate::look::Look { model, items }),
        (false, _) => Err(format!("_COPY_PED_OUTFIT_TO_COLLECTION returned false (collection {coll:#x})")),
        (true, None) => Err(format!("collection {coll:#x} not found in the pool (layout differs?)")),
    }
}
