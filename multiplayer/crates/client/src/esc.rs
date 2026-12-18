//! `menu_esc_so_mapa_config`: menu do ESC só com "Mapa" e "Configurações". DESLIGADO por padrão.
//!
//! ## O que é "item do ESC" e o que é "aba" (não confundir)
//! - **Itens do ESC desta versão (Xbox/Scarlett)** = as 6 LINHAS da lista de pausa (Mapa, Jogo, Loja, Ajuda, Estúdio de
//!   fotos, Configurações). É o que este módulo mexe.
//! - **Abas** (Jason/Lucia, Mapa, Registro, Progresso...) = outra tela, o "app" do mapa (hash 0x8646B488, segundo o
//!   VISE), com layout próprio. NÃO é tratado aqui: precisa do mesmo tipo de medida em outro layout (ver docs/menu-esc.md).
//!
//! ## Estado honesto
//! MEDIDO NO ARQUIVO (exe e95020b2...8993, capstone; bytes conferidos antes de qualquer escrita):
//! - Leitor genérico de "arrays" do layout: 0x04062610(parser rcx, elemento rdx, destino r8). Prólogo de 19 bytes sem
//!   instrução relativa (copiável para trampolim). Só usa rcx/rdx/r8 (nenhum argumento na pilha).
//! - Nó-fonte do layout: primeiro filho em +0x48, próximo irmão em +0x30 (0x0406275A e 0x04062868); flag +0x1A bit 0x20 =
//!   array de valores crus (não é lista de filhos; 0x040626DA).
//! - Atributos do nó (0x00044FDF0 -> 0x05283330): ponteiro do vetor em [nó+8], contagem u16 em [nó+0x10], entradas de 0x18
//!   bytes (nome C-string em +0, valor em +8, tipo em +0x10: 0 texto, 1 dword).
//! - Widgets: contagem u32 de filhos em +0x16C e vetor de ponteiros (8 bytes) em +0x170 (0x0148FC1E..0x0148FC4C e ~30 métodos).
//! DOCUMENTADO PELO VISE (docs/ui/pause-settings.md; bytes de entrada conferidos aqui, comportamento NÃO visto por nós):
//! - A lista de pausa é um nó com EXATAMENTE 7 filhos: 6 linhas + o painel oculto `rage__fwuiStackPanel` (atributo `type`);
//!   a 6ª linha é "Configurações" (rótulo 0x2226FB22 no widget de texto, +0x198); o menu abre o app 0x8646B488 para o Mapa.
//! ASSUMIDO (por isso o modo `medir` existe):
//! - Que a linha do Mapa e a de Configurações têm, em algum atributo da sub-árvore, o dword 0x8646B488 (= joaat("map"),
//!   conferido por conta) / 0x2226FB22 (rótulo, VISE) / joaat("settings") 0xA4FEB6F7 (palpite), ou um texto cujo joaat
//!   seja isso. Se não achar exatamente a linha 5 (Configurações) e UMA linha 0..4 (Mapa), NADA é mexido e o motivo vai
//!   para o log.
//! - Que tirar as linhas 1..4 do encadeamento-fonte ANTES do parser (o mesmo lugar onde o VISE INSERE linhas) gera um menu
//!   consistente (foco, navegação, tamanho). Nunca rodou no jogo.
//! - Que o parser da lista de pausa roda de novo a cada abertura do ESC (o VISE sugere); se rodou só no boot, antes do
//!   cliente carregar, o gancho nunca vê a lista (o log diz `lista de pausa NAO apareceu`).
//! DESCONHECIDO: efeito visual/foco no jogo; qualquer condição de visibilidade (uiConditionStore) por linha.
//!
//! ## Como age
//! 1. `iniciar`: confere o código do jogo; instala UM gancho (jmp absoluto de 14 bytes) no prólogo de 0x04062610, com
//!    trampolim; só roda com `menu_esc_medir = 1` ou `menu_esc_so_mapa_config = 1`.
//! 2. No gancho: filtro barato (1 leitura) e, se o nó tem a FORMA da lista de pausa (7 filhos, 6 com filhos, o 7º é
//!    `rage__fwuiStackPanel`), despeja a árvore-fonte (arquivo `sixm-out-esc-fonte-N.txt`) e, com `acao`, escolhe as
//!    linhas a manter e reescreve só ponteiros de irmão (+0x30) para pular as outras (no caso normal: UMA escrita de 8 bytes).
//! 3. `desligar` (reload): devolve os ponteiros (só se ainda valem o que escrevemos) e tira o gancho.
//!
//! Ini: `menu_esc_medir = 1` (só despeja e loga), `menu_esc_so_mapa_config = 1` (age), `menu_esc_manter = 0x8646B488, ...`
//! (hashes/nomes EXTRAS que marcam a linha a manter), `menu_esc_manter_linhas = 0, 5` (índices 0..5 a manter; manda mais que
//! a busca por hash).
//!
//! Console: `N esc` (com o ESC ABERTO e o usuário parado) despeja as linhas-widget vivas (rótulos, vtables, listas);
//! `N esc estado` mostra os contadores do gancho; `N esc volta` devolve os ponteiros agora.

use crate::mem::Mem;
use std::sync::Mutex;

// ---------------------------------------------------------------------------------------------------------------
// Constantes medidas
// ---------------------------------------------------------------------------------------------------------------

pub const PARSER: u32 = 0x0406_2610;
/// Prólogo copiado para o trampolim (9 instruções, 19 bytes, nenhuma relativa).
pub const PROLOGO: usize = 19;
/// Bytes do `jmp [rip+0]; dq destino`.
pub const PATCH: usize = 14;

pub const OFF_FILHO: u64 = 0x48;
pub const OFF_IRMAO: u64 = 0x30;
/// Último filho. MEDIDO (v127c, `sixm-out-abas-barra-1.txt`): na barra de abas +0x40 = a 4a aba e +0x48 = a 1a.
pub const OFF_ULTIMO: u64 = 0x40;
/// u32 com a quantidade de filhos do nó-lista. MEDIDO no exe: o parser 0x04062610 chama 0x011CC480 (`mov eax,[rdx+0x60]`) para saber quantos
/// elementos alocar/preencher e termina o laço por essa conta (0x040628E6 `cmp r15,r14`), não só pelo encadeamento +0x30; o que sobra
/// da conta vira elementos padrão (laço 0x04062939). Cortar o encadeamento sem baixar este número é a causa provável dos 2 crashes.
pub const OFF_CONTAGEM: u64 = 0x60;
pub const CONTAGEM_ORIGINAL: u32 = 7;
pub const OFF_FLAGS: u64 = 0x1A;
pub const FLAG_CRU: u8 = 0x20;
pub const OFF_ATTR_VET: u64 = 0x08;
pub const OFF_ATTR_N: u64 = 0x10;
pub const ATTR_PASSO: u64 = 0x18;

pub const OFF_W_N: u64 = 0x16C;
pub const OFF_W_VET: u64 = 0x170;
pub const OFF_W_ROTULO: u64 = 0x198;

/// Vtables de widget (RVA), do VISE (`pause_*_vtable_rva`); a 1ª confere com o exe (`DADOS`).
pub const VT_LINHA: u32 = 0x0631_0470;
pub const VT_CONTAINERS: [u32; 6] = [0x0631_0470, 0x061A_1AC0, 0x0631_AD00, 0x0631_00A0, 0x061A_0F90, 0x061A_7660];
pub const VT_TEXTOS: [u32; 2] = [0x061A_2C90, 0x061A_38E0];

/// Rótulo do botão Configurações (VISE `pause_settings_label`) e app do Mapa (VISE docs). ASSUMIDOS como atributo da fonte.
pub const HASH_CONFIG: u32 = 0x2226_FB22;
/// joaat("map") == 0x8646B488: MEDIDO por conta (a "app" do Mapa é o nome `map`).
pub const HASH_APP_MAPA: u32 = 0x8646_B488;
/// joaat("settings"): PALPITE de que a linha Configurações também traga o app `settings` (não medido).
pub const HASH_APP_CONFIG: u32 = 0xA4FE_B6F7;
pub const TIPO_PILHA: &str = "rage__fwuiStackPanel";
/// MEDIDO em 16/12 (sixm-out-esc-fonte-2/3.txt, ESC aberto): as 6 linhas reais do ESC são `rage__fwuiPanel` e cada uma tem um
/// `uiScreenSelectableBehavior` na sub-árvore. Outro layout de 7 filhos (UIRectangle, UIImage, fwuiGrid... visto em fonte-1) NÃO é o menu.
pub const TIPO_LINHA: &str = "rage__fwuiPanel";
pub const TIPO_SELECIONAVEL: &str = "uiScreenSelectableBehavior";

/// Código do jogo conferido antes de instalar o gancho: (rva, bytes em hex).
pub const CODIGO: [(u32, &str); 7] = [
    (PARSER, "5541574156415541545657534881eca8000000"),
    // `mov rdi,[rdi+0x48]` (1º filho) e `mov rdi,[rdi+0x30]` (próximo irmão) do laço do parser.
    (0x0406_275A, "488b7f48"),
    (0x0406_2868, "488b7f30"),
    // `test byte [rdi+0x1a],0x20; je; cmp qword [rdi+0x48],0`
    (0x0406_26DA, "f6471a20740b48837f4800"),
    // `add rcx,8; jmp` -> busca de atributo
    (0x0044_FDF0, "4883c108e9"),
    // busca de atributo: u16 contagem em [rcx+8], vetor em [rcx], flags em [rcx+0x12]
    (0x0528_3349, "440fb77108"),
    // laço de filhos de widget: contagem u32 +0x16C, vetor +0x170, passo 8
    (0x0148_FC1E, "83be6c01000000742a488bbe70010000"),
];

/// (rva do dado, rva que o 1º qword deve apontar): vtables conferidas no exe.
pub const DADOS: [(u32, u32); 4] = [(0x0631_0470, 0x022C_C910), (0x0631_7300, 0x02A8_5380), (0x0631_7340, 0x02A8_53D0), (0x0631_8160, 0x02A5_06A0)];

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

pub fn prologo() -> Vec<u8> {
    hex(CODIGO[0].1)
}

/// Confere código e vtables na imagem viva. `Err` diz o primeiro trecho diferente.
pub fn conferir(mem: &dyn Mem, base: u64) -> Result<(), String> {
    conferir_ate(mem, base, true)
}

/// Igual a `conferir`, mas sem o prólogo do parser: depois que o NOSSO gancho está instalado esse trecho
/// já foi reescrito por nós (visto no jogo em 16/12: `N esc` dava "codigo em 0x04062610 nao bate").
pub fn conferir_sem_parser(mem: &dyn Mem, base: u64) -> Result<(), String> {
    conferir_ate(mem, base, false)
}

fn conferir_ate(mem: &dyn Mem, base: u64, com_parser: bool) -> Result<(), String> {
    for (rva, h) in CODIGO {
        if !com_parser && rva == PARSER {
            continue;
        }
        let want = hex(h);
        match mem.bytes(base + rva as u64, want.len()) {
            Some(got) if got == want => {}
            _ => return Err(format!("codigo em {rva:#010x} nao bate")),
        }
    }
    for (rva, alvo) in DADOS {
        if mem.u64(base + rva as u64) != Some(base + alvo as u64) {
            return Err(format!("vtable em {rva:#010x} nao aponta para {alvo:#010x}"));
        }
    }
    Ok(())
}

/// v96c: arquivo de guarda contra crash do corte (pasta do cliente). Existe ao abrir = o jogo caiu até 15 s depois do
/// último corte: a ação fica desligada nesta abertura (só mede) e o arquivo é apagado (a próxima tenta de novo).
pub const GUARDA_ARQUIVO: &str = "sixm-esc-guarda.txt";
/// v135: 15 -> 4 s. MEDIDO no v134c: fechar o jogo logo depois de abrir o ESC deixava a guarda e a abertura seguinte mostrava
/// o ESC inteiro ("GUARDA: o jogo caiu" sem queda). As quedas medidas dos cortes vieram em menos de 1 s.
pub const GUARDA_SEGUNDOS: u64 = 4;
/// v130: guarda das abas e dos ícones do mapa. MEDIDO: o crash do v127c veio 0,3 s depois do corte; com 15 s, fechar o jogo logo depois
/// de olhar o mapa deixava a guarda e a abertura seguinte desligava o corte à toa (v129c: "GUARDA ICONES" sem queda).
pub const GUARDA_MAPA_SEGUNDOS: u64 = 4;

/// Decide a ação desta abertura pela guarda. Devolve a config efetiva e a linha de log (se desligou).
pub fn aplicar_guarda(mut cfg: Config, guarda_existia: bool) -> (Config, Option<String>) {
    if cfg.acao && guarda_existia {
        cfg.acao = false;
        cfg.medir = true;
        return (cfg, Some("esc: GUARDA: o jogo caiu logo depois do corte do ESC na ultima vez; nesta abertura o ESC fica normal (so mede). A proxima abertura tenta de novo.".into()));
    }
    (cfg, None)
}

// ---------------------------------------------------------------------------------------------------------------
// Ini
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Só despeja a árvore-fonte da lista de pausa e loga (não escreve nada no jogo).
    pub medir: bool,
    /// Age: pula no encadeamento-fonte as linhas que não são Mapa/Configurações.
    pub acao: bool,
    /// Hashes extras que marcam a linha a manter (além de HASH_CONFIG e HASH_APP_MAPA).
    pub manter: Vec<u32>,
    /// Índices (0..=5) das linhas a manter; vazio = achar por hash.
    pub linhas: Vec<u8>,
    /// v105c `menu_esc_mapa_so_map = 1`: barra de abas do mapa (MAP/BRIEF/PROGRESS) com só a 1ª (MAP).
    pub so_map: bool,
    /// v124 `menu_esc_mapa_textos = 0` desliga a procura (só leitura) dos textos "year(s) ago" e do uiConditionStore com o mapa aberto.
    pub sem_textos: bool,
    /// v126 `menu_esc_mapa_so_map_v2 = 1`: corta as abas do mapa NA FONTE (antes do parser), como o corte do ESC. DESLIGADO por padrão.
    pub abas_v2: bool,
    /// v126 `menu_esc_abas_fonte = 0xHASH/N/T`: dword em nó+0x20 do nó-fonte da barra de abas e quantas abas ele tem (vem do log
    /// `esc: abas FONTE candidata ...`). Sem isto o v2 não corta nada.
    pub abas_fonte: Option<(u32, usize, usize)>,
    /// v126 `menu_esc_abas_manter = 1`: índice (0..N-1, ordem da fonte) da aba a manter (MAP é a 2ª na tela hoje).
    pub abas_manter: usize,
    /// v126 `menu_esc_abas_teclas = 0` deixa Tab/Q passarem com o menu de pausa aberto (padrão: bloqueadas).
    pub abas_teclas_livres: bool,
    /// v129: tira os ícones Tab e Q da barra do mapa (na fonte). Padrão ligado; `menu_esc_abas_icones = 0` deixa.
    pub sem_icones: bool,
}

fn valor_hash(s: &str) -> Option<u32> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(h) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return u32::from_str_radix(h, 16).ok();
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        return s.parse().ok();
    }
    Some(crate::cru::joaat(s))
}

impl Config {
    pub fn set(&mut self, k: &str, v: &str) {
        match k {
            "menu_esc_medir" => self.medir = v == "1",
            // TRAVA (16/12): com a lista REAL do ESC, tirar linhas do encadeamento derrubou o jogo 2 vezes (~50 ms depois da escrita).
            // Só age com `menu_esc_so_mapa_config = 2` (aceito o risco de crash); `1` fica como "desligado" para ninguém cair por engano.
            "menu_esc_so_mapa_config" => self.acao = v == "2",
            "menu_esc_manter" => self.manter = v.split(',').filter_map(valor_hash).collect(),
            "menu_esc_mapa_so_map" => self.so_map = v == "1",
            "menu_esc_mapa_textos" => self.sem_textos = v.trim() == "0",
            "menu_esc_mapa_so_map_v2" => self.abas_v2 = v.trim() != "0",
            "menu_esc_abas_fonte" => self.abas_fonte = fonte_abas(v),
            "menu_esc_abas_manter" => {
                if let Ok(n) = v.trim().parse::<usize>() {
                    self.abas_manter = n.min(7);
                }
            }
            "menu_esc_abas_teclas" => self.abas_teclas_livres = v.trim() == "0",
            "menu_esc_abas_icones" => self.sem_icones = v.trim() != "0",
            "menu_esc_manter_linhas" => {
                self.linhas = v.split(',').filter_map(|x| x.trim().parse::<u8>().ok()).filter(|n| *n < 6).collect();
            }
            _ => {}
        }
    }

    pub fn ligado(&self) -> bool {
        self.medir || self.acao || self.so_map || self.abas_v2
    }
}

impl Default for Config {
    fn default() -> Config {
        Config::PADRAO
    }
}

impl Config {
    /// Padrão: tudo desligado; se o corte v2 for ligado, mantém a aba 1 (MAP é a 2ª na tela hoje).
    pub const PADRAO: Config = Config {
        medir: false,
        acao: false,
        manter: Vec::new(),
        linhas: Vec::new(),
        so_map: false,
        sem_textos: false,
        abas_v2: true,
        abas_fonte: None,
        abas_manter: 1,
        abas_teclas_livres: false,
        sem_icones: true,
    };
}

static CONFIG: Mutex<Config> = Mutex::new(Config::PADRAO);

/// v128: guarda do corte das abas. v127c (contagem 4 -> 1) derrubou o jogo ao abrir o mapa; o v128 esconde as abas em vez de tirar,
/// então usa outro arquivo (a guarda velha `sixm-abas-guarda.txt` é do corte antigo e é apagada ao abrir).
pub const ABAS_GUARDA: &str = "sixm-abas3-guarda.txt";
pub const ABAS_GUARDA_VELHA: &str = "sixm-abas-guarda.txt";
/// v129: guarda do corte dos ícones Tab/Q (separada: se cair, só os ícones voltam; as abas continuam escondidas).
pub const ICONES_GUARDA: &str = "sixm-icones-guarda.txt";

/// v105c: decide se encolhe a barra de abas (só leitura aqui). Confere tudo de novo antes: vt do dono, contagem 3, vetor.
/// Devolve o endereço do u32 a escrever (contagem em +0x16C) ou o motivo da recusa.
pub fn plano_abas(mem: &dyn Mem, base: u64, dono: u64, vetor: u64) -> Result<u64, String> {
    let vt = mem.u64(dono).ok_or("dono ilegivel")?;
    if vt != base + VT_ABA_A as u64 {
        return Err(format!("vtable do dono mudou ({:#x})", vt.wrapping_sub(base)));
    }
    if mem.u64(dono + OFF_W_VET) != Some(vetor) {
        return Err("vetor de filhos do dono mudou".into());
    }
    match mem.u32(dono + OFF_W_N) {
        Some(3) => Ok(dono + OFF_W_N),
        Some(1) => Err("ja tem 1 aba".into()),
        x => Err(format!("contagem {x:?}, esperava 3")),
    }
}

