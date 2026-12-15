//! v49d: despejos (dumps) da memória do jogo rodando, só leitura — `N dumpscripts`, `N dumpui`, `N dumparquivos`.
//!
//! O TOC dos RPF é criptografado no disco (docs/dados-do-jogo.md). Em vez de seguir structs que não medimos,
//! procuramos na memória do processo (regiões privadas/mapeadas, não a imagem do exe) **tabelas de nomes**:
//! sequências de textos terminados em zero, um atrás do outro. Uma tabela só vale para scripts se tiver pelo
//! menos 3 nomes da lista conhecida (`cru::NOMES_DE_SCRIPT`); para arquivos, se tiver 20+ nomes e um nome-âncora
//! de UI/dados. Nada é escrito no jogo. Aqui é só a lógica pura (testada); quem lê a memória é `win.rs`.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    Scripts,
    Ui,
    Arquivos,
}

/// Maior nome aceito numa tabela.
const MAX_NOME: usize = 160;
/// Zeros de enchimento aceitos entre dois nomes.
const MAX_ZEROS: usize = 16;
const MIN_SCRIPTS: usize = 10;
const MIN_CONHECIDOS: usize = 3;
const MIN_ARQUIVOS: usize = 20;
const MAX_TABELA: usize = 200_000;
const MAX_UI_BIN: usize = 24;
const UI_JANELA: usize = 64 * 1024;
const MAX_GFX: usize = 4000;

pub const ANCORAS_SCRIPT: &[&[u8]] = &[b"story000", b"worldevents", b"gamemodes", b"introprologue"];
pub const ANCORAS_UI: &[&[u8]] = &[
    b"uiConditionStore",
    b"uiconditionstore",
    b"uiFeedConditions",
    b"uifeedconditions",
    b"helpDataset_core",
    b"helpdataset_core",
    b"fwuiAreaBlipStyle",
    b"fwuiareablipstyle",
    b"main_colortable",
];

fn letra_ok(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"_./:-\\@#$()+, ".contains(&b)
}

/// Uma tabela de nomes: endereço do primeiro nome e os nomes.
#[derive(Clone, Debug, PartialEq)]
pub struct Tabela {
    pub addr: u64,
    pub nomes: Vec<String>,
}

/// Expande a partir de `pos` (dentro de um nome) até as bordas da tabela de nomes. `None` se `pos` não está num nome.
pub fn tabela_em(buf: &[u8], pos: usize) -> Option<(usize, Vec<String>)> {
    if pos >= buf.len() || !letra_ok(buf[pos]) {
        return None;
    }
    let mut ini = pos;
    while ini > 0 && letra_ok(buf[ini - 1]) {
        ini -= 1;
    }
    // Para trás: nome anterior separado por 1..MAX_ZEROS zeros.
    loop {
        let mut z = ini;
        while z > 0 && buf[z - 1] == 0 && ini - z < MAX_ZEROS {
            z -= 1;
        }
        if z == ini || z == 0 || !letra_ok(buf[z - 1]) {
            break;
        }
        let fim = z;
        let mut s = fim;
        while s > 0 && letra_ok(buf[s - 1]) && fim - s <= MAX_NOME {
            s -= 1;
        }
        let len = fim - s;
        if !(2..=MAX_NOME).contains(&len) {
            break;
        }
        ini = s;
    }
    // Para frente.
    let mut nomes = Vec::new();
    let mut p = ini;
    loop {
        let s = p;
        while p < buf.len() && letra_ok(buf[p]) && p - s <= MAX_NOME {
            p += 1;
        }
        let len = p - s;
        if p >= buf.len() || buf[p] != 0 || !(2..=MAX_NOME).contains(&len) {
            if nomes.is_empty() {
                return None;
            }
            break;
        }
        nomes.push(String::from_utf8_lossy(&buf[s..p]).into_owned());
        if nomes.len() >= MAX_TABELA {
            break;
        }
        let z = p;
        while p < buf.len() && buf[p] == 0 && p - z < MAX_ZEROS {
            p += 1;
        }
        if p >= buf.len() || !letra_ok(buf[p]) {
            break;
        }
    }
    Some((ini, nomes))
}

