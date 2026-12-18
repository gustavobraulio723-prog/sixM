//! 6M loader. Shipped as `sixm_client.dll` in the VODKA `mods` folder.
//!
//! The client itself lives in `sixm-core.bin` (a DLL with another extension, so VODKA does not
//! load it by itself). The loader copies it to `sixm-core-run-<pid>-<n>.bin`, loads the copy and
//! calls its `sixm_run(n)`, which runs until the client stops. A return value of 1 means "load
//! the newest sixm-core.bin now": that is how the client is updated without closing the game.
//!
//! An old copy is never unloaded: game threads may still be returning through its code, and
//! memory it handed to the game must stay valid. It is left in place, doing nothing.
#![cfg(windows)]

use std::ffi::c_void;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateThread(
        attrs: *mut c_void,
        stack: usize,
        start: unsafe extern "system" fn(*mut c_void) -> u32,
        param: *mut c_void,
        flags: u32,
        id: *mut u32,
    ) -> *mut c_void;
    fn CloseHandle(h: *mut c_void) -> i32;
    fn GetModuleFileNameW(m: *mut c_void, buf: *mut u16, n: u32) -> u32;
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn GetCurrentProcessId() -> u32;
    fn GetLastError() -> u32;
    fn GetEnvironmentVariableW(name: *const u16, buf: *mut u16, n: u32) -> u32;
    fn SetEnvironmentVariableW(name: *const u16, value: *const u16) -> i32;
}

/// v157: fotos dos rostos (cliente `rostos.rs`): o VODKA salva um quadro do jogo quando `LARP_CAPTURE=<pasta>` estava no
/// ambiente no primeiro present e aparece `now` nessa pasta (`larp-gpu/src/capture.rs`, v0.7.2). Este DLL é carregado
/// antes do jogo (antes do primeiro present), então põe `<mods>\sixm-cache\quadros` se ninguém pôs. Efeito colateral do
/// VODKA: salva também os quadros de número potência de 2 (o cliente apaga). Desligar: `sixm-sem-captura.txt` em mods.
fn ligar_captura(dir: &Path) {
    if dir.join("sixm-sem-captura.txt").exists() {
        return;
    }
    let nome: Vec<u16> = "LARP_CAPTURE".encode_utf16().chain(Some(0)).collect();
    let mut buf = [0u16; 4];
    // SAFETY: nome terminado em zero; buffer de 4.
    if unsafe { GetEnvironmentVariableW(nome.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } != 0 {
        return; // já posto (por quem abre o VODKA): fica o de quem pôs
    }
    let valor: Vec<u16> = dir.join("sixm-cache").join("quadros").as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: os dois terminados em zero.
    unsafe { SetEnvironmentVariableW(nome.as_ptr(), valor.as_ptr()) };
}

static MODULE: AtomicUsize = AtomicUsize::new(0);
const CORE: &str = "sixm-core.bin";
const RUN_PREFIX: &str = "sixm-core-run-";

fn own_dir() -> PathBuf {
    let mut buf = [0u16; 1024];
    // SAFETY: valid buffer; MODULE is this DLL's handle from DllMain.
    let n = unsafe { GetModuleFileNameW(MODULE.load(Ordering::Acquire) as *mut c_void, buf.as_mut_ptr(), buf.len() as u32) };
    let path = PathBuf::from(String::from_utf16_lossy(&buf[..n as usize]));
    path.parent().map(|p| p.to_path_buf()).unwrap_or_default()
}

fn log(dir: &Path, text: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("sixm-loader.log")) {
        let _ = writeln!(f, "{text}");
    }
}

/// Loads one copy of the client and runs it to the end. Ok(true) = it asked for a reload.
fn run_once(dir: &Path, generation: u32) -> Result<bool, String> {
    let copy = dir.join(format!("{RUN_PREFIX}{}-{generation}.bin", unsafe { GetCurrentProcessId() }));
    std::fs::copy(dir.join(CORE), &copy).map_err(|e| format!("cannot copy {CORE}: {e}"))?;
    let wide: Vec<u16> = copy.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: NUL-terminated path of a file we just wrote.
    let module = unsafe { LoadLibraryW(wide.as_ptr()) };
    if module.is_null() {
        return Err(format!("LoadLibrary failed for {} (error {})", copy.display(), unsafe { GetLastError() }));
    }
    // SAFETY: valid module handle and NUL-terminated name.
    let entry = unsafe { GetProcAddress(module, c"sixm_run".as_ptr().cast()) };
    if entry.is_null() {
        return Err(format!("{CORE} has no sixm_run entry"));
    }
    // SAFETY: the client exports `extern "system" fn sixm_run(u32) -> u32`.
    let run: unsafe extern "system" fn(u32) -> u32 = unsafe { std::mem::transmute(entry) };
    Ok(unsafe { run(generation) } == 1)
}

unsafe extern "system" fn worker(_: *mut c_void) -> u32 {
    let dir = own_dir();
    let _ = std::fs::remove_file(dir.join("sixm-loader.log"));
    // Copies left by earlier game sessions. One still in use by another process fails to delete; fine.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with(RUN_PREFIX) && name.ends_with(".bin") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let mut generation = 0u32;
    let mut failures = 0u32;
    loop {
        match run_once(&dir, generation) {
            Ok(true) => {
                log(&dir, &format!("client {generation} asked for a reload"));
                failures = 0;
            }
            Ok(false) => {
                log(&dir, &format!("client {generation} ended"));
                return 0;
            }
            Err(e) => {
                log(&dir, &format!("client {generation}: {e}"));
                failures += 1;
                if failures > 900 {
                    return 1;
                }
                // A broken or missing file: wait for a good one to be put in place.
                std::thread::sleep(Duration::from_secs(2));
            }
        }
        generation += 1;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(module: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == 1 {
        MODULE.store(module as usize, Ordering::Release);
        ligar_captura(&own_dir());
        // SAFETY: plain Win32 calls with valid arguments.
        unsafe {
            let h = CreateThread(std::ptr::null_mut(), 0, worker, std::ptr::null_mut(), 0, std::ptr::null_mut());
            if !h.is_null() {
                CloseHandle(h);
            }
        }
    }
    1
}