/// `0xHASH/N[/T]` -> (hash, N, T). N em 2..=8; T (nós por aba) opcional, 0 = não confere.
pub fn fonte_abas(v: &str) -> Option<(u32, usize, usize)> {
    let mut it = v.trim().split('/');
    let h = it.next()?.trim();
    let h = u32::from_str_radix(h.strip_prefix("0x").or_else(|| h.strip_prefix("0X")).unwrap_or(h), 16).ok()?;
    let n: usize = it.next()?.trim().parse().ok()?;
    let t: usize = match it.next() {
        Some(x) => x.trim().parse().ok()?,
        None => 0,
    };
    (2..=8).contains(&n).then_some((h, n, t))
}

/// O candidato casa com `menu_esc_abas_fonte`?
pub fn casa_fonte(c: &CandAbas, f: Option<(u32, usize, usize)>) -> bool {
    matches!(f, Some((h, n, t)) if h == c.hash && n == c.filhos.len() && (t == 0 || t == c.tamanho))
}

/// v126: dword em nó+0x20 do nó-fonte. Medido nos despejos (`sixm-out-mapa-*.txt`, v99c): repete em nós do mesmo tipo
/// (ex.: 0x063fa3f2 em todo nó com atributo `type`), então serve de assinatura do elemento. O significado exato não é conhecido.
pub const OFF_HASH_ELEM: u64 = 0x20;

/// v128: tipo de cada aba da barra do mapa na fonte. MEDIDO no v126c (`sixm-out-mapa-fonte-lista.txt`, +8416 ms depois do ESC, quando o
/// mapa abriu): nó 0x136c6f980 com +0x60 = 4 e 4 filhos, cada um com `type="rage__fwuiTabItemControl"` (e um `rage__fwuiGrid` dentro);
/// o pai (+8415 ms, 5 filhos) é a grade com o StackPanel das abas, os 2 `UIIcon` (Tab e Q) e um painel. Em toda a lista só esse nó tem
/// filhos desse tipo.
pub const TIPO_ABA: &str = "rage__fwuiTabItemControl";
/// v128: marca do app do mapa na fonte. MEDIDO: v125c (lista 37, 2,74 s depois do ESC) e v126c (+2471 ms) a máquina de estados lida quando
/// o mapa abre tem `type="StateUIObjectStreamedSceneHost"` e os links `key="back"` e `key="to_uiapp_progress"`. Só corta a barra de abas
/// depois de ver isso no mesmo menu (outras telas com abas, ex. Configurações, não são cortadas).
pub const CHAVE_APP_MAPA: &str = "to_uiapp_progress";

/// A sub-árvore (até 4 níveis, 80 nós) tem o atributo `key = <chave>`?
pub fn tem_chave(mem: &dyn Mem, no: u64, chave: &str) -> bool {
    subarvore(mem, no, 4, 80).into_iter().any(|(_, _, at)| at.iter().any(|a| a.nome == "key" && a.valor == Valor::Texto(chave.to_string())))
}

fn tipo_do_no(mem: &dyn Mem, no: u64) -> Option<String> {
    atributos(mem, no).into_iter().find(|a| a.nome == "type").and_then(|a| match a.valor {
        Valor::Texto(t) => Some(t),
        _ => None,
    })
}

/// A barra de abas na fonte: 2..=8 filhos, TODOS com `type = rage__fwuiTabItemControl`, e a contagem +0x60 igual ao encadeamento.
pub fn barra_de_abas(mem: &dyn Mem, no: u64) -> Option<Vec<u64>> {
    let f = filhos(mem, no, 9)?;
    if !(2..=8).contains(&f.len()) || mem.u32(no + OFF_CONTAGEM)? as usize != f.len() {
        return None;
    }
    f.iter().all(|c| tipo_do_no(mem, *c).as_deref() == Some(TIPO_ABA)).then_some(f)
}

/// Textos (atributos e nós-valor) e dwords de atributo da sub-árvore de uma aba, para achar qual é o MAP.
pub fn marcas_da_aba(mem: &dyn Mem, aba: u64) -> (Vec<String>, Vec<u32>) {
    let mut textos = Vec::new();
    let mut dwords = Vec::new();
    for (_, n, at) in subarvore(mem, aba, 8, 300) {
        if let Some(t) = texto_cru(mem, n) {
            textos.push(t);
        }
        for a in at {
            match a.valor {
                Valor::Texto(t) if a.nome != "type" => textos.push(format!("{}={t}", a.nome)),
                Valor::Dword(d) => dwords.push(d),
                _ => {}
            }
        }
    }
    (textos, dwords)
}

/// O texto marca o app/aba do mapa? ("map", "uiapp_map", "MAP", "...=map"; não "mapping"/"minimap").
pub fn texto_e_mapa(t: &str) -> bool {
    let v = t.rsplit('=').next().unwrap_or(t).trim().to_ascii_lowercase();
    v == "map" || v.ends_with("_map") || v.ends_with(":map") || v.ends_with("/map") || v.ends_with(".map")
}

/// Escolhe a aba a manter: a ÚNICA cujas marcas dizem "map" (texto ou joaat("map")); senão o índice da config. Devolve (índice, motivo).
pub fn escolher_aba(marcas: &[(Vec<String>, Vec<u32>)], padrao: usize) -> (usize, String) {
    let achadas: Vec<usize> = marcas
        .iter()
        .enumerate()
        .filter(|(_, (t, d))| t.iter().any(|x| texto_e_mapa(x)) || d.contains(&HASH_APP_MAPA))
        .map(|(i, _)| i)
        .collect();
    match achadas.as_slice() {
        [i] => (*i, format!("a aba {i} e a unica com marca de mapa")),
        [] => (padrao, format!("nenhuma aba com marca de mapa; uso menu_esc_abas_manter = {padrao} (MAP e a 2a na tela)")),
        v => (padrao, format!("marca de mapa em {v:?}; uso menu_esc_abas_manter = {padrao}")),
    }
}

/// Candidato a lista-fonte de abas: 2..=8 filhos encadeados, todos com o mesmo dword +0x20 e cada um com sub-árvore de 6+ nós.
#[derive(Clone, Debug, PartialEq)]
pub struct CandAbas {
    pub no: u64,
    pub hash: u32,
    pub hash_filho: u32,
    pub filhos: Vec<u64>,
    /// Nós na sub-árvore da 1ª aba (o T de `menu_esc_abas_fonte`).
    pub tamanho: usize,
    pub tamanhos: Vec<usize>,
}

/// Quantos nós há na sub-árvore (só o encadeamento +0x48/+0x30, sem atributos: barato para o gancho).
pub fn contar_nos(mem: &dyn Mem, no: u64, max_prof: usize, max: usize) -> usize {
    let mut n = 0usize;
    let mut pilha = vec![(no, 0usize)];
    while let Some((a, p)) = pilha.pop() {
        n += 1;
        if n >= max {
            break;
        }
        if p < max_prof {
            if let Some(fs) = filhos(mem, a, 32) {
                pilha.extend(fs.into_iter().map(|f| (f, p + 1)));
            }
        }
    }
    n
}

pub fn candidato_abas(mem: &dyn Mem, no: u64) -> Option<CandAbas> {
    let f = filhos(mem, no, 9)?;
    if !(2..=8).contains(&f.len()) || !f.iter().all(|c| tem_filho(mem, *c)) {
        return None;
    }
    let hf = mem.u32(f[0] + OFF_HASH_ELEM)?;
    if f.iter().any(|c| mem.u32(c + OFF_HASH_ELEM) != Some(hf)) {
        return None;
    }
    let tam: Vec<usize> = f.iter().map(|c| contar_nos(mem, *c, 8, 200)).collect();
    // abas de verdade têm sub-árvore (texto, sublinhado...): pelo menos 6 nós cada. Tamanhos podem diferir (JASON & LUCIA pode ter outra forma).
    if tam.iter().any(|t| *t < 6) {
        return None;
    }
    Some(CandAbas { no, hash: mem.u32(no + OFF_HASH_ELEM)?, hash_filho: hf, filhos: f, tamanho: tam[0], tamanhos: tam })
}

/// v126: escritas para o nó-fonte `no` ficar só com os filhos `manter` (crescente), como `plano` faz no ESC: encadeamento (+0x48 e +0x30
/// dos mantidos) e a contagem u32 em +0x60 (só se ela vale o número de filhos de agora).
pub fn plano_corte(mem: &dyn Mem, no: u64, filhos_: &[u64], manter: &[usize]) -> Result<Vec<Escrita>, String> {
    if manter.is_empty() || manter.len() >= filhos_.len() || manter.iter().any(|i| *i >= filhos_.len()) || manter.windows(2).any(|w| w[0] >= w[1]) {
        return Err("manter invalido".into());
    }
    let ler = |a: u64| mem.u64(a).ok_or(format!("nao li {a:#x}"));
    let c = mem.u32(no + OFF_CONTAGEM).ok_or("nao li a contagem")?;
    if c as usize != filhos_.len() {
        return Err(format!("contagem em +0x60 vale {c}, o encadeamento tem {}: nao mexo", filhos_.len()));
    }
    let cadeia: Vec<u64> = manter.iter().map(|i| filhos_[*i]).collect();
    let mut w = Vec::new();
    let primeiro = ler(no + OFF_FILHO)?;
    if primeiro != cadeia[0] {
        w.push(Escrita { addr: no + OFF_FILHO, antigo: primeiro, novo: cadeia[0] });
    }
    for par in cadeia.windows(2) {
        let atual = ler(par[0] + OFF_IRMAO)?;
        if atual != par[1] {
            w.push(Escrita { addr: par[0] + OFF_IRMAO, antigo: atual, novo: par[1] });
        }
    }
    // O +0x30 do último mantido NÃO é zerado: igual ao corte do ESC que funciona (lá o último era o painel). O parser para pela
    // contagem +0x60 (0x011CC480 / `cmp r15,r14` em 0x040628E6), não pelo fim do encadeamento.
    let antigo = ler(no + OFF_CONTAGEM)?;
    w.push(Escrita { addr: no + OFF_CONTAGEM, antigo, novo: (antigo & !0xFFFF_FFFF) | cadeia.len() as u64 });
    Ok(w)
}

/// Hash do nó-lista de filhos (`children`) no layout. MEDIDO: a barra de abas (v126c/v127c) e as listas de filhos de Grid/Panel têm +0x20 = este valor.
pub const HASH_FILHOS: u32 = 0xc5a0_4dc4;

/// v128: esconde as abas que não são `manter` SEM mudar a contagem da barra. MEDIDO no v127c: tirar abas (contagem 4 -> 1) derrubou o
/// jogo 0,3 s depois (int3 no larp), provavelmente porque o app seleciona a aba pelo índice (MAP = 1). Aqui as 4 abas continuam
/// existindo; de cada aba escondida só a lista de filhos do Grid do rótulo (imagem + painel com texto e sublinhado) fica vazia, com
/// primeiro filho = 0, último = 0 e contagem = 0, igual a um nó sem filhos. Caminho: aba -> filho com +0x20 = HASH_FILHOS -> seu
/// primeiro filho (o Grid, `type = rage__fwuiGrid`) -> filho do Grid com +0x20 = HASH_FILHOS.
pub fn plano_esconder(mem: &dyn Mem, abas: &[u64], manter: usize) -> Result<Vec<Escrita>, String> {
    if manter >= abas.len() {
        return Err("manter invalido".into());
    }
    let ler = |a: u64| mem.u64(a).ok_or(format!("nao li {a:#x}"));
    let lista_de = |no: u64| -> Result<u64, String> {
        let f = filhos(mem, no, 16).ok_or(format!("nao li os filhos de {no:#x}"))?;
        let l: Vec<u64> = f.into_iter().filter(|c| mem.u32(c + OFF_HASH_ELEM) == Some(HASH_FILHOS)).collect();
        match l.as_slice() {
            [x] => Ok(*x),
            _ => Err(format!("{no:#x}: {} listas de filhos (esperava 1)", l.len())),
        }
    };
    let mut w = Vec::new();
    for (i, aba) in abas.iter().enumerate() {
        if i == manter {
            continue;
        }
        let la = lista_de(*aba)?;
        let grid = ler(la + OFF_FILHO)?;
        if tipo_do_no(mem, grid).as_deref() != Some("rage__fwuiGrid") {
            return Err(format!("aba {i}: o conteudo {grid:#x} nao e rage__fwuiGrid"));
        }
        let lg = lista_de(grid)?;
        let f = filhos(mem, lg, 16).ok_or(format!("aba {i}: nao li os filhos do Grid"))?;
        let c = mem.u32(lg + OFF_CONTAGEM).ok_or("nao li a contagem")?;
        if f.is_empty() || c as usize != f.len() {
            return Err(format!("aba {i}: contagem {c} e encadeamento {} nao batem", f.len()));
        }
        let antigo_c = ler(lg + OFF_CONTAGEM)?;
        w.push(Escrita { addr: lg + OFF_FILHO, antigo: ler(lg + OFF_FILHO)?, novo: 0 });
        w.push(Escrita { addr: lg + OFF_ULTIMO, antigo: ler(lg + OFF_ULTIMO)?, novo: 0 });
        w.push(Escrita { addr: lg + OFF_CONTAGEM, antigo: antigo_c, novo: antigo_c & !0xFFFF_FFFF });
    }
    Ok(w)
}

/// v129: a lista de filhos do Grid da barra do mapa, lida ANTES da barra de abas. MEDIDO (v126c, +8415 ms, nó 0x136c6f360, 5 filhos):
/// `rage__fwuiStackPanel` (com as 4 `rage__fwuiTabItemControl` dentro), `UIIcon` (Tab), `rage__fwuiPanel`, `UIIcon` (Q). Devolve
/// (filhos, índices a manter = todos menos os 2 `UIIcon`). Exige: lista com +0x20 = HASH_FILHOS, contagem = encadeamento, exatamente 2
/// `UIIcon` e um filho com `rage__fwuiTabItemControl` na sub-árvore.
pub fn barra_icones(mem: &dyn Mem, no: u64) -> Option<(Vec<u64>, Vec<usize>)> {
    if mem.u32(no + OFF_HASH_ELEM)? != HASH_FILHOS {
        return None;
    }
    let f = filhos(mem, no, 9)?;
    if !(3..=8).contains(&f.len()) || mem.u32(no + OFF_CONTAGEM)? as usize != f.len() {
        return None;
    }
    let tipos: Vec<Option<String>> = f.iter().map(|c| tipo_do_no(mem, *c)).collect();
    if tipos.iter().filter(|t| t.as_deref() == Some("UIIcon")).count() != 2 {
        return None;
    }
    let tem_abas = f.iter().zip(&tipos).any(|(c, t)| {
        t.as_deref() == Some("rage__fwuiStackPanel")
            && subarvore(mem, *c, 6, 400).iter().any(|(_, _, at)| at.iter().any(|a| a.nome == "type" && a.valor == Valor::Texto(TIPO_ABA.into())))
    });
    if !tem_abas {
        return None;
    }
    let manter = tipos.iter().enumerate().filter(|(_, t)| t.as_deref() != Some("UIIcon")).map(|(i, _)| i).collect();
    Some((f, manter))
}

/// Chamado pelo `net::parse_ini`.
pub fn publish(cfg: Config) {
    if let Ok(mut c) = CONFIG.lock() {
        *c = cfg;
    }
}