/// Nome sem pasta e sem extensão, minúsculo (o que vira hash).
pub fn raiz(nome: &str) -> String {
    let n = nome.rsplit(['/', '\\', ':']).next().unwrap_or(nome);
    let n = match n.rfind('.') {
        Some(i) if i > 0 => &n[..i],
        _ => n,
    };
    n.to_ascii_lowercase()
}

pub struct Achado {
    pub addr: u64,
    pub ancora: String,
    pub contexto: Vec<u8>,
}

pub struct Gfx {
    pub addr: u64,
    pub magia: [u8; 3],
    pub versao: u8,
    pub tamanho: u32,
}

/// Junta o que cada pedaço de memória mostra.
pub struct Despejo {
    pub tipo: Tipo,
    pub tabelas: BTreeMap<u64, Vec<String>>,
    pub achados: Vec<Achado>,
    pub bins: Vec<(u64, Vec<u8>)>,
    pub gfx: Vec<Gfx>,
    pub nomes_gfx: BTreeSet<String>,
    pub bytes_lidos: u64,
    pub regioes: u64,
}

impl Despejo {
    pub fn novo(tipo: Tipo) -> Self {
        Despejo {
            tipo,
            tabelas: BTreeMap::new(),
            achados: Vec::new(),
            bins: Vec::new(),
            gfx: Vec::new(),
            nomes_gfx: BTreeSet::new(),
            bytes_lidos: 0,
            regioes: 0,
        }
    }

    fn guardar_tabela(&mut self, addr: u64, buf: &[u8], pos: usize) {
        if let Some((ini, nomes)) = tabela_em(buf, pos) {
            let a = addr + ini as u64;
            let maior = self.tabelas.get(&a).map_or(0, |t| t.len());
            if nomes.len() > maior {
                self.tabelas.insert(a, nomes);
            }
        }
    }

    /// Um pedaço de memória lido em `addr`.
    pub fn pedaco(&mut self, addr: u64, buf: &[u8]) {
        self.bytes_lidos += buf.len() as u64;
        match self.tipo {
            Tipo::Scripts => {
                for a in ANCORAS_SCRIPT {
                    for pos in memchr::memmem::find_iter(buf, a) {
                        self.guardar_tabela(addr, buf, pos);
                    }
                }
            }
            Tipo::Arquivos | Tipo::Ui => {
                for a in ANCORAS_UI {
                    for pos in memchr::memmem::find_iter(buf, a) {
                        self.guardar_tabela(addr, buf, pos);
                        if self.tipo == Tipo::Ui && self.achados.len() < 4000 {
                            let i = pos.saturating_sub(256);
                            let f = (pos + 256).min(buf.len());
                            self.achados.push(Achado {
                                addr: addr + pos as u64,
                                ancora: String::from_utf8_lossy(a).into_owned(),
                                contexto: buf[i..f].to_vec(),
                            });
                            let ja = self.bins.iter().any(|(b, d)| {
                                let p = addr + pos as u64;
                                p >= *b && p < *b + d.len() as u64
                            });
                            if !ja && self.bins.len() < MAX_UI_BIN {
                                let i = pos.saturating_sub(UI_JANELA);
                                let f = (pos + UI_JANELA).min(buf.len());
                                self.bins.push((addr + i as u64, buf[i..f].to_vec()));
                            }
                        }
                    }
                }
                if self.tipo == Tipo::Ui {
                    self.scaleform(addr, buf);
                }
            }
        }
    }

    fn scaleform(&mut self, addr: u64, buf: &[u8]) {
        for m in [b"GFX", b"CFX"] {
            for pos in memchr::memmem::find_iter(buf, m) {
                if self.gfx.len() >= MAX_GFX || pos + 8 > buf.len() {
                    break;
                }
                let versao = buf[pos + 3];
                let tamanho = u32::from_le_bytes(buf[pos + 4..pos + 8].try_into().unwrap());
                if (8..=0x30).contains(&versao) && (64..=64 * 1024 * 1024).contains(&tamanho) {
                    self.gfx.push(Gfx { addr: addr + pos as u64, magia: *m, versao, tamanho });
                }
            }
        }
        for ext in [&b".gfx\0"[..], b".swf\0"] {
            for pos in memchr::memmem::find_iter(buf, ext) {
                let mut s = pos;
                while s > 0 && letra_ok(buf[s - 1]) && pos - s < MAX_NOME {
                    s -= 1;
                }
                if pos > s && self.nomes_gfx.len() < 20_000 {
                    self.nomes_gfx.insert(String::from_utf8_lossy(&buf[s..pos + 4]).into_owned());
                }
            }
        }
    }

