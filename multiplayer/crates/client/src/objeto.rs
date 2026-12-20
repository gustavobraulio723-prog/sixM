//! Objetos (props) criados pelo cliente: caixas de loot, armas no chão, enfeites de arena.
//!
//! Scripts de cliente (Lua, `scripts.rs`):
//! - `SixmCreateObject(modelo, x, y, z, giro, chao)` -> id. `modelo` = nome (vira MM3-64, `carro::model_hash`) ou `0x` + 16 hex.
//! - `SixmCreateWeaponObject(arma, x, y, z, giro, chao)` -> id: o modelo da arma vem do que o cliente APRENDEU
//!   (quando o jogador segura a arma: GET_WEAPON_OBJECT_FROM_PED -> GET_ENTITY_MODEL), guardado em
//!   `sixm-modelos-armas.txt` ao lado do log.
//! - `SixmDeleteObject(id)`, `SixmObjectState(id)` -> 'busy' | 'done' | 'failed', motivo.
//! - `SixmTestModels({nomes})` + `SixmModelValid(nome)` -> true/false/nil (IS_MODEL_VALID no jogo).
//!
//! Criação: igual carro/boneco (`spawn::create_object`): token do tipo "objeto" do programa do script que está
//! rodando, VI_CREATE_OBJECT_ASYNC, tarefa presa com o pino, espera status 5 e lê a entidade em +0x28.
//! Ninguém apaga objeto (DELETE_OBJECT não medido): "apagar" esconde e guarda para reusar o mesmo modelo,
//! porque os seguradores de tarefa (96 na sessão, divididos com bonecos e carros) não voltam.
//!
//! Estado 2026-12-20: NADA disto rodou no jogo ainda. Células e hash do tipo da tarefa: ViceHook docs/SPAWNING.md
//! e VISE core/src/object_spawn.cpp (MIT, testados por eles no jogo).

use std::collections::{BTreeMap, VecDeque};

pub type Entidade = (u64, u64);

/// As 11 células de VI_CREATE_OBJECT_ASYNC (VISE `object_spawn.cpp`, caminho de produção).
pub fn celulas_criar(model: u64, pos: [f32; 3], token: u32) -> [u64; 11] {
    let b = |v: f32| v.to_bits() as u64;
    [model, b(pos[0]) | (b(pos[1]) << 32), b(pos[2]), 0, 1, 0, 0, 0, 0, 0, token as u64]
}