pub fn config() -> Config {
    CONFIG.lock().map(|c| c.clone()).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------------------------
// Nó-fonte do layout
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Valor {
    Texto(String),
    Dword(u32),
    Outro(u8, u64),
}

impl Valor {
    pub fn texto(&self) -> String {
        match self {
            Valor::Texto(s) => format!("{s:?}"),
            Valor::Dword(d) => format!("{d:#010x}"),
            Valor::Outro(k, v) => format!("k{k}:{v:#x}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Atributo {
    pub nome: String,
    pub valor: Valor,
}

fn plausivel(p: u64) -> bool {
    (0x1_0000..0x7FFF_FFFF_0000).contains(&p)
}

/// C-string imprimível de até `max` bytes (lê byte a byte: não passa de página sem querer).
pub fn cstr(mem: &dyn Mem, addr: u64, max: usize) -> Option<String> {
    if !plausivel(addr) {
        return None;
    }
    let mut v = Vec::new();
    for i in 0..max {
        let b = mem.u8(addr + i as u64)?;
        if b == 0 {
            return String::from_utf8(v).ok();
        }
        if !(0x20..0x7F).contains(&b) {
            return None;
        }
        v.push(b);
    }
    None
}

/// Atributos de um nó-fonte. Vazio se o vetor não existe ou não dá para ler.
pub fn atributos(mem: &dyn Mem, no: u64) -> Vec<Atributo> {
    let (Some(vet), Some(n)) = (mem.u64(no + OFF_ATTR_VET), mem.u16(no + OFF_ATTR_N)) else { return vec![] };
    if !plausivel(vet) || n == 0 || n > 64 {
        return vec![];
    }
    let Some(raw) = mem.bytes(vet, n as usize * ATTR_PASSO as usize) else { return vec![] };
    let mut out = Vec::new();
    for i in 0..n as usize {
        let e = &raw[i * 0x18..i * 0x18 + 0x18];
        let nome_p = u64::from_le_bytes(e[0..8].try_into().unwrap());
        let val = u64::from_le_bytes(e[8..16].try_into().unwrap());
        let tipo = e[16];
        let Some(nome) = cstr(mem, nome_p, 48) else { continue };
        let valor = match tipo {
            0 => match cstr(mem, val, 80) {
                Some(s) => Valor::Texto(s),
                None => Valor::Outro(0, val),
            },
            1 => Valor::Dword(val as u32),
            k => Valor::Outro(k, val),
        };
        out.push(Atributo { nome, valor });
    }
    out
}

/// Entradas CRUAS do vetor de atributos de um nó, como o jogo as guarda (`nome`/`valor` em hex + tipo), para o despejo
/// mostrar o que `atributos` descarta (nome que não é C-string legível, ex.: hash). Vazio se não há vetor legível.
pub fn atributos_brutos(mem: &dyn Mem, no: u64) -> String {
    let (Some(vet), Some(n)) = (mem.u64(no + OFF_ATTR_VET), mem.u16(no + OFF_ATTR_N)) else { return String::new() };
    if !plausivel(vet) || n == 0 || n > 64 {
        return String::new();
    }
    let Some(raw) = mem.bytes(vet, n as usize * ATTR_PASSO as usize) else { return String::new() };
    let mut v = Vec::new();
    for i in 0..(n as usize).min(16) {
        let e = &raw[i * 0x18..i * 0x18 + 0x18];
        let nome_p = u64::from_le_bytes(e[0..8].try_into().unwrap());
        let val = u64::from_le_bytes(e[8..16].try_into().unwrap());
        let nome = cstr(mem, nome_p, 48).map_or(format!("{nome_p:#x}"), |s| format!("\"{s}\""));
        v.push(format!("{nome}:t{}={val:#x}", e[16]));
    }
    format!("[n={n} {}]", v.join(" "))
}

/// Filhos encadeados de um nó-fonte (até `max`). `None` se o nó é array cru, a leitura falha ou há laço.
pub fn filhos(mem: &dyn Mem, no: u64, max: usize) -> Option<Vec<u64>> {
    let flags = mem.u8(no + OFF_FLAGS)?;
    if flags & FLAG_CRU != 0 {
        return None;
    }
    let mut v = Vec::new();
    let mut c = mem.u64(no + OFF_FILHO)?;
    while c != 0 {
        if !plausivel(c) || v.contains(&c) || v.len() >= max {
            return None;
        }
        v.push(c);
        c = mem.u64(c + OFF_IRMAO)?;
    }
    Some(v)
}

fn tem_filho(mem: &dyn Mem, no: u64) -> bool {
    mem.u64(no + OFF_FILHO).is_some_and(plausivel)
}

/// A lista de pausa achada: o nó, as 6 linhas e o painel oculto.
#[derive(Clone, Debug, PartialEq)]
pub struct ListaPausa {
    pub no: u64,
    pub linhas: [u64; 6],
    pub pilha: u64,
}

/// A linha tem a forma de um item de menu selecionável (medido): tipo `rage__fwuiPanel` e um `uiScreenSelectableBehavior` até 4 níveis abaixo.
pub fn linha_de_menu(mem: &dyn Mem, linha: u64) -> bool {
    let tipo_ok = atributos(mem, linha).into_iter().any(|a| a.nome == "type" && a.valor == Valor::Texto(TIPO_LINHA.to_string()));
    tipo_ok
        && subarvore(mem, linha, 4, NOS_MAX)
            .into_iter()
            .any(|(_, _, at)| at.iter().any(|a| a.nome == "type" && a.valor == Valor::Texto(TIPO_SELECIONAVEL.to_string())))
}

/// Filtro do gancho (barato: só passa para as leituras caras se há exatamente 7 filhos).
pub fn forma_pausa(mem: &dyn Mem, no: u64) -> Option<ListaPausa> {
    if !plausivel(no) {
        return None;
    }
    let f = filhos(mem, no, 8)?;
    if f.len() != 7 {
        return None;
    }
    if !f[..6].iter().all(|l| tem_filho(mem, *l)) || !tem_filho(mem, f[6]) {
        return None;
    }
    let tipo = atributos(mem, f[6]).into_iter().find(|a| a.nome == "type")?;
    if tipo.valor != Valor::Texto(TIPO_PILHA.to_string()) {
        return None;
    }
    if !f[..6].iter().all(|l| linha_de_menu(mem, *l)) {
        return None;
    }
    Some(ListaPausa { no, linhas: f[..6].try_into().ok()?, pilha: f[6] })
}

/// Um nó da sub-árvore, para o despejo: (profundidade, endereço, atributos).
pub fn subarvore(mem: &dyn Mem, raiz: u64, max_prof: usize, max_nos: usize) -> Vec<(usize, u64, Vec<Atributo>)> {
    let mut out = Vec::new();
    fn rec(mem: &dyn Mem, no: u64, prof: usize, max_prof: usize, max_nos: usize, out: &mut Vec<(usize, u64, Vec<Atributo>)>) {
        if out.len() >= max_nos {
            return;
        }
        out.push((prof, no, atributos(mem, no)));
        if prof >= max_prof {
            return;
        }
        if let Some(fs) = filhos(mem, no, 32) {
            for f in fs {
                rec(mem, f, prof + 1, max_prof, max_nos, out);
            }
        }
    }
    rec(mem, raiz, 0, max_prof, max_nos, &mut out);
    out
}

pub const PROF_MAX: usize = 5;
pub const NOS_MAX: usize = 48;

/// v98c: os 0x68 primeiros bytes do nó em hex (as linhas do ESC não têm atributos com nome: o que as distingue está aqui).
pub fn no_cru(mem: &dyn Mem, no: u64) -> String {
    match mem.bytes(no, 0x68) {
        Some(b) => b.chunks(8).map(|c| format!("{:016x}", u64::from_le_bytes(c.try_into().unwrap()))).collect::<Vec<_>>().join(" "),
        None => "?".into(),
    }
}

/// v127: texto cru de um nó-valor. VISTO nos despejos v125 (não no código): nó com flag +0x1A & 0x20 traz um ponteiro em +0x50 e
/// u32 tamanho/capacidade iguais em +0x58/+0x5C (ex.: `0000001d0000001d`). Só devolve se os bytes são texto imprimível do tamanho dito.
pub fn texto_cru(mem: &dyn Mem, no: u64) -> Option<String> {
    let flags = mem.u8(no + OFF_FLAGS)?;
    if flags & FLAG_CRU == 0 {
        return None;
    }
    let p = mem.u64(no + 0x50)?;
    let n = mem.u32(no + 0x58)? as usize;
    if !plausivel(p) || n == 0 || n > 160 {
        return None;
    }
    let b = mem.bytes(p, n)?;
    let b = b.strip_suffix(&[0]).unwrap_or(&b);
    (!b.is_empty() && b.iter().all(|c| (0x20..0x7f).contains(c))).then(|| String::from_utf8_lossy(b).into_owned())
}

/// Uma linha do despejo de nó-fonte: atributos, texto cru (se houver) e os 0x68 bytes.
pub fn linha_no(mem: &dyn Mem, prof: usize, no: u64, attrs: &[Atributo]) -> String {
    let a: Vec<String> = attrs.iter().map(|a| format!("{}={}", a.nome, a.valor.texto())).collect();
    let txt = texto_cru(mem, no).map_or(String::new(), |t| format!("str={t:?} "));
    format!("  {}{:#x}: {} {}{} | cru {}\n", "  ".repeat(prof), no, a.join(" "), txt, atributos_brutos(mem, no), no_cru(mem, no))
}

/// v127: assinatura de uma linha para a lista compacta do que o parser leu com o menu aberto (sem limite de 40):
/// nó, nº de filhos, dword +0x20, dwords +0x20 dos filhos e os textos crus dos filhos e netos (até 12).
pub fn assinatura(mem: &dyn Mem, no: u64) -> Option<String> {
    let f = filhos(mem, no, 64)?;
    if f.is_empty() {
        return None;
    }
    let h = mem.u32(no + OFF_HASH_ELEM)?;
    let hs: Vec<String> = f.iter().take(16).map(|c| mem.u32(c + OFF_HASH_ELEM).map_or("?".into(), |x| format!("{x:08x}"))).collect();
    let mut textos = Vec::new();
    for (_, n, at) in subarvore(mem, no, 3, 64) {
        if let Some(t) = texto_cru(mem, n) {
            textos.push(t);
        }
        for a in at {
            if let Valor::Texto(t) = a.valor {
                textos.push(format!("{}={t}", a.nome));
            }
        }
        if textos.len() >= 12 {
            break;
        }
    }
    Some(format!("no {no:#x} n={} +60={:?} h={h:08x} filhos=[{}] textos={textos:?}", f.len(), mem.u32(no + OFF_CONTAGEM), hs.join(" ")))
}

/// Despejo legível da lista de pausa (vai para o arquivo).
pub fn despejo_fonte(mem: &dyn Mem, l: &ListaPausa) -> String {
    let mut t = format!("# esc: lista de pausa (fonte) no {:#x}; 6 linhas + painel {:#x}; contagem em +0x60 = {:?}\n", l.no, l.pilha, mem.u32(l.no + OFF_CONTAGEM));
    for (i, linha) in l.linhas.iter().enumerate() {
        t.push_str(&format!("linha {i} no {linha:#x}\n"));
        for (prof, no, attrs) in subarvore(mem, *linha, PROF_MAX, NOS_MAX) {
            t.push_str(&linha_no(mem, prof, no, &attrs));
        }
    }
    t.push_str(&format!("painel {:#x}\n", l.pilha));
    for (prof, no, attrs) in subarvore(mem, l.pilha, 2, 8) {
        let a: Vec<String> = attrs.iter().map(|a| format!("{}={}", a.nome, a.valor.texto())).collect();
        t.push_str(&format!("  {}{:#x}: {}\n", "  ".repeat(prof), no, a.join(" ")));
    }
    t
}

/// Todos os valores (dword e texto) de uma linha, para casar com os hashes.
pub fn valores_da_linha(mem: &dyn Mem, linha: u64) -> Vec<Valor> {
    subarvore(mem, linha, PROF_MAX, NOS_MAX).into_iter().flat_map(|(_, _, a)| a.into_iter().map(|x| x.valor)).collect()
}

fn casa(v: &Valor, chaves: &[u32]) -> bool {
    match v {
        Valor::Dword(d) => chaves.contains(d),
        Valor::Texto(s) => chaves.contains(&crate::cru::joaat(s)),
        Valor::Outro(..) => false,
    }
}

/// Escolhe as linhas a MANTER (índices crescentes) ou diz por que recusou.
pub fn escolher(valores: &[Vec<Valor>; 6], cfg: &Config) -> Result<Vec<usize>, String> {
    if !cfg.linhas.is_empty() {
        let mut v: Vec<usize> = cfg.linhas.iter().map(|n| *n as usize).collect();
        v.sort_unstable();
        v.dedup();
        if v.is_empty() || v.len() >= 6 {
            return Err("menu_esc_manter_linhas: precisa de 1 a 5 linhas".into());
        }
        return Ok(v);
    }
    let mut chaves_mapa = vec![HASH_APP_MAPA];
    chaves_mapa.extend(cfg.manter.iter().copied());
    let config: Vec<usize> = (0..6).filter(|i| valores[*i].iter().any(|v| casa(v, &[HASH_CONFIG, HASH_APP_CONFIG]))).collect();
    if config != [5] {
        return Err(format!("Configuracoes (hash {HASH_CONFIG:#010x} ou app settings) nao achado so na linha 5; achado em {config:?}"));
    }
    let mapa: Vec<usize> = (0..5).filter(|i| valores[*i].iter().any(|v| casa(v, &chaves_mapa))).collect();
    if mapa.len() != 1 {
        return Err(format!("linha do Mapa (hashes {chaves_mapa:08x?}) achada em {mapa:?}; preciso de exatamente 1 entre 0..4"));
    }
    Ok(vec![mapa[0], 5])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Escrita {
    pub addr: u64,
    pub antigo: u64,
    pub novo: u64,
}

/// Escritas de ponteiro para a lista passar a ter só as linhas `manter` (crescente) + o painel.
pub fn plano(mem: &dyn Mem, l: &ListaPausa, manter: &[usize]) -> Result<Vec<Escrita>, String> {
    if manter.is_empty() || manter.len() >= 6 || manter.iter().any(|i| *i >= 6) || manter.windows(2).any(|w| w[0] >= w[1]) {
        return Err("manter invalido".into());
    }
    let ler = |a: u64| mem.u64(a).ok_or(format!("nao li {a:#x}"));
    let mut cadeia: Vec<u64> = manter.iter().map(|i| l.linhas[*i]).collect();
    cadeia.push(l.pilha);
    let mut w = Vec::new();
    let primeiro = ler(l.no + OFF_FILHO)?;
    if primeiro != cadeia[0] {
        w.push(Escrita { addr: l.no + OFF_FILHO, antigo: primeiro, novo: cadeia[0] });
    }
    for par in cadeia.windows(2) {
        let atual = ler(par[0] + OFF_IRMAO)?;
        if atual != par[1] {
            w.push(Escrita { addr: par[0] + OFF_IRMAO, antigo: atual, novo: par[1] });
        }
    }
    // A contagem guardada no nó (+0x60) tem que acompanhar o encadeamento. Só mexe se ela vale o original (6 linhas + painel):
    // qualquer outro valor = a hipótese está errada para este nó, então RECUSA (nada escrito) e o log traz o valor medido.
    if !w.is_empty() {
        let c = mem.u32(l.no + OFF_CONTAGEM).ok_or(format!("nao li a contagem em {:#x}", l.no + OFF_CONTAGEM))?;
        if c != CONTAGEM_ORIGINAL {
            return Err(format!("contagem de filhos em {:#x} vale {c}, esperava {CONTAGEM_ORIGINAL}: nao reescrevo o encadeamento", l.no + OFF_CONTAGEM));
        }
        let antigo = ler(l.no + OFF_CONTAGEM)?;
        let novo = (antigo & !0xFFFF_FFFF) | (cadeia.len() as u64);
        w.push(Escrita { addr: l.no + OFF_CONTAGEM, antigo, novo });
    }
    Ok(w)
}

// ---------------------------------------------------------------------------------------------------------------
// Widgets vivos (comando `N esc`, só leitura)
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct NoWidget {
    pub addr: u64,
    pub vt: Option<u32>,
    pub filhos: Vec<u64>,
    pub rotulo: Option<u32>,
}

pub fn ler_widget(mem: &dyn Mem, base: u64, addr: u64) -> Option<NoWidget> {
    if !plausivel(addr) {
        return None;
    }
    let vt = mem.u64(addr)?;
    let vt = vt.checked_sub(base).filter(|r| *r < 0x1000_0000).map(|r| r as u32);
    let mut filhos = Vec::new();
    if vt.is_some_and(|v| VT_CONTAINERS.contains(&v)) {
        let n = mem.u32(addr + OFF_W_N)?;
        let vet = mem.u64(addr + OFF_W_VET)?;
        if n > 0 && n <= 512 && plausivel(vet) {
            let raw = mem.bytes(vet, n as usize * 8)?;
            filhos = raw.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
        }
    }
    let rotulo = if vt.is_some_and(|v| VT_TEXTOS.contains(&v)) { mem.u32(addr + OFF_W_ROTULO) } else { None };
    Some(NoWidget { addr, vt, filhos, rotulo })
}

/// Sub-árvore de widgets em DFS: (profundidade, nó).
pub fn arvore_widget(mem: &dyn Mem, base: u64, raiz: u64, max_prof: usize, max_nos: usize) -> Vec<(usize, NoWidget)> {
    let mut out = Vec::new();
    fn rec(mem: &dyn Mem, base: u64, a: u64, prof: usize, max_prof: usize, max_nos: usize, out: &mut Vec<(usize, NoWidget)>) {
        if out.len() >= max_nos {
            return;
        }
        let Some(n) = ler_widget(mem, base, a) else { return };
        let filhos = n.filhos.clone();
        out.push((prof, n));
        if prof < max_prof {
            for f in filhos {
                rec(mem, base, f, prof + 1, max_prof, max_nos, out);
            }
        }
    }
    rec(mem, base, raiz, 0, max_prof, max_nos, &mut out);
    out
}

/// Varre as regiões lendo qwords alinhados; `f(endereço, valor)` devolve false para parar. Devolve bytes lidos.
pub fn varrer(mem: &dyn Mem, regioes: &[(u64, usize)], mut f: impl FnMut(u64, u64) -> bool) -> u64 {
    const BLOCO: usize = 1 << 20;
    let mut lidos = 0u64;
    let mut buf = vec![0u8; BLOCO];
    for &(ini, tam) in regioes {
        let mut off = 0usize;
        while off < tam {
            let n = (tam - off).min(BLOCO) & !7;
            if n == 0 {
                break;
            }
            let a = ini + off as u64;
            let ok = mem.read(a, &mut buf[..n]);
            if !ok {
                // página ruim dentro do bloco: tenta por páginas de 4 KiB
                let mut p = 0usize;
                while p < n {
                    let m = (n - p).min(0x1000);
                    if mem.read(a + p as u64, &mut buf[p..p + m]) {
                        for (i, c) in buf[p..p + m].chunks_exact(8).enumerate() {
                            if !f(a + (p + i * 8) as u64, u64::from_le_bytes(c.try_into().unwrap())) {
                                return lidos;
                            }
                        }
                        lidos += m as u64;
                    }
                    p += m;
                }
            } else {
                for (i, c) in buf[..n].chunks_exact(8).enumerate() {
                    if !f(a + (i * 8) as u64, u64::from_le_bytes(c.try_into().unwrap())) {
                        return lidos;
                    }
                }
                lidos += n as u64;
            }
            off += n.max(8);
        }
    }
    lidos
}

/// v102c: blocos de 1 MiB (com 1 de margem de cada lado) onde há widgets de linha, recortados nas regiões legíveis.
/// A leitura rápida do mapa varre só isto (a completa varre ~17 GB e leva 90 s).
pub fn blocos_de_widgets(enderecos: &[u64], regioes: &[(u64, usize)]) -> Vec<(u64, usize)> {
    const B: u64 = 1 << 20;
    let mut blocos: Vec<u64> = enderecos.iter().flat_map(|a| {
        let b = a & !(B - 1);
        [b.saturating_sub(B), b, b + B]
    }).collect();
    blocos.sort_unstable();
    blocos.dedup();
    let mut out: Vec<(u64, usize)> = Vec::new();
    for b in blocos {
        for &(ini, tam) in regioes {
            let fim = ini + tam as u64;
            let (lo, hi) = (b.max(ini), (b + B).min(fim));
            if lo < hi {
                match out.last_mut() {
                    Some((i, t)) if *i + *t as u64 == lo => *t += (hi - lo) as usize,
                    _ => out.push((lo, (hi - lo) as usize)),
                }
            }
        }
    }
    out
}

/// v102c: varredura completa UMA vez (em segundo plano): endereços dos widgets de linha (vtable VT_LINHA).
pub fn achar_widgets(mem: &dyn Mem, base: u64, regioes: &[(u64, usize)]) -> Vec<u64> {
    let vt = base + VT_LINHA as u64;
    let mut v = Vec::new();
    varrer(mem, regioes, |a, q| {
        if q == vt {
            v.push(a);
        }
        v.len() < 200_000
    });
    v
}

pub const VT_ABA_A: u32 = 0x0631_AD00;
pub const VT_ABA_B: u32 = 0x0630_F060;
/// Widget de texto das abas (vtable 0x061A7660; formato do texto NÃO medido: o despejo mostra os bytes e os textos achados).
pub const VT_TEXTO_ABA: u32 = 0x061A_7660;

/// Bytes crus em hex (linhas de 0x20) + textos ASCII/UTF-16 achados neles ou em ponteiros dentro deles (64 bytes cada).
pub fn cru_com_textos(mem: &dyn Mem, a: u64, n: usize) -> String {
    let Some(b) = mem.bytes(a, n) else { return "    ?\n".into() };
    let mut t = String::new();
    for (i, c) in b.chunks(0x20).enumerate() {
        let hex: Vec<String> = c.chunks(8).map(|q| format!("{:016x}", u64::from_le_bytes(q.try_into().unwrap_or([0; 8])))).collect();
        t.push_str(&format!("    +{:03x}: {}\n", i * 0x20, hex.join(" ")));
    }
    let mut achados = Vec::new();
    for (i, q) in b.chunks_exact(8).enumerate() {
        let p = u64::from_le_bytes(q.try_into().unwrap());
        if !plausivel(p) {
            continue;
        }
        if let Some(s) = mem.bytes(p, 64).and_then(|x| texto_de(&x)) {
            achados.push(format!("+{:03x}->{s:?}", i * 8));
        }
    }
    if let Some(s) = texto_de(&b) {
        achados.push(format!("dentro {s:?}"));
    }
    if !achados.is_empty() {
        t.push_str(&format!("    textos: {}\n", achados.join(" | ")));
    }
    t
}

/// Texto legível no começo do buffer: ASCII (>= 3 letras) ou UTF-16LE (>= 3 letras).
pub fn texto_de(b: &[u8]) -> Option<String> {
    let ok = |c: u8| (0x20..0x7f).contains(&c);
    let a: String = b.iter().take_while(|c| ok(**c)).map(|c| *c as char).collect();
    if a.len() >= 3 {
        return Some(a);
    }
    let u: String = b.chunks_exact(2).take_while(|c| ok(c[0]) && c[1] == 0).map(|c| c[0] as char).collect();
    (u.len() >= 3).then_some(u)
}

/// v124: a lista tem forma de barra de abas: 2+ abas e cada sub-árvore tem um 0x631AD00 e um 0x630F060 (forma medida no v104c).
pub fn forma_de_abas(arvs: &[Vec<(usize, NoWidget)>]) -> bool {
    arvs.len() >= 2
        && arvs.iter().all(|a| a.iter().any(|(_, n)| n.vt == Some(VT_ABA_A)) && a.iter().any(|(_, n)| n.vt == Some(VT_ABA_B)))
}

/// Bytes de cada widget lidos para comparar as abas (o widget de linha tem 0x1C0 bytes: slot +0x30 da vtable 0x06310470 devolve 0x1C0;
/// para os outros é só uma janela de leitura, pode passar do fim do objeto).
pub const ABA_JANELA: usize = 0x1C0;

/// v124 (só leitura): compara as abas nó a nó (mesma posição no DFS e mesma vtable) e lista os u32 que NÃO são iguais em todas,
/// pulando qwords que parecem ponteiro. É assim que se acha o campo "selecionada" e, se houver, o de visibilidade (o sublinhado rosa
/// só aparece na aba selecionada). Devolve (texto do arquivo, linha curta do log).
pub fn diferencas_abas(mem: &dyn Mem, arvs: &[Vec<(usize, NoWidget)>]) -> (String, String) {
    let mut t = String::from("  ## diferencas entre as abas (u32 que mudam; ponteiros pulados)\n");
    let mut curtas: Vec<String> = Vec::new();
    let n = arvs.iter().map(|a| a.len()).min().unwrap_or(0);
    for j in 0..n {
        let vt = arvs[0][j].1.vt;
        if arvs.iter().any(|a| a[j].1.vt != vt) {
            t.push_str(&format!("  no {j}: vtables diferentes entre as abas, parei a comparacao aqui\n"));
            break;
        }
        let bufs: Vec<Option<Vec<u8>>> = arvs.iter().map(|a| mem.bytes(a[j].1.addr, ABA_JANELA)).collect();
        if bufs.iter().any(|b| b.is_none()) {
            continue;
        }
        let bufs: Vec<Vec<u8>> = bufs.into_iter().flatten().collect();
        let mut campos = Vec::new();
        for q in (0..ABA_JANELA).step_by(8) {
            let qs: Vec<u64> = bufs.iter().map(|b| u64::from_le_bytes(b[q..q + 8].try_into().unwrap())).collect();
            if qs.iter().all(|v| *v == qs[0]) || qs.iter().any(|v| plausivel(*v)) {
                continue;
            }
            for h in [0usize, 4] {
                let ds: Vec<u32> = bufs.iter().map(|b| u32::from_le_bytes(b[q + h..q + h + 4].try_into().unwrap())).collect();
                if ds.iter().any(|d| *d != ds[0]) {
                    let vals: Vec<String> = ds.iter().map(|d| format!("{d:08x}")).collect();
                    campos.push(format!("+{:03x}=[{}]", q + h, vals.join(" ")));
                }
            }
        }
        if !campos.is_empty() {
            let vt_txt = vt.map_or("?".into(), |v| format!("{v:#x}"));
            t.push_str(&format!("  no {j} vt {vt_txt}: {}\n", campos.join(" ")));
            if curtas.len() < 6 {
                curtas.push(format!("no{j}/{vt_txt} {}", campos.iter().take(4).cloned().collect::<Vec<_>>().join(" ")));
            }
        }
    }
    // +0x80 do 1º texto de cada aba: hash próprio do widget (o +0x84 é joaat("map") em todos); ajuda a casar aba <-> rótulo.
    let ids: Vec<String> = arvs
        .iter()
        .map(|a| a.iter().find(|(_, n)| n.vt == Some(VT_TEXTO_ABA)).and_then(|(_, n)| mem.u32(n.addr + 0x80)).map_or("?".into(), |h| format!("{h:08x}")))
        .collect();
    t.push_str(&format!("  +0x80 do 1o texto de cada aba: [{}]\n", ids.join(" ")));
    let linha = if curtas.is_empty() {
        format!("esc: abas: nenhum campo difere entre as {} abas (ids {})", arvs.len(), ids.join(" "))
    } else {
        format!("esc: abas: campos que mudam entre as {} abas (aba 0..{}): {}", arvs.len(), arvs.len() - 1, curtas.join(" | "))
    };
    (t, linha)
}

/// v124: nomes PALPITE (não medidos) de condição/app das abas, só para marcar no despejo do uiConditionStore se algum hash casar.
pub const NOMES_ABAS: [&str; 16] = [
    "map", "brief", "progress", "jason_lucia", "jasonlucia", "character", "characters", "stats",
    "pause_map", "pause_brief", "pause_progress", "pausemenu_map", "pausemenu_brief", "pausemenu_progress", "tab_brief", "tab_progress",
];

/// v124: textos procurados na memória com o mapa aberto (o dono vê "... year(s) ago in VC" no mapa). ASCII e UTF-16LE.
pub const TEXTOS_ANOS: [&str; 6] = ["years ago", "year ago", "YEARS AGO", "YEAR AGO", "ago in ", "AGO IN "];
pub const TEXTOS_MAX: usize = 40;

/// Um texto achado: endereço do começo da string (voltando até o 0 anterior), se é UTF-16 e o texto legível.
#[derive(Clone, Debug, PartialEq)]
pub struct TextoAchado {
    pub inicio: u64,
    pub utf16: bool,
    pub texto: String,
    /// Outras cópias do mesmo texto (até 4 endereços; algumas podem ser cópias nossas, feitas depois de achar a 1ª).
    pub outros: Vec<u64>,
}

fn agulhas() -> Vec<(memchr::memmem::Finder<'static>, bool)> {
    let mut v = Vec::new();
    for s in TEXTOS_ANOS {
        v.push((memchr::memmem::Finder::new(s.as_bytes()).into_owned(), false));
        let u: Vec<u8> = s.bytes().flat_map(|b| [b, 0]).collect();
        v.push((memchr::memmem::Finder::new(&u).into_owned(), true));
    }
    v
}

/// Lê a string inteira em volta de `hit` (até 160 bytes para trás e 200 para frente).
fn texto_em_volta(mem: &dyn Mem, hit: u64, utf16: bool) -> Option<TextoAchado> {
    // 160 bytes para trás; se não dá (começo da região), só até o começo da página de 4 KiB; senão a partir do achado.
    let (b, antes) = [160u64.min(hit), (hit & 0xFFF).min(160), 0]
        .into_iter()
        .find_map(|q| mem.bytes(hit - q, q as usize + 200).map(|b| (b, q as usize)))
        .or_else(|| mem.bytes(hit, 32).map(|b| (b, 0)))?;
    let passo = if utf16 { 2 } else { 1 };
    let ok = |i: usize| -> bool {
        if utf16 {
            i + 1 < b.len() && b[i + 1] == 0 && (0x20..0x7f).contains(&b[i])
        } else {
            i < b.len() && (0x20..0x7f).contains(&b[i])
        }
    };
    let mut ini = antes;
    while ini >= passo && ok(ini - passo) {
        ini -= passo;
    }
    let mut fim = antes;
    while ok(fim) {
        fim += passo;
    }
    let texto: String = (ini..fim).step_by(passo).map(|i| b[i] as char).collect();
    Some(TextoAchado { inicio: hit - (antes - ini) as u64, utf16, texto, outros: Vec::new() })
}

/// v124 (só leitura): procura `TEXTOS_ANOS` nas regiões. Para em `TEXTOS_MAX` achados ou quando `parar()` diz.
pub fn achar_textos(mem: &dyn Mem, regioes: &[(u64, usize)], parar: &dyn Fn() -> bool) -> Vec<TextoAchado> {
    const BLOCO: usize = 1 << 20;
    const SOBRA: usize = 32;
    let ag = agulhas();
    let mut out: Vec<TextoAchado> = Vec::new();
    let mut buf = vec![0u8; BLOCO + SOBRA];
    let (meu_buf, buf_len) = (buf.as_ptr() as u64, buf.len() as u64);
    let mut contador = 0u32;
    for &(ini, tam) in regioes {
        let mut off = 0usize;
        while off < tam {
            let n = (tam - off).min(BLOCO + SOBRA);
            let a = ini + off as u64;
            if mem.read(a, &mut buf[..n]) {
                let janela = &buf[..n];
                for (finder, utf16) in &ag {
                    for p in finder.find_iter(janela) {
                        let hit = a + p as u64;
                        // o próprio buffer de leitura é memória legível do processo: pula
                        if (meu_buf..meu_buf + buf_len).contains(&hit) {
                            continue;
                        }
                        let Some(t) = texto_em_volta(mem, hit, *utf16) else { continue };
                        // a agulha sozinha = a nossa cópia da agulha (memmem::Finder) ou lixo
                        if TEXTOS_ANOS.iter().any(|x| t.texto.trim() == x.trim()) {
                            continue;
                        }
                        match out.iter_mut().find(|o| o.texto == t.texto && o.utf16 == t.utf16) {
                            Some(o) => {
                                if o.inicio != t.inicio && !o.outros.contains(&t.inicio) && o.outros.len() < 4 {
                                    o.outros.push(t.inicio);
                                }
                            }
                            None => {
                                out.push(t);
                                if out.len() >= TEXTOS_MAX {
                                    return out;
                                }
                            }
                        }
                    }
                }
            }
            off += BLOCO.min(n.max(1));
            contador = contador.wrapping_add(1);
            if contador & 0x3F == 0 && parar() {
                return out;
            }
        }
    }
    out
}

/// v124 (só leitura): quem aponta para o começo de cada texto achado, dentro das regiões dadas (os blocos dos widgets). Para cada ponteiro,
/// procura até 0x200 bytes para trás um qword que seja vtable de widget conhecida: (texto, endereço do ponteiro, widget e vtable se achou).
pub fn quem_aponta_textos(mem: &dyn Mem, base: u64, regioes: &[(u64, usize)], textos: &[TextoAchado]) -> Vec<(usize, u64, Option<(u64, u32)>)> {
    let mut alvos: Vec<(u64, usize)> =
        textos.iter().enumerate().flat_map(|(i, t)| std::iter::once(t.inicio).chain(t.outros.iter().copied()).map(move |a| (a, i))).collect();
    alvos.sort_unstable();
    let mut hits: Vec<(usize, u64)> = Vec::new();
    varrer(mem, regioes, |a, v| {
        if let Ok(k) = alvos.binary_search_by_key(&v, |x| x.0) {
            hits.push((alvos[k].1, a));
        }
        hits.len() < 64
    });
    let vts: Vec<u32> = VT_CONTAINERS.iter().chain(VT_TEXTOS.iter()).copied().chain([VT_ABA_A, VT_ABA_B, VT_TEXTO_ABA]).collect();
    hits.into_iter()
        .map(|(i, a)| {
            let dono = (0..0x40u64).find_map(|k| {
                let cand = a.checked_sub(8 * k)?;
                let vt = mem.u64(cand)?.checked_sub(base).filter(|r| *r < 0x1000_0000)? as u32;
                vts.contains(&vt).then_some((cand, vt))
            });
            (i, a, dono)
        })
        .collect()
}

/// Resultado da medição ao vivo.
pub struct Medida {
    /// v105c: (dono, vetor) de cada barra de 3 abas achada (dono vt 0x631AD00, contagem +0x16C = 3, vetor em +0x170).
    pub abas: Vec<(u64, u64)>,
    /// v124: linhas curtas para o sixm-client.log (abas achadas, campos que mudam entre as abas).
    pub resumo: Vec<String>,
    pub linhas: usize,
    pub listas: usize,
    pub texto: String,
}

/// `N esc`: acha os widgets de linha (vtable VT_LINHA), agrupa os que estão lado a lado num vetor de filhos e despeja
/// rótulos/vtables. Só leitura. `limite_ms` aborta a varredura.
pub fn medir_widgets(mem: &dyn Mem, base: u64, regioes: &[(u64, usize)], agora: &dyn Fn() -> u64, limite_ms: u64) -> Medida {
    let t0 = agora();
    let vt_linha = base + VT_LINHA as u64;
    let mut t = String::from("# esc: widgets de linha vivos (ESC aberto?)\n");
    // 1ª varredura: widgets cujo 1º qword é a vtable da linha. Guardados "não-bit a bit" para a 2ª varredura não os achar
    // na nossa própria memória.
    let mut ocultos: Vec<u64> = Vec::new();
    let mut parou = false;
    // O relógio só é lido a cada 64 Ki qwords: lido a cada qword, a varredura de ~6 GB levava mais de 90 s e travava o jogo.
    let mut n1 = 0u32;
    let lidos1 = varrer(mem, regioes, |a, v| {
        if v == vt_linha {
            ocultos.push(!a);
        }
        n1 = n1.wrapping_add(1);
        if ocultos.len() > 4000 || (n1 & 0xFFFF == 0 && agora().saturating_sub(t0) > limite_ms) {
            parou = true;
            return false;
        }
        true
    });
    ocultos.sort_unstable();
    t.push_str(&format!("varredura 1: {} MiB, {} widgets com a vtable de linha{}\n", lidos1 >> 20, ocultos.len(), if parou { " (INTERROMPIDA)" } else { "" }));
    if ocultos.is_empty() {
        t.push_str("nenhuma linha achada: o ESC estava fechado, ou a vtable 0x06310470 nao e a das linhas nesta sessao\n");
        return Medida { abas: Vec::new(), resumo: Vec::new(), linhas: 0, listas: 0, texto: t };
    }
    let eh_linha = |v: u64| ocultos.binary_search(&!v).is_ok();
    // 2ª varredura: qwords que apontam para uma linha; runs de endereços consecutivos = vetor de filhos.
    let mut hits: Vec<(u64, u64)> = Vec::new();
    let mut n2 = 0u32;
    let lidos2 = varrer(mem, regioes, |a, v| {
        if eh_linha(v) {
            hits.push((a, v));
        }
        n2 = n2.wrapping_add(1);
        hits.len() < 20_000 && (n2 & 0xFFFF != 0 || agora().saturating_sub(t0) <= limite_ms)
    });
    hits.sort_unstable();
    t.push_str(&format!("varredura 2: {} MiB, {} ponteiros para linhas\n", lidos2 >> 20, hits.len()));
    let mut listas: Vec<(u64, Vec<u64>)> = Vec::new();
    for (a, v) in &hits {
        match listas.last_mut() {
            Some((ini, vs)) if *ini + 8 * vs.len() as u64 == *a => vs.push(*v),
            _ => listas.push((*a, vec![*v])),
        }
    }
    let mut n_listas = 0;
    for (ini, vs) in listas.iter().filter(|(_, vs)| vs.len() >= 2) {
        n_listas += 1;
        let depois = mem.u64(ini + 8 * vs.len() as u64).unwrap_or(0);
        t.push_str(&format!("\nlista em {ini:#x}: {} linhas seguidas; proximo qword {depois:#x}\n", vs.len()));
        if let Some(extra) = ler_widget(mem, base, depois) {
            t.push_str(&format!("  proximo widget: vtable {}\n", extra.vt.map_or("?".into(), |v| format!("{v:#x}"))));
        }
        for (i, w) in vs.iter().enumerate() {
            let arv = arvore_widget(mem, base, *w, 8, 64);
            let rotulos: Vec<String> = arv.iter().filter_map(|(_, n)| n.rotulo.map(|r| format!("{r:#010x}"))).collect();
            let marca = if arv.iter().any(|(_, n)| n.rotulo == Some(HASH_CONFIG)) { " <- Configuracoes" } else { "" };
            t.push_str(&format!("  linha {i} widget {w:#x}: {} nos; rotulos [{}]{marca}\n", arv.len(), rotulos.join(" ")));
            for (prof, n) in &arv {
                t.push_str(&format!(
                    "    {}{:#x} vt {} filhos {} {}\n",
                    "  ".repeat(*prof),
                    n.addr,
                    n.vt.map_or("?".into(), |v| format!("{v:#x}")),
                    n.filhos.len(),
                    n.rotulo.map_or(String::new(), |r| format!("rotulo {r:#010x}"))
                ));
            }
        }
    }
    let mut abas: Vec<(u64, u64)> = Vec::new();
    let mut resumo: Vec<String> = Vec::new();
    // v103c: listas de 3 abas (forma vista no v101c). v124: 2..=8 abas (17/12 o dono viu 4: JASON & LUCIA, MAP, BRIEF, PROGRESS) e sem
    // exigir 12 nós por aba (a aba nova pode ter outra forma); basta cada aba ter 0x631AD00 e 0x630F060 na sub-árvore.
    for (ini, vs) in listas.iter().filter(|(_, vs)| (2..=8).contains(&vs.len())) {
        let arvs: Vec<_> = vs.iter().map(|w| arvore_widget(mem, base, *w, 8, 64)).collect();
        if !forma_de_abas(&arvs) || regioes.is_empty() {
            continue;
        }
        t.push_str(&format!("\n## ABAS? lista em {ini:#x} ({} abas)\n", vs.len()));
        for (i, a) in arvs.iter().enumerate() {
            for (_, n) in a.iter().filter(|(_, n)| n.vt == Some(VT_TEXTO_ABA)) {
                t.push_str(&format!("  linha {i} texto {:#x}:\n{}", n.addr, cru_com_textos(mem, n.addr, 0x200)));
            }
        }
        let (dif_texto, dif_resumo) = diferencas_abas(mem, &arvs);
        t.push_str(&dif_texto);
        // dono: quem aponta para o vetor (vetor de filhos fica em +0x170 do widget)
        let mut donos = Vec::new();
        varrer(mem, regioes, |a, v| {
            if v == *ini {
                donos.push(a);
            }
            donos.len() < 16
        });
        t.push_str(&format!("  ponteiros para o vetor: {:x?}\n", donos));
        for p in donos {
            let dono = p.wrapping_sub(OFF_W_VET);
            let Some(w) = ler_widget(mem, base, dono) else { continue };
            if w.vt == Some(VT_ABA_A) && mem.u32(dono + OFF_W_N) == Some(vs.len() as u32) && mem.u64(dono + OFF_W_VET) == Some(*ini) {
                abas.push((dono, *ini));
                resumo.push(format!("esc: abas do mapa: {} abas achadas (dono {dono:#x}, contagem +0x16c = {}); nada escrito (so leitura)", vs.len(), vs.len()));
                resumo.push(dif_resumo.clone());
            }
            t.push_str(&format!(
                "  DONO {dono:#x} vt {} contagem +0x16c = {:?}\n",
                w.vt.map_or("?".into(), |v| format!("{v:#x}")),
                mem.u32(dono + OFF_W_N)
            ));
            t.push_str(&format!("  cru do dono:\n{}", cru_com_textos(mem, dono, 0x200)));
            // sobe 2 níveis: quem aponta para o dono (pais), para achar a tela inteira e o $0
            let mut raiz = dono;
            for _ in 0..3 {
                let mut pais = Vec::new();
                varrer(mem, regioes, |a, v| {
                    if v == raiz {
                        pais.push(a);
                    }
                    pais.len() < 8
                });
                t.push_str(&format!("  quem aponta para {raiz:#x}: {:x?}\n", pais));
                // pai = widget container cujo vetor de filhos contém `raiz`
                let pai = pais.iter().find_map(|&a| {
                    (0..64u64).find_map(|k| {
                        let cand = a.wrapping_sub(8 * k).wrapping_sub(OFF_W_VET);
                        let w = ler_widget(mem, base, cand)?;
                        w.filhos.contains(&raiz).then_some(cand)
                    })
                });
                match pai {
                    Some(p) => raiz = p,
                    None => break,
                }
            }
            t.push_str(&format!("  ARVORE a partir de {raiz:#x}:\n"));
            for (prof, n) in arvore_widget(mem, base, raiz, 14, 600) {
                t.push_str(&format!(
                    "    {}{:#x} vt {} filhos {} {}\n",
                    "  ".repeat(prof),
                    n.addr,
                    n.vt.map_or("?".into(), |v| format!("{v:#x}")),
                    n.filhos.len(),
                    n.rotulo.map_or(String::new(), |r| format!("rotulo {r:#010x}"))
                ));
                if n.vt == Some(VT_TEXTO_ABA) || n.vt.is_some_and(|v| VT_TEXTOS.contains(&v)) {
                    t.push_str(&cru_com_textos(mem, n.addr, 0x100));
                }
            }
        }
    }
    let soltas = listas.iter().filter(|(_, vs)| vs.len() < 2).count();
    t.push_str(&format!("\n{n_listas} lista(s) com 2+ linhas; {soltas} ponteiro(s) solto(s) para linha\n"));
    Medida { abas, resumo, linhas: ocultos.len(), listas: n_listas, texto: t }
}

// ---------------------------------------------------------------------------------------------------------------
// Console
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pedido {
    Ler,
    Volta,
    /// `esc estado`: contadores do gancho (quantas vezes o parser rodou, quantas listas de pausa vistas).
    Estado,
}

pub fn parse_cmd(a: &[&str]) -> Option<Pedido> {
    match a {
        [] => Some(Pedido::Ler),
        ["volta"] => Some(Pedido::Volta),
        ["estado"] => Some(Pedido::Estado),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Gancho no jogo (só Windows)
// ---------------------------------------------------------------------------------------------------------------

#[cfg(windows)]
pub mod vivo {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use std::time::Duration;

    #[repr(C)]
    struct ThreadEntry32 {
        size: u32,
        usage: u32,
        thread_id: u32,
        owner_process_id: u32,
        base_pri: i32,
        delta_pri: i32,
        flags: u32,
    }

    #[repr(C, align(16))]
    struct Context([u8; 0x4D0]);
    const CONTEXT_FLAGS_OFF: usize = 0x30;
    const CONTEXT_RIP_OFF: usize = 0xF8;
    const CONTEXT_CONTROL: u32 = 0x0010_0001;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
        fn Thread32First(snap: *mut c_void, e: *mut ThreadEntry32) -> i32;
        fn Thread32Next(snap: *mut c_void, e: *mut ThreadEntry32) -> i32;
        fn OpenThread(access: u32, inherit: i32, tid: u32) -> *mut c_void;
        fn SuspendThread(h: *mut c_void) -> u32;
        fn ResumeThread(h: *mut c_void) -> u32;
        fn GetThreadContext(h: *mut c_void, ctx: *mut Context) -> i32;
        fn CloseHandle(h: *mut c_void) -> i32;
        fn GetCurrentThreadId() -> u32;
        fn GetCurrentProcessId() -> u32;
        fn GetCurrentProcess() -> *mut c_void;
        fn VirtualAlloc(addr: *mut c_void, size: usize, ty: u32, protect: u32) -> *mut c_void;
        fn VirtualProtect(addr: *mut c_void, size: usize, new: u32, old: *mut u32) -> i32;
        fn FlushInstructionCache(p: *mut c_void, addr: *const c_void, size: usize) -> i32;
        fn WriteProcessMemory(p: *mut c_void, addr: *mut c_void, buf: *const c_void, n: usize, written: *mut usize) -> i32;
    }

    static INSTALADO: AtomicBool = AtomicBool::new(false);
    static ATIVO: AtomicBool = AtomicBool::new(false);
    static TRAMPOLIM: AtomicUsize = AtomicUsize::new(0);
    static BASE: AtomicU64 = AtomicU64::new(0);
    static CHAMADAS: AtomicU64 = AtomicU64::new(0);
    static LISTAS: AtomicU64 = AtomicU64::new(0);

    struct Estado {
        cfg: Config,
        aplicados: Vec<Escrita>,
        cortado: u64,
        /// Elementos já despejados (no máx. 3 despejos por sessão).
        vistos: Vec<u64>,
        recusas: u32,
        log: Vec<String>,
        arquivos: Vec<(String, String)>,
        /// v96c guarda contra crash: arquivo gravado ANTES do corte e apagado 15 s depois (o jogo sobreviveu).
        guarda: Option<std::path::PathBuf>,
        corte: Option<std::time::Instant>,
        mapa_vistos: Vec<u64>,
        /// v126: candidatos a fonte das abas já registrados (máx. 16 por sessão).
        abas_vistos: Vec<u64>,
        /// v126: guarda do corte das abas (`sixm-abas-guarda.txt`) e quando foi gravada.
        abas_guarda: Option<std::path::PathBuf>,
        abas_corte: Option<std::time::Instant>,
        abas_cortes: u32,
        barras: u32,
        icones_guarda: Option<std::path::PathBuf>,
        icones_corte: Option<std::time::Instant>,
    }

    pub const ASSINATURAS_MAX: usize = 4000;
    static ASSINATURAS: Mutex<Vec<String>> = Mutex::new(Vec::new());
    static ASSINATURAS_N: AtomicUsize = AtomicUsize::new(0);
    static ASSINATURAS_GRAVADAS: AtomicUsize = AtomicUsize::new(0);

    /// v127: o texto da lista compacta, se cresceu desde a última vez (o laço principal grava `sixm-out-mapa-fonte-lista.txt`).
    pub fn assinaturas_novas() -> Option<String> {
        let n = ASSINATURAS_N.load(Ordering::Relaxed);
        if n == ASSINATURAS_GRAVADAS.load(Ordering::Relaxed) {
            return None;
        }
        let v = ASSINATURAS.try_lock().ok()?;
        ASSINATURAS_GRAVADAS.store(v.len(), Ordering::Relaxed);
        Some(format!("# listas lidas pelo parser com o menu de pausa aberto ({} de no max. {ASSINATURAS_MAX}); ms desde a lista do ESC\n{}\n", v.len(), v.join("\n")))
    }

    /// v126: menu de pausa aberto agora (pausadores classe 1 > 0, lido pelo win.rs a cada ~100 ms).
    pub static MENU_ABERTO: AtomicBool = AtomicBool::new(false);
    /// v128: o app do mapa abriu neste menu (visto `key=to_uiapp_progress` no parser). O win.rs zera quando o menu fecha.
    pub static MAPA_APP: AtomicBool = AtomicBool::new(false);

    static ESTADO: Mutex<Option<Estado>> = Mutex::new(None);

    fn abs_jump(to: u64) -> [u8; PATCH] {
        let mut j = [0xFF, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        j[6..].copy_from_slice(&to.to_le_bytes());
        j
    }

    /// Gancho do parser: filtro barato e, se for a lista de pausa, despeja/age. Sempre chama o original.
    unsafe extern "system" fn gancho(a: usize, b: usize, c: usize) -> u64 {
        CHAMADAS.fetch_add(1, Ordering::Relaxed);
        if ATIVO.load(Ordering::Acquire) && b != 0 {
            // pânico dentro de gancho de jogo seria abort: contém.
            let _ = std::panic::catch_unwind(|| tratar(b as u64));
        }
        // SAFETY: o trampolim guarda o prólogo original e volta para dentro da função.
        let original: unsafe extern "system" fn(usize, usize, usize) -> u64 = unsafe { std::mem::transmute(TRAMPOLIM.load(Ordering::Acquire)) };
        unsafe { original(a, b, c) }
    }

    fn tratar(elemento: u64) {
        let mem = crate::win::SelfMem;
        // filtro: 1ª leitura barata (flags + 1º filho) antes do resto
        let Some(cabeca) = mem.bytes(elemento + 0x18, 0x38) else { return };
        if cabeca[(OFF_FLAGS - 0x18) as usize] & FLAG_CRU != 0 {
            return;
        }
        let filho = u64::from_le_bytes(cabeca[(OFF_FILHO - 0x18) as usize..(OFF_FILHO - 0x18) as usize + 8].try_into().unwrap());
        if filho == 0 {
            return;
        }
        let Some(lista) = forma_pausa(&mem, elemento) else {
            abas_fonte(&mem, elemento);
            despejo_mapa(&mem, elemento);
            return;
        };
        LISTAS.fetch_add(1, Ordering::Relaxed);
        PAUSA_VISTA_MS.store(agora_ms(), Ordering::Release);
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(st) = g.as_mut() else { return };
        let novo = !st.vistos.contains(&elemento);
        if novo && st.vistos.len() < 3 {
            st.vistos.push(elemento);
            let texto = despejo_fonte(&mem, &lista);
            let n = st.vistos.len();
            st.log.push(format!("esc: lista de pausa VISTA no parser (no {elemento:#x}); despejo em sixm-out-esc-fonte-{n}.txt"));
            st.arquivos.push((format!("sixm-out-esc-fonte-{n}.txt"), texto));
        }
        // v101c: cada abertura do ESC monta uma lista nova; corta cada uma (antes so a primeira).
        if !st.cfg.acao || st.cortado == elemento {
            return;
        }
        let valores: [Vec<Valor>; 6] = std::array::from_fn(|i| valores_da_linha(&mem, lista.linhas[i]));
        let manter = match escolher(&valores, &st.cfg) {
            Ok(m) => m,
            Err(e) => {
                st.recusas += 1;
                if st.recusas <= 3 {
                    st.log.push(format!("esc: RECUSADO, nada mexido: {e}"));
                }
                return;
            }
        };
        let w = match plano(&mem, &lista, &manter) {
            Ok(w) => w,
            Err(e) => {
                st.log.push(format!("esc: RECUSADO ao montar o plano: {e}"));
                return;
            }
        };
        // Guarda (v96c): sem o arquivo gravado, não corta. Se o jogo cair logo depois, o arquivo fica e a próxima abertura
        // desliga a ação sozinha (win.rs).
        match &st.guarda {
            Some(p) if std::fs::write(p, b"corte do ESC em andamento; se este arquivo existe ao abrir, o jogo caiu logo depois do corte\n").is_ok() => {}
            _ => {
                st.log.push("esc: RECUSADO, nao deu para gravar o arquivo de guarda contra crash".into());
                return;
            }
        }
        for e in &w {
            if mem.u64(e.addr) != Some(e.antigo) {
                st.log.push(format!("esc: RECUSADO, {:#x} mudou durante o plano", e.addr));
                return;
            }
        }
        // As escritas da lista anterior eram de uma lista que o jogo ja jogou fora: nao devolver nelas.
        st.aplicados.clear();
        for e in &w {
            if !escrever_u64(e.addr, e.novo) {
                st.log.push(format!("esc: escrita em {:#x} falhou; devolvendo o que ja foi escrito", e.addr));
                let feitos = std::mem::take(&mut st.aplicados);
                for f in feitos.iter().rev() {
                    escrever_u64(f.addr, f.antigo);
                }
                return;
            }
            st.aplicados.push(e.clone());
        }
        st.cortado = elemento;
        st.corte = Some(std::time::Instant::now());
        st.log.push(format!("esc: lista de pausa reduzida: linhas mantidas {manter:?}; {} escrita(s) de ponteiro", w.len()));
    }

    /// v96c medição do mapa: depois que a lista do ESC aparece, por 60 s, despeja (só leitura) até 24 outras listas
    /// parseadas (o app do mapa abre a partir do ESC: abas BRIEF/PROGRESSO, dinheiro). Só com `menu_esc_medir = 1`.
    static PAUSA_VISTA_MS: AtomicU64 = AtomicU64::new(0);
    static INICIO: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    const MAPA_JANELA_MS: u64 = 60_000;
    const MAPA_MAX: usize = 120;
    const MAPA_ATRASO_MS: u64 = 1500;

    fn agora_ms() -> u64 {
        INICIO.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
    }

    fn despejo_mapa(mem: &dyn Mem, elemento: u64) {
        let vista = PAUSA_VISTA_MS.load(Ordering::Acquire);
        // v98c: as listas dos primeiros 1,5 s são do próprio ESC (v97c: as 24 saíram em 10 ms); o mapa abre depois.
        let dt = agora_ms().saturating_sub(vista);
        if vista == 0 || dt < MAPA_ATRASO_MS || dt > MAPA_JANELA_MS {
            return;
        }
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(st) = g.as_mut() else { return };
        if !st.cfg.medir || st.mapa_vistos.len() >= MAPA_MAX || st.mapa_vistos.contains(&elemento) {
            return;
        }
        st.mapa_vistos.push(elemento);
        let n = st.mapa_vistos.len();
        let mut t = format!("# esc/mapa: lista parseada {} ms depois do ESC, no {elemento:#x}, contagem +0x60 = {:?}\n", agora_ms() - vista, mem.u32(elemento + OFF_CONTAGEM));
        for (prof, no, attrs) in subarvore(mem, elemento, PROF_MAX, 200) {
            t.push_str(&linha_no(mem, prof, no, &attrs));
        }
        st.log.push(format!("esc: lista do mapa {n} despejada em sixm-out-mapa-{n}.txt"));
        st.arquivos.push((format!("sixm-out-mapa-{n}.txt"), t));
    }

    /// v126: com o menu de pausa aberto e depois da lista do ESC, todo nó-fonte com forma de barra de abas é registrado (log + arquivo);
    /// com `menu_esc_mapa_so_map_v2 = 1` e `menu_esc_abas_fonte` batendo, corta as outras abas ANTES do parser (mesmo jeito do ESC).
    fn abas_fonte(mem: &dyn Mem, elemento: u64) {
        if !MENU_ABERTO.load(Ordering::Acquire) || PAUSA_VISTA_MS.load(Ordering::Acquire) == 0 {
            return;
        }
        // v127: lista compacta de TUDO o que o parser lê com o menu aberto (o despejo `sixm-out-mapa-N` para em 40 e no v125 encheu em
        // 3 ms com a máquina de estados do app do mapa, antes do layout das abas).
        if ASSINATURAS_N.load(Ordering::Relaxed) < ASSINATURAS_MAX {
            if let Some(a) = assinatura(mem, elemento) {
                let ms = agora_ms().saturating_sub(PAUSA_VISTA_MS.load(Ordering::Acquire));
                if let Ok(mut v) = ASSINATURAS.lock() {
                    v.push(format!("+{ms} ms {a}"));
                    ASSINATURAS_N.store(v.len(), Ordering::Relaxed);
                }
            }
        }
        if !MAPA_APP.load(Ordering::Acquire) && tem_chave(mem, elemento, CHAVE_APP_MAPA) {
            MAPA_APP.store(true, Ordering::Release);
            if let Ok(mut g) = ESTADO.lock() {
                if let Some(st) = g.as_mut() {
                    st.log.push(format!("esc: app do mapa abrindo (key=\"{CHAVE_APP_MAPA}\" no {elemento:#x})"));
                }
            }
        }
        if MAPA_APP.load(Ordering::Acquire) {
            if let Some((f, manter)) = barra_icones(mem, elemento) {
                cortar_icones(mem, elemento, &f, &manter);
                return;
            }
        }
        if let Some(f) = barra_de_abas(mem, elemento) {
            // uma barra por abertura do mapa: depois dela a marca é apagada (voltar ao ESC e abrir outra tela com abas não corta nada)
            cortar_barra(mem, elemento, &f, MAPA_APP.swap(false, Ordering::AcqRel));
            return;
        }
        let Some(c) = candidato_abas(mem, elemento) else { return };
        let Ok(mut g) = ESTADO.try_lock() else { return };
        let Some(st) = g.as_mut() else { return };
        if !st.abas_vistos.contains(&elemento) && st.abas_vistos.len() < 16 {
            st.abas_vistos.push(elemento);
            let k = st.abas_vistos.len();
            st.log.push(format!(
                "esc: abas FONTE candidata {k}: no {elemento:#x} com {} filhos (nos por filho {:?}) -> menu_esc_abas_fonte = {:#010x}/{}/{}; contagem +0x60 = {:?}",
                c.filhos.len(),
                c.tamanhos,
                c.hash,
                c.filhos.len(),
                c.tamanho,
                mem.u32(elemento + OFF_CONTAGEM)
            ));
            let mut t = format!("# abas: fonte candidata {k} no {elemento:#x} hash {:#010x} filhos {:x?} (hash dos filhos {:#010x})\n", c.hash, c.filhos, c.hash_filho);
            for (prof, no, attrs) in subarvore(mem, elemento, 9, 800) {
            t.push_str(&linha_no(mem, prof, no, &attrs));
            }
            st.arquivos.push((format!("sixm-out-abas-fonte-{k}.txt"), t));
        }
        if !st.cfg.abas_v2 {
            return;
        }
        if !casa_fonte(&c, st.cfg.abas_fonte) {
            if st.cfg.abas_fonte.is_none() && st.abas_cortes == 0 {
                st.abas_cortes = u32::MAX;
                st.log.push("esc: abas: candidatas genericas so sao cortadas com menu_esc_abas_fonte (a barra rage__fwuiTabItemControl e cortada sozinha)".into());
            }
            return;
        }
        let manter = st.cfg.abas_manter;
        if manter >= c.filhos.len() {
            st.log.push(format!("esc: abas: RECUSADO, menu_esc_abas_manter = {manter} mas a fonte tem {} abas", c.filhos.len()));
            return;
        }
        aplicar_corte(st, mem, elemento, &c.filhos, manter);
    }

    /// v128: a barra de abas do mapa na fonte (filhos `rage__fwuiTabItemControl`): registra e, com `menu_esc_mapa_so_map_v2` (padrão
    /// ligado), deixa só a aba do MAP antes do parser criar os widgets (mesmo corte do ESC). Espera o lock (é raro: 1 vez por abertura do mapa).
    /// v129: tira da fonte os 2 `UIIcon` (Tab e Q) da barra do mapa, mesmo corte do ESC (encadeamento + contagem antes do parser).
    fn cortar_icones(mem: &dyn Mem, elemento: u64, f: &[u64], manter: &[usize]) {
        let Ok(mut g) = ESTADO.lock() else { return };
        let Some(st) = g.as_mut() else { return };
        st.log.push(format!("esc: icones Tab/Q da barra do mapa na FONTE: no {elemento:#x}, {} filhos, mantenho {manter:?}", f.len()));
        if !st.cfg.sem_icones {
            st.log.push("esc: icones: corte desligado (menu_esc_abas_icones = 0)".into());
            return;
        }
        let w = match plano_corte(mem, elemento, f, manter) {
            Ok(w) => w,
            Err(e) => {
                st.log.push(format!("esc: icones: RECUSADO ao montar o corte: {e}"));
                return;
            }
        };
        let Some(p) = st.icones_guarda.clone() else {
            st.log.push("esc: icones: RECUSADO, sem arquivo de guarda".into());
            return;
        };
        if std::fs::write(&p, b"icones Tab/Q cortados na fonte agora; se existe ao abrir, o jogo caiu logo depois\n").is_err() {
            st.log.push("esc: icones: RECUSADO, sem arquivo de guarda".into());
            return;
        }
        if escrever_todas(&w, mem) {
            st.icones_corte = Some(std::time::Instant::now());
            st.log.push(format!("esc: icones Tab/Q cortados NA FONTE ({} escrita(s))", w.len()));
        } else {
            st.log.push("esc: icones: escrita falhou ou a fonte mudou; desfeito".into());
        }
    }

    /// Confere os valores antigos e escreve; desfaz tudo se uma escrita falhar.
    fn escrever_todas(w: &[Escrita], mem: &dyn Mem) -> bool {
        if w.iter().any(|e| mem.u64(e.addr) != Some(e.antigo)) {
            return false;
        }
        let mut feitos: Vec<&Escrita> = Vec::new();
        for e in w {
            if !escrever_u64(e.addr, e.novo) {
                for x in feitos.iter().rev() {
                    escrever_u64(x.addr, x.antigo);
                }
                return false;
            }
            feitos.push(e);
        }
        true
    }

    fn cortar_barra(mem: &dyn Mem, elemento: u64, f: &[u64], do_mapa: bool) {
        let marcas: Vec<_> = f.iter().map(|a| marcas_da_aba(mem, *a)).collect();
        let Ok(mut g) = ESTADO.lock() else { return };
        let Some(st) = g.as_mut() else { return };
        st.barras += 1;
        let k = st.barras;
        st.log.push(format!("esc: barra de abas do mapa na FONTE: no {elemento:#x}, {} abas {TIPO_ABA} (vez {k})", f.len()));
        if k <= 4 {
            let mut t = format!("# barra de abas do mapa na fonte, no {elemento:#x}, abas {f:x?}\n");
            for (i, (tx, dw)) in marcas.iter().enumerate() {
                t.push_str(&format!("# aba {i}: textos {tx:?} dwords {dw:08x?}\n"));
            }
            for (prof, no, attrs) in subarvore(mem, elemento, 9, 800) {
                t.push_str(&linha_no(mem, prof, no, &attrs));
            }
            st.arquivos.push((format!("sixm-out-abas-barra-{k}.txt"), t));
        }
        if !st.cfg.abas_v2 {
            st.log.push("esc: abas: corte desligado (menu_esc_mapa_so_map_v2 = 0); as abas ficam".into());
            return;
        }
        if !do_mapa {
            st.log.push(format!("esc: abas: barra vista SEM o app do mapa abrindo antes (key={CHAVE_APP_MAPA}); nao corto (outra tela com abas?)"));
            return;
        }
        let (manter, motivo) = escolher_aba(&marcas, st.cfg.abas_manter);
        if manter >= f.len() {
            st.log.push(format!("esc: abas: RECUSADO, aba {manter} nao existe (a barra tem {})", f.len()));
            return;
        }
        st.log.push(format!("esc: abas: mantenho a aba {manter} ({motivo}); as outras ficam escondidas (a barra continua com {} abas)", f.len()));
        match plano_esconder(mem, f, manter) {
            Ok(w) => aplicar_escritas(st, mem, w, &format!("abas do mapa ESCONDIDAS na fonte: so a aba {manter} de {} aparece (no {elemento:#x}", f.len())),
            Err(e) => st.log.push(format!("esc: abas: RECUSADO ao montar o esconder: {e}")),
        }
    }

    fn aplicar_corte(st: &mut Estado, mem: &dyn Mem, elemento: u64, f: &[u64], manter: usize) {
        let w = match plano_corte(mem, elemento, f, &[manter]) {
            Ok(w) => w,
            Err(e) => {
                st.log.push(format!("esc: abas: RECUSADO ao montar o corte: {e}"));
                return;
            }
        };
        aplicar_escritas(st, mem, w, &format!("abas do mapa cortadas NA FONTE: ficou so a aba {manter} de {} (no {elemento:#x}", f.len()));
    }

    fn aplicar_escritas(st: &mut Estado, mem: &dyn Mem, w: Vec<Escrita>, msg: &str) {
        match &st.abas_guarda {
            Some(p) if std::fs::write(p, b"abas do mapa cortadas na fonte agora; se existe ao abrir, o jogo caiu logo depois\n").is_ok() => {}
            _ => {
                st.log.push("esc: abas: RECUSADO, sem arquivo de guarda".into());
                return;
            }
        }
        if w.iter().any(|e| mem.u64(e.addr) != Some(e.antigo)) {
            st.log.push("esc: abas: RECUSADO, a fonte mudou durante o plano".into());
            return;
        }
        let mut feitos: Vec<&Escrita> = Vec::new();
        for e in &w {
            if !escrever_u64(e.addr, e.novo) {
                for x in feitos.iter().rev() {
                    escrever_u64(x.addr, x.antigo);
                }
                st.log.push(format!("esc: abas: escrita em {:#x} falhou; desfeito", e.addr));
                return;
            }
            feitos.push(e);
        }
        st.abas_cortes = st.abas_cortes.saturating_add(1);
        st.abas_corte = Some(std::time::Instant::now());
        st.log.push(format!("esc: {msg}, {} escrita(s))", w.len()));
    }

    fn escrever_u64(addr: u64, v: u64) -> bool {
        let b = v.to_le_bytes();
        let mut w = 0usize;
        // SAFETY: WriteProcessMemory valida o destino; o endereço acabou de ser lido com sucesso.
        let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), addr as *mut c_void, b.as_ptr().cast(), 8, &mut w) };
        ok != 0 && w == 8
    }

    pub fn iniciar(cfg: &Config, mem: &dyn Mem, base: u64, guarda: Option<std::path::PathBuf>) -> (bool, Vec<String>) {
        ATIVO.store(false, Ordering::Release);
        let mut linhas = vec![format!(
            "esc: menu_esc_medir {} menu_esc_so_mapa_config {} manter {:08x?} linhas {:?} (experimental, nunca rodou no jogo)",
            cfg.medir as u8, cfg.acao as u8, cfg.manter, cfg.linhas
        )];
        if let Err(e) = conferir(mem, base) {
            linhas.push(format!("esc: PARADO ({e}); nada instalado nem escrito"));
            return (false, linhas);
        }
        if let Ok(mut g) = ESTADO.lock() {
            *g = Some(Estado { cfg: cfg.clone(), aplicados: vec![], cortado: 0, vistos: vec![], recusas: 0, log: vec![], arquivos: vec![], guarda: guarda.clone(), corte: None, mapa_vistos: vec![], abas_vistos: vec![], abas_guarda: guarda.as_ref().map(|g| g.with_file_name(ABAS_GUARDA)), abas_corte: None, abas_cortes: 0, barras: 0, icones_guarda: guarda.as_ref().map(|g| g.with_file_name(ICONES_GUARDA)), icones_corte: None });
        }
        BASE.store(base, Ordering::Release);
        if let Err(e) = instalar(base) {
            linhas.push(format!("esc: PARADO (gancho: {e})"));
            return (false, linhas);
        }
        ATIVO.store(true, Ordering::Release);
        linhas.push("esc: codigo do jogo conferido; gancho no parser de layout instalado (vai ver a lista de pausa quando o ESC abrir)".into());
        (true, linhas)
    }

    fn instalar(base: u64) -> Result<(), String> {
        if INSTALADO.load(Ordering::Acquire) {
            return Ok(());
        }
        let alvo = (base + PARSER as u64) as *mut u8;
        let orig = prologo();
        // SAFETY: lê o prólogo dentro da imagem validada.
        let vivo = unsafe { std::slice::from_raw_parts(alvo, PROLOGO) };
        if vivo != orig.as_slice() {
            return Err("prologo do parser mudou (outro gancho?)".into());
        }
        // SAFETY: página executável própria para o trampolim.
        let tramp = unsafe { VirtualAlloc(std::ptr::null_mut(), 0x1000, 0x3000, 0x40) } as *mut u8;
        if tramp.is_null() {
            return Err("VirtualAlloc do trampolim falhou".into());
        }
        // SAFETY: `tramp` tem 0x1000 bytes; copia 19 + 14 bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(orig.as_ptr(), tramp, PROLOGO);
            let volta = abs_jump(alvo as u64 + PROLOGO as u64);
            std::ptr::copy_nonoverlapping(volta.as_ptr(), tramp.add(PROLOGO), PATCH);
        }
        TRAMPOLIM.store(tramp as usize, Ordering::Release);
        escrever_codigo(alvo, &abs_jump(gancho as *const () as usize as u64))?;
        INSTALADO.store(true, Ordering::Release);
        Ok(())
    }

    fn tirar() -> Result<(), String> {
        if !INSTALADO.load(Ordering::Acquire) {
            return Ok(());
        }
        let alvo = (BASE.load(Ordering::Acquire) + PARSER as u64) as *mut u8;
        let orig = prologo();
        escrever_codigo(alvo, &orig[..PATCH])?;
        INSTALADO.store(false, Ordering::Release);
        Ok(())
    }

    /// Troca os primeiros bytes com as outras threads suspensas e nenhuma executando nos 19 primeiros bytes.
    fn escrever_codigo(alvo: *mut u8, patch: &[u8]) -> Result<(), String> {
        let (pid, eu) = unsafe { (GetCurrentProcessId(), GetCurrentThreadId()) };
        let mut handles: Vec<*mut c_void> = Vec::with_capacity(4096);
        unsafe {
            let snap = CreateToolhelp32Snapshot(4, 0);
            if snap as isize == -1 {
                return Err("snapshot de threads falhou".into());
            }
            let mut e: ThreadEntry32 = std::mem::zeroed();
            e.size = size_of::<ThreadEntry32>() as u32;
            let mut ok = Thread32First(snap, &mut e);
            while ok != 0 && handles.len() < handles.capacity() {
                if e.owner_process_id == pid && e.thread_id != eu {
                    let h = OpenThread(0x0002 | 0x0008, 0, e.thread_id);
                    if !h.is_null() {
                        handles.push(h);
                    }
                }
                ok = Thread32Next(snap, &mut e);
            }
            CloseHandle(snap);
        }
        let (lo, hi) = (alvo as u64, alvo as u64 + PROLOGO as u64);
        let mut feito = false;
        let mut sem_protecao = false;
        for _ in 0..50 {
            let mut dentro = false;
            // SAFETY: handles válidos; nada aloca enquanto as threads estão suspensas.
            unsafe {
                for &h in &handles {
                    SuspendThread(h);
                }
                let mut ctx: Context = std::mem::zeroed();
                for &h in &handles {
                    ctx.0[CONTEXT_FLAGS_OFF..CONTEXT_FLAGS_OFF + 4].copy_from_slice(&CONTEXT_CONTROL.to_le_bytes());
                    if GetThreadContext(h, &mut ctx) != 0 {
                        let rip = u64::from_le_bytes(ctx.0[CONTEXT_RIP_OFF..CONTEXT_RIP_OFF + 8].try_into().unwrap());
                        if rip >= lo && rip < hi {
                            dentro = true;
                        }
                    }
                }
                if !dentro {
                    let mut velho = 0u32;
                    if VirtualProtect(alvo.cast(), patch.len(), 0x40, &mut velho) != 0 {
                        std::ptr::copy_nonoverlapping(patch.as_ptr(), alvo, patch.len());
                        let mut x = 0u32;
                        VirtualProtect(alvo.cast(), patch.len(), velho, &mut x);
                        FlushInstructionCache(GetCurrentProcess(), alvo.cast(), patch.len());
                        feito = true;
                    } else {
                        sem_protecao = true;
                    }
                }
                for &h in &handles {
                    ResumeThread(h);
                }
            }
            if feito || sem_protecao {
                break;
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        for h in handles {
            unsafe { CloseHandle(h) };
        }
        if feito {
            Ok(())
        } else if sem_protecao {
            Err("VirtualProtect no parser falhou".into())
        } else {
            Err("uma thread estava no prologo do parser em todas as tentativas".into())
        }
    }

    /// Linhas de log e arquivos (nome, texto) pendentes. Chamado do laço principal.
    pub fn drenar() -> (Vec<String>, Vec<(String, String)>) {
        match ESTADO.try_lock() {
            Ok(mut g) => match g.as_mut() {
                Some(s) => {
                    if let (Some(t), Some(p)) = (s.corte, &s.guarda) {
                        if t.elapsed() >= std::time::Duration::from_secs(GUARDA_SEGUNDOS) {
                            let _ = std::fs::remove_file(p);
                            s.corte = None;
                            s.log.push(format!("esc: o jogo seguiu {GUARDA_SEGUNDOS} s depois do corte; guarda apagada"));
                        }
                    }
                    if let (Some(t), Some(p)) = (s.icones_corte, &s.icones_guarda) {
                        if t.elapsed() >= std::time::Duration::from_secs(GUARDA_MAPA_SEGUNDOS) {
                            let _ = std::fs::remove_file(p);
                            s.icones_corte = None;
                            s.log.push(format!("esc: icones: o jogo seguiu {GUARDA_MAPA_SEGUNDOS} s depois do corte; guarda apagada"));
                        }
                    }
                    if let (Some(t), Some(p)) = (s.abas_corte, &s.abas_guarda) {
                        if t.elapsed() >= std::time::Duration::from_secs(GUARDA_MAPA_SEGUNDOS) {
                            let _ = std::fs::remove_file(p);
                            s.abas_corte = None;
                            s.log.push(format!("esc: abas: o jogo seguiu {GUARDA_MAPA_SEGUNDOS} s depois do corte; guarda apagada"));
                        }
                    }
                    (std::mem::take(&mut s.log), std::mem::take(&mut s.arquivos))
                }
                None => (vec![], vec![]),
            },
            Err(_) => (vec![], vec![]),
        }
    }

    /// v101c: quantas vezes a lista de pausa (ESC) já foi vista no parser.
    pub fn listas_vistas() -> u64 {
        LISTAS.load(Ordering::Relaxed)
    }

    pub fn estado_texto() -> String {
        let ap = ESTADO.try_lock().ok().and_then(|g| g.as_ref().map(|s| s.aplicados.len())).unwrap_or(0);
        format!(
            "esc: gancho {} ativo {} chamadas do parser {} listas de pausa vistas {} escritas ativas {}",
            INSTALADO.load(Ordering::Relaxed),
            ATIVO.load(Ordering::Relaxed),
            CHAMADAS.load(Ordering::Relaxed),
            LISTAS.load(Ordering::Relaxed),
            ap
        )
    }

    /// Devolve os ponteiros que escrevemos (só os que ainda valem o que escrevemos).
    pub fn devolver() -> Vec<String> {
        let mut out = Vec::new();
        let Ok(mut g) = ESTADO.lock() else { return out };
        let Some(s) = g.as_mut() else { return out };
        let mem = crate::win::SelfMem;
        let feitos = std::mem::take(&mut s.aplicados);
        for e in feitos.iter().rev() {
            if mem.u64(e.addr) == Some(e.novo) && escrever_u64(e.addr, e.antigo) {
                out.push(format!("esc: ponteiro em {:#x} devolvido", e.addr));
            } else {
                out.push(format!("esc: ponteiro em {:#x} NAO devolvido (memoria mudou ou ilegivel)", e.addr));
            }
        }
        out
    }

    /// Reload: para de agir, devolve ponteiros e tira o gancho.
    pub fn desligar() -> Vec<String> {
        ATIVO.store(false, Ordering::Release);
        if !INSTALADO.load(Ordering::Acquire) && ESTADO.lock().map(|g| g.is_none()).unwrap_or(true) {
            return vec![];
        }
        let mut out = vec![estado_texto()];
        out.extend(devolver());
        match tirar() {
            Ok(()) => out.push("esc: gancho do parser removido".into()),
            Err(e) => out.push(format!("esc: NAO consegui tirar o gancho do parser ({e})")),
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    const BASE: u64 = 0x1_4000_0000;

    /// Constrói uma fonte falsa: nó 0x10000 com 7 filhos (6 linhas + pilha), tudo em um bloco só.
    struct Fonte {
        m: FakeMem,
        no: u64,
        linhas: Vec<u64>,
        pilha: u64,
    }

    fn put_cstr(m: &mut FakeMem, addr: u64, s: &str) {
        let mut v = s.as_bytes().to_vec();
        v.push(0);
        m.put(addr, v);
    }

    /// Escreve um nó em `addr` com `attrs` e filhos já criados. Strings ficam em 0x90000+.
    fn no(m: &mut FakeMem, addr: u64, attrs: &[(&str, Valor)], filho: u64, irmao: u64, str_ptr: &mut u64) {
        let mut raw = vec![0u8; 0x68];
        raw[0x60..0x64].copy_from_slice(&7u32.to_le_bytes());
        raw[0x30..0x38].copy_from_slice(&irmao.to_le_bytes());
        raw[0x48..0x50].copy_from_slice(&filho.to_le_bytes());
        raw[0x10..0x12].copy_from_slice(&(attrs.len() as u16).to_le_bytes());
        let vet = *str_ptr;
        *str_ptr += 0x100;
        raw[8..16].copy_from_slice(&vet.to_le_bytes());
        m.put(addr, raw);
        let mut ent = vec![0u8; attrs.len().max(1) * 0x18];
        for (i, (nome, v)) in attrs.iter().enumerate() {
            let np = *str_ptr;
            *str_ptr += 0x40;
            put_cstr(m, np, nome);
            ent[i * 0x18..i * 0x18 + 8].copy_from_slice(&np.to_le_bytes());
            match v {
                Valor::Texto(s) => {
                    let vp = *str_ptr;
                    *str_ptr += 0x80;
                    put_cstr(m, vp, s);
                    ent[i * 0x18 + 8..i * 0x18 + 16].copy_from_slice(&vp.to_le_bytes());
                    ent[i * 0x18 + 16] = 0;
                }
                Valor::Dword(d) => {
                    ent[i * 0x18 + 8..i * 0x18 + 12].copy_from_slice(&d.to_le_bytes());
                    ent[i * 0x18 + 16] = 1;
                }
                Valor::Outro(k, x) => {
                    ent[i * 0x18 + 8..i * 0x18 + 16].copy_from_slice(&x.to_le_bytes());
                    ent[i * 0x18 + 16] = *k;
                }
            }
        }
        m.put(vet, ent);
    }

    /// Executa `f` e faz o que ele escreveu valer por cima do que já existia.
    fn sobrepor(m: &mut FakeMem, f: impl FnOnce(&mut FakeMem)) {
        let antes = m.regions.len();
        f(m);
        let novas = m.regions.split_off(antes);
        for (i, r) in novas.into_iter().enumerate() {
            m.regions.insert(i, r);
        }
    }

    fn fonte(map_hash: u32, cfg_hash: u32) -> Fonte {
        fonte_tipo(map_hash, cfg_hash, TIPO_PILHA)
    }

    fn fonte_tipo(map_hash: u32, cfg_hash: u32, tipo_pilha: &str) -> Fonte {
        let mut m = FakeMem::default();
        let mut sp = 0x90000u64;
        let no_pai = 0x10000u64;
        let linhas: Vec<u64> = (0..6).map(|i| 0x20000 + i * 0x1000).collect();
        let pilha = 0x30000u64;
        // folhas das linhas
        for (i, l) in linhas.iter().enumerate() {
            let folha = l + 0x800;
            let h = match i {
                0 => map_hash,
                5 => cfg_hash,
                _ => 0x1111_0000 + i as u32,
            };
            let irmao = if i < 5 { linhas[i + 1] } else { pilha };
            let sel = l + 0x900;
            no(&mut m, sel, &[("type", Valor::Texto(TIPO_SELECIONAVEL.into()))], 0, 0, &mut sp);
            no(&mut m, folha, &[("label", Valor::Dword(h))], 0, sel, &mut sp);
            no(&mut m, *l, &[("type", Valor::Texto(TIPO_LINHA.into()))], folha, irmao, &mut sp);
        }
        let folha_p = pilha + 0x800;
        no(&mut m, folha_p, &[], 0, 0, &mut sp);
        no(&mut m, pilha, &[("type", Valor::Texto(tipo_pilha.into()))], folha_p, 0, &mut sp);
        no(&mut m, no_pai, &[], linhas[0], 0, &mut sp);
        Fonte { m, no: no_pai, linhas, pilha }
    }

    #[test]
    fn acha_a_lista_de_pausa() {
        let f = fonte(HASH_APP_MAPA, HASH_CONFIG);
        let l = forma_pausa(&f.m, f.no).expect("forma");
        assert_eq!(l.linhas.to_vec(), f.linhas);
        assert_eq!(l.pilha, f.pilha);
        assert!(forma_pausa(&f.m, f.linhas[0]).is_none());
        assert!(forma_pausa(&f.m, 0).is_none());
    }

    #[test]
    fn nao_confunde_outra_lista_de_7() {
        // 7 filhos, mas o 7º não é o painel de pilha: não é a lista de pausa
        let f = fonte_tipo(HASH_APP_MAPA, HASH_CONFIG, "rage__fwuiRow");
        assert!(forma_pausa(&f.m, f.no).is_none());
    }

    #[test]
    fn layout_de_7_filhos_que_nao_e_menu_e_recusado() {
        // fonte-1 de 16/12: 7 filhos e o 7º é o painel de pilha, mas as linhas são UIRectangle/UIImage/grid, não itens selecionáveis.
        let mut f = fonte(HASH_APP_MAPA, HASH_CONFIG);
        let mut sp = 0xA0000u64;
        let irmao = f.m.u64(f.linhas[2] + OFF_IRMAO).unwrap();
        let filho = f.m.u64(f.linhas[2] + OFF_FILHO).unwrap();
        let l2 = f.linhas[2];
        sobrepor(&mut f.m, |m| no(m, l2, &[("type", Valor::Texto("UIImage".into()))], filho, irmao, &mut sp));
        assert!(forma_pausa(&f.m, f.no).is_none());
    }

    #[test]
    fn linha_sem_selecionavel_e_recusada() {
        let mut f = fonte(HASH_APP_MAPA, HASH_CONFIG);
        let mut sp = 0xA0000u64;
        let irmao = f.m.u64(f.linhas[4] + OFF_IRMAO).unwrap();
        let folha = f.linhas[4] + 0x800;
        let l4 = f.linhas[4];
        sobrepor(&mut f.m, |m| {
            no(m, folha, &[("label", Valor::Dword(1))], 0, 0, &mut sp);
            no(m, l4, &[("type", Valor::Texto(TIPO_LINHA.into()))], folha, irmao, &mut sp);
        });
        assert!(forma_pausa(&f.m, f.no).is_none());
    }

    #[test]
    fn array_cru_nao_e_lista() {
        let mut f = fonte(HASH_APP_MAPA, HASH_CONFIG);
        let mut flags = f.m.bytes(f.no, 0x60).unwrap();
        flags[0x1A] = FLAG_CRU;
        f.m.put_front(f.no, flags);
        assert!(forma_pausa(&f.m, f.no).is_none());
    }

    #[test]
    fn despejo_tem_atributos() {
        let f = fonte(HASH_APP_MAPA, HASH_CONFIG);
        let l = forma_pausa(&f.m, f.no).unwrap();
        let t = despejo_fonte(&f.m, &l);
        assert!(t.contains("label=0x8646b488"), "{t}");
        assert!(t.contains("label=0x2226fb22"));
        assert!(t.contains("type=\"rage__fwuiStackPanel\""));
    }

    fn valores(f: &Fonte) -> [Vec<Valor>; 6] {
        let l = forma_pausa(&f.m, f.no).unwrap();
        std::array::from_fn(|i| valores_da_linha(&f.m, l.linhas[i]))
    }

    #[test]
    fn escolhe_mapa_e_config_por_hash() {
        let f = fonte(HASH_APP_MAPA, HASH_CONFIG);
        assert_eq!(escolher(&valores(&f), &Config::default()).unwrap(), vec![0, 5]);
    }

    #[test]
    fn recusa_sem_hash_conhecido() {
        let f = fonte(0xDEAD_BEEF, HASH_CONFIG);
        let e = escolher(&valores(&f), &Config::default()).unwrap_err();
        assert!(e.contains("Mapa"), "{e}");
        let mut c = Config::default();
        c.set("menu_esc_manter", "0xDEADBEEF");
        assert_eq!(escolher(&valores(&f), &c).unwrap(), vec![0, 5]);
        let g = fonte(HASH_APP_MAPA, 0x1234);
        assert!(escolher(&valores(&g), &Config::default()).unwrap_err().contains("Configuracoes"));
    }

    #[test]
    fn hash_do_app_mapa_e_joaat_de_map() {
        assert_eq!(crate::cru::joaat("map"), HASH_APP_MAPA);
        assert_eq!(crate::cru::joaat("settings"), HASH_APP_CONFIG);
        // texto "map" / "settings" na fonte também casa (o jogo pode guardar o nome em vez do hash)
        let mut f = fonte(0x1, 0x2);
        let mut v = valores(&f);
        v[2].push(Valor::Texto("map".into()));
        v[5].push(Valor::Texto("settings".into()));
        assert_eq!(escolher(&v, &Config::default()).unwrap(), vec![2, 5]);
        // "map" em duas linhas: ambíguo, recusa
        v[3].push(Valor::Texto("MAP".into()));
        assert!(escolher(&v, &Config::default()).unwrap_err().contains("exatamente 1"));
        f.no = 0;
    }

    #[test]
    fn abas_plano_confere() {
        let mut m = crate::mem::FakeMem::default();
        let base = 0x1_4000_0000u64;
        let dono = 0x2000_0000u64;
        m.put_u64(dono, base + VT_ABA_A as u64);
        m.put(dono + OFF_W_N, 3u32.to_le_bytes().to_vec());
        m.put_u64(dono + OFF_W_VET, 0x3000_0000);
        assert_eq!(plano_abas(&m, base, dono, 0x3000_0000), Ok(dono + OFF_W_N));
        assert!(plano_abas(&m, base, dono, 0x3000_0008).is_err());
        let mut m1 = crate::mem::FakeMem::default();
        m1.put_u64(dono, base + VT_ABA_A as u64);
        m1.put(dono + OFF_W_N, 1u32.to_le_bytes().to_vec());
        m1.put_u64(dono + OFF_W_VET, 0x3000_0000);
        assert!(plano_abas(&m1, base, dono, 0x3000_0000).is_err());
    }

    fn no_simples(m: &mut FakeMem, addr: u64, hash: u32, n: u32, filho: u64, irmao: u64) {
        let mut raw = vec![0u8; 0x68];
        raw[0x20..0x24].copy_from_slice(&hash.to_le_bytes());
        raw[0x30..0x38].copy_from_slice(&irmao.to_le_bytes());
        raw[0x48..0x50].copy_from_slice(&filho.to_le_bytes());
        raw[0x60..0x64].copy_from_slice(&n.to_le_bytes());
        m.put(addr, raw);
    }

    /// Fonte com `n` abas iguais (cada uma com 6 folhas encadeadas = 7 nós).
    fn fonte_de_abas(n: usize) -> (FakeMem, u64, Vec<u64>) {
        let mut m = FakeMem::default();
        let raiz = 0x2000_0000u64;
        let abas: Vec<u64> = (0..n as u64).map(|i| 0x2000_1000 + i * 0x1000).collect();
        no_simples(&mut m, raiz, 0xAAAA_0001, n as u32, abas[0], 0);
        for (i, a) in abas.iter().enumerate() {
            let prox = abas.get(i + 1).copied().unwrap_or(0);
            let folhas: Vec<u64> = (0..6u64).map(|k| a + 0x100 + k * 0x80).collect();
            no_simples(&mut m, *a, 0xBBBB_0002, 6, folhas[0], prox);
            for (k, f) in folhas.iter().enumerate() {
                no_simples(&mut m, *f, 0xCCCC_0000 + k as u32, 0, 0, folhas.get(k + 1).copied().unwrap_or(0));
            }
        }
        (m, raiz, abas)
    }

    /// Barra como no v126c: nó com +0x60 = n e n filhos `type = rage__fwuiTabItemControl`.
    fn barra(n: usize, tipo: &str) -> (FakeMem, u64, Vec<u64>) {
        let mut m = FakeMem::default();
        let mut sp = 0x6000_0000u64;
        let raiz = 0x2000_0000u64;
        let abas: Vec<u64> = (0..n as u64).map(|i| 0x2000_1000 + i * 0x1000).collect();
        no(&mut m, raiz, &[], abas[0], 0, &mut sp);
        let mut raw = m.bytes(raiz, 0x68).unwrap();
        raw[0x60..0x64].copy_from_slice(&(n as u32).to_le_bytes());
        m.put_front(raiz, raw);
        for (i, a) in abas.iter().enumerate() {
            let prox = abas.get(i + 1).copied().unwrap_or(0);
            no(&mut m, *a, &[("type", Valor::Texto(tipo.into()))], 0, prox, &mut sp);
        }
        (m, raiz, abas)
    }

    #[test]
    fn barra_de_abas_pelo_tipo_e_corte() {
        let (m, raiz, abas) = barra(4, TIPO_ABA);
        assert_eq!(barra_de_abas(&m, raiz), Some(abas.clone()));
        let w = plano_corte(&m, raiz, &abas, &[1]).unwrap();
        assert_eq!(w[0], Escrita { addr: raiz + OFF_FILHO, antigo: abas[0], novo: abas[1] });
        assert_eq!(w[1].novo & 0xFFFF_FFFF, 1);
        let (m2, raiz2, _) = barra(4, "rage__fwuiGrid");
        assert_eq!(barra_de_abas(&m2, raiz2), None, "outro tipo nao e a barra");
        // contagem +0x60 diferente do encadeamento: nao e a barra
        let mut m3 = FakeMem::default();
        let (mb, rb, _) = barra(3, TIPO_ABA);
        m3.regions = mb.regions;
        let mut raw = m3.bytes(rb, 0x68).unwrap();
        raw[0x60..0x64].copy_from_slice(&5u32.to_le_bytes());
        m3.put_front(rb, raw);
        assert_eq!(barra_de_abas(&m3, rb), None);
    }

    fn por(m: &mut FakeMem, addr: u64, off: usize, v: &[u8]) {
        let mut raw = m.bytes(addr, 0x68).unwrap();
        raw[off..off + v.len()].copy_from_slice(v);
        m.put_front(addr, raw);
    }

    /// Barra como a do v127c (`sixm-out-abas-barra-1.txt`): aba -> [props, lista(c5a04dc4) -> Grid -> [params, lista(c5a04dc4) -> [img, painel]]].
    fn barra_real(n: usize) -> (FakeMem, Vec<u64>, Vec<u64>) {
        let mut m = FakeMem::default();
        let mut sp = 0x6000_0000u64;
        let mut abas = vec![];
        let mut listas_grid = vec![];
        for i in 0..n as u64 {
            let b = 0x2000_0000 + i * 0x10_000;
            let (aba, props, la, grid, gp, lg, img, pn) = (b, b + 0x100, b + 0x200, b + 0x300, b + 0x400, b + 0x500, b + 0x600, b + 0x700);
            let prox = if i + 1 < n as u64 { b + 0x10_000 } else { 0 };
            no(&mut m, aba, &[("type", Valor::Texto(TIPO_ABA.into()))], props, prox, &mut sp);
            no(&mut m, props, &[], 0, la, &mut sp);
            no(&mut m, la, &[], grid, 0, &mut sp);
            no(&mut m, grid, &[("type", Valor::Texto("rage__fwuiGrid".into()))], gp, 0, &mut sp);
            no(&mut m, gp, &[], 0, lg, &mut sp);
            no(&mut m, lg, &[], img, 0, &mut sp);
            no(&mut m, img, &[("type", Valor::Texto("UIImage".into()))], 0, pn, &mut sp);
            no(&mut m, pn, &[("type", Valor::Texto("rage__fwuiPanel".into()))], 0, 0, &mut sp);
            for (a, c) in [(aba, 2u32), (props, 0), (la, 1), (grid, 2), (gp, 0), (lg, 2)] {
                por(&mut m, a, 0x60, &c.to_le_bytes());
            }
            por(&mut m, props, 0x20, &0xe2b5_adb9u32.to_le_bytes());
            por(&mut m, la, 0x20, &HASH_FILHOS.to_le_bytes());
            por(&mut m, gp, 0x20, &0x1ee5_7836u32.to_le_bytes());
            por(&mut m, lg, 0x20, &HASH_FILHOS.to_le_bytes());
            por(&mut m, lg, 0x40, &pn.to_le_bytes());
            abas.push(aba);
            listas_grid.push(lg);
        }
        (m, abas, listas_grid)
    }

    #[test]
    fn icones_tab_q_saem_da_lista_do_grid() {
        let (mut m, abas, _) = barra_real(4);
        let mut sp = 0x7000_0000u64;
        let lista = 0x3000_0000u64;
        let (pilha, ic1, painel, ic2) = (0x3000_1000u64, 0x3000_2000u64, 0x3000_3000u64, 0x3000_4000u64);
        no(&mut m, lista, &[], pilha, 0, &mut sp);
        no(&mut m, pilha, &[("type", Valor::Texto("rage__fwuiStackPanel".into()))], abas[0], ic1, &mut sp);
        no(&mut m, ic1, &[("type", Valor::Texto("UIIcon".into()))], 0, painel, &mut sp);
        no(&mut m, painel, &[("type", Valor::Texto("rage__fwuiPanel".into()))], 0, ic2, &mut sp);
        no(&mut m, ic2, &[("type", Valor::Texto("UIIcon".into()))], 0, 0, &mut sp);
        por(&mut m, lista, 0x20, &HASH_FILHOS.to_le_bytes());
        por(&mut m, lista, 0x60, &4u32.to_le_bytes());
        let (f, manter) = barra_icones(&m, lista).unwrap();
        assert_eq!(f, vec![pilha, ic1, painel, ic2]);
        assert_eq!(manter, vec![0, 2]);
        let w = plano_corte(&m, lista, &f, &manter).unwrap();
        assert!(w.contains(&Escrita { addr: pilha + OFF_IRMAO, antigo: ic1, novo: painel }));
        assert!(w.iter().any(|e| e.addr == lista + OFF_CONTAGEM && e.novo & 0xFFFF_FFFF == 2));
        // sem as abas dentro do StackPanel: nao e a barra do mapa
        por(&mut m, pilha, 0x48, &0u64.to_le_bytes());
        assert!(barra_icones(&m, lista).is_none());
    }

    #[test]
    fn esconder_abas_sem_mudar_a_contagem_da_barra() {
        let (m, abas, lg) = barra_real(4);
        let w = plano_esconder(&m, &abas, 1).unwrap();
        assert_eq!(w.len(), 9, "3 abas x (primeiro, ultimo, contagem)");
        for i in [0usize, 2, 3] {
            assert!(w.contains(&Escrita { addr: lg[i] + OFF_FILHO, antigo: lg[i] + 0x100, novo: 0 }));
            assert!(w.contains(&Escrita { addr: lg[i] + OFF_ULTIMO, antigo: lg[i] + 0x200, novo: 0 }));
            assert!(w.iter().any(|e| e.addr == lg[i] + OFF_CONTAGEM && e.novo & 0xFFFF_FFFF == 0));
        }
        assert!(w.iter().all(|e| !(lg[1]..lg[1] + 0x68).contains(&e.addr)), "o MAP nao e tocado");
        assert!(w.iter().all(|e| !abas.iter().any(|a| (*a..*a + 0x68).contains(&e.addr))), "a barra e as abas nao mudam");
        assert!(plano_esconder(&m, &abas, 4).is_err());
        // conteudo que nao e Grid: recusa
        let (mut m2, abas2, _) = barra_real(2);
        let (grid0, img0) = (abas2[0] + 0x300, abas2[0] + 0x600);
        let attrs_img = m2.bytes(img0, 0x18).unwrap();
        por(&mut m2, grid0, 0x08, &attrs_img[0x08..0x18]);
        assert!(plano_esconder(&m2, &abas2, 1).is_err());
    }

    #[test]
    fn escolhe_a_aba_do_mapa() {
        let nada = (vec![], vec![]);
        let mapa = (vec!["app=uiapp_map".to_string()], vec![]);
        assert_eq!(escolher_aba(&[nada.clone(), mapa.clone(), nada.clone(), nada.clone()], 1).0, 1);
        assert_eq!(escolher_aba(&[mapa.clone(), nada.clone(), nada.clone()], 1).0, 0, "a marca manda mais que o padrao");
        assert_eq!(escolher_aba(&[nada.clone(), (vec![], vec![HASH_APP_MAPA]), nada.clone()], 0).0, 1);
        assert_eq!(escolher_aba(&[nada.clone(), nada.clone()], 1).0, 1, "sem marca: padrao");
        assert_eq!(escolher_aba(&[mapa.clone(), mapa.clone()], 1).0, 1, "marca ambigua: padrao");
        assert!(texto_e_mapa("MAP") && texto_e_mapa("uiapp_map") && texto_e_mapa("label=map"));
        assert!(!texto_e_mapa("minimap") && !texto_e_mapa("mapping") && !texto_e_mapa("to_uiapp_progress"));
    }

    #[test]
    fn chave_do_app_do_mapa() {
        let mut m = FakeMem::default();
        let mut sp = 0x6000_0000u64;
        no(&mut m, 0x2000_0000, &[("type", Valor::Texto("StateUIObjectStreamedSceneHost".into()))], 0x2000_1000, 0, &mut sp);
        no(&mut m, 0x2000_1000, &[("key", Valor::Texto("back".into()))], 0, 0x2000_2000, &mut sp);
        no(&mut m, 0x2000_2000, &[("key", Valor::Texto(CHAVE_APP_MAPA.into()))], 0, 0, &mut sp);
        assert!(tem_chave(&m, 0x2000_0000, CHAVE_APP_MAPA));
        assert!(!tem_chave(&m, 0x2000_1000 + 0, "to_uiapp_brief"));
    }

    #[test]
    fn v2_ligado_por_padrao() {
        let mut c = Config::default();
        assert!(c.abas_v2 && c.ligado());
        c.set("menu_esc_mapa_so_map_v2", "0");
        assert!(!c.abas_v2);
    }

    #[test]
    fn texto_cru_e_assinatura() {
        let (mut m, raiz, abas) = fonte_de_abas(2);
        // a 1ª folha da 1ª aba vira nó-valor com texto "to_uiapp_progress"
        let folha = abas[0] + 0x100;
        let mut raw = m.bytes(folha, 0x68).unwrap();
        raw[0x1A] = FLAG_CRU;
        raw[0x50..0x58].copy_from_slice(&0x5000_0000u64.to_le_bytes());
        raw[0x58..0x60].copy_from_slice(&0x0000_0011_0000_0011u64.to_le_bytes());
        m.put_front(folha, raw);
        m.put(0x5000_0000, b"to_uiapp_progress".to_vec());
        assert_eq!(texto_cru(&m, folha).as_deref(), Some("to_uiapp_progress"));
        assert_eq!(texto_cru(&m, raiz), None);
        let a = assinatura(&m, raiz).unwrap();
        assert!(a.contains("n=2") && a.contains("h=aaaa0001") && a.contains("bbbb0002 bbbb0002"), "{a}");
        // profundidade 3 alcança a folha (raiz -> aba -> folha)
        assert!(a.contains("to_uiapp_progress"), "{a}");
        assert!(linha_no(&m, 0, folha, &[]).contains("str=\"to_uiapp_progress\""));
    }

    #[test]
    fn fonte_das_abas_candidata_e_corte() {
        let (m, raiz, abas) = fonte_de_abas(4);
        let c = candidato_abas(&m, raiz).expect("candidata");
        assert_eq!((c.hash, c.hash_filho, c.filhos.len(), c.tamanho), (0xAAAA_0001, 0xBBBB_0002, 4, 7));
        assert!(casa_fonte(&c, fonte_abas("0xAAAA0001/4/7")));
        assert!(casa_fonte(&c, fonte_abas("0xaaaa0001/4")));
        assert!(!casa_fonte(&c, fonte_abas("0xAAAA0001/3")));
        assert!(!casa_fonte(&c, fonte_abas("0xAAAA0001/4/8")));
        assert!(!casa_fonte(&c, None));
        // manter a 2ª (MAP): +0x48 da raiz -> aba 1, contagem 4 -> 1; nada mais muda
        let w = plano_corte(&m, raiz, &c.filhos, &[1]).unwrap();
        assert_eq!(w.len(), 2);
        assert_eq!(w[0], Escrita { addr: raiz + OFF_FILHO, antigo: abas[0], novo: abas[1] });
        assert_eq!((w[1].addr, w[1].novo & 0xFFFF_FFFF), (raiz + OFF_CONTAGEM, 1));
        // manter a 1ª: só a contagem
        assert_eq!(plano_corte(&m, raiz, &c.filhos, &[0]).unwrap().len(), 1);
        assert!(plano_corte(&m, raiz, &c.filhos, &[0, 1, 2, 3]).is_err());
        assert!(plano_corte(&m, raiz, &c.filhos, &[4]).is_err());
    }

    #[test]
    fn corte_recusa_contagem_diferente() {
        let (mut m, raiz, abas) = fonte_de_abas(3);
        no_simples(&mut m, 0x3000_0000, 0xAAAA_0001, 5, abas[0], 0);
        let c = candidato_abas(&m, 0x3000_0000).unwrap();
        assert!(plano_corte(&m, 0x3000_0000, &c.filhos, &[1]).unwrap_err().contains("vale 5"));
        assert!(candidato_abas(&m, raiz).is_some());
    }

    #[test]
    fn abas_diferentes_nao_sao_candidatas() {
        let (mut m, raiz, abas) = fonte_de_abas(3);
        // a 3ª aba com outro hash de elemento
        no_simples(&mut m, 0x4000_0000, 0xDDDD_0000, 0, 0, 0);
        let mut raw = m.bytes(abas[2], 0x68).unwrap();
        raw[0x20..0x24].copy_from_slice(&0xEEEE_0000u32.to_le_bytes());
        m.put_front(abas[2], raw);
        assert!(candidato_abas(&m, raiz).is_none());
    }

    #[test]
    fn config_abas_v2() {
        let mut c = Config::default();
        assert!(c.abas_v2 && c.abas_fonte.is_none() && !c.abas_teclas_livres);
        c.set("menu_esc_mapa_so_map_v2", "1");
        c.set("menu_esc_abas_fonte", "0x12AB34CD/4/12");
        c.set("menu_esc_abas_manter", "1");
        c.set("menu_esc_abas_teclas", "0");
        assert!(c.abas_v2 && c.ligado() && c.abas_teclas_livres);
        assert_eq!((c.abas_fonte, c.abas_manter), (Some((0x12AB_34CD, 4, 12)), 1));
        assert_eq!(fonte_abas("0x1/9"), None);
        assert_eq!(fonte_abas("lixo"), None);
        assert_eq!(Config::default().abas_manter, 1, "padrao: manter a aba 1 (MAP)");
    }

    #[test]
    fn acha_texto_ascii_e_utf16_e_volta_ao_comeco() {
        let mut m = FakeMem::default();
        let mut a = vec![0u8; 0x400];
        let s1 = b"Last seen 2 years ago in VC";
        a[0x40..0x40 + s1.len()].copy_from_slice(s1);
        let s2: Vec<u8> = "1 YEAR AGO IN VC".bytes().flat_map(|b| [b, 0]).collect();
        a[0x200..0x200 + s2.len()].copy_from_slice(&s2);
        m.put(0x5000_0000, a);
        let r = achar_textos(&m, &[(0x5000_0000, 0x400)], &|| false);
        let t: Vec<_> = r.iter().map(|x| (x.inicio, x.utf16, x.texto.clone())).collect();
        assert!(r.iter().all(|x| x.outros.is_empty()), "{r:?}");
        assert!(t.contains(&(0x5000_0040, false, "Last seen 2 years ago in VC".into())), "{t:?}");
        assert!(t.contains(&(0x5000_0200, true, "1 YEAR AGO IN VC".into())), "{t:?}");
        assert_eq!(r.len(), 2, "o mesmo texto nao entra duas vezes: {t:?}");
    }

    #[test]
    fn diferencas_entre_abas() {
        let base = 0x7FF0_0000_0000u64;
        let mut m = FakeMem::default();
        let mut w = |addr: u64, vt: u32, campo: u32| {
            let mut b = vec![0u8; ABA_JANELA];
            b[0..8].copy_from_slice(&(base + vt as u64).to_le_bytes());
            b[0x140..0x144].copy_from_slice(&campo.to_le_bytes());
            b[0x88..0x90].copy_from_slice(&(0x1_3000_0000u64 + addr).to_le_bytes()); // ponteiro: pulado
            m.put(addr, b);
        };
        w(0x4000_0000, VT_TEXTO_ABA, 0xd06);
        w(0x4000_1000, VT_TEXTO_ABA, 0xc06);
        let no = |a: u64| (0usize, NoWidget { addr: a, vt: Some(VT_TEXTO_ABA), filhos: vec![], rotulo: None });
        let (t, l) = diferencas_abas(&m, &[vec![no(0x4000_0000)], vec![no(0x4000_1000)]]);
        assert!(t.contains("+140=[00000d06 00000c06]"), "{t}");
        assert!(!t.contains("+088"), "{t}");
        assert!(l.contains("+140"), "{l}");
    }

    #[test]
    fn forma_de_abas_aceita_4() {
        let n = |vt: u32| (0usize, NoWidget { addr: 0x1_0000_0000, vt: Some(vt), filhos: vec![], rotulo: None });
        let aba = vec![n(VT_LINHA), n(VT_ABA_A), n(VT_ABA_B)];
        assert!(forma_de_abas(&vec![aba.clone(); 4]));
        assert!(!forma_de_abas(&[aba.clone()]));
        assert!(!forma_de_abas(&[aba, vec![n(VT_LINHA)]]));
    }

    #[test]
    fn mapa_textos_desliga_pelo_ini() {
        let mut c = Config::default();
        assert!(!c.sem_textos);
        c.set("menu_esc_mapa_textos", "0");
        assert!(c.sem_textos);
    }

    #[test]
    fn textos_ascii_e_utf16() {
        assert_eq!(texto_de(b"BRIEF\0xx"), Some("BRIEF".into()));
        assert_eq!(texto_de(&[b'M', 0, b'A', 0, b'P', 0, 0, 0]), Some("MAP".into()));
        assert_eq!(texto_de(&[1, 2, 3]), None);
    }

    #[test]
    fn blocos_recortados_e_juntos() {
        const M: u64 = 1 << 20;
        let r = vec![(10 * M, (4 * M) as usize), (20 * M, M as usize)];
        let b = blocos_de_widgets(&[11 * M + 5, 12 * M + 8, 20 * M + 1], &r);
        assert_eq!(b, vec![(10 * M, (4 * M) as usize), (20 * M, M as usize)]);
        assert!(blocos_de_widgets(&[], &r).is_empty());
    }

    #[test]
    fn linhas_explicitas_mandam() {
        let f = fonte(0xDEAD_BEEF, 0x1234);
        let mut c = Config::default();
        c.set("menu_esc_manter_linhas", "0, 5, 5, 9");
        assert_eq!(escolher(&valores(&f), &c).unwrap(), vec![0, 5]);
        c.set("menu_esc_manter_linhas", "0,1,2,3,4,5");
        assert!(escolher(&valores(&f), &c).is_err());
    }

    #[test]
    fn plano_normal_escreve_encadeamento_e_contagem() {
        let f = fonte(HASH_APP_MAPA, HASH_CONFIG);
        let l = forma_pausa(&f.m, f.no).unwrap();
        let w = plano(&f.m, &l, &[0, 5]).unwrap();
        assert_eq!(w[0], Escrita { addr: f.linhas[0] + 0x30, antigo: f.linhas[1], novo: f.linhas[5] });
        // e a contagem de filhos (+0x60) cai de 7 para 3 (linha 0 + linha 5 + painel), mantendo o resto do u64
        assert_eq!(w.len(), 2);
        assert_eq!(w[1].addr, f.no + 0x60);
        assert_eq!(w[1].novo & 0xFFFF_FFFF, 3);
        assert_eq!(w[1].novo >> 32, w[1].antigo >> 32);
        // Mapa não primeiro: o pai passa a apontar para a linha mantida
        let w = plano(&f.m, &l, &[2, 5]).unwrap();
        assert_eq!(w[0], Escrita { addr: f.no + 0x48, antigo: f.linhas[0], novo: f.linhas[2] });
        assert_eq!(w[1], Escrita { addr: f.linhas[2] + 0x30, antigo: f.linhas[3], novo: f.linhas[5] });
        assert_eq!(w[2].addr, f.no + 0x60);
        assert!(plano(&f.m, &l, &[]).is_err());
        // contagem que não vale o original = recusa, sem escrita
        let mut g = fonte(HASH_APP_MAPA, HASH_CONFIG);
        sobrepor(&mut g.m, |m| m.put(g.no + 0x60, 9u32.to_le_bytes().to_vec()));
        let lg = forma_pausa(&g.m, g.no).unwrap();
        let e = plano(&g.m, &lg, &[0, 5]).unwrap_err();
        assert!(e.contains("vale 9"), "{e}");
        assert!(plano(&f.m, &l, &[5, 0]).is_err());
    }

    #[test]
    fn config_do_ini() {
        let mut c = Config::default();
        c.set("menu_esc_so_mapa_config", "2");
        let (g, l) = aplicar_guarda(c.clone(), true);
        assert!(!g.acao && g.medir && l.is_some());
        let (g, l) = aplicar_guarda(c.clone(), false);
        assert!(g.acao && l.is_none());
        c.set("menu_esc_medir", "1");
        c.set("menu_esc_manter", "0x8646B488, 123, MAP_NAME");
        c.set("menu_esc_manter_linhas", "0, 5, 7");
        assert!(c.acao && c.medir && c.ligado());
        assert_eq!(c.manter.len(), 3);
        assert_eq!(c.manter[0], 0x8646B488);
        assert_eq!(c.manter[1], 123);
        assert_eq!(c.manter[2], crate::cru::joaat("MAP_NAME"));
        assert_eq!(c.linhas, vec![0, 5]);
        assert!(Config::default().ligado(), "v128: o corte das abas (v2) vem ligado, entao o gancho e instalado");
    }

    #[test]
    fn confere_codigo_e_vtables() {
        let mut m = FakeMem::default();
        for (r, h) in CODIGO {
            m.put(BASE + r as u64, hex(h));
        }
        for (r, alvo) in DADOS {
            m.put_u64(BASE + r as u64, BASE + alvo as u64);
        }
        assert!(conferir(&m, BASE).is_ok());
        // com o nosso gancho instalado o prólogo do parser é outro: `conferir` recusa, `conferir_sem_parser` aceita
        let mut m3 = FakeMem::default();
        for (r, h) in CODIGO {
            if r == PARSER {
                m3.put(BASE + r as u64, vec![0xFF, 0x25, 0, 0, 0, 0, 0x34, 0x12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            } else {
                m3.put(BASE + r as u64, hex(h));
            }
        }
        for (r, alvo) in DADOS {
            m3.put_u64(BASE + r as u64, BASE + alvo as u64);
        }
        assert!(conferir(&m3, BASE).is_err());
        assert!(conferir_sem_parser(&m3, BASE).is_ok());
        let mut m2 = FakeMem::default();
        m2.put(BASE + PARSER as u64, vec![0; 19]);
        assert!(conferir(&m2, BASE).is_err());
        assert_eq!(prologo().len(), PROLOGO);
    }

    /// Escreve um widget numa imagem (`img` começa em `ini`).
    fn widget(img: &mut [u8], ini: u64, addr: u64, vt: u32, filhos: &[u64], rotulo: Option<u32>, vet: u64) {
        let o = (addr - ini) as usize;
        img[o..o + 8].copy_from_slice(&(BASE + vt as u64).to_le_bytes());
        img[o + 0x16C..o + 0x170].copy_from_slice(&(filhos.len() as u32).to_le_bytes());
        img[o + 0x170..o + 0x178].copy_from_slice(&vet.to_le_bytes());
        if let Some(r) = rotulo {
            img[o + 0x198..o + 0x19C].copy_from_slice(&r.to_le_bytes());
        }
        let v = (vet.wrapping_sub(ini)) as usize;
        for (i, f) in filhos.iter().enumerate() {
            img[v + i * 8..v + i * 8 + 8].copy_from_slice(&f.to_le_bytes());
        }
    }

    #[test]
    fn mede_widgets_vivos() {
        let ini = 0x40_0000u64;
        let mut img = vec![0u8; 0x4000];
        let linhas: Vec<u64> = (0..6).map(|i| ini + i * 0x200).collect();
        for (i, l) in linhas.iter().enumerate() {
            let texto = ini + 0x1800 + i as u64 * 0x200;
            widget(&mut img, ini, texto, VT_TEXTOS[0], &[], Some(if i == 5 { HASH_CONFIG } else { 0x77 + i as u32 }), 0);
            widget(&mut img, ini, *l, VT_LINHA, &[texto], None, ini + 0x3000 + i as u64 * 0x40);
        }
        let painel = ini + 0x1400;
        widget(&mut img, ini, painel, 0x0631_AD00, &[], None, 0);
        let mut m = FakeMem::default();
        m.put(ini, img);
        // vetor de filhos do container: as 6 linhas seguidas + o painel
        let mut v = Vec::new();
        for l in &linhas {
            v.extend_from_slice(&l.to_le_bytes());
        }
        v.extend_from_slice(&painel.to_le_bytes());
        m.put(0x80_0000, v);
        let regioes = [(ini, 0x4000), (0x80_0000u64, 0x38)];
        let r = medir_widgets(&m, BASE, &regioes, &|| 0, 1000);
        assert_eq!(r.linhas, 6, "{}", r.texto);
        assert_eq!(r.listas, 1, "{}", r.texto);
        assert!(r.texto.contains("<- Configuracoes"), "{}", r.texto);
        assert!(r.texto.contains("lista em 0x800000: 6 linhas seguidas"), "{}", r.texto);
        assert!(r.texto.contains("proximo widget: vtable 0x631ad00"), "{}", r.texto);
    }

    #[test]
    fn varre_pulando_regiao_ilegivel() {
        let mut m = FakeMem::default();
        let mut pag = vec![0u8; 0x1000];
        pag[..8].copy_from_slice(&0xAAu64.to_le_bytes());
        m.put(0x1000, pag);
        let mut achados = vec![];
        varrer(&m, &[(0x1000, 0x1000), (0x9000, 0x1000)], |a, v| {
            if v == 0xAA {
                achados.push(a);
            }
            true
        });
        assert_eq!(achados, vec![0x1000]);
    }

    #[test]
    fn comando() {
        assert_eq!(parse_cmd(&[]), Some(Pedido::Ler));
        assert_eq!(parse_cmd(&["volta"]), Some(Pedido::Volta));
        assert_eq!(parse_cmd(&["estado"]), Some(Pedido::Estado));
        assert_eq!(parse_cmd(&["x"]), None);
    }
}