    /// Tabelas que passam na validação deste tipo.
    pub fn validas(&self) -> Vec<Tabela> {
        let conhecidos: BTreeSet<&str> = crate::cru::NOMES_DE_SCRIPT.iter().copied().collect();
        self.tabelas
            .iter()
            .filter(|(_, n)| match self.tipo {
                Tipo::Scripts => {
                    n.len() >= MIN_SCRIPTS
                        && n.iter().filter(|x| conhecidos.contains(raiz(x).as_str())).count() >= MIN_CONHECIDOS
                }
                Tipo::Arquivos => n.len() >= MIN_ARQUIVOS,
                Tipo::Ui => true,
            })
            .map(|(a, n)| Tabela { addr: *a, nomes: n.clone() })
            .collect()
    }

    fn cabecalho(&self, titulo: &str) -> String {
        format!(
            "# multiSIX {titulo} — memoria do jogo (so leitura)\n# regioes {} | lidos {} MB | tabelas vistas {}\n",
            self.regioes,
            self.bytes_lidos / (1024 * 1024),
            self.tabelas.len()
        )
    }

    /// `mods\multisix-scripts.txt`. Erro (texto) se nada validou.
    pub fn texto_scripts(&self) -> Result<String, String> {
        let v = self.validas();
        if v.is_empty() {
            return Err(format!(
                "nenhuma tabela de nomes com {MIN_CONHECIDOS}+ scripts conhecidos ({} tabelas vistas, {} MB lidos)",
                self.tabelas.len(),
                self.bytes_lidos / (1024 * 1024)
            ));
        }
        let mut t = self.cabecalho("dumpscripts");
        let mut todos: BTreeMap<u32, String> = BTreeMap::new();
        for tab in &v {
            t.push_str(&format!("# tabela {:#x}: {} nomes\n", tab.addr, tab.nomes.len()));
            for n in &tab.nomes {
                todos.entry(crate::cru::joaat(&raiz(n))).or_insert_with(|| n.clone());
            }
        }
        t.push_str(&format!("# nomes unicos {}\n# joaat(raiz)  raiz  nome_na_memoria\n", todos.len()));
        for (h, n) in &todos {
            t.push_str(&format!("{h:#010x} {} {n}\n", raiz(n)));
        }
        Ok(t)
    }

    /// `mods\multisix-data-files.txt`.
    pub fn texto_arquivos(&self) -> Result<String, String> {
        let v = self.validas();
        if v.is_empty() {
            return Err(format!(
                "nenhuma tabela com {MIN_ARQUIVOS}+ nomes perto de uiConditionStore/helpDataset/etc ({} tabelas vistas, {} MB lidos)",
                self.tabelas.len(),
                self.bytes_lidos / (1024 * 1024)
            ));
        }
        let mut t = self.cabecalho("dumparquivos");
        for tab in &v {
            t.push_str(&format!("\n# tabela {:#x}: {} nomes\n", tab.addr, tab.nomes.len()));
            for n in &tab.nomes {
                t.push_str(n);
                t.push('\n');
            }
        }
        Ok(t)
    }