/// Nome -> chave MM3-64; `0x` + 16 hex -> a própria chave.
pub fn modelo(arg: &str) -> Option<u64> {
    let a = arg.trim();
    if let Some(h) = a.strip_prefix("0x").or_else(|| a.strip_prefix("0X")) {
        return u64::from_str_radix(h, 16).ok().filter(|v| *v != 0);
    }
    if a.is_empty() || a.len() > 96 || !a.chars().all(|c| c.is_ascii_alphanumeric() || "_-/\\.".contains(c)) {
        return None;
    }
    Some(crate::carro::model_hash(a))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Modelo {
    Chave(u64),
    Arma(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    Criar { id: u32, modelo: Modelo, pos: [f32; 3], giro: f32, chao: bool },
    Apagar(u32),
    Testar(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Estado {
    Esperando,
    Tarefa { task: u64, desde: u64, chave: u64 },
    Pronto { e: Entidade, chave: u64 },
    Falhou(String),
}

impl Estado {
    pub fn texto(&self) -> (&'static str, Option<String>) {
        match self {
            Estado::Esperando | Estado::Tarefa { .. } => ("busy", None),
            Estado::Pronto { .. } => ("done", None),
            Estado::Falhou(m) => ("failed", Some(m.clone())),
        }
    }
}

struct Obj {
    pedido: (Modelo, [f32; 3], f32, bool),
    estado: Estado,
    apagar: bool,
    esperas: u32,
}

/// Tudo o que o tick precisa, sem o jogo (testável).
#[derive(Default)]
pub struct Objetos {
    objs: BTreeMap<u32, Obj>,
    fila: VecDeque<Pedido>,
    /// Escondidos, para reusar: (chave do modelo, entidade).
    guardados: Vec<(u64, Entidade)>,
    pub armas: BTreeMap<u32, u64>,
    pub validos: BTreeMap<String, bool>,
    testar: VecDeque<String>,
    pub log: Vec<String>,
    pub armas_mudou: bool,
}

const MAX_OBJS: usize = 256;
const PRAZO_MS: u64 = 8000;

impl Objetos {
    pub fn pedir(&mut self, p: Pedido) {
        if self.fila.len() < 1024 {
            self.fila.push_back(p);
        }
    }

    pub fn estado(&self, id: u32) -> Option<(&'static str, Option<String>)> {
        self.objs.get(&id).map(|o| o.estado.texto())
    }

    /// Aplica os pedidos novos ao mapa (sem chamar o jogo).
    pub fn receber(&mut self) {
        while let Some(p) = self.fila.pop_front() {
            match p {
                Pedido::Criar { id, modelo, pos, giro, chao } => {
                    if self.objs.len() >= MAX_OBJS && !self.objs.contains_key(&id) {
                        self.log.push(format!("objeto: {id} recusado: mais de {MAX_OBJS} objetos"));
                        continue;
                    }
                    self.objs.insert(id, Obj { pedido: (modelo, pos, giro, chao), estado: Estado::Esperando, apagar: false, esperas: 0 });
                }
                Pedido::Apagar(id) => {
                    if let Some(o) = self.objs.get_mut(&id) {
                        o.apagar = true;
                    }
                }
                Pedido::Testar(nomes) => {
                    for n in nomes.into_iter().take(512) {
                        if !self.validos.contains_key(&n) && !self.testar.contains(&n) {
                            self.testar.push_back(n);
                        }
                    }
                }
            }
        }
    }

    pub fn ocioso(&self) -> bool {
        self.fila.is_empty() && self.testar.is_empty() && self.objs.values().all(|o| matches!(o.estado, Estado::Pronto { .. } | Estado::Falhou(_)) && !o.apagar)
    }
}

/// O que o tick pede ao jogo.
pub trait Jogo {
    fn agora(&mut self) -> u64;
    fn modelo_valido(&mut self, chave: u64) -> bool;
    fn criar(&mut self, chave: u64, pos: [f32; 3]) -> crate::carro::Criacao;
    /// (status, erro, entidade)
    fn tarefa(&mut self, task: u64) -> Option<(u8, u64, Entidade)>;
    fn existe(&mut self, e: Entidade) -> bool;
    fn chao(&mut self, pos: [f32; 3]) -> Option<f32>;
    fn por(&mut self, e: Entidade, pos: [f32; 3], giro: f32, visivel: bool);
    /// (hash da arma na mão, modelo do objeto da arma)
    fn arma_na_mao(&mut self) -> Option<(u32, u64)>;
}

fn lugar(j: &mut dyn Jogo, pos: [f32; 3], chao: bool) -> [f32; 3] {
    if chao {
        if let Some(z) = j.chao([pos[0], pos[1], pos[2] + 2.0]) {
            return [pos[0], pos[1], z];
        }
    }
    pos
}

/// v188: false = nunca chama GET_WEAPON_OBJECT_FROM_PED sozinho (ela derruba a arma).
pub const APRENDER_ARMA_NA_MAO: bool = false;

pub fn tick(s: &mut Objetos, j: &mut dyn Jogo, aprender: bool) {
    s.receber();
    let agora = j.agora();

    // v188: DESLIGADO. GET_WEAPON_OBJECT_FROM_PED DERRUBA a arma da mao (doc do GTA V: "Drops the current weapon
    // and returns the object"; medido no jogo v187c: a arma posta na mao pelos slots 1-4 do ZTK caia no chao
    // ~0.5 s depois, sempre). Os modelos ja aprendidos (sixm-modelos-armas.txt) continuam valendo.
    if aprender && APRENDER_ARMA_NA_MAO {
        if let Some((hash, chave)) = j.arma_na_mao() {
            if hash != 0 && chave != 0 && s.armas.get(&hash) != Some(&chave) {
                s.armas.insert(hash, chave);
                s.armas_mudou = true;
                s.log.push(format!("objeto: aprendi o modelo da arma {} = {chave:#018x}", crate::armas::nome_da_arma(hash)));
            }
        }
    }

    for _ in 0..8 {
        let Some(n) = s.testar.pop_front() else { break };
        let Some(chave) = modelo(&n) else {
            s.validos.insert(n, false);
            continue;
        };
        let ok = j.modelo_valido(chave);
        if ok {
            s.log.push(format!("objeto: modelo EXISTE: {n} ({chave:#018x})"));
        }
        s.validos.insert(n, ok);
    }

    // apagar = esconder e guardar
    let ids: Vec<u32> = s.objs.keys().copied().collect();
    for id in &ids {
        let o = s.objs.get_mut(id).unwrap();
        if !o.apagar {
            continue;
        }
        match o.estado.clone() {
            Estado::Pronto { e, chave } => {
                let p = o.pedido.1;
                j.por(e, [p[0], p[1], p[2] - 60.0], 0.0, false);
                if s.guardados.len() < 128 {
                    s.guardados.push((chave, e));
                }
                s.objs.remove(id);
            }
            Estado::Tarefa { .. } => {}
            _ => {
                s.objs.remove(id);
            }
        }
    }

    // tarefas em andamento
    for id in &ids {
        let Some(o) = s.objs.get_mut(id) else { continue };
        let Estado::Tarefa { task, desde, chave } = o.estado else { continue };
        match j.tarefa(task) {
            Some((5, 0, e)) if e != (0, 0) => {
                let (_, pos, giro, chao) = o.pedido;
                let p = lugar(j, pos, chao);
                j.por(e, p, giro, !o.apagar);
                s.log.push(format!("objeto: {id} criado {:#x}:{:#x} em ({:.1},{:.1},{:.1})", e.0, e.1, p[0], p[1], p[2]));
                o.estado = Estado::Pronto { e, chave };
            }
            Some((_, err, _)) if err != 0 => {
                s.log.push(format!("objeto: {id} o jogo deu erro {err:#x} na tarefa"));
                o.estado = Estado::Falhou(format!("erro do jogo {err:#x}"));
            }
            _ if agora > desde + PRAZO_MS => {
                s.log.push(format!("objeto: {id} a tarefa nao terminou em {PRAZO_MS} ms"));
                o.estado = Estado::Falhou("tempo esgotado".into());
            }
            _ => {}
        }
    }

    // um pedido novo por tick
    let proximo = ids.iter().copied().find(|id| s.objs.get(id).is_some_and(|o| o.estado == Estado::Esperando && !o.apagar));
    let Some(id) = proximo else { return };
    let o = s.objs.get_mut(&id).unwrap();
    let (m, pos, giro, chao) = o.pedido;
    let chave = match m {
        Modelo::Chave(c) => c,
        Modelo::Arma(h) => match s.armas.get(&h) {
            Some(c) => *c,
            None => {
                o.estado = Estado::Falhou(format!("modelo da arma {} ainda nao aprendido (segure a arma uma vez)", crate::armas::nome_da_arma(h)));
                s.log.push(format!("objeto: {id} sem modelo para {}", crate::armas::nome_da_arma(h)));
                return;
            }
        },
    };
    if let Some(i) = s.guardados.iter().position(|(c, _)| *c == chave) {
        let (_, e) = s.guardados.swap_remove(i);
        if j.existe(e) {
            let p = lugar(j, pos, chao);
            j.por(e, p, giro, true);
            o.estado = Estado::Pronto { e, chave };
            return;
        }
    }
    match j.criar(chave, pos) {
        crate::carro::Criacao::Pedido(task) => {
            o.estado = Estado::Tarefa { task, desde: agora, chave };
            s.log.push(format!("objeto: {id} pedido ao jogo (modelo {chave:#018x})"));
        }
        crate::carro::Criacao::SemToken => {
            o.esperas += 1;
            if o.esperas == 1 || o.esperas % 5000 == 0 {
                s.log.push(format!("objeto: {id} esperando um script que possa criar objetos ({} ticks)", o.esperas));
            }
        }
        crate::carro::Criacao::Recusado(r) => {
            s.log.push(format!("objeto: {id} recusado: {r}"));
            o.estado = Estado::Falhou(r);
        }
        #[allow(unreachable_patterns)]
        _ => {
            o.estado = Estado::Falhou("caminho de criacao nao suportado".into());
        }
    }
}

/// Arquivo `hash=chave` por linha.
pub fn ler_armas(txt: &str) -> BTreeMap<u32, u64> {
    txt.lines()
        .filter_map(|l| {
            let (a, b) = l.split_once('=')?;
            let a = u32::from_str_radix(a.trim().trim_start_matches("0x"), 16).ok()?;
            let b = u64::from_str_radix(b.trim().trim_start_matches("0x"), 16).ok()?;
            (a != 0 && b != 0).then_some((a, b))
        })
        .collect()
}

pub fn escrever_armas(m: &BTreeMap<u32, u64>) -> String {
    m.iter().map(|(a, b)| format!("{a:#010x}={b:#018x}\n")).collect()
}

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::game::objeto as g;
    use crate::hook;
    use crate::mem::Mem;
    use crate::win::SelfMem;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    static LIGADO: AtomicBool = AtomicBool::new(false);
    static PRONTO: AtomicBool = AtomicBool::new(false);
    static PROXIMO_ID: AtomicU32 = AtomicU32::new(1);
    static ESTADO: Mutex<Option<(Objetos, Instant, std::path::PathBuf, u64)>> = Mutex::new(None);

    struct Real {
        base: u64,
        thread: u64,
        inicio: Instant,
    }

    fn f(v: f32) -> u64 {
        v.to_bits() as u64
    }
    fn v3(p: [f32; 3]) -> [u64; 2] {
        [f(p[0]) | f(p[1]) << 32, f(p[2])]
    }

    impl Real {
        fn c(&self, n: g::Nat, cel: &[u64]) -> [u64; 4] {
            // SAFETY: handlers conferidos na imagem viva em `iniciar`; thread de script do jogo.
            unsafe { hook::call_native(self.base, n.rva, cel) }
        }
    }

    impl Jogo for Real {
        fn agora(&mut self) -> u64 {
            self.inicio.elapsed().as_millis() as u64
        }
        fn modelo_valido(&mut self, chave: u64) -> bool {
            self.c(g::IS_MODEL_VALID, &[chave])[0] & 0xFF != 0
        }
        fn criar(&mut self, chave: u64, pos: [f32; 3]) -> crate::carro::Criacao {
            // SAFETY: dentro do gancho do interpretador (thread de script real), build conferido.
            match unsafe { crate::spawn::create_object(self.base, self.thread, chave, pos) } {
                crate::spawn::Outcome::Queued { task, .. } => crate::carro::Criacao::Pedido(task),
                crate::spawn::Outcome::NoToken => crate::carro::Criacao::SemToken,
                crate::spawn::Outcome::Refused(m) => crate::carro::Criacao::Recusado(m.to_string()),
            }
        }
        fn tarefa(&mut self, task: u64) -> Option<(u8, u64, Entidade)> {
            use crate::game::carro as c;
            if task < 0x10000 {
                return None;
            }
            let m = SelfMem;
            Some((m.u8(task + c::TASK_STATUS)?, m.u64(task + c::TASK_ERROR)?, (m.u64(task + c::TASK_RESULT)?, m.u64(task + c::TASK_RESULT + 8)?)))
        }
        fn existe(&mut self, e: Entidade) -> bool {
            self.c(g::DOES_ENTITY_EXIST, &[e.0, e.1])[0] & 1 != 0
        }
        fn chao(&mut self, pos: [f32; 3]) -> Option<f32> {
            let mut z = 0f32;
            let mut normal = [0f32; 8];
            let q = v3(pos);
            let r = self.c(crate::dev::GET_GROUND_Z, &[q[0], q[1], &mut z as *mut f32 as u64, normal.as_mut_ptr() as u64]);
            (r[0] & 0xFF != 0 && z.is_finite() && z > -200.0 && z <= pos[2] + 1.0).then_some(z)
        }
        fn por(&mut self, e: Entidade, pos: [f32; 3], giro: f32, visivel: bool) {
            let c = v3(pos);
            self.c(g::FREEZE_ENTITY_POSITION, &[e.0, e.1, 1]);
            self.c(crate::dev::SET_COORDS_DEFERRED, &[e.0, e.1, c[0], c[1], 0, 1, 1, f(-1.0)]);
            if giro.is_finite() {
                self.c(g::SET_ENTITY_HEADING, &[e.0, e.1, f(giro)]);
            }
            self.c(g::SET_ENTITY_VISIBLE, &[e.0, e.1, visivel as u64]);
        }
        fn arma_na_mao(&mut self) -> Option<(u32, u64)> {
            let me = self.c(g::PLAYER_PED_ID, &[]);
            if me[0] == 0 && me[1] == 0 {
                return None;
            }
            let mut saida = [0u32; 4];
            let r = self.c(g::GET_CURRENT_PED_WEAPON, &[me[0], me[1], saida.as_mut_ptr() as u64, 0, 0]);
            if r[0] & 0xFF == 0 || saida[0] == 0 {
                return None;
            }
            let o = self.c(g::GET_WEAPON_OBJECT_FROM_PED, &[me[0], me[1]]);
            if (o[0] == 0 && o[1] == 0) || !self.existe((o[0], o[1])) {
                return None;
            }
            let m = self.c(g::GET_ENTITY_MODEL, &[o[0], o[1]])[0];
            (m != 0).then_some((saida[0], m))
        }
    }

    /// Confere as nativas na imagem viva. (pronto, linhas)
    pub fn iniciar(mem: &dyn Mem, base: u64, pasta: std::path::PathBuf) -> (bool, Vec<String>) {
        let mut linhas = vec!["objeto: props do cliente (experimental, nunca rodou no jogo)".to_string()];
        if let Some(n) = g::TODAS.iter().chain([crate::dev::GET_GROUND_Z].iter()).find(|n| !crate::blip::conferir(mem, base, n)) {
            linhas.push(format!("objeto: PARADO: o codigo em {:#010x} nao tem o hash de {}", n.rva, n.nome));
            return (false, linhas);
        }
        if !crate::spawn::pin_helper_matches(base) {
            linhas.push("objeto: PARADO: o pino de tarefas nao bate com esta build".into());
            return (false, linhas);
        }
        let arq = pasta.join("sixm-modelos-armas.txt");
        let mut s = Objetos::default();
        s.armas = std::fs::read_to_string(&arq).map(|t| ler_armas(&t)).unwrap_or_default();
        linhas.push(format!("objeto: pronto; {} modelo(s) de arma ja aprendidos", s.armas.len()));
        if let Ok(mut e) = ESTADO.lock() {
            *e = Some((s, Instant::now(), arq, 0));
        }
        PRONTO.store(true, Ordering::Release);
        (true, linhas)
    }

    pub fn ligar(sim: bool) {
        LIGADO.store(sim && PRONTO.load(Ordering::Acquire), Ordering::Release);
    }

    pub fn pronto() -> bool {
        PRONTO.load(Ordering::Acquire)
    }

    fn com<R>(f: impl FnOnce(&mut Objetos) -> R) -> Option<R> {
        ESTADO.lock().ok().and_then(|mut e| e.as_mut().map(|v| f(&mut v.0)))
    }

    pub fn criar(modelo: Modelo, pos: [f32; 3], giro: f32, chao: bool) -> Option<u32> {
        if !pronto() || !pos.iter().all(|v| v.is_finite()) {
            return None;
        }
        let id = PROXIMO_ID.fetch_add(1, Ordering::Relaxed);
        com(|s| s.pedir(Pedido::Criar { id, modelo, pos, giro, chao }))?;
        Some(id)
    }

    pub fn apagar(id: u32) {
        com(|s| s.pedir(Pedido::Apagar(id)));
    }

    pub fn testar(nomes: Vec<String>) -> bool {
        pronto() && com(|s| s.pedir(Pedido::Testar(nomes))).is_some()
    }

    pub fn estado(id: u32) -> Option<(&'static str, Option<String>)> {
        com(|s| {
            s.receber();
            s.estado(id)
        })
        .flatten()
    }

    pub fn valido(nome: &str) -> Option<bool> {
        com(|s| s.validos.get(nome).copied()).flatten()
    }

    pub fn arma_conhecida(h: u32) -> bool {
        com(|s| s.armas.contains_key(&h)).unwrap_or(false)
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|v| std::mem::take(&mut v.0.log))).unwrap_or_default()
    }

    /// Do gancho do interpretador (script real: tem programa e token).
    pub fn script_tick(base: u64, thread: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some((s, inicio, arq, ultimo_aprender)) = g.as_mut() else { return };
        let agora = inicio.elapsed().as_millis() as u64;
        let aprender = agora >= *ultimo_aprender + 500;
        if aprender {
            *ultimo_aprender = agora;
        }
        if !aprender && s.ocioso() {
            return;
        }
        tick(s, &mut Real { base, thread, inicio: *inicio }, aprender);
        if s.armas_mudou {
            s.armas_mudou = false;
            let _ = std::fs::write(&*arq, escrever_armas(&s.armas));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::carro::Criacao;

    #[test]
    fn celulas() {
        let c = celulas_criar(0x1122_3344_5566_7788, [1.5, -2.0, 30.25], 77);
        assert_eq!(c[0], 0x1122_3344_5566_7788);
        assert_eq!(c[1], 1.5f32.to_bits() as u64 | ((-2.0f32).to_bits() as u64) << 32);
        assert_eq!(c[2], 30.25f32.to_bits() as u64);
        assert_eq!(&c[3..10], &[0, 1, 0, 0, 0, 0, 0]);
        assert_eq!(c[10], 77);
    }

    #[test]
    fn modelos() {
        assert_eq!(modelo("0x00000000000000AB"), Some(0xAB));
        assert_eq!(modelo("0x0"), None);
        assert_eq!(modelo("prop_box_ammo03a"), Some(crate::carro::model_hash("prop_box_ammo03a")));
        assert_eq!(modelo("a b"), None);
        assert_eq!(modelo(""), None);
    }

    #[test]
    fn arquivo_de_armas() {
        let m = ler_armas("0x5875b5dc=0x1122334455667788\nlixo\n0x0=0x1\n");
        assert_eq!(m.len(), 1);
        assert_eq!(ler_armas(&escrever_armas(&m)), m);
    }

    #[derive(Default)]
    struct Falso {
        t: u64,
        tarefas: BTreeMap<u64, (u8, u64, Entidade)>,
        criados: Vec<u64>,
        postos: Vec<(Entidade, bool)>,
        sem_token: bool,
        na_mao: Option<(u32, u64)>,
    }
    impl Jogo for Falso {
        fn agora(&mut self) -> u64 {
            self.t
        }
        fn modelo_valido(&mut self, chave: u64) -> bool {
            chave == crate::carro::model_hash("existe")
        }
        fn criar(&mut self, chave: u64, _pos: [f32; 3]) -> Criacao {
            if self.sem_token {
                return Criacao::SemToken;
            }
            self.criados.push(chave);
            let t = 0x10_0000 + self.criados.len() as u64;
            self.tarefas.insert(t, (1, 0, (0, 0)));
            Criacao::Pedido(t)
        }
        fn tarefa(&mut self, task: u64) -> Option<(u8, u64, Entidade)> {
            self.tarefas.get(&task).copied()
        }
        fn existe(&mut self, _e: Entidade) -> bool {
            true
        }
        fn chao(&mut self, _pos: [f32; 3]) -> Option<f32> {
            Some(5.0)
        }
        fn por(&mut self, e: Entidade, _pos: [f32; 3], _giro: f32, visivel: bool) {
            self.postos.push((e, visivel));
        }
        fn arma_na_mao(&mut self) -> Option<(u32, u64)> {
            self.na_mao
        }
    }

    #[test]
    fn criar_esperar_apagar_e_reusar() {
        let mut s = Objetos::default();
        let mut j = Falso { sem_token: true, ..Default::default() };
        let k = crate::carro::model_hash("caixa");
        s.pedir(Pedido::Criar { id: 1, modelo: Modelo::Chave(k), pos: [1.0, 2.0, 3.0], giro: 0.0, chao: true });
        tick(&mut s, &mut j, false);
        assert_eq!(s.estado(1), Some(("busy", None)), "sem token espera");
        j.sem_token = false;
        tick(&mut s, &mut j, false);
        assert_eq!(j.criados, vec![k]);
        j.tarefas.insert(0x10_0001, (5, 0, (7, 8)));
        tick(&mut s, &mut j, false);
        assert_eq!(s.estado(1), Some(("done", None)));
        assert_eq!(j.postos.last(), Some(&((7, 8), true)));
        s.pedir(Pedido::Apagar(1));
        tick(&mut s, &mut j, false);
        assert_eq!(s.estado(1), None);
        assert_eq!(j.postos.last(), Some(&((7, 8), false)));
        // mesmo modelo: reusa sem criar outro
        s.pedir(Pedido::Criar { id: 2, modelo: Modelo::Chave(k), pos: [0.0; 3], giro: 0.0, chao: false });
        tick(&mut s, &mut j, false);
        assert_eq!(j.criados.len(), 1);
        assert_eq!(s.estado(2), Some(("done", None)));
    }

    #[test]
    fn erro_prazo_e_arma() {
        let mut s = Objetos::default();
        let mut j = Falso::default();
        s.pedir(Pedido::Criar { id: 1, modelo: Modelo::Chave(9), pos: [0.0; 3], giro: 0.0, chao: false });
        tick(&mut s, &mut j, false);
        j.t = PRAZO_MS + 1;
        tick(&mut s, &mut j, false);
        assert_eq!(s.estado(1).unwrap().0, "failed");
        s.pedir(Pedido::Criar { id: 2, modelo: Modelo::Arma(0x5875_B5DC), pos: [0.0; 3], giro: 0.0, chao: false });
        tick(&mut s, &mut j, false);
        assert_eq!(s.estado(2).unwrap().0, "failed", "arma sem modelo aprendido");
        // v188: segurar a arma NAO aprende mais (GET_WEAPON_OBJECT_FROM_PED derruba a arma da mao)
        j.na_mao = Some((0x5875_B5DC, 0xABC));
        tick(&mut s, &mut j, true);
        assert_eq!(s.armas.get(&0x5875_B5DC), None, "nao pode chamar a nativa que derruba a arma");
        // modelo ja aprendido antes (arquivo) continua funcionando
        s.armas.insert(0x5875_B5DC, 0xABC);
        s.pedir(Pedido::Criar { id: 3, modelo: Modelo::Arma(0x5875_B5DC), pos: [0.0; 3], giro: 0.0, chao: false });
        tick(&mut s, &mut j, true);
        assert_eq!(*j.criados.last().unwrap(), 0xABC);
    }

    #[test]
    fn testar_modelos() {
        let mut s = Objetos::default();
        let mut j = Falso::default();
        s.pedir(Pedido::Testar(vec!["existe".into(), "nao".into(), "a b".into()]));
        tick(&mut s, &mut j, false);
        assert_eq!(s.validos.get("existe"), Some(&true));
        assert_eq!(s.validos.get("nao"), Some(&false));
        assert_eq!(s.validos.get("a b"), Some(&false));
    }
}

/// Entradas dos scripts de cliente (no Linux/testes: nada acontece).
pub mod api {
    use super::*;
    #[cfg(windows)]
    pub fn criar(m: Modelo, pos: [f32; 3], giro: f32, chao: bool) -> Option<u32> {
        vivo::criar(m, pos, giro, chao)
    }
    #[cfg(not(windows))]
    pub fn criar(_m: Modelo, _pos: [f32; 3], _giro: f32, _chao: bool) -> Option<u32> {
        None
    }
    #[cfg(windows)]
    pub fn apagar(id: u32) {
        vivo::apagar(id)
    }
    #[cfg(not(windows))]
    pub fn apagar(_id: u32) {}
    #[cfg(windows)]
    pub fn estado(id: u32) -> Option<(&'static str, Option<String>)> {
        vivo::estado(id)
    }
    #[cfg(not(windows))]
    pub fn estado(_id: u32) -> Option<(&'static str, Option<String>)> {
        None
    }
    #[cfg(windows)]
    pub fn testar(n: Vec<String>) -> bool {
        vivo::testar(n)
    }
    #[cfg(not(windows))]
    pub fn testar(_n: Vec<String>) -> bool {
        false
    }
    #[cfg(windows)]
    pub fn valido(n: &str) -> Option<bool> {
        vivo::valido(n)
    }
    #[cfg(not(windows))]
    pub fn valido(_n: &str) -> Option<bool> {
        None
    }
    #[cfg(windows)]
    pub fn arma_conhecida(h: u32) -> bool {
        vivo::arma_conhecida(h)
    }
    #[cfg(not(windows))]
    pub fn arma_conhecida(_h: u32) -> bool {
        false
    }
}