    /// `mods\multisix-ui.txt` (+ os .bin em `bins`).
    pub fn texto_ui(&self) -> Result<String, String> {
        if self.achados.is_empty() && self.gfx.is_empty() && self.nomes_gfx.is_empty() {
            return Err(format!("nada de UI achado ({} MB lidos)", self.bytes_lidos / (1024 * 1024)));
        }
        let mut t = self.cabecalho("dumpui");
        t.push_str(&format!("\n## {} ocorrencias das ancoras (contexto +-256 bytes)\n", self.achados.len()));
        for a in &self.achados {
            let txt: String =
                a.contexto.iter().map(|&b| if (0x20..0x7f).contains(&b) { b as char } else { '.' }).collect();
            t.push_str(&format!("{:#x} {} | {txt}\n", a.addr, a.ancora));
        }
        t.push_str(&format!("\n## {} arquivos .bin (+-64 KB em volta)\n", self.bins.len()));
        for (i, (a, d)) in self.bins.iter().enumerate() {
            t.push_str(&format!("multisix-ui-{i}.bin = {a:#x} {} bytes\n", d.len()));
        }
        t.push_str("\n## tabelas de nomes em volta das ancoras\n");
        for (a, n) in &self.tabelas {
            t.push_str(&format!("# {a:#x}: {} nomes: {}\n", n.len(), n.iter().take(40).cloned().collect::<Vec<_>>().join(" | ")));
        }
        t.push_str(&format!("\n## Scaleform: {} cabecalhos GFX/CFX na memoria\n", self.gfx.len()));
        for g in &self.gfx {
            t.push_str(&format!("{:#x} {} v{} {} bytes\n", g.addr, String::from_utf8_lossy(&g.magia), g.versao, g.tamanho));
        }
        t.push_str(&format!("\n## {} nomes .gfx/.swf na memoria\n", self.nomes_gfx.len()));
        for n in &self.nomes_gfx {
            t.push_str(n);
            t.push('\n');
        }
        Ok(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabela(nomes: &[&str]) -> Vec<u8> {
        let mut v = vec![0xAAu8, 0x91, 0x07];
        for n in nomes {
            v.extend_from_slice(n.as_bytes());
            v.push(0);
        }
        v.extend_from_slice(&[0xFF, 0x13]);
        v
    }

    #[test]
    fn expande_tabela() {
        let buf = tabela(&["abc.ysc", "story000.ysc", "worldevents.ysc"]);
        let pos = memchr::memmem::find(&buf, b"story000").unwrap();
        let (ini, n) = tabela_em(&buf, pos).unwrap();
        assert_eq!(ini, 3);
        assert_eq!(n, vec!["abc.ysc", "story000.ysc", "worldevents.ysc"]);
    }

    #[test]
    fn raiz_tira_pasta_e_extensao() {
        assert_eq!(raiz("platform:/data/ui/loose/uiConditionStore"), "uiconditionstore");
        assert_eq!(raiz("Story000.YSC"), "story000");
    }

    #[test]
    fn scripts_valida_e_recusa() {
        let mut nomes: Vec<String> = (0..20).map(|i| format!("x{i}")).collect();
        nomes.extend(["story000", "gamemodes", "worldevents"].map(String::from));
        let refs: Vec<&str> = nomes.iter().map(|s| s.as_str()).collect();
        let mut d = Despejo::novo(Tipo::Scripts);
        d.pedaco(0x1000, &tabela(&refs));
        let t = d.texto_scripts().unwrap();
        assert!(t.contains("0x5b5eeffe story000 story000"), "{t}");
        let mut d = Despejo::novo(Tipo::Scripts);
        d.pedaco(0x1000, &tabela(&["story000", "abc"]));
        assert!(d.texto_scripts().is_err());
    }

    #[test]
    fn ui_acha_ancora_e_gfx() {
        let mut buf = tabela(&["platform:/data/ui/loose/uiConditionStore", "menu.gfx"]);
        buf.extend_from_slice(b"GFX\x0a\x00\x10\x00\x00rest");
        let mut d = Despejo::novo(Tipo::Ui);
        d.pedaco(0x2000, &buf);
        let t = d.texto_ui().unwrap();
        assert!(t.contains("uiConditionStore"));
        assert_eq!(d.gfx.len(), 1);
        assert!(d.nomes_gfx.contains("menu.gfx"));
        assert_eq!(d.bins.len(), 1);
    }
}

/// v53d: registro de scripts do jogo, medido no exe (0x029DE990, a função real atrás do ponteiro 0x06C32278):
/// `idx = hash % [RVA 0x09DD7C60]`; `e = [[RVA 0x09DD7C58] + idx*4]` (u32, -1 = vazio);
/// entrada = `[RVA 0x09DD7C48] + e*12` = { u32 hash, u32 valor, u32 próxima (-1 = fim) }.
/// `valor & 0x3FFFFF` = índice no streaming (0x3FFFFF ou -1 = não carregável). O jogo só guarda HASH aqui, sem nome.
pub mod registro {
    use crate::mem::Mem;

    pub const RVA_BALDES: u64 = 0x09DD_7C58;
    pub const RVA_QTD: u64 = 0x09DD_7C60;
    pub const RVA_ENTRADAS: u64 = 0x09DD_7C48;
    const MAX_BALDES: u32 = 1 << 20;
    const MAX_ENTRADAS: usize = 200_000;

    #[derive(Debug, PartialEq)]
    pub struct Script {
        pub hash: u32,
        pub valor: u32,
        pub entrada: u32,
    }

    pub fn ler(mem: &dyn Mem, base: u64) -> Result<Vec<Script>, String> {
        let qtd = mem.u32(base + RVA_QTD).ok_or("contagem de baldes ilegivel")?;
        if qtd == 0 || qtd > MAX_BALDES {
            return Err(format!("contagem de baldes estranha: {qtd}"));
        }
        let baldes = mem.u64(base + RVA_BALDES).ok_or("ponteiro dos baldes ilegivel")?;
        let entradas = mem.u64(base + RVA_ENTRADAS).ok_or("ponteiro das entradas ilegivel")?;
        let b = mem.bytes(baldes, qtd as usize * 4).ok_or_else(|| format!("baldes {baldes:#x} ilegiveis"))?;
        let mut vistos = std::collections::BTreeSet::new();
        let mut v = Vec::new();
        for i in 0..qtd as usize {
            let mut e = u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
            while e != u32::MAX {
                if !vistos.insert(e) || v.len() >= MAX_ENTRADAS {
                    return Err(format!("corrente com laco ou grande demais (entrada {e})"));
                }
                let x = mem.bytes(entradas + e as u64 * 12, 12).ok_or_else(|| format!("entrada {e} ilegivel"))?;
                let hash = u32::from_le_bytes(x[0..4].try_into().unwrap());
                if hash % qtd != i as u32 {
                    return Err(format!("entrada {e} hash {hash:#x} no balde errado {i}"));
                }
                v.push(Script { hash, valor: u32::from_le_bytes(x[4..8].try_into().unwrap()), entrada: e });
                e = u32::from_le_bytes(x[8..12].try_into().unwrap());
            }
        }
        if v.is_empty() {
            return Err("registro vazio".into());
        }
        Ok(v)
    }

    pub fn texto(v: &[Script]) -> String {
        let mut t = format!(
            "# multiSIX dumpscripts — registro de scripts do jogo (RVA 0x09DD7C48/58/60), so leitura\n# {} scripts. So hash: o jogo nao guarda o nome.\n# hash  carregavel  indice  nome(se conhecido)\n",
            v.len()
        );
        let mut s: Vec<&Script> = v.iter().collect();
        s.sort_by_key(|x| x.hash);
        let mut conhecidos = 0;
        for x in s {
            let idx = x.valor & 0x3F_FFFF;
            let ok = x.valor != u32::MAX && idx != 0x3F_FFFF;
            let nome = crate::cru::NOMES_DE_SCRIPT.iter().find(|n| crate::cru::joaat(n) == x.hash);
            conhecidos += nome.is_some() as usize;
            t.push_str(&format!("{:#010x} {} {:#x} {}\n", x.hash, if ok { "sim" } else { "nao" }, idx, nome.unwrap_or(&"?")));
        }
        t.push_str(&format!("# nomes conhecidos {conhecidos}\n"));
        t
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::mem::FakeMem;

        #[test]
        fn le_registro() {
            let base = 0x1_4000_0000u64;
            let mut m = FakeMem::default();
            m.put(base + RVA_QTD, 2u32.to_le_bytes().to_vec());
            m.put_u64(base + RVA_BALDES, 0x5000);
            m.put_u64(base + RVA_ENTRADAS, 0x6000);
            m.put(0x5000, [0u32, u32::MAX].iter().flat_map(|x| x.to_le_bytes()).collect());
            let h = crate::cru::joaat("story000");
            assert_eq!(h % 2, 0);
            let e: Vec<u32> = vec![h, 5, 1, 4, 0x3F_FFFF, u32::MAX];
            m.put(0x6000, e.iter().flat_map(|x| x.to_le_bytes()).collect());
            let v = ler(&m, base).unwrap();
            assert_eq!(v.len(), 2);
            let t = texto(&v);
            assert!(t.contains("0x5b5eeffe sim 0x5 story000"), "{t}");
            // laço
            m.put_front(0x6000 + 12, [4u32, 0, 1].iter().flat_map(|x| x.to_le_bytes()).collect());
            assert!(ler(&m, base).is_err());
        }
    }
}
