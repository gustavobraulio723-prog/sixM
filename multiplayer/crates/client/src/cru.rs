//! "Jogo cru": the map without the single-player furniture, like an empty FiveM server.
//! OFF by default (`cru = 0` in `sixm.ini`). NOTHING in this file has run in the game yet.
//!
//! `cru = 1` turns every feature below on at level 1; each has its own key to change that:
//! `cru_celular`, `cru_missoes`, `cru_blips`, `cru_hud`, `cru_eventos`, `cru_policia`,
//! `cru_transito` = 0 (off) | 1 (only natives marked `Confirmado`) | 2 (also `Incerto`).
//! `cru_matar = name, 0xHASH, ...` lists the scripts `cru_missoes` may terminate (empty = none).
//!
//! Rules of this module (see `multiplayer/docs/jogo-cru.md` for the table and the test order):
//! - Every native comes from the VISE catalogue (hash + RVA). Its argument cells were read from
//!   the handler in the user's executable (SHA-256 e95020b2...8993) on 2026-12-14; that is what
//!   `Confirmado` and `Incerto` mean. `Incerto` = cells confirmed, but the name or the effect is a
//!   low-confidence reading. `Desconhecido` = listed only, never called.
//! - A native whose code reaches the "calling script's handler" (RVA 0x00A54D90, the crash of
//!   SET_ENTITY_AS_MISSION_ENTITY in HANDOFF.md) is never called: `Risco::HandlerScript`.
//! - Before the first call the live handler bytes must contain `48 B9 <hash>`, as they do in the
//!   file. First mismatch or implausible result stops the whole module.
//!
//! The decision logic has no game or Windows code (`Plano` talks to a `Jogo` trait); the glue that
//! runs it on a game script thread is `vivo`, at the end.

use crate::game;
use crate::mem::Mem;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recurso {
    /// Helpers shared by the features (PLAYER_PED_ID).
    Base,
    Celular,
    Missoes,
    Blips,
    Hud,
    Eventos,
    Policia,
    Transito,
}

pub const RECURSOS: [(Recurso, &str); 7] = [
    (Recurso::Celular, "celular"),
    (Recurso::Missoes, "missoes"),
    (Recurso::Blips, "blips"),
    (Recurso::Hud, "hud"),
    (Recurso::Eventos, "eventos"),
    (Recurso::Policia, "policia"),
    (Recurso::Transito, "transito"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estado {
    /// Cells read from the handler in the file and the values we pass have a known meaning.
    Confirmado,
    /// Cells read from the handler in the file; name or effect is a low-confidence reading.
    Incerto,
    /// Listed only. Never called by this module.
    Desconhecido,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Risco {
    Nenhum,
    /// Reads the id of the script thread it is called from (RVA 0x04F61E80 / 0x04F61F00): the
    /// effect is tied to whichever script our hook happens to run in.
    ThreadAtual,
    /// Reaches RVA 0x00A54D90, which returns `[thread + 0x378]`; that was null in our hook and
    /// crashed the game twice. Never called.
    HandlerScript,
}

#[derive(Debug)]
pub struct Nativa {
    pub nome: &'static str,
    pub hash: u64,
    pub rva: u32,
    pub recurso: Recurso,
    pub estado: Estado,
    pub risco: Risco,
    /// Argument and result cells as read from the handler in the file.
    pub celulas: &'static str,
    pub nota: &'static str,
}

// Generated from the VISE catalogue (profiles/natives.1.0.2.1.json); the test
// `tabela_confere_com_o_catalogo` compares it again when that file is on the machine.
pub const TABELA: &[Nativa] = &[
    Nativa { nome: "PLAYER::PLAYER_PED_ID", hash: 0x6471F11FF69D8A77, rva: 0x04504480, recurso: Recurso::Base, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "() -> Ped (2 células)", nota: "já chamada no jogo por nós (HANDOFF); dá o ped do jogador para as outras" },
    Nativa { nome: "MOBILE::_IS_PED_MOBILE_PHONE_ACTIVE", hash: 0x7030AF245D52AA90, rva: 0x04C18200, recurso: Recurso::Celular, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(Ped: 2 células) -> BOOL", nota: "lida todo tick" },
    Nativa { nome: "MOBILE::_DESTROY_MOBILE_PHONE_FOR_PED", hash: 0x90BBF18029130F9D, rva: 0x04C12E30, recurso: Recurso::Celular, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(Ped: 2 células, BOOL, BOOL)", nota: "(jogador, 0, 0) quando a leitura acima dá 1; no arquivo é o mesmo caminho de _SET_MOBILE_PHONE_STATE_FOR_PED(ped, -1)" },
    Nativa { nome: "MOBILE::_SET_MOBILE_PHONE_STATE_FOR_PED", hash: 0xC0E4642E65478112, rva: 0x04C16E80, recurso: Recurso::Celular, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(Ped: 2 células, int estado)", nota: "não usada: -1 cai no mesmo código da nativa acima; outros estados (0, 5, 7) sem significado medido" },
    Nativa { nome: "MOBILE::_GET_MOBILE_PHONE_STATE_FOR_PED", hash: 0xA0567FFC02A30D36, rva: 0x04C135F0, recurso: Recurso::Celular, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(Ped: 2 células) -> int", nota: "valores do estado não medidos" },
    Nativa { nome: "MOBILE::_SET_PLAYER_MOBILE_PHONE_MODE", hash: 0xFB2F78A04FC0C8EE, rva: 0x04C17990, recurso: Recurso::Celular, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(Ped: 2 células, int modo)", nota: "modo 0..2 sem significado medido" },
    Nativa { nome: "UIAPPS::_CLOSE_ALL_UIAPPS", hash: 0xDCF3A5ED52848F08, rva: 0x044BC860, recurso: Recurso::Celular, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "() -> BOOL", nota: "nome é palpite de listagem; efeito desconhecido" },
    Nativa { nome: "PAD::DISABLE_CONTROL_ACTION", hash: 0xF863094301664992, rva: 0x04BC94F0, recurso: Recurso::Celular, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(int, Hash ação, BOOL)", nota: "só com cru_controles (vazio por padrão): (0, hash, bool) todo tick. No arquivo o 1º int só é comparado com 2; o hash é procurado num mapa de entradas. Falta medir qual hash é a seta para cima" },
    Nativa { nome: "SCRIPT::SCRIPT_THREAD_ITERATOR_RESET", hash: 0x232797B2C6C7D147, rva: 0x04461FA0, recurso: Recurso::Missoes, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "()", nota: "zera um índice global; usada no levantamento de scripts (a cada 5 s)" },
    Nativa { nome: "SCRIPT::SCRIPT_THREAD_ITERATOR_GET_NEXT_THREAD_ID", hash: 0x817C8283C31C04E9, rva: 0x04461F50, recurso: Recurso::Missoes, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "() -> int id (0 = fim)", nota: "levantamento de scripts" },
    Nativa { nome: "SCRIPT::GET_NAME_OF_SCRIPT_WITH_THIS_ID", hash: 0xCA4D7C2F8DB34762, rva: 0x0445E410, recurso: Recurso::Missoes, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(int id) -> Hash 32 bits", nota: "levantamento de scripts; lê thread+0x2b8" },
    Nativa { nome: "SCRIPT::TERMINATE_THREAD", hash: 0xBF15E5AD7812AD51, rva: 0x04468B10, recurso: Recurso::Missoes, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(int id)", nota: "só para scripts cujo nome está em cru_matar (lista vazia por padrão); nunca para o script em que o nosso gancho está rodando" },
    Nativa { nome: "SCRIPT::_REQUEST_THREAD_EXIT", hash: 0xA8529B93821B9BCE, rva: 0x04461290, recurso: Recurso::Missoes, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(int id)", nota: "só com cru_matar_jeito 1/2: pede para o script sair sozinho (núcleo 0x044815E0 grava thread+0x3A8 = 3 e +0x39D = 0). Relido 15/12: o núcleo termina no ret 0x0444814F e NÃO chama 0x00A54D90; a marca antiga vinha da função seguinte (0x04481650, pedido de script async), que a busca lia junto" },
    Nativa { nome: "MISC::SET_MISSION_FLAG", hash: 0x37A6A63FE57FA549, rva: 0x03E90DF0, recurso: Recurso::Missoes, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "(BOOL)", nota: "só com cru_missao_flag = 2: grava o byte global RVA 0x09E40E38 (lido em 30 lugares do código). Efeito no VI não medido (no GTA V, 1 = missão rodando, segura outras missões e eventos)" },
    Nativa { nome: "MISC::_MARK_GAME_MODE_FOR_EXIT", hash: 0x669E392E14195EE9, rva: 0x03C0F620, recurso: Recurso::Missoes, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "()", nota: "efeito no modo história não medido; pode derrubar a sessão" },
    Nativa { nome: "SCRIPT::GET_ID_OF_THIS_THREAD", hash: 0x9410969FAAADA3CB, rva: 0x04468FF0, recurso: Recurso::Missoes, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "() -> int", nota: "usada só para saber em qual script o nosso gancho está (para nunca encerrá-lo), quando a leitura em thread+0x348 falha (medido no jogo em 2026-12-15: falha). No arquivo (0x04F61E80): acha o thread atual e devolve o u32 em +0x348, 0 se não houver; não passa pelo handler de script (0x00A54D90)" },
    Nativa { nome: "MAP::_SET_BLIP_TYPE_ENABLED", hash: 0xF2E464A4CC623307, rva: 0x044C2B70, recurso: Recurso::Blips, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(Hash tipo, BOOL)", nota: "faltam os hashes dos tipos de blip (tabela montada em tempo de execução)" },
    Nativa { nome: "MAP::_SET_SHOW_MINIMAP_OVERRIDE", hash: 0xA1EA197B49682366, rva: 0x044C3CF0, recurso: Recurso::Blips, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(BOOL)", nota: "grava 1 byte do minimapa (+0x488); não se sabe se 1 mostra ou esconde" },
    Nativa { nome: "MAP::_SET_RADAR_CONFIG_TYPE", hash: 0x6E0415B22141DB98, rva: 0x044C3B40, recurso: Recurso::Blips, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(Hash config)", nota: "só se conhece city (0xEEC15169, o normal); falta uma config sem ícones" },
    Nativa { nome: "MAP::_GET_RADAR_BLIPS_BY_CATEGORY", hash: 0x85C1827BF34DD7A0, rva: 0x044BF400, recurso: Recurso::Blips, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(8 ponteiros para arrays de script)", nota: "formato do array de script não medido" },
    Nativa { nome: "MAP::_CLEAR_BLIP", hash: 0xD1E674FEFE46D735, rva: 0x044BCF00, recurso: Recurso::Blips, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(int blip) -> BOOL", nota: "precisa de ids de blip (não temos como listar)" },
    Nativa { nome: "MAP::_SET_REGION_BLIP_DISABLED", hash: 0x5B5F6F49EEC1A08B, rva: 0x044BCFB0, recurso: Recurso::Blips, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(int id da região)", nota: "ids de região desconhecidos" },
    Nativa { nome: "MAP::REMOVE_BLIP", hash: 0xB8555AB50D3C3625, rva: 0x044C2080, recurso: Recurso::Blips, estado: Estado::Desconhecido, risco: Risco::HandlerScript, celulas: "(ponteiro para o blip)", nota: "PERIGO: chega em 0x00A54D90 (handler do script chamador)" },
    Nativa { nome: "MAP::DOES_BLIP_EXIST", hash: 0xBF7F4C4E327D05E8, rva: 0x044BDB20, recurso: Recurso::Blips, estado: Estado::Desconhecido, risco: Risco::HandlerScript, celulas: "(int blip) -> BOOL", nota: "PERIGO: chega em 0x00A54D90" },
    Nativa { nome: "MAP::_SET_OBJECTIVE_BLIP_ACTIVE", hash: 0x08D576189DCC9F68, rva: 0x044C3790, recurso: Recurso::Blips, estado: Estado::Desconhecido, risco: Risco::HandlerScript, celulas: "(int blip, BOOL) -> BOOL", nota: "PERIGO: chega em 0x00A54D90" },
    Nativa { nome: "UILOG::_CLEAR_CACHED_OBJECTIVE", hash: 0xD884BE07200F2BE8, rva: 0x044BC7A0, recurso: Recurso::Hud, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "()", nota: "a cada 1 s; apaga o texto de objetivo guardado" },
    Nativa { nome: "HUD::_UI_DESTROY_MISSION_HUD", hash: 0x450048896ACC781D, rva: 0x044CC2B0, recurso: Recurso::Hud, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "()", nota: "a cada 1 s; fecha o HUD de missão se existir (no arquivo: não faz nada quando o ponteiro global é nulo)" },
    Nativa { nome: "HUD::CLEAR_FLOATING_HELP", hash: 0xB43236C66B9511CB, rva: 0x04BC7A50, recurso: Recurso::Hud, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(int, int)", nota: "os dois ints sem significado medido" },
    Nativa { nome: "HUD::_STOP_ALL_HUD_MESSAGES_OF_TYPE", hash: 0xD462AAF772414BFB, rva: 0x044BD000, recurso: Recurso::Hud, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(int tipo)", nota: "tipos desconhecidos (um script passa 4)" },
    Nativa { nome: "HUD::_SET_MISSION_HUD_OBJECTIVE_VISIBLE", hash: 0xCFD6BFD1A35A78BB, rva: 0x044CDBF0, recurso: Recurso::Hud, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(BOOL)", nota: "só vale com o HUD de missão ativo; nome é palpite" },
    Nativa { nome: "HUD::_DISABLE_PENDING_ITEMS_THIS_FRAME", hash: 0xAEB8E37D5C576D96, rva: 0x03E83BE0, recurso: Recurso::Hud, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "()", nota: "não se sabe o que some da tela" },
    Nativa { nome: "EVENT::_DISABLE_SHOCKING_EVENTS", hash: 0x9E6374B199417259, rva: 0x03C07420, recurso: Recurso::Eventos, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "(BOOL)", nota: "(1) a cada 2 s; grava 1 byte global. Desliga reação de pedestres a sustos, não é evento aleatório de roteiro" },
    Nativa { nome: "EVENT::_SET_SUPPRESS_AMBIENT_EVENTS", hash: 0xE2FA57BA011ABD92, rva: 0x03C16390, recurso: Recurso::Eventos, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "(BOOL)", nota: "(1) a cada 2 s; grava 1 byte global vizinho; nome é estimativa fraca" },
    Nativa { nome: "MISC::_SELECT_WORLD_EVENT_ASYNC", hash: 0xDA34BB10F77B476C, rva: 0x04A8DB90, recurso: Recurso::Eventos, estado: Estado::Desconhecido, risco: Risco::ThreadAtual, celulas: "(int, Any, int) -> tarefa", nota: "é como o story000 sorteia eventos; usa o script atual; não há nativa para desligar o sorteio" },
    Nativa { nome: "MISC::_CLEAR_FORCED_EVENT", hash: 0xD9EAEE483BF333D0, rva: 0x0445C860, recurso: Recurso::Eventos, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(Hash evento)", nota: "hashes de evento desconhecidos" },
    Nativa { nome: "ANIMSCENE::_IS_CUTSCENE_PLAYING", hash: 0x5729033625EDA6F2, rva: 0x04BF56C0, recurso: Recurso::Eventos, estado: Estado::Desconhecido, risco: Risco::ThreadAtual, celulas: "() -> BOOL", nota: "só leitura (já está no módulo entrada); não existe nativa de parar cutscene no catálogo" },
    Nativa { nome: "PLAYER::GET_MAX_WANTED_LEVEL", hash: 0x1D4867B52FB3052E, rva: 0x03E86760, recurso: Recurso::Policia, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "() -> int", nota: "lida uma vez, antes da primeira troca, e escrita no log (para poder voltar)" },
    Nativa { nome: "PLAYER::SET_MAX_WANTED_LEVEL", hash: 0x11DC91E6D75B42D3, rva: 0x03E90B70, recurso: Recurso::Policia, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(int nível)", nota: "(0) a cada 2 s; grava um global" },
    Nativa { nome: "PED::SET_CREATE_RANDOM_COPS", hash: 0xFDB2AC92EFD1974D, rva: 0x04BD5F60, recurso: Recurso::Policia, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(BOOL)", nota: "(0) a cada 2 s; grava 2 bytes globais" },
    Nativa { nome: "PLAYER::GET_PLAYER_WANTED_LEVEL", hash: 0xF6740262543ACD06, rva: 0x03E885A0, recurso: Recurso::Policia, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(Ped: 2 células) -> int", nota: "lida a cada 1 s" },
    Nativa { nome: "PLAYER::CLEAR_PLAYER_WANTED_LEVEL", hash: 0x6D738559B1B46693, rva: 0x03E83400, recurso: Recurso::Policia, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(Ped: 2 células)", nota: "só quando a leitura acima dá 1..6" },
    Nativa { nome: "PLAYER::SET_POLICE_IGNORE_PLAYER", hash: 0x3CDC5451252F7504, rva: 0x03E90FF0, recurso: Recurso::Policia, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(Ped: 2 células, BOOL)", nota: "(jogador, 1) a cada 2 s" },
    Nativa { nome: "LAW::_SET_WANTED_SUPPRESSED", hash: 0xBD98CF676638B3A1, rva: 0x03E91E30, recurso: Recurso::Policia, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "(BOOL)", nota: "(1) a cada 2 s; no arquivo: bit 7 do byte de lei 0x0A1E8940" },
    Nativa { nome: "LAW::_SET_ALL_POLICE_IGNORE_PED", hash: 0xCC94A82A03884C23, rva: 0x03E8FFC0, recurso: Recurso::Policia, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "(Ped: 2 células, BOOL)", nota: "(jogador, 1) a cada 2 s" },
    Nativa { nome: "LAW::_SET_FORCE_SUPPRESS_INCIDENTS", hash: 0xD41C3E867A5D4652, rva: 0x03E90630, recurso: Recurso::Policia, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "(BOOL)", nota: "(1) a cada 2 s; bit 5 do mesmo byte" },
    Nativa { nome: "LAW::_DISABLE_INCIDENTS_THIS_FRAME", hash: 0x6BB683296837DCDB, rva: 0x03E83BA0, recurso: Recurso::Policia, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "()", nota: "todo quadro" },
    Nativa { nome: "PLAYER::SET_DISPATCH_COPS_FOR_PLAYER", hash: 0x7042B9CCAD69C9EC, rva: 0x03E90440, recurso: Recurso::Policia, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(int, BOOL)", nota: "o 1º int não é o ped (1 célula só); significado não medido" },
    Nativa { nome: "LAW::SUPPRESS_CRIME_THIS_FRAME", hash: 0x2A828C7687AE881B, rva: 0x03E926E0, recurso: Recurso::Policia, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(Ped: 2 células, Hash crime, int, int, int)", nota: "hashes de crime desconhecidos" },
    Nativa { nome: "LAW::_SET_INVESTIGATIONS_SUPPRESSED", hash: 0x17F3890A33BB0E1C, rva: 0x03E90930, recurso: Recurso::Policia, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(BOOL)", nota: "nome é estimativa fraca; os scripts só usam em cutscene" },
    Nativa { nome: "VEHICLE::SET_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME", hash: 0x03D84ECC9F9C8B14, rva: 0x04A92990, recurso: Recurso::Transito, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(float)", nota: "(0.0) todo quadro" },
    Nativa { nome: "VEHICLE::SET_RANDOM_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME", hash: 0x6F1E15F3E06E2BBB, rva: 0x04A90FD0, recurso: Recurso::Transito, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(float)", nota: "(0.0) todo quadro" },
    Nativa { nome: "VEHICLE::SET_PARKED_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME", hash: 0xC729E2B501205689, rva: 0x04A908C0, recurso: Recurso::Transito, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(float)", nota: "(0.0) todo quadro" },
    Nativa { nome: "PED::SET_PED_DENSITY_MULTIPLIER_THIS_FRAME", hash: 0x20E10293D13ADD21, rva: 0x04BD8960, recurso: Recurso::Transito, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(float)", nota: "(0.0) todo quadro" },
    Nativa { nome: "PED::SET_SCENARIO_PED_DENSITY_MULTIPLIER_THIS_FRAME", hash: 0x5E3FC76785AA9EBC, rva: 0x04BDB5E0, recurso: Recurso::Transito, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(float)", nota: "(0.0) todo quadro" },
    Nativa { nome: "VEHICLE::SET_RANDOM_TRAINS", hash: 0x817D5675EEA93911, rva: 0x04A90F80, recurso: Recurso::Transito, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(BOOL)", nota: "(0) a cada 2 s" },
    Nativa { nome: "VEHICLE::SET_RANDOM_BOATS", hash: 0xB1C924780BB2BB92, rva: 0x04A90F30, recurso: Recurso::Transito, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(BOOL)", nota: "(0) a cada 2 s" },
    Nativa { nome: "VEHICLE::_SET_VEHICLE_DENSITY_MULTIPLIER_ON_ROADS_THIS_FRAME", hash: 0x48E24B3273B0167D, rva: 0x04A92940, recurso: Recurso::Transito, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "(float)", nota: "(0.0) todo quadro" },
    Nativa { nome: "PED::_SET_WANDERING_PED_DENSITY_MULTIPLIER_THIS_FRAME", hash: 0x1DF591DA54F2AAC0, rva: 0x04BDBD40, recurso: Recurso::Transito, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "(float)", nota: "(0.0) todo quadro" },
    Nativa { nome: "VEHICLE::_SET_VEHICLE_DENSITY_MULTIPLIER_CAP", hash: 0x5500241FDEFFE663, rva: 0x04A928F0, recurso: Recurso::Transito, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "(float)", nota: "(0.0) a cada 2 s; no arquivo: grava 2 floats globais (teto dos carros andando e dos estacionados); fica até fechar o jogo" },
    Nativa { nome: "VEHICLE::_SET_PARKED_VEHICLE_DENSITY_MULTIPLIER_CAP", hash: 0xE0650B81A99AC517, rva: 0x04A90870, recurso: Recurso::Transito, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "(float)", nota: "(0.0) a cada 2 s; grava 1 float global; fica até fechar o jogo" },
    Nativa { nome: "POPULATION::_SET_MAX_AMBIENT_PED_DENSITY_MULTIPLIER", hash: 0x370CEFE995818886, rva: 0x04506C90, recurso: Recurso::Transito, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "(float 0..1)", nota: "(0.0) a cada 2 s; fica até fechar o jogo" },
    Nativa { nome: "POPULATION::DISABLE_AMBIENT_ROAD_POPULATION", hash: 0x577DA37A39233D5C, rva: 0x044FE260, recurso: Recurso::Transito, estado: Estado::Desconhecido, risco: Risco::ThreadAtual, celulas: "(BOOL, BOOL)", nota: "usa o script atual (o pedido fica preso ao script em que o gancho cair); os 2 BOOL sem significado medido" },
    Nativa { nome: "POPULATION::_ENABLE_AMBIENT_POPULATION_TYPE", hash: 0xBEF170AE2373F20A, rva: 0x044FE620, recurso: Recurso::Transito, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "(BOOL, int tipo 0..3)", nota: "(0, tipo) para os tipos 0..3 a cada 2 s; no arquivo (núcleo 0x05F18500): só grava 1 byte global de 'ligado' por tipo (0x06D31B5C..5F); o que é cada tipo não foi medido; fica até fechar o jogo" },
    Nativa { nome: "VEHICLE::_CLEAR_AMBIENT_VEHICLE_POPULATION", hash: 0xDDC1721536129101, rva: 0x03CCE090, recurso: Recurso::Transito, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "()", nota: "apagaria os carros que já existem; não se sabe se pega carros de jogadores" },
    Nativa { nome: "VEHICLE::SET_VEHICLE_POPULATION_BUDGET", hash: 0x9A7EE6A1D6661AD0, rva: 0x03CD8BC0, recurso: Recurso::Transito, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "(int 0..2)", nota: "(0) a cada 2 s; no arquivo (0x03CDC750): valores acima de 2 são ignorados; efeito de 0 não medido; fica até fechar o jogo" },
    Nativa { nome: "VEHICLE::SET_DISABLE_RANDOM_TRAINS_THIS_FRAME", hash: 0x178990082BD779FC, rva: 0x04A8EFB0, recurso: Recurso::Transito, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "() (não lê nenhuma célula)", nota: "no arquivo o handler está vazio: não faz nada neste build" },
    Nativa { nome: "PED::_CLEAR_ALL_PED_POPULATION", hash: 0x61911F28A157AEF7, rva: 0x04BC7700, recurso: Recurso::Transito, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(BOOL, BOOL, BOOL)", nota: "PROIBIDA: apaga todos os peds do pool, inclusive os bonecos dos outros jogadores" },
    Nativa { nome: "MISC::CLEAR_AREA_OF_PEDS", hash: 0x13EF4B1E67AE2185, rva: 0x04BC77D0, recurso: Recurso::Transito, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(Vector3: 2 células, float raio, BOOL, BOOL, BOOL)", nota: "PROIBIDA: apaga peds por área, inclusive os bonecos dos outros jogadores" },
    Nativa { nome: "POPULATION::_CLEAR_ALL_AMBIENT_POPULATION_OF_TYPE", hash: 0x7AF79158288C46A1, rva: 0x044FCF70, recurso: Recurso::Transito, estado: Estado::Incerto, risco: Risco::Nenhum, celulas: "(int tipo 0..3)", nota: "(tipo) para os tipos 0..3 a cada 2 s; no arquivo (núcleo 0x0451BBF0): só marca 1 byte global de limpeza pendente por tipo; apagaria a população AMBIENTE que já existe (medido no jogo em 2026-12-15 que sem isto ainda passa um carro ou outro); não foi visto se poupa peds criados por script (os bonecos com spawn = 1)" },
    Nativa { nome: "PAD::IS_CONTROL_JUST_PRESSED", hash: 0xE224B6D0A7FBE8EF, rva: 0x04BCF540, recurso: Recurso::Celular, estado: Estado::Desconhecido, risco: Risco::Nenhum, celulas: "(int pad, Hash ação) -> BOOL", nota: "só com cru_sonda: lê as 858 ações nos pads 0..2 para achar a tecla do celular. No arquivo usa o mesmo mapa hash->ação (0x00B1B050) que DISABLE_CONTROL_ACTION" },
    Nativa { nome: "PLAYER::SET_PLAYER_WANTED_LEVEL", hash: 0x88C97E5E37D82C5F, rva: 0x03E91DB0, recurso: Recurso::Policia, estado: Estado::Confirmado, risco: Risco::Nenhum, celulas: "(Ped: 2 células, int nível)", nota: "só com procurado do servidor (__lv:procurado / procurado = n). No arquivo: lê [args] ped e [args+0x10] u32 e chama 0x03E952C0; busca 4 níveis sem 0x00A54D90/0x04F61E80" },
];

/// Índices em `TABELA`.
pub mod id {
    pub const PLAYER_PED_ID: usize = 0;
    pub const IS_PED_MOBILE_PHONE_ACTIVE: usize = 1;
    pub const DESTROY_MOBILE_PHONE_FOR_PED: usize = 2;
    pub const SET_MOBILE_PHONE_STATE_FOR_PED: usize = 3;
    pub const GET_MOBILE_PHONE_STATE_FOR_PED: usize = 4;
    pub const SET_PLAYER_MOBILE_PHONE_MODE: usize = 5;
    pub const CLOSE_ALL_UIAPPS: usize = 6;
    pub const DISABLE_CONTROL_ACTION: usize = 7;
    pub const SCRIPT_THREAD_ITERATOR_RESET: usize = 8;
    pub const SCRIPT_THREAD_ITERATOR_GET_NEXT_THREAD_ID: usize = 9;
    pub const GET_NAME_OF_SCRIPT_WITH_THIS_ID: usize = 10;
    pub const TERMINATE_THREAD: usize = 11;
    pub const REQUEST_THREAD_EXIT: usize = 12;
    pub const SET_MISSION_FLAG: usize = 13;
    pub const MARK_GAME_MODE_FOR_EXIT: usize = 14;
    pub const GET_ID_OF_THIS_THREAD: usize = 15;
    pub const SET_BLIP_TYPE_ENABLED: usize = 16;
    pub const SET_SHOW_MINIMAP_OVERRIDE: usize = 17;
    pub const SET_RADAR_CONFIG_TYPE: usize = 18;
    pub const GET_RADAR_BLIPS_BY_CATEGORY: usize = 19;
    pub const CLEAR_BLIP: usize = 20;
    pub const SET_REGION_BLIP_DISABLED: usize = 21;
    pub const REMOVE_BLIP: usize = 22;
    pub const DOES_BLIP_EXIST: usize = 23;
    pub const SET_OBJECTIVE_BLIP_ACTIVE: usize = 24;
    pub const CLEAR_CACHED_OBJECTIVE: usize = 25;
    pub const UI_DESTROY_MISSION_HUD: usize = 26;
    pub const CLEAR_FLOATING_HELP: usize = 27;
    pub const STOP_ALL_HUD_MESSAGES_OF_TYPE: usize = 28;
    pub const SET_MISSION_HUD_OBJECTIVE_VISIBLE: usize = 29;
    pub const DISABLE_PENDING_ITEMS_THIS_FRAME: usize = 30;
    pub const DISABLE_SHOCKING_EVENTS: usize = 31;
    pub const SET_SUPPRESS_AMBIENT_EVENTS: usize = 32;
    pub const SELECT_WORLD_EVENT_ASYNC: usize = 33;
    pub const CLEAR_FORCED_EVENT: usize = 34;
    pub const IS_CUTSCENE_PLAYING: usize = 35;
    pub const GET_MAX_WANTED_LEVEL: usize = 36;
    pub const SET_MAX_WANTED_LEVEL: usize = 37;
    pub const SET_CREATE_RANDOM_COPS: usize = 38;
    pub const GET_PLAYER_WANTED_LEVEL: usize = 39;
    pub const CLEAR_PLAYER_WANTED_LEVEL: usize = 40;
    pub const SET_POLICE_IGNORE_PLAYER: usize = 41;
    pub const SET_WANTED_SUPPRESSED: usize = 42;
    pub const SET_ALL_POLICE_IGNORE_PED: usize = 43;
    pub const SET_FORCE_SUPPRESS_INCIDENTS: usize = 44;
    pub const DISABLE_INCIDENTS_THIS_FRAME: usize = 45;
    pub const SET_DISPATCH_COPS_FOR_PLAYER: usize = 46;
    pub const SUPPRESS_CRIME_THIS_FRAME: usize = 47;
    pub const SET_INVESTIGATIONS_SUPPRESSED: usize = 48;
    pub const SET_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME: usize = 49;
    pub const SET_RANDOM_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME: usize = 50;
    pub const SET_PARKED_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME: usize = 51;
    pub const SET_PED_DENSITY_MULTIPLIER_THIS_FRAME: usize = 52;
    pub const SET_SCENARIO_PED_DENSITY_MULTIPLIER_THIS_FRAME: usize = 53;
    pub const SET_RANDOM_TRAINS: usize = 54;
    pub const SET_RANDOM_BOATS: usize = 55;
    pub const SET_VEHICLE_DENSITY_MULTIPLIER_ON_ROADS_THIS_FRAME: usize = 56;
    pub const SET_WANDERING_PED_DENSITY_MULTIPLIER_THIS_FRAME: usize = 57;
    pub const SET_VEHICLE_DENSITY_MULTIPLIER_CAP: usize = 58;
    pub const SET_PARKED_VEHICLE_DENSITY_MULTIPLIER_CAP: usize = 59;
    pub const SET_MAX_AMBIENT_PED_DENSITY_MULTIPLIER: usize = 60;
    pub const DISABLE_AMBIENT_ROAD_POPULATION: usize = 61;
    pub const ENABLE_AMBIENT_POPULATION_TYPE: usize = 62;
    pub const CLEAR_AMBIENT_VEHICLE_POPULATION: usize = 63;
    pub const SET_VEHICLE_POPULATION_BUDGET: usize = 64;
    pub const SET_DISABLE_RANDOM_TRAINS_THIS_FRAME: usize = 65;
    pub const CLEAR_ALL_PED_POPULATION: usize = 66;
    pub const CLEAR_AREA_OF_PEDS: usize = 67;
    pub const CLEAR_ALL_AMBIENT_POPULATION_OF_TYPE: usize = 68;
    pub const IS_CONTROL_JUST_PRESSED: usize = 69;
    pub const SET_PLAYER_WANTED_LEVEL: usize = 70;
}

/// Script names seen in ragetools/vi-natives' notes (names of the scripts' source files). Used
/// only to label hashes in the log and to accept names in `cru_matar`. NOT measured by us: that
/// a running thread's name hash is the joaat of one of these is known for `story000` only
/// (0x5B5EEFFE, quoted by vi-natives). Which of them are missions is not known either.
pub const NOMES_DE_SCRIPT: &[&str] = &[
    // vistos rodando no jogo em 2026-12-15 (hash do log = joaat do nome): eventos de rua e apoio da história
    "nieauthored", "storyhubs", "coppatdown", "drivethrumeltdown",
    "acthub", "activityhub", "addictrecoverycenter", "airportheistarmouredtruck", "airportheistbondbeach",
    "airportheistbondbusintro", "airportheistcateringtruck", "airportheistdrone", "airportheistfinale",
    "airportheistgangintegrationintro", "arcadegamehunter", "arcadegamesurvivor", "bankheistfinale",
    "bankheistprepacquireexplosives", "bankheistprepcartelkidnap", "bankheistpreprescuesafecracker",
    "bankheistprepstealsafe", "basketballchallengedowntown", "beachbumpreacherrant", "billionairefinale",
    "billionairepenthouse", "billionairepickup", "billionaireprecinctassault", "boatdisaster",
    "brokendowncarracer", "brokendowncarwanted", "clubmeet", "clubscuffle", "clubstealcar", "clubvideo",
    "coastguardcargoship", "coastguardstealhelis", "compoundcriminalcartheftring",
    "compoundcriminaldrugkingpin", "compoundkoltdocks", "compoundkoltworkvangarage", "couchloader",
    "cubanintro", "dirtracerfinale", "drugplaneaftermath", "farmhouseemergency", "fightchallenge",
    "freewaychallenge", "gamemodes", "gunnut", "hangoutpartnertattoo", "introprologue", "lifeguardtower",
    "meditationminigame", "mistermangrovehelicopterhunt", "moneykidnap", "moneypartyhard", "motelambulance",
    "motelgetpainkillers", "motelmudclub", "narcoboatrunner", "overpassidiots", "planesmuggling",
    "planesmugglingdoublecross", "policechopperhunt", "realestate", "regions", "robberboatchase",
    "robbergetvehicle", "shared", "story000", "targetpracticefriendlyfire", "targetpracticerednecks",
    "treasurehuntercharter", "vehicleracing", "worldevents",
];

/// Jenkins one-at-a-time over the lower-cased name: the game's 32-bit name hash.
/// Nível de trânsito/pedestres mandado pelo servidor em tempo real (`__lv:transito [n]`); 255 = usa o config.
/// Vale no próximo tick (o plano lê `nivel` a cada tick). Os "tetos" do nível 2 ficam até fechar o jogo.
pub static TRANSITO_SERVIDOR: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(u8::MAX);

/// `__lv:transito` [n]: 0 = trânsito e pedestres do jogo, 1 = zera (nativas confirmadas), 2 = zera tudo,
/// -1 = volta ao config. `None` se não é este evento.
pub fn evento_transito(nome: &str, args: &str) -> Option<String> {
    if nome != "__lv:transito" {
        return None;
    }
    let v = args.trim().trim_start_matches('[').trim_end_matches(']').split(',').next()?.trim().trim_matches('"').to_string();
    let n = v.parse::<f64>().ok()? as i32;
    Some(definir_transito(n))
}

pub fn ler_evento_procurado(nome: &str, args: &str) -> Option<i32> {
    if nome != "__lv:procurado" {
        return None;
    }
    let v = args.trim().trim_start_matches('[').trim_end_matches(']').split(',').next()?.trim().trim_matches('"').to_string();
    Some(v.parse::<f64>().ok()? as i32)
}

pub fn evento_procurado(nome: &str, args: &str) -> Option<String> {
    ler_evento_procurado(nome, args).map(definir_procurado)
}

/// Procurado mandado pelo dono do servidor (`procurado = n` no `game` / evento `__lv:procurado [n]`).
/// -1 = jogo branco: ninguém fica procurado, polícia ignora o jogador (cru_policia normal).
/// 0..6 = o servidor manda: o cru mantém o nível do jogador IGUAL a n (crime do jogo não muda nada, porque
/// incidentes continuam suprimidos), a polícia deixa de ignorar o jogador e o máximo vira 6 (valor do jogo,
/// medido no log: "nivel maximo de procurado era 6"). Só vale com `cru_policia >= 1`.
pub static PROCURADO_SERVIDOR: std::sync::atomic::AtomicI8 = std::sync::atomic::AtomicI8::new(-1);

pub fn definir_procurado(n: i32) -> String {
    let novo = if n < 0 { -1 } else { n.min(6) as i8 };
    PROCURADO_SERVIDOR.store(novo, std::sync::atomic::Ordering::Relaxed);
    if novo < 0 { "policia: servidor devolveu ao jogo branco (sem procurado)".into() } else { format!("policia: servidor manda no procurado: nivel {novo}") }
}

fn procurado_servidor() -> Option<i32> {
    let v = PROCURADO_SERVIDOR.load(std::sync::atomic::Ordering::Relaxed);
    (v >= 0).then_some(v as i32)
}

/// Com procurado do servidor, os ajustes de polícia que travam o procurado mudam de valor (ou não rodam).
/// `None` = não chama neste modo.
fn args_policia_servidor(nativa: usize) -> Option<&'static [Arg]> {
    match nativa {
        id::SET_MAX_WANTED_LEVEL => Some(&[Arg::Int(6)]),
        id::SET_POLICE_IGNORE_PLAYER | id::SET_ALL_POLICE_IGNORE_PED => Some(&[Arg::Jogador, Arg::Int(0)]),
        id::SET_WANTED_SUPPRESSED => Some(&[Arg::Int(0)]),
        _ => None,
    }
}

pub fn definir_transito(n: i32) -> String {
    let novo = if n < 0 { u8::MAX } else { n.min(2) as u8 };
    TRANSITO_SERVIDOR.store(novo, std::sync::atomic::Ordering::Relaxed);
    if novo == u8::MAX { "transito: servidor devolveu ao config".into() } else { format!("transito: servidor pediu nivel {novo}") }
}

pub fn joaat(s: &str) -> u32 {
    let mut h = 0u32;
    for b in s.bytes() {
        h = h.wrapping_add(b.to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

pub fn nome_de_script(hash: u32) -> Option<&'static str> {
    NOMES_DE_SCRIPT.iter().copied().find(|n| joaat(n) == hash)
}

/// The `cru*` keys of `sixm.ini`.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Config {
    /// `cru = 1`. With 0 (default) nothing in this module runs, whatever the other keys say.
    pub cru: bool,
    /// `cru_<recurso> = 0|1|2`, in the order of `RECURSOS`. `None` = not in the file = 1.
    pub niveis: [Option<u8>; 7],
    /// `cru_matar`: name hashes of the scripts `cru_missoes` may terminate.
    pub matar: Vec<u32>,
    /// `cru_matar_modo`: 0 (default) = old way (current thread by id; measured not to work),
    /// 1 = read the game's thread array and never touch the thread we run in (we must find
    /// ourselves in it), 2 = like 1 but also when we cannot find ourselves (riskier).
    pub matar_modo: u8,
    /// `cru_controles`: input hashes (rage__InputType) for DISABLE_CONTROL_ACTION every tick,
    /// with the BOOL 3rd argument. Empty (default) = not called.
    pub controles: Vec<(u32, bool)>,
    /// v48 `cru_controles_pad = 0|1|2`: 1st argument of DISABLE_CONTROL_ACTION. [file] it picks
    /// the control object (0x00A335D0: 0, 1 and other values go to three different getters).
    pub controles_pad: u8,
    /// v48 `cru_celular_fechar = 0`: no _DESTROY_MOBILE_PHONE_FOR_PED (only cru_controles).
    /// [game 2026-12-15] destroying every tick made the ped pull the phone out and put it away in a loop.
    pub celular_nao_fechar: bool,
    /// v48 `cru_sonda = segundos` (0..120, 0 = off): after load/`N reload`, logs every input action
    /// "just pressed" on pads 0..2 and every change of the phone state, to find the phone key.
    pub sonda: u8,
    /// v100 `cru_celular_jogador = 0|1` (server key): 1 = the story phone is closed on the SAME tick it shows up
    /// (no 3 s wait, no give-up), unless the player himself pressed INPUT_PHONE (0x25418315, the action his own
    /// VODKA binding sends) on pad 0..2 in the last `CELULAR_JOGADOR_MS`; a phone the player opened stays open
    /// until it closes. Uses only IS_CONTROL_JUST_PRESSED / _IS_PED_MOBILE_PHONE_ACTIVE /
    /// _DESTROY_MOBILE_PHONE_FOR_PED (hash-checked like every native here).
    pub celular_jogador: bool,
    /// `cru_tempo = 0|1|2` (TAB/weapon-wheel slow motion; see `game::tempo`). 0 (default) = off,
    /// 1 = only log when one of the game's time-scale slots goes below 1.0, 2 = also put every slot
    /// and the combined value back to 1.0 (the same values the game's own reset writes).
    pub tempo: u8,
    /// `cru_procurado = -1|0..6` (server key): None/-1 = blank (no wanted). 0..6 = the server owns the
    /// player's wanted level (`PROCURADO_SERVIDOR`). Also live: event `__lv:procurado [n]`.
    pub procurado: Option<i8>,
    /// `cru_bloquear = 0|1|2|3` (needs `cru_matar` + `cru_matar_modo >= 1` for 1, and
    /// `cru_missoes >= 1`). 0 (default) = the thread list is checked every 5 s. 1 = every tick, so a
    /// script of `cru_matar` is ended as soon as it appears. 2 = also put our function in the game's
    /// "start a script" slot (`game::scripts::START_SLOT`) only to WRITE every start in the log.
    /// 3 = like 2, and starts of `cru_matar` names are refused (the slot returns 0, as the game's
    /// own function does for a script that is not loaded).
    pub bloquear: u8,
    /// `cru_matar_jeito = 0|1|2`: how a script of `cru_matar` is ended. 0 (default) =
    /// TERMINATE_THREAD. 1 = _REQUEST_THREAD_EXIT only (the script leaves by itself, with its own
    /// clean-up, IF it checks the request). 2 = ask first, TERMINATE_THREAD after `SAIDA_ESPERA_MS`.
    pub matar_jeito: u8,
    /// `cru_missao_flag = 0|1|2`: 1 = log the mission flag byte (`game::scripts::MISSION_FLAG`)
    /// when it changes. 2 = also SET_MISSION_FLAG(TRUE) once a second while it reads 0.
    pub missao_flag: u8,
    /// `cru_permitir = nome, 0xHASH, ...` (v47): with `cru_bloquear = 4` ONLY these scripts may
    /// start or keep running; every other start is refused and every other thread is asked to
    /// leave. Empty = `PERMITIR_PADRAO`. `story000` (our tick runs in it) is always allowed.
    pub permitir: Vec<u32>,
}

/// v47 default allowlist for `cru_bloquear = 4`: scripts seen running at boot, before the player
/// touched anything, in the v46 logs (2026-12-15). The 0x... ones have
/// unknown names but are there at every boot. Kept minimal on purpose; widen with cru_permitir. NOT in it (measured to be events/missions):
/// vehicleracing, nieauthored, drivethrumeltdown, billionaireprecinctassault. Also left out on
/// purpose: 0xe236abc5, 0xab797626, 0x12aa79d2, 0xca62933d (appear later, not at boot; candidates
/// for the mission "launcher" that draws the map/world markers; blocking them may clear those).
pub const PERMITIR_PADRAO: &[&str] = &[
    "story000", "regions", "0x9866af61", "0x9055121a", "0x8e304ce4", "0xa84e304a",
    // v89c: story000 lança 0xf024c932 (programa pequeno, 0x2bf) logo que o jogador existe, no caminho
    // "continuar" com 0 saves; a lista branca recusava em TODA sessão (logs v86l..v88c: 32.69s, 33.50s,
    // 42.09s) e a tela ficava preta sem nenhum _INITIATE_SCREEN_FADE_OUT de script. Liberado.
    "0xf024c932",
];

/// v91c: entram na lista branca MESMO com `cru_permitir` do servidor (que antes substituía o padrão e
/// deixava 0xf024c932 de fora). Medido (logs v90c 2026-12-17, sixm-client-2..7): story000 no caminho
/// "continuar" com 0 saves lança 0xf024c932 ~1 vez/s; a lista branca recusava (ou matava em 101 ms) em
/// TODAS as sessões e a tela ficava preta sem nenhum _INITIATE_SCREEN_FADE_OUT. O story000 só segue
/// (mostra o mundo) quando esse script roda.
pub const SEMPRE_PERMITIDOS: &[u32] = &[0x5B5E_EFFE /* story000 */, 0xF024_C932];

/// v92c: 0xf024c932 é a abertura ("Vice City, dois anos antes" + cutscene com "segure Shift"). Precisa rodar
/// para o mundo aparecer (v91c), mas segura o controle para sempre (log v91c sixm-client-8: tela clara,
/// carregando 0, controle 0 por 90 s+, DarControle não pega). Quando primeira.rs vê isso, liga esta
/// marca: a lista branca passa a encerrar e recusar 0xf024c932 (story000 está congelado e não segue o prólogo).
pub const ABERTURA: u32 = 0xF024_C932;

/// Auditoria (docs/scripts-auditoria.md): conteúdo de história/atividade com NOME conhecido, visto largando
/// nos logs (crash1 + teste41) ANTES do jogador ficar livre. Nenhum monta o mundo; com a lista branca ligada
/// são recusados desde o boot (a porta aberta do v90c continua valendo para o resto, como a abertura).
pub const SEMPRE_RECUSADOS: &[u32] = &[
    0x71BD_9CF7, /* nieauthored */
    0xEE31_86AF, /* billionaireprecinctassault */
    0x3B87_E6A5, /* vehicleracing */
    0x5CC8_BB14, /* drivethrumeltdown */
    0x074C_5C69, /* storyhubs */
    0x26AE_A22E, /* acthub */
];
pub static ABERTURA_ENCERRAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// v116c: scripts que o jogo larga de novo logo depois de encerrados (o story000 relança 0x9513bb24 a cada
/// ~2 s enquanto o jogador está na tela de personagem). Cada volta rodava ~200 ms e a tela piscava. Depois de
/// `REPETIDO_VEZES` encerramentos o nome entra aqui e a largada passa a ser recusada (com a lista branca).
pub const REPETIDO_VEZES: u32 = 2;
static REPETIDOS: [std::sync::atomic::AtomicU32; 32] = [const { std::sync::atomic::AtomicU32::new(0) }; 32];

/// Põe um nome na lista dos repetidos. false = já estava (ou a lista encheu).
pub fn marcar_repetido(h: u32) -> bool {
    use std::sync::atomic::Ordering;
    if h == 0 || repetido(h) {
        return false;
    }
    REPETIDOS.iter().any(|s| s.compare_exchange(0, h, Ordering::AcqRel, Ordering::Acquire).is_ok())
}

pub fn repetido(h: u32) -> bool {
    h != 0 && REPETIDOS.iter().any(|s| s.load(std::sync::atomic::Ordering::Acquire) == h)
}

/// Quantas vezes o nome já foi encerrado; devolve true quando acabou de virar repetido.
pub fn contar_encerrado(contagem: &mut Vec<(u32, u32)>, h: u32) -> bool {
    let n = match contagem.iter_mut().find(|c| c.0 == h) {
        Some(c) => {
            c.1 += 1;
            c.1
        }
        None => {
            contagem.push((h, 1));
            1
        }
    };
    n == REPETIDO_VEZES && marcar_repetido(h)
}

fn abertura_encerrada(h: u32) -> bool {
    h == ABERTURA && ABERTURA_ENCERRAR.load(std::sync::atomic::Ordering::Acquire)
}

pub fn permitir_padrao() -> Vec<u32> {
    parse_matar(&PERMITIR_PADRAO.join(",")).unwrap_or_default()
}

impl Config {
    /// Takes one `key = value` pair. Returns false when the key is not ours or the value is bad
    /// (a bad value changes nothing).
    pub fn set(&mut self, chave: &str, valor: &str) -> bool {
        let valor = valor.trim();
        if chave == "cru" {
            return match valor {
                "0" => {
                    self.cru = false;
                    true
                }
                "1" => {
                    self.cru = true;
                    true
                }
                _ => false,
            };
        }
        let Some(resto) = chave.strip_prefix("cru_") else { return false };
        if resto == "matar_modo" {
            return match valor.parse::<u8>() {
                Ok(v) if v <= 2 => {
                    self.matar_modo = v;
                    true
                }
                _ => false,
            };
        }
        for (k, max, campo) in [("bloquear", 4u8, 0usize), ("matar_jeito", 2, 1), ("missao_flag", 2, 2)] {
            if resto == k {
                return match valor.parse::<u8>() {
                    Ok(v) if v <= max => {
                        *[&mut self.bloquear, &mut self.matar_jeito, &mut self.missao_flag][campo] = v;
                        true
                    }
                    _ => false,
                };
            }
        }
        if resto == "procurado" {
            return match valor.parse::<i8>() {
                Ok(v) if (-1..=6).contains(&v) => {
                    self.procurado = Some(v);
                    true
                }
                _ => false,
            };
        }
        if resto == "tempo" {
            return match valor.parse::<u8>() {
                Ok(v) if v <= 2 => {
                    self.tempo = v;
                    true
                }
                _ => false,
            };
        }
        if resto == "controles_pad" || resto == "celular_fechar" || resto == "sonda" || resto == "celular_jogador" {
            let max = if resto == "sonda" { 120 } else if resto == "controles_pad" { 2 } else { 1 };
            return match valor.parse::<u8>() {
                Ok(v) if v <= max => {
                    match resto {
                        "controles_pad" => self.controles_pad = v,
                        "celular_fechar" => self.celular_nao_fechar = v == 0,
                        "celular_jogador" => self.celular_jogador = v == 1,
                        _ => self.sonda = v,
                    }
                    true
                }
                _ => false,
            };
        }
        if resto == "controles" {
            return match parse_controles(valor) {
                Some(l) => {
                    self.controles = l;
                    true
                }
                None => false,
            };
        }
        if resto == "permitir" {
            return match parse_matar(valor) {
                Some(l) => {
                    self.permitir = l;
                    true
                }
                None => false,
            };
        }
        if resto == "matar" {
            return match parse_matar(valor) {
                Some(l) => {
                    self.matar = l;
                    true
                }
                None => false,
            };
        }
        let Some(i) = RECURSOS.iter().position(|(_, n)| *n == resto) else { return false };
        match valor.parse::<u8>() {
            Ok(v) if v <= 2 => {
                self.niveis[i] = Some(v);
                true
            }
            _ => false,
        }
    }

    /// 0 = off, 1 = `Confirmado` natives only, 2 = also `Incerto`.
    pub fn nivel(&self, r: Recurso) -> u8 {
        if !self.cru {
            return 0;
        }
        if r == Recurso::Transito {
            let s = TRANSITO_SERVIDOR.load(std::sync::atomic::Ordering::Relaxed);
            if s != u8::MAX {
                return s;
            }
        }
        RECURSOS.iter().position(|(x, _)| *x == r).map_or(0, |i| self.niveis[i].unwrap_or(1))
    }

    /// v47: `cru_bloquear = 4` = allowlist mode.
    pub fn lista_branca(&self) -> bool {
        self.bloquear >= 4
    }

    /// The allowlist in use (`cru_permitir` or the default), always with `SEMPRE_PERMITIDOS`.
    pub fn permitidos(&self) -> Vec<u32> {
        let mut v = if self.permitir.is_empty() { permitir_padrao() } else { self.permitir.clone() };
        for s in SEMPRE_PERMITIDOS {
            if !v.contains(s) {
                v.push(*s);
            }
        }
        v
    }

    /// True when a running script with this name hash must be ended.
    pub fn alvo(&self, nome: u32) -> bool {
        if abertura_encerrada(nome) {
            return true;
        }
        if self.lista_branca() {
            nome != 0 && nome != joaat("story000") && !self.permitidos().contains(&nome)
        } else {
            self.matar.contains(&nome)
        }
    }

    fn mata_algo(&self) -> bool {
        !self.matar.is_empty() || self.lista_branca()
    }

    pub fn descrever(&self) -> String {
        let partes: Vec<String> = RECURSOS.iter().map(|(r, n)| format!("{n}={}", self.nivel(*r))).collect();
        format!(
            "cru={} {} matar={:x?} matar_modo={} matar_jeito={} bloquear={} missao_flag={} controles={:x?} celular_jogador={} tempo={} permitir={:x?}",
            self.cru as u8,
            partes.join(" "),
            self.matar,
            self.matar_modo,
            self.matar_jeito,
            self.bloquear,
            self.missao_flag,
            self.controles,
            self.celular_jogador as u8,
            self.tempo,
            if self.lista_branca() { self.permitidos() } else { self.permitir.clone() }
        )
    }
}

/// `nome, 0xHASH, ...`. A name becomes its joaat. Any bad item rejects the whole list.
pub fn parse_matar(v: &str) -> Option<Vec<u32>> {
    let mut out = Vec::new();
    for item in v.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let h = match item.strip_prefix("0x").or_else(|| item.strip_prefix("0X")) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None if item.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') => joaat(item),
            None => return None,
        };
        if h == 0 || out.len() >= 64 {
            return None;
        }
        if !out.contains(&h) {
            out.push(h);
        }
    }
    Some(out)
}

/// Input names accepted in `cru_controles`. Hash and value from ragetools/vi-natives
/// `enums/latest.json` (rage__InputType); [file] the same (hash, value) pairs are in the user's
/// executable's parser table (0x25418315 -> 56 at file offset 0x618DA90, 0x43D3B373 -> 375 at
/// 0x618E984). DISABLE_CONTROL_ACTION looks the hash up in a hash map (0x00B1B050). NOT measured:
/// which of them is the key that opens the phone (arrow up on the pad).
pub const CONTROLES_CONHECIDOS: &[(&str, u32)] = &[
    ("INPUT_PHONE", 0x2541_8315),
    ("INPUT_CELLPHONE_CANCEL", 0x43D3_B373),
];

/// `INPUT_PHONE, 0x25418315/1, ...`: a known name or a hash, optional `/0` or `/1` for the
/// native's BOOL 3rd argument (default 0). Any bad item rejects the whole list.
pub fn parse_controles(v: &str) -> Option<Vec<(u32, bool)>> {
    let mut out: Vec<(u32, bool)> = Vec::new();
    for item in v.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let (nome, b) = match item.split_once('/') {
            Some((n, "0")) => (n.trim(), false),
            Some((n, "1")) => (n.trim(), true),
            Some(_) => return None,
            None => (item, false),
        };
        let h = match nome.strip_prefix("0x").or_else(|| nome.strip_prefix("0X")) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => CONTROLES_CONHECIDOS.iter().find(|(n, _)| n.eq_ignore_ascii_case(nome))?.1,
        };
        if h == 0 || out.len() >= 16 {
            return None;
        }
        if !out.iter().any(|(x, _)| *x == h) {
            out.push((h, b));
        }
    }
    Some(out)
}

/// One entry of the game's script thread array (see `game::scripts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Thread {
    pub ptr: u64,
    pub id: u32,
    pub estado: u8,
    pub nome: u32,
    /// u32 at +0x420 (third part of the program GUID; VISE: the mission id on launcher + mission).
    pub guid: u32,
    /// u32 at +0x3A8 (3 = exit requested by _REQUEST_THREAD_EXIT).
    pub saida: u32,
}

/// Reads the script thread array. `None` when anything is unreadable or implausible.
pub fn ler_threads(mem: &dyn Mem, base: u64) -> Option<Vec<Thread>> {
    use game::scripts::*;
    let arr = mem.u64(base + THREAD_ARRAY as u64)?;
    let n = mem.u16(base + THREAD_COUNT as u64)? as usize;
    if n > MAX_THREADS || (n > 0 && (arr < 0x10000 || arr % 8 != 0)) {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let ptr = mem.u64(arr + i as u64 * 8)?;
        if ptr < 0x10000 || ptr % 8 != 0 {
            return None;
        }
        out.push(Thread {
            ptr,
            id: mem.u32(ptr + T_ID)?,
            estado: mem.u8(ptr + T_STATE)?,
            nome: mem.u32(ptr + T_NAME)?,
            guid: mem.u32(ptr + T_GUID_ID)?,
            saida: mem.u32(ptr + T_EXIT)?,
        });
    }
    Some(out)
}

/// `cru_matar_modo` 1/2: ids to terminate. Never id 0, never a thread in a state the iterator
/// skips (4, 5, 6) or 7, never a thread whose pointer is one of `atual` (the interpreter argument
/// and the object at its +8). Mode 1 also needs one of `atual` to be in the array (we found
/// ourselves); otherwise `Err` with the reason.
pub fn decidir_matar_ptr(ts: &[Thread], alvo: &dyn Fn(u32) -> bool, atual: [u64; 2], forcar: bool) -> Result<Vec<u32>, String> {
    let achou = ts.iter().any(|t| atual.contains(&t.ptr));
    if !achou && !forcar {
        return Err(format!("o thread atual ({:#x} / {:#x}) nao esta na lista do jogo", atual[0], atual[1]));
    }
    Ok(ts
        .iter()
        .filter(|t| t.id != 0 && !(4..=7).contains(&t.estado) && !atual.contains(&t.ptr) && t.nome != joaat("story000") && alvo(t.nome))
        .map(|t| t.id)
        .take(MAX_MORTES_POR_VEZ)
        .collect())
}

/// True when the handler bytes at `base + rva` carry the native's hash the way every handler in
/// the file does: `mov rcx, <hash>` (48 B9 imm64) on its "negative argument count" path.
/// [file] for the natives in `TABELA` the pattern sits between +0x2A and +0x7B of the handler.
pub fn conferir(mem: &dyn Mem, base: u64, n: &Nativa) -> bool {
    conferir_hash(mem, base, n.rva, n.hash)
}

/// Same check for any (handler RVA, native hash) pair (used by `pvp`).
pub fn conferir_hash(mem: &dyn Mem, base: u64, rva: u32, hash: u64) -> bool {
    if rva < game::BUILD.text_rva.0 || rva >= game::BUILD.text_rva.1 {
        return false;
    }
    let Some(code) = mem.bytes(base + rva as u64, 0x100) else { return false };
    let mut pat = [0u8; 10];
    pat[0] = 0x48;
    pat[1] = 0xB9;
    pat[2..].copy_from_slice(&hash.to_le_bytes());
    code.windows(10).any(|w| w == pat)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arg {
    /// One cell holding a 32-bit int or a BOOL (0 / 1).
    Int(i32),
    /// One cell holding an f32.
    F32(f32),
    /// The two cells PLAYER_PED_ID returned.
    Jogador,
}

/// A native that is simply called again and again with fixed arguments.
pub struct Ajuste {
    /// Index in `TABELA`; its `recurso` and `estado` decide when it runs.
    pub nativa: usize,
    pub args: &'static [Arg],
    /// Minimum time between two calls. 0 = "this frame" natives: every tick `vivo` lets through.
    pub cada_ms: u32,
}

/// "This frame" natives must be repeated every frame; the tick throttle in `vivo` bounds them.
const QUADRO: u32 = 0;
/// Persistent switches are written again every 2 s in case a game script changes them back.
const LENTO: u32 = 2000;
const ZERO: &[Arg] = &[Arg::F32(0.0)];
const NAO: &[Arg] = &[Arg::Int(0)];
const SIM: &[Arg] = &[Arg::Int(1)];
const JOGADOR_SIM: &[Arg] = &[Arg::Jogador, Arg::Int(1)];

pub const AJUSTES: &[Ajuste] = &[
    Ajuste { nativa: id::CLEAR_CACHED_OBJECTIVE, args: &[], cada_ms: 1000 },
    Ajuste { nativa: id::UI_DESTROY_MISSION_HUD, args: &[], cada_ms: 1000 },
    Ajuste { nativa: id::DISABLE_SHOCKING_EVENTS, args: SIM, cada_ms: LENTO },
    Ajuste { nativa: id::SET_SUPPRESS_AMBIENT_EVENTS, args: SIM, cada_ms: LENTO },
    Ajuste { nativa: id::SET_MAX_WANTED_LEVEL, args: NAO, cada_ms: LENTO },
    Ajuste { nativa: id::SET_CREATE_RANDOM_COPS, args: NAO, cada_ms: LENTO },
    Ajuste { nativa: id::SET_POLICE_IGNORE_PLAYER, args: JOGADOR_SIM, cada_ms: LENTO },
    Ajuste { nativa: id::SET_WANTED_SUPPRESSED, args: SIM, cada_ms: LENTO },
    Ajuste { nativa: id::SET_ALL_POLICE_IGNORE_PED, args: JOGADOR_SIM, cada_ms: LENTO },
    Ajuste { nativa: id::SET_FORCE_SUPPRESS_INCIDENTS, args: SIM, cada_ms: LENTO },
    Ajuste { nativa: id::DISABLE_INCIDENTS_THIS_FRAME, args: &[], cada_ms: QUADRO },
    Ajuste { nativa: id::SET_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME, args: ZERO, cada_ms: QUADRO },
    Ajuste { nativa: id::SET_RANDOM_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME, args: ZERO, cada_ms: QUADRO },
    Ajuste { nativa: id::SET_PARKED_VEHICLE_DENSITY_MULTIPLIER_THIS_FRAME, args: ZERO, cada_ms: QUADRO },
    Ajuste { nativa: id::SET_PED_DENSITY_MULTIPLIER_THIS_FRAME, args: ZERO, cada_ms: QUADRO },
    Ajuste { nativa: id::SET_SCENARIO_PED_DENSITY_MULTIPLIER_THIS_FRAME, args: ZERO, cada_ms: QUADRO },
    Ajuste { nativa: id::SET_VEHICLE_DENSITY_MULTIPLIER_ON_ROADS_THIS_FRAME, args: ZERO, cada_ms: QUADRO },
    Ajuste { nativa: id::SET_WANDERING_PED_DENSITY_MULTIPLIER_THIS_FRAME, args: ZERO, cada_ms: QUADRO },
    Ajuste { nativa: id::SET_RANDOM_TRAINS, args: NAO, cada_ms: LENTO },
    Ajuste { nativa: id::SET_RANDOM_BOATS, args: NAO, cada_ms: LENTO },
    Ajuste { nativa: id::SET_VEHICLE_DENSITY_MULTIPLIER_CAP, args: ZERO, cada_ms: LENTO },
    Ajuste { nativa: id::SET_PARKED_VEHICLE_DENSITY_MULTIPLIER_CAP, args: ZERO, cada_ms: LENTO },
    Ajuste { nativa: id::SET_MAX_AMBIENT_PED_DENSITY_MULTIPLIER, args: ZERO, cada_ms: LENTO },
    Ajuste { nativa: id::ENABLE_AMBIENT_POPULATION_TYPE, args: &[Arg::Int(0), Arg::Int(0)], cada_ms: LENTO },
    Ajuste { nativa: id::ENABLE_AMBIENT_POPULATION_TYPE, args: &[Arg::Int(0), Arg::Int(1)], cada_ms: LENTO },
    Ajuste { nativa: id::ENABLE_AMBIENT_POPULATION_TYPE, args: &[Arg::Int(0), Arg::Int(2)], cada_ms: LENTO },
    Ajuste { nativa: id::ENABLE_AMBIENT_POPULATION_TYPE, args: &[Arg::Int(0), Arg::Int(3)], cada_ms: LENTO },
    Ajuste { nativa: id::SET_VEHICLE_POPULATION_BUDGET, args: NAO, cada_ms: LENTO },
    Ajuste { nativa: id::CLEAR_ALL_AMBIENT_POPULATION_OF_TYPE, args: &[Arg::Int(0)], cada_ms: LENTO },
    Ajuste { nativa: id::CLEAR_ALL_AMBIENT_POPULATION_OF_TYPE, args: &[Arg::Int(1)], cada_ms: LENTO },
    Ajuste { nativa: id::CLEAR_ALL_AMBIENT_POPULATION_OF_TYPE, args: &[Arg::Int(2)], cada_ms: LENTO },
    Ajuste { nativa: id::CLEAR_ALL_AMBIENT_POPULATION_OF_TYPE, args: &[Arg::Int(3)], cada_ms: LENTO },
];

/// Natives used by the hand-written steps of `Plano::tick` (not in `AJUSTES`), per feature.
const PASSOS: &[(Recurso, &[usize])] = &[
    (Recurso::Celular, &[id::IS_PED_MOBILE_PHONE_ACTIVE, id::DESTROY_MOBILE_PHONE_FOR_PED]),
    (
        Recurso::Missoes,
        &[
            id::SCRIPT_THREAD_ITERATOR_RESET,
            id::SCRIPT_THREAD_ITERATOR_GET_NEXT_THREAD_ID,
            id::GET_NAME_OF_SCRIPT_WITH_THIS_ID,
            id::TERMINATE_THREAD,
            id::GET_ID_OF_THIS_THREAD,
        ],
    ),
    (Recurso::Policia, &[id::GET_MAX_WANTED_LEVEL, id::GET_PLAYER_WANTED_LEVEL, id::CLEAR_PLAYER_WANTED_LEVEL, id::SET_PLAYER_WANTED_LEVEL]),
];

/// Level a feature must have for a native of this state to be called.
fn nivel_minimo(e: Estado) -> u8 {
    match e {
        Estado::Confirmado => 1,
        Estado::Incerto => 2,
        Estado::Desconhecido => u8::MAX,
    }
}

/// What the plan needs from the game. The real one calls handlers on a script thread.
pub trait Jogo {
    fn chamar(&mut self, n: &'static Nativa, celulas: &[u64]) -> [u64; 4];
    /// Id of the script thread this tick runs in ([file] u32 at thread + 0x348). `None` = unreadable.
    fn id_thread_atual(&self) -> Option<u32>;
    /// The game's script thread array (`cru_matar_modo` >= 1). `None` = unreadable.
    fn threads(&self) -> Option<Vec<Thread>> {
        None
    }
    /// Pointers that may be the thread this tick runs in: the interpreter argument and [arg+8].
    fn atual_ptrs(&self) -> [u64; 2] {
        [0, 0]
    }
    /// `cru_tempo`: the 7 time-scale slots and the combined value (`game::tempo`). `None` = unreadable.
    fn tempo_ler(&self) -> Option<[f32; 8]> {
        None
    }
    /// `cru_tempo = 2`: writes 1.0 to the 7 slots and to the combined value.
    fn tempo_forcar(&mut self) {}
    /// `cru_missao_flag`: the byte at `game::scripts::MISSION_FLAG`. `None` = unreadable.
    fn missao_flag(&self) -> Option<u8> {
        None
    }
    /// v42: `_GET_PAUSE_STATE_FLAGS` (hud.rs, [file] 0x03E86BE0). `None` = not checked / unknown.
    /// Not 0 = pause menu / map (hypothesis: only "0 = playing" is assumed).
    fn pausa(&mut self) -> Option<u8> {
        None
    }
}

/// One script start seen by our function in the start slot (`cru_bloquear >= 2`), packed in a
/// u64 for the lock-free log ring: name hash, descriptor kind (+0: 0 name hash, 1 delegate),
/// low 24 bits of the new thread id, refused.
pub fn largada_empacotar(hash: u32, tipo: u8, id: u32, recusada: bool) -> u64 {
    (hash as u64) << 32 | ((id as u64 & 0xFF_FFFF) << 8) | ((tipo as u64 & 0x7F) << 1) | recusada as u64
}

pub fn largada_linha(v: u64) -> String {
    let hash = (v >> 32) as u32;
    let id = ((v >> 8) & 0xFF_FFFF) as u32;
    let tipo = match (v >> 1) & 0x7F {
        0 => "nome".to_string(),
        1 => "delegate (hash = script que chamou)".to_string(),
        k => format!("tipo {k}"),
    };
    let nome = nome_de_script(hash).unwrap_or("?");
    if v & 1 == 1 {
        format!("cru: largada RECUSADA: {hash:#010x}({nome}) [{tipo}]")
    } else if id == 0 {
        format!("cru: largada: {hash:#010x}({nome}) [{tipo}] -> nao comecou (id 0)")
    } else {
        format!("cru: largada: {hash:#010x}({nome}) [{tipo}] -> thread id {id}")
    }
}

/// What the start slot holds now (`game::scripts::START_SLOT`).
#[derive(Debug, PartialEq, Eq)]
pub enum Slot {
    /// The game's own function: we may put ours.
    Pronto,
    /// Still the file's `xor eax, eax; ret`: the script engine is not set up yet; try later.
    Cedo,
    /// Already our function.
    Nosso,
    /// Something else (another mod?): leave it alone.
    Estranho(u64),
}

/// [file] checks before touching the slot: the START_NEW_SCRIPT core still calls through the
/// slot (`FF 15 disp32`), and the real start function still begins with
/// `push rsi; sub rsp, 0x20; mov r8, [rip+..]` (56 48 83 EC 20 4C 8B 05).
pub fn conferir_largada(mem: &dyn Mem, base: u64, nosso: u64) -> Result<Slot, String> {
    use game::scripts::*;
    let site = mem.bytes(base + START_CALL_SITE as u64, 6).ok_or("chamada da largada ilegivel")?;
    if site[..2] != [0xFF, 0x15] {
        return Err(format!("em {START_CALL_SITE:#010x} nao ha call [rip] ({:02x?})", &site[..2]));
    }
    let disp = i32::from_le_bytes([site[2], site[3], site[4], site[5]]) as i64;
    if START_CALL_SITE as i64 + 6 + disp != START_SLOT as i64 {
        return Err("a chamada da largada nao aponta para o slot medido".into());
    }
    let real = mem.bytes(base + START_REAL as u64, 8).ok_or("funcao de largada ilegivel")?;
    if real != [0x56, 0x48, 0x83, 0xEC, 0x20, 0x4C, 0x8B, 0x05] {
        return Err(format!("o comeco da funcao de largada mudou ({real:02x?})"));
    }
    let v = mem.u64(base + START_SLOT as u64).ok_or("slot da largada ilegivel")?;
    Ok(if v == base + START_REAL as u64 {
        Slot::Pronto
    } else if v == base + START_STUB as u64 {
        Slot::Cedo
    } else if v == nosso && nosso != 0 {
        Slot::Nosso
    } else {
        Slot::Estranho(v)
    })
}

/// Names of the time-scale slots for the log ([file] who writes each one: `game::tempo`).
pub const TEMPO_SLOTS: [&str; 8] = ["0(objeto)", "1(script SET_TIME_SCALE)", "2(mapa/ui 0.1)", "3(camera/efeito)", "4", "5", "6", "final"];

/// True when every value looks like a time scale (finite, 0..=10). Anything else = wrong build.
pub fn tempo_plausivel(v: &[f32; 8]) -> bool {
    v.iter().all(|x| x.is_finite() && (0.0..=10.0).contains(x))
}

/// Indices of the slots (and the combined value, index 7) below 1.0.
/// v189c: quantas trocas lento/1.0 do `cru_tempo` vão inteiras para o log (depois, 1 a cada 100).
pub const TEMPO_TROCAS_LOG: u32 = 6;

pub fn tempo_lentos(v: &[f32; 8]) -> Vec<usize> {
    (0..8).filter(|i| v[*i] < 0.999).collect()
}

/// [file] the live image must still store to the slot and to the combined value from the
/// SET_TIME_SCALE core (`vmovss [rip+disp], xmm0` = C5 FA 11 05 disp32 at both sites).
pub fn conferir_tempo(mem: &dyn Mem, base: u64) -> bool {
    use game::tempo::*;
    let site = |rva: u32, alvo: u32| -> bool {
        let Some(b) = mem.bytes(base + rva as u64, 8) else { return false };
        if b[..4] != [0xC5, 0xFA, 0x11, 0x05] {
            return false;
        }
        let disp = i32::from_le_bytes([b[4], b[5], b[6], b[7]]) as i64;
        (rva as i64 + 8 + disp) == alvo as i64
    };
    site(SITE_SLOT_SCRIPT, SLOTS + 4) && site(SITE_FINAL, FINAL)
}

/// [file] the thread id is the u32 at +0x348 of the thread object (RVA 0x01CD35D0 and
/// 0x04F61ED8 both read it); TERMINATE_THREAD ignores id 0.
pub const THREAD_ID_OFF: u64 = 0x348;

/// v42: after a destroy, wait this long before the next (v41 destroyed every tick: open/close loop).
const CELULAR_DEPOIS_MS: u64 = 3000;
/// v42: this many destroys within `CELULAR_JANELA_MS` = the game keeps reopening it; stop destroying.
const CELULAR_DESISTE: usize = 4;
const CELULAR_JANELA_MS: u64 = 20_000;
/// v48: at most this many `cru: sonda:` lines per load.
const SONDA_MAX_LINHAS: u32 = 400;
/// v100 `cru_celular_jogador`: a press of INPUT_PHONE this recent lets the phone open (the hand animation
/// takes a moment after the key).
pub const CELULAR_JOGADOR_MS: u64 = 2000;
const CELULAR_CADA_MS: u64 = 0; // todo tick: medido no jogo (2026-12-15) que a cada 250 ms o celular chega a aparecer na mao
const PROCURADO_CADA_MS: u64 = 1000;
const SCRIPTS_CADA_MS: u64 = 5000;
/// v48: a tabela `threads do jogo` sai no máximo a cada 30 s se nada mudou.
const FOTO_CADA_MS: u64 = 30_000;
/// The thread iterator must end long before this; if it does not, something is wrong.
const MAX_THREADS: usize = 4096;
const MAX_MORTES_POR_VEZ: usize = 16;
/// `cru_matar_jeito = 2`: time a script gets to leave by itself before TERMINATE_THREAD.
pub const SAIDA_ESPERA_MS: u64 = 5000;
const FLAG_CADA_MS: u64 = 1000;
const SEM_JOGADOR_ESPERA_MS: u64 = 250;

/// Which threads to terminate: the ones whose name is in `matar`, never id 0, never the thread
/// our own tick is running in (we return into its interpreter right after).
pub fn decidir_matar(lista: &[(u32, u32)], matar: &[u32], atual: u32) -> Vec<u32> {
    lista
        .iter()
        .filter(|(id, hash)| *id != 0 && *id != atual && *hash != 0 && matar.contains(hash))
        .map(|(id, _)| *id)
        .take(MAX_MORTES_POR_VEZ)
        .collect()
}

pub struct Plano {
    cfg: Config,
    proximo: Vec<u64>,
    ja_logado: Vec<bool>,
    prox_celular: u64,
    prox_procurado: u64,
    prox_scripts: u64,
    max_lido: bool,
    scripts: Vec<u32>,
    celular_fechado: u32,
    celular_vezes: Vec<u64>,
    celular_desistiu: bool,
    /// v100: last INPUT_PHONE press by the player (ms) and "the open phone is the player's".
    celular_tecla: Option<u64>,
    celular_do_jogador: bool,
    pausa_ult: Option<u8>,
    mortos: u32,
    controles_logado: bool,
    sonda_fim: Option<u64>,
    sonda_linhas: u32,
    sonda_cel: Option<(u64, u64)>,
    tempo_lentos: Vec<usize>,
    tempo_forcado: u32,
    /// v189c: trocas lento/1.0 já escritas no log (a roda de armas do TAB gera 2 linhas por uso; log v187c: dezenas).
    tempo_trocas: u32,
    foto_threads: Vec<(u64, u32, u8, u32)>,
    prox_foto: u64,
    aviso_matar: bool,
    /// Ids asked to leave (`cru_matar_jeito` 1/2): (id, name, when, terminated already).
    pedidos: Vec<(u32, u32, u64, bool)>,
    encerrados: Vec<(u32, u32)>,
    flag_lida: Option<u8>,
    prox_flag: u64,
    flag_postas: u32,
    parado: Option<String>,
    pub chamadas: u64,
}

impl Plano {
    pub fn novo(cfg: Config) -> Plano {
        if let Some(v) = cfg.procurado {
            definir_procurado(v as i32);
        }
        Plano {
            cfg,
            proximo: vec![0; AJUSTES.len()],
            ja_logado: vec![false; AJUSTES.len()],
            prox_celular: 0,
            prox_procurado: 0,
            prox_scripts: 0,
            max_lido: false,
            scripts: Vec::new(),
            celular_fechado: 0,
            celular_vezes: Vec::new(),
            celular_desistiu: false,
            celular_tecla: None,
            celular_do_jogador: false,
            pausa_ult: None,
            mortos: 0,
            controles_logado: false,
            sonda_fim: None,
            sonda_linhas: 0,
            sonda_cel: None,
            tempo_lentos: Vec::new(),
            tempo_forcado: 0,
            tempo_trocas: 0,
            foto_threads: Vec::new(),
            prox_foto: 0,
            aviso_matar: false,
            pedidos: Vec::new(),
            encerrados: Vec::new(),
            flag_lida: None,
            prox_flag: 0,
            flag_postas: 0,
            parado: None,
            chamadas: 0,
        }
    }

    /// `N permitir`: adds a name hash to the allowlist at runtime.
    pub fn permitir(&mut self, h: u32) {
        if self.cfg.permitir.is_empty() {
            self.cfg.permitir = permitir_padrao();
        }
        if !self.cfg.permitir.contains(&h) {
            self.cfg.permitir.push(h);
        }
    }

    pub fn parado(&self) -> Option<&str> {
        self.parado.as_deref()
    }

    fn ativa(&self, i: usize) -> bool {
        let n = &TABELA[i];
        n.risco == Risco::Nenhum && self.cfg.nivel(n.recurso) >= nivel_minimo(n.estado)
    }

    fn passo(&self, r: Recurso) -> bool {
        self.cfg.nivel(r) >= 1
    }

    /// Indices in `TABELA` of every native this plan can call with its configuration.
    pub fn usadas(&self) -> Vec<usize> {
        let mut out: Vec<usize> = AJUSTES.iter().map(|a| a.nativa).filter(|i| self.ativa(*i)).collect();
        for (r, ids) in PASSOS {
            if self.passo(*r) {
                out.extend(ids.iter().copied().filter(|i| *i != id::TERMINATE_THREAD || (self.cfg.mata_algo() && self.cfg.matar_jeito != 1)));
                if *r == Recurso::Missoes && self.cfg.mata_algo() && self.cfg.matar_jeito >= 1 {
                    out.push(id::REQUEST_THREAD_EXIT);
                }
                if *r == Recurso::Missoes && self.cfg.missao_flag >= 2 {
                    out.push(id::SET_MISSION_FLAG);
                }
                if *r == Recurso::Celular && !self.cfg.controles.is_empty() {
                    out.push(id::DISABLE_CONTROL_ACTION);
                }
                if *r == Recurso::Celular && self.cfg.celular_jogador && !self.cfg.celular_nao_fechar {
                    out.push(id::IS_CONTROL_JUST_PRESSED);
                }
                if *r == Recurso::Celular && self.cfg.celular_nao_fechar {
                    out.retain(|i| *i != id::DESTROY_MOBILE_PHONE_FOR_PED);
                }
            }
        }
        if self.cfg.cru && self.cfg.sonda > 0 {
            out.extend([id::IS_CONTROL_JUST_PRESSED, id::IS_PED_MOBILE_PHONE_ACTIVE, id::GET_MOBILE_PHONE_STATE_FOR_PED]);
        }
        if !out.is_empty() {
            out.push(id::PLAYER_PED_ID);
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// One line per feature: what will be called and what stays off.
    pub fn resumo(&self) -> Vec<String> {
        let usadas = self.usadas();
        RECURSOS
            .iter()
            .map(|(r, nome)| {
                let nivel = self.cfg.nivel(*r);
                let n = usadas.iter().filter(|i| TABELA[**i].recurso == *r).count();
                let travadas = TABELA.iter().filter(|t| t.recurso == *r).count() - n;
                if nivel == 0 {
                    format!("cru: {nome}: desligado")
                } else if n == 0 {
                    format!("cru: {nome}: nivel {nivel}, mas NENHUMA nativa liberada neste nivel ({travadas} travadas); nada sera chamado")
                } else {
                    format!("cru: {nome}: nivel {nivel}, {n} nativa(s) em uso, {travadas} travada(s)")
                }
            })
            .collect()
    }

    fn matar_por_ponteiro(&mut self, agora_ms: u64, jogo: &mut dyn Jogo, log: &mut Vec<String>) {
        let Some(ts) = jogo.threads() else {
            log.push("cru: matar_modo: nao consegui ler a lista de threads do jogo; nada encerrado".into());
            return;
        };
        let atual = jogo.atual_ptrs();
        // v48: o estado 2/3 troca a cada tick (3 = o thread que está rodando agora), então não conta como
        // mudança; a linha sai só quando a lista muda de verdade ou a cada 30 s (o log v47 tinha 14 MB disto).
        let foto: Vec<(u64, u32, u8, u32)> =
            ts.iter().map(|t| (t.ptr, t.id, if t.estado == 3 { 2 } else { t.estado }, t.nome)).collect();
        if foto != self.foto_threads || agora_ms >= self.prox_foto {
            self.prox_foto = agora_ms + FOTO_CADA_MS;
            let linhas: Vec<String> = ts
                .iter()
                .map(|t| {
                    let eu = if atual.contains(&t.ptr) { " <- ESTE (nosso tick)" } else { "" };
                    let nome = nome_de_script(t.nome).unwrap_or("?");
                    let guid = if t.guid != 0 { format!(" guid {:#010x}", t.guid) } else { String::new() };
                    let saida = if t.saida != 0 { format!(" saida {}", t.saida) } else { String::new() };
                    format!("{:#x} id {} estado {} nome {:#010x}({nome}){guid}{saida}{eu}", t.ptr, t.id, t.estado, t.nome)
                })
                .collect();
            log.push(format!("cru: threads do jogo ({}), arg {:#x}, [arg+8] {:#x}: {}", ts.len(), atual[0], atual[1], linhas.join(" | ")));
            self.foto_threads = foto;
        }
        let cfg = self.cfg.clone();
        match decidir_matar_ptr(&ts, &|h| cfg.alvo(h), atual, self.cfg.matar_modo >= 2) {
            Err(e) => {
                if !self.aviso_matar {
                    self.aviso_matar = true;
                    log.push(format!("cru: matar_modo 1: {e}; nada encerrado (matar_modo = 2 encerra mesmo assim)"));
                }
            }
            Ok(ids) => {
                // Asked earlier and gone from the list (or finished, state 7): it left.
                let vivos: Vec<u32> = ts.iter().filter(|t| t.estado != 7).map(|t| t.id).collect();
                self.pedidos.retain(|(tid, nome, quando, _)| {
                    let fica = vivos.contains(tid);
                    if !fica {
                        log.push(format!(
                            "cru: script {nome:#010x}({}) id {tid} saiu {} ms depois do pedido",
                            nome_de_script(*nome).unwrap_or("?"),
                            agora_ms.saturating_sub(*quando)
                        ));
                    }
                    fica
                });
                for tid in ids {
                    let nome = ts.iter().find(|t| t.id == tid).map_or(0, |t| t.nome);
                    let rotulo = nome_de_script(nome).unwrap_or("?");
                    if self.cfg.matar_jeito == 0 {
                        self.chamar(jogo, id::TERMINATE_THREAD, &[tid as u64]);
                        self.mortos += 1;
                        log.push(format!("cru: TERMINATE_THREAD id {tid} script {nome:#010x}({rotulo}) (total {})", self.mortos));
                        continue;
                    }
                    match self.pedidos.iter().position(|p| p.0 == tid) {
                        None => {
                            self.chamar(jogo, id::REQUEST_THREAD_EXIT, &[tid as u64]);
                            self.pedidos.push((tid, nome, agora_ms, false));
                            log.push(format!("cru: _REQUEST_THREAD_EXIT id {tid} script {nome:#010x}({rotulo}) (pedido para sair)"));
                            if contar_encerrado(&mut self.encerrados, nome) {
                                log.push(format!("cru: {nome:#010x}({rotulo}) volta logo depois de encerrado ({REPETIDO_VEZES}x): a largada dele passa a ser recusada (a tela nao pisca mais)"));
                            }
                        }
                        Some(k) if self.cfg.matar_jeito >= 2 && !self.pedidos[k].3 && agora_ms >= self.pedidos[k].2 + SAIDA_ESPERA_MS => {
                            self.pedidos[k].3 = true;
                            self.chamar(jogo, id::TERMINATE_THREAD, &[tid as u64]);
                            self.mortos += 1;
                            log.push(format!(
                                "cru: script {nome:#010x}({rotulo}) id {tid} nao saiu em {} ms -> TERMINATE_THREAD (total {})",
                                SAIDA_ESPERA_MS, self.mortos
                            ));
                        }
                        Some(_) => {}
                    }
                }
            }
        }
    }

    /// `cru_bloquear >= 1`: the thread list is checked on every tick instead of every 5 s.
    fn bloqueio_por_tick(&self) -> bool {
        self.passo(Recurso::Missoes) && ((self.cfg.bloquear >= 1 && self.cfg.matar_modo >= 1 && !self.cfg.matar.is_empty()) || self.cfg.lista_branca())
    }

    fn parar(&mut self, por_que: String, log: &mut Vec<String>) {
        log.push(format!("cru: PARADO ({por_que}); nada mais sera chamado ate o proximo reload"));
        self.parado = Some(por_que);
    }

    fn chamar(&mut self, jogo: &mut dyn Jogo, i: usize, celulas: &[u64]) -> [u64; 4] {
        self.chamadas += 1;
        jogo.chamar(&TABELA[i], celulas)
    }

    /// Runs everything that is due at `agora_ms`. Must be called on a game script thread, at most
    /// once at a time. Returns the lines for the log.
    pub fn tick(&mut self, agora_ms: u64, jogo: &mut dyn Jogo) -> Vec<String> {
        let mut log = Vec::new();
        if self.parado.is_some() || !self.cfg.cru {
            return log;
        }
        // The player ped is asked for at most once per tick, and only when something needs it.
        let mut jogador: Option<Option<(u64, u64)>> = None;
        let mut pegar = |p: &mut Plano, jogo: &mut dyn Jogo| -> Option<(u64, u64)> {
            *jogador.get_or_insert_with(|| {
                let r = p.chamar(jogo, id::PLAYER_PED_ID, &[]);
                (r[0] != 0 || r[1] != 0).then_some((r[0], r[1]))
            })
        };

        if self.passo(Recurso::Policia) && !self.max_lido {
            self.max_lido = true;
            let v = self.chamar(jogo, id::GET_MAX_WANTED_LEVEL, &[])[0] as u32 as i32;
            if !(0..=6).contains(&v) {
                self.parar(format!("GET_MAX_WANTED_LEVEL devolveu {v}, fora de 0..6"), &mut log);
                return log;
            }
            log.push(format!("cru: policia: nivel maximo de procurado era {v} (para voltar: SET_MAX_WANTED_LEVEL {v})"));
        }

        for (k, a) in AJUSTES.iter().enumerate() {
            if !self.ativa(a.nativa) || agora_ms < self.proximo[k] {
                continue;
            }
            let mut args = a.args;
            if TABELA[a.nativa].recurso == Recurso::Policia && procurado_servidor().is_some() {
                match a.nativa {
                    id::SET_MAX_WANTED_LEVEL | id::SET_POLICE_IGNORE_PLAYER | id::SET_ALL_POLICE_IGNORE_PED | id::SET_WANTED_SUPPRESSED => {
                        args = args_policia_servidor(a.nativa).unwrap_or(a.args)
                    }
                    _ => {}
                }
            }
            let mut celulas = [0u64; 8];
            let mut n = 0;
            let mut falta_jogador = false;
            for arg in args {
                match *arg {
                    Arg::Int(v) => {
                        celulas[n] = v as u32 as u64;
                        n += 1;
                    }
                    Arg::F32(v) => {
                        celulas[n] = v.to_bits() as u64;
                        n += 1;
                    }
                    Arg::Jogador => match pegar(self, jogo) {
                        Some(j) => {
                            celulas[n] = j.0;
                            celulas[n + 1] = j.1;
                            n += 2;
                        }
                        None => falta_jogador = true,
                    },
                }
            }
            if falta_jogador {
                self.proximo[k] = agora_ms + SEM_JOGADOR_ESPERA_MS;
                continue;
            }
            self.chamar(jogo, a.nativa, &celulas[..n]);
            self.proximo[k] = agora_ms + a.cada_ms as u64;
            if !self.ja_logado[k] {
                self.ja_logado[k] = true;
                log.push(format!("cru: primeira chamada de {} {:?}", TABELA[a.nativa].nome, a.args));
            }
        }

        // v42: pause menu / map open -> no time-scale forcing and no control disabling this tick.
        let pausado = match jogo.pausa() {
            Some(f) => {
                if self.pausa_ult != Some(f) {
                    log.push(format!("cru: pausa bits {:#04x} -> {:#04x}", self.pausa_ult.unwrap_or(0), f));
                    self.pausa_ult = Some(f);
                }
                f != 0
            }
            None => false,
        };

        // v100 `cru_celular_jogador`: never the story's phone; only the one the player opens with his own key.
        let celular_jogador = self.passo(Recurso::Celular) && self.cfg.celular_jogador && !self.cfg.celular_nao_fechar;
        if celular_jogador {
            for pad in 0..3u64 {
                if self.chamar(jogo, id::IS_CONTROL_JUST_PRESSED, &[pad, 0x2541_8315])[0] & 0xff != 0 {
                    if self.celular_tecla.map_or(true, |t| agora_ms.saturating_sub(t) > CELULAR_JOGADOR_MS) {
                        log.push(format!("cru: celular: jogador apertou INPUT_PHONE (pad {pad}); o celular pode abrir"));
                    }
                    self.celular_tecla = Some(agora_ms);
                }
            }
            if let Some(j) = pegar(self, jogo) {
                match self.chamar(jogo, id::IS_PED_MOBILE_PHONE_ACTIVE, &[j.0, j.1])[0] {
                    0 => self.celular_do_jogador = false,
                    1 => {
                        if !self.celular_do_jogador && self.celular_tecla.is_some_and(|t| agora_ms.saturating_sub(t) <= CELULAR_JOGADOR_MS) {
                            self.celular_do_jogador = true;
                            log.push("cru: celular aberto pelo jogador: fica".into());
                        }
                        if !self.celular_do_jogador {
                            self.chamar(jogo, id::DESTROY_MOBILE_PHONE_FOR_PED, &[j.0, j.1, 0, 0]);
                            self.celular_fechado += 1;
                            if self.celular_fechado <= 3 || self.celular_fechado % 50 == 0 {
                                log.push(format!("cru: celular da historia -> _DESTROY_MOBILE_PHONE_FOR_PED no mesmo tick ({} vez(es))", self.celular_fechado));
                            }
                        }
                    }
                    v => {
                        self.parar(format!("_IS_PED_MOBILE_PHONE_ACTIVE devolveu {v:#x}, que nao e 0 nem 1"), &mut log);
                        return log;
                    }
                }
            }
        }
        if !celular_jogador && self.passo(Recurso::Celular) && !self.cfg.celular_nao_fechar && !self.celular_desistiu && agora_ms >= self.prox_celular {
            self.prox_celular = agora_ms + CELULAR_CADA_MS;
            if let Some(j) = pegar(self, jogo) {
                match self.chamar(jogo, id::IS_PED_MOBILE_PHONE_ACTIVE, &[j.0, j.1])[0] {
                    0 => {}
                    1 => {
                        self.chamar(jogo, id::DESTROY_MOBILE_PHONE_FOR_PED, &[j.0, j.1, 0, 0]);
                        self.celular_fechado += 1;
                        self.prox_celular = agora_ms + CELULAR_DEPOIS_MS;
                        self.celular_vezes.retain(|t| agora_ms.saturating_sub(*t) < CELULAR_JANELA_MS);
                        self.celular_vezes.push(agora_ms);
                        if self.celular_vezes.len() >= CELULAR_DESISTE {
                            self.celular_desistiu = true;
                            log.push(format!("cru: celular: o jogo reabre sempre ({} vezes em {} s); parei de fechar (N reload volta)", CELULAR_DESISTE, CELULAR_JANELA_MS / 1000));
                        }
                        if self.celular_fechado == 1 || self.celular_fechado % 20 == 0 {
                            log.push(format!("cru: celular aberto -> _DESTROY_MOBILE_PHONE_FOR_PED ({} vez(es))", self.celular_fechado));
                        }
                    }
                    v => {
                        self.parar(format!("_IS_PED_MOBILE_PHONE_ACTIVE devolveu {v:#x}, que nao e 0 nem 1"), &mut log);
                        return log;
                    }
                }
            }
        }

        // [file] DISABLE_CONTROL_ACTION (0x04BC94F0 -> 0x04BED290): 1st int only compared with 2
        // (then sets one global byte), hash looked up in the input hash map, BOOL passed on.
        if self.passo(Recurso::Celular) && !pausado && !self.cfg.controles.is_empty() {
            for k in 0..self.cfg.controles.len() {
                let (h, b) = self.cfg.controles[k];
                self.chamar(jogo, id::DISABLE_CONTROL_ACTION, &[self.cfg.controles_pad as u64, h as u64, b as u64]);
            }
            if !self.controles_logado {
                self.controles_logado = true;
                log.push(format!(
                    "cru: celular: DISABLE_CONTROL_ACTION({}, hash, bool) todo tick para {:x?}; fechar = {}",
                    self.cfg.controles_pad,
                    self.cfg.controles,
                    !self.cfg.celular_nao_fechar
                ));
            }
        }

        // v48 sonda: which action does the phone key fire, on which pad (measured in game, not guessed).
        if self.cfg.sonda > 0 {
            let fim = *self.sonda_fim.get_or_insert_with(|| {
                log.push(format!(
                    "cru: sonda: {} s lendo {} acoes x pads 0..2 (IS_CONTROL_JUST_PRESSED) e o estado do celular",
                    self.cfg.sonda,
                    crate::entradas::ENTRADAS.len()
                ));
                agora_ms + self.cfg.sonda as u64 * 1000
            });
            if agora_ms < fim {
                for pad in 0..3u64 {
                    for (v, h) in crate::entradas::ENTRADAS.iter().enumerate() {
                        let r = self.chamar(jogo, id::IS_CONTROL_JUST_PRESSED, &[pad, *h as u64])[0];
                        if r & 0xff != 0 && self.sonda_linhas < SONDA_MAX_LINHAS {
                            self.sonda_linhas += 1;
                            log.push(format!(
                                "cru: sonda: {:.2}s pad {pad} apertou {:#010x} (#{v} {})",
                                agora_ms as f64 / 1000.0,
                                h,
                                crate::entradas::nome(*h).unwrap_or("?")
                            ));
                        }
                    }
                }
                if let Some(j) = pegar(self, jogo) {
                    let a = self.chamar(jogo, id::IS_PED_MOBILE_PHONE_ACTIVE, &[j.0, j.1])[0] & 0xff;
                    let e = self.chamar(jogo, id::GET_MOBILE_PHONE_STATE_FOR_PED, &[j.0, j.1])[0] as u32 as i32 as i64 as u64;
                    if self.sonda_cel != Some((a, e)) && self.sonda_linhas < SONDA_MAX_LINHAS {
                        self.sonda_linhas += 1;
                        log.push(format!(
                            "cru: sonda: {:.2}s celular ativo={a} estado={}",
                            agora_ms as f64 / 1000.0,
                            e as i64
                        ));
                        self.sonda_cel = Some((a, e));
                    }
                }
            } else if self.sonda_linhas != u32::MAX {
                log.push(format!("cru: sonda: acabou ({} linhas)", self.sonda_linhas));
                self.sonda_linhas = u32::MAX;
            }
        }

        if self.cfg.tempo >= 1 {
            match jogo.tempo_ler() {
                Some(v) if !tempo_plausivel(&v) => {
                    self.parar(format!("tempo: valores estranhos {v:?}; build diferente?"), &mut log);
                    return log;
                }
                Some(v) => {
                    let lentos = tempo_lentos(&v);
                    if lentos != self.tempo_lentos {
                        let t: Vec<String> = lentos.iter().map(|i| format!("{}={:.3}", TEMPO_SLOTS[*i], v[*i])).collect();
                        // v189c: só as 6 primeiras trocas e depois 1 a cada 100 (cada uso da roda de armas = 2 trocas)
                        self.tempo_trocas += 1;
                        if self.tempo_trocas <= TEMPO_TROCAS_LOG || self.tempo_trocas % 100 == 0 {
                            log.push(if t.is_empty() {
                                "cru: tempo: tudo em 1.0".into()
                            } else {
                                format!("cru: tempo: lento: {} (troca {})", t.join(" "), self.tempo_trocas)
                            });
                        }
                        self.tempo_lentos = lentos.clone();
                    }
                    // v42: a slot at 0.0 = the game is paused (pause menu/map); never force it back.
                    let parado0 = v.iter().any(|x| *x == 0.0);
                    if self.cfg.tempo >= 2 && !lentos.is_empty() && !pausado && !parado0 {
                        jogo.tempo_forcar();
                        self.tempo_forcado += 1;
                        if self.tempo_forcado == 1 || self.tempo_forcado % 200 == 0 {
                            log.push(format!("cru: tempo: voltei para 1.0 ({} vez(es))", self.tempo_forcado));
                        }
                    }
                }
                None => {}
            }
        }

        if self.passo(Recurso::Policia) && agora_ms >= self.prox_procurado {
            self.prox_procurado = agora_ms + PROCURADO_CADA_MS;
            if let Some(j) = pegar(self, jogo) {
                let v = self.chamar(jogo, id::GET_PLAYER_WANTED_LEVEL, &[j.0, j.1])[0] as u32 as i32;
                if !(0..=6).contains(&v) {
                    self.parar(format!("GET_PLAYER_WANTED_LEVEL devolveu {v}, fora de 0..6"), &mut log);
                    return log;
                }
                let alvo = procurado_servidor().unwrap_or(0);
                if v != alvo && alvo == 0 {
                    self.chamar(jogo, id::CLEAR_PLAYER_WANTED_LEVEL, &[j.0, j.1]);
                    log.push(format!("cru: policia: procurado nivel {v} -> CLEAR_PLAYER_WANTED_LEVEL"));
                } else if v != alvo {
                    self.chamar(jogo, id::SET_PLAYER_WANTED_LEVEL, &[j.0, j.1, alvo as u32 as u64]);
                    log.push(format!("cru: policia: procurado nivel {v} -> {alvo} (servidor)"));
                }
            }
        }

        if self.passo(Recurso::Missoes) && self.cfg.missao_flag >= 1 {
            let v = jogo.missao_flag();
            if v != self.flag_lida {
                log.push(format!("cru: missao: flag (RVA 0x09E40E38) = {}", v.map_or("ilegivel".to_string(), |b| b.to_string())));
                self.flag_lida = v;
            }
            if self.cfg.missao_flag >= 2 && v == Some(0) && agora_ms >= self.prox_flag {
                self.prox_flag = agora_ms + FLAG_CADA_MS;
                self.chamar(jogo, id::SET_MISSION_FLAG, &[1]);
                self.flag_postas += 1;
                if self.flag_postas == 1 || self.flag_postas % 60 == 0 {
                    log.push(format!("cru: missao: SET_MISSION_FLAG(1) (vez {})", self.flag_postas));
                }
            }
        }
        if self.bloqueio_por_tick() {
            self.matar_por_ponteiro(agora_ms, jogo, &mut log);
        }

        if self.passo(Recurso::Missoes) && agora_ms >= self.prox_scripts {
            self.prox_scripts = agora_ms + SCRIPTS_CADA_MS;
            // The iterator is one global index ([file] RVA 0x058856C0 / 0x01CD35B0), so the whole
            // walk happens inside this one tick.
            self.chamar(jogo, id::SCRIPT_THREAD_ITERATOR_RESET, &[]);
            let mut lista: Vec<(u32, u32)> = Vec::new();
            loop {
                let tid = self.chamar(jogo, id::SCRIPT_THREAD_ITERATOR_GET_NEXT_THREAD_ID, &[])[0] as u32;
                if tid == 0 {
                    break;
                }
                if lista.len() >= MAX_THREADS {
                    self.parar(format!("o iterador de scripts nao terminou em {MAX_THREADS} passos"), &mut log);
                    return log;
                }
                let hash = self.chamar(jogo, id::GET_NAME_OF_SCRIPT_WITH_THIS_ID, &[tid as u64])[0] as u32;
                lista.push((tid, hash));
            }
            let mut nomes: Vec<u32> = lista.iter().map(|(_, h)| *h).filter(|h| *h != 0).collect();
            nomes.sort_unstable();
            nomes.dedup();
            if nomes != self.scripts {
                let texto: Vec<String> = nomes
                    .iter()
                    .map(|h| match nome_de_script(*h) {
                        Some(n) => format!("{h:#010x}({n})"),
                        None => format!("{h:#010x}"),
                    })
                    .collect();
                log.push(format!("cru: scripts rodando: {} threads, {} nomes: {}", lista.len(), nomes.len(), texto.join(" ")));
                self.scripts = nomes;
            }
            if self.bloqueio_por_tick() {
                // already done above, on every tick
            } else if !self.cfg.matar.is_empty() && self.cfg.matar_modo >= 1 {
                self.matar_por_ponteiro(agora_ms, jogo, &mut log);
            } else if !self.cfg.matar.is_empty() {
                let atual = jogo.id_thread_atual().or_else(|| {
                    let v = self.chamar(jogo, id::GET_ID_OF_THIS_THREAD, &[])[0] as u32;
                    (v != 0).then_some(v)
                });
                match atual {
                    Some(atual) if !lista.iter().any(|(i, _)| *i == atual) => {
                        log.push(format!("cru: o id lido para o script atual ({atual}) nao esta na lista de threads; nenhum script foi encerrado desta vez"));
                    }
                    Some(atual) => {
                        for tid in decidir_matar(&lista, &self.cfg.matar, atual) {
                            let hash = lista.iter().find(|(i, _)| *i == tid).map_or(0, |(_, h)| *h);
                            // matar_jeito 1 never terminates (TERMINATE_THREAD is not even checked then)
                            let n = if self.cfg.matar_jeito == 1 { id::REQUEST_THREAD_EXIT } else { id::TERMINATE_THREAD };
                            self.chamar(jogo, n, &[tid as u64]);
                            self.mortos += 1;
                            log.push(format!("cru: {} id {tid} script {hash:#010x} (total {})", TABELA[n].nome, self.mortos));
                        }
                    }
                    None => log.push("cru: nao consegui ler o id do script atual; nenhum script foi encerrado desta vez".into()),
                }
            }
        }
        log
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    #[derive(Default)]
    struct Falso {
        chamadas: Vec<(&'static str, Vec<u64>)>,
        jogador: (u64, u64),
        celular: u64,
        procurado: u64,
        maximo: u64,
        threads: Vec<(u32, u32)>,
        cursor: usize,
        atual: Option<u32>,
        sem_fim: bool,
        tabela: Option<Vec<Thread>>,
        ptrs: [u64; 2],
        tempo: Option<[f32; 8]>,
        forcados: u32,
        flag: Option<u8>,
        /// (pad, hash) that IS_CONTROL_JUST_PRESSED reports as pressed.
        apertado: Option<(u64, u64)>,
    }

    impl Jogo for Falso {
        fn chamar(&mut self, n: &'static Nativa, celulas: &[u64]) -> [u64; 4] {
            self.chamadas.push((n.nome, celulas.to_vec()));
            let um = |v: u64| [v, 0, 0, 0];
            match n.nome.split("::").nth(1).unwrap() {
                "PLAYER_PED_ID" => [self.jogador.0, self.jogador.1, 0, 0],
                "_IS_PED_MOBILE_PHONE_ACTIVE" => um(self.celular),
                "IS_CONTROL_JUST_PRESSED" => um((self.apertado == Some((celulas[0], celulas[1]))) as u64),
                "GET_PLAYER_WANTED_LEVEL" => um(self.procurado),
                "GET_MAX_WANTED_LEVEL" => um(self.maximo),
                "SCRIPT_THREAD_ITERATOR_RESET" => {
                    self.cursor = 0;
                    um(0)
                }
                "SCRIPT_THREAD_ITERATOR_GET_NEXT_THREAD_ID" => {
                    if self.sem_fim {
                        return um(7);
                    }
                    let v = self.threads.get(self.cursor).map_or(0, |t| t.0);
                    self.cursor += 1;
                    um(v as u64)
                }
                "GET_NAME_OF_SCRIPT_WITH_THIS_ID" => um(self.threads.iter().find(|t| t.0 as u64 == celulas[0]).map_or(0, |t| t.1) as u64),
                _ => um(0),
            }
        }
        fn id_thread_atual(&self) -> Option<u32> {
            self.atual
        }
        fn threads(&self) -> Option<Vec<Thread>> {
            self.tabela.clone()
        }
        fn missao_flag(&self) -> Option<u8> {
            self.flag
        }
        fn tempo_ler(&self) -> Option<[f32; 8]> {
            self.tempo
        }
        fn tempo_forcar(&mut self) {
            self.forcados += 1;
            self.tempo = Some([1.0; 8]);
        }
        fn atual_ptrs(&self) -> [u64; 2] {
            self.ptrs
        }
    }

    fn th(ptr: u64, id: u32, estado: u8, nome: u32) -> Thread {
        Thread { ptr, id, estado, nome, guid: 0, saida: 0 }
    }

    #[test]
    fn tempo_config_conferir_e_tick() {
        let mut c = Config::default();
        assert!(c.set("cru_tempo", "2") && c.tempo == 2);
        assert!(!c.set("cru_tempo", "3") && c.tempo == 2);
        // site check: C5 FA 11 05 disp32, rip = site + 8
        let base = 0x1_4000_0000u64;
        let mut m = FakeMem::default();
        let d1 = (game::tempo::SLOTS + 4) as i64 - (game::tempo::SITE_SLOT_SCRIPT as i64 + 8);
        let d2 = game::tempo::FINAL as i64 - (game::tempo::SITE_FINAL as i64 + 8);
        let mut b1 = vec![0xC5, 0xFA, 0x11, 0x05];
        b1.extend((d1 as i32).to_le_bytes());
        let mut b2 = vec![0xC5, 0xFA, 0x11, 0x05];
        b2.extend((d2 as i32).to_le_bytes());
        m.put(base + game::tempo::SITE_SLOT_SCRIPT as u64, b1.clone());
        assert!(!conferir_tempo(&m, base), "falta o segundo");
        m.put(base + game::tempo::SITE_FINAL as u64, b2);
        assert!(conferir_tempo(&m, base));
        // the real file: 0x143e957c2 c5 fa 11 05 2a 31 f4 02 / 0x143e95835 c5 fa 11 05 43 03 f6 02
        assert_eq!(d1 as i32, 0x02F4_312A);
        assert_eq!(d2 as i32, 0x02F6_0343);
        // tick: logs and forces only when something is slow
        let mut cfgt = cfg(&[("cru", "1"), ("cru_tempo", "2")]);
        for (_, n) in RECURSOS.iter() {
            cfgt.set(&format!("cru_{n}"), "0");
        }
        let mut p = Plano::novo(cfgt);
        let mut j = jogo();
        j.tempo = Some([1.0; 8]);
        p.tick(10, &mut j);
        assert_eq!(j.forcados, 0);
        let mut lento = [1.0f32; 8];
        lento[2] = 0.1;
        lento[7] = 0.1;
        j.tempo = Some(lento);
        let l = p.tick(20, &mut j);
        assert_eq!(j.forcados, 1);
        assert!(l.iter().any(|x| x.contains("2(mapa/ui 0.1)=0.100")), "{l:?}");
        j.tempo = Some([f32::NAN; 8]);
        p.tick(30, &mut j);
        assert!(p.parado().is_some());
        // level 1 only logs
        let mut p = Plano::novo(cfg(&[("cru", "1"), ("cru_tempo", "1")]));
        let mut j = jogo();
        j.tempo = Some(lento);
        p.tick(10, &mut j);
        assert_eq!(j.forcados, 0);
        // v189c: a roda de armas liga/desliga o lento a cada uso; o log não repete isso sem fim
        let mut linhas = 0;
        for i in 0..60u64 {
            j.tempo = Some(if i % 2 == 0 { [1.0; 8] } else { lento });
            linhas += p.tick(20 + i * 10, &mut j).iter().filter(|l| l.starts_with("cru: tempo:")).count();
        }
        assert!(linhas < TEMPO_TROCAS_LOG as usize, "{linhas}");
    }

    #[test]
    fn controles_parse_e_chamada() {
        assert_eq!(parse_controles("INPUT_PHONE, 0x43d3b373/1"), Some(vec![(0x2541_8315, false), (0x43D3_B373, true)]));
        assert_eq!(parse_controles(""), Some(vec![]));
        assert_eq!(parse_controles("input_phone/1, INPUT_PHONE"), Some(vec![(0x2541_8315, true)]));
        for ruim in ["INPUT_NADA", "0x0", "0xZZ", "INPUT_PHONE/2"] {
            assert_eq!(parse_controles(ruim), None, "{ruim}");
        }
        let mut c = so("celular", "1");
        let p = Plano::novo(c.clone());
        assert!(!p.usadas().contains(&id::DISABLE_CONTROL_ACTION), "vazio = nao chama");
        assert!(c.set("cru_controles", "INPUT_PHONE/1"));
        let mut p = Plano::novo(c);
        assert!(p.usadas().contains(&id::DISABLE_CONTROL_ACTION));
        let mut j = jogo();
        let log = p.tick(0, &mut j);
        p.tick(4, &mut j);
        let d: Vec<&Vec<u64>> = j.chamadas.iter().filter(|c| c.0 == "PAD::DISABLE_CONTROL_ACTION").map(|c| &c.1).collect();
        assert_eq!(d, [&vec![0, 0x2541_8315, 1], &vec![0, 0x2541_8315, 1]], "todo tick");
        assert_eq!(log.iter().filter(|l| l.contains("DISABLE_CONTROL_ACTION")).count(), 1);
        // cru = 0: nothing
        let mut c = Config::default();
        assert!(c.set("cru_controles", "INPUT_PHONE"));
        assert!(Plano::novo(c).usadas().is_empty());
    }

    #[test]
    fn celular_jogador_fecha_o_da_historia_e_deixa_o_do_jogador() {
        let mut c = so("celular", "1");
        assert!(c.set("cru_celular_jogador", "1"));
        assert!(!c.set("cru_celular_jogador", "2"));
        let mut p = Plano::novo(c);
        assert!(p.usadas().contains(&id::IS_CONTROL_JUST_PRESSED));
        let mut j = jogo();
        // historia abre: fecha no mesmo tick, todo tick, sem desistir
        j.celular = 1;
        for t in 0..10u64 {
            j.chamadas.clear();
            p.tick(t * 10, &mut j);
            assert!(j.chamadas.iter().any(|c| c.0.contains("DESTROY")), "tick {t}");
        }
        // jogador aperta a tecla dele: o celular aberto fica
        j.celular = 0;
        p.tick(200, &mut j);
        j.apertado = Some((0, 0x2541_8315));
        let log = p.tick(210, &mut j);
        assert!(log.iter().any(|l| l.contains("jogador apertou")), "{log:?}");
        j.apertado = None;
        j.celular = 1;
        j.chamadas.clear();
        p.tick(600, &mut j);
        p.tick(5000, &mut j);
        assert!(!j.chamadas.iter().any(|c| c.0.contains("DESTROY")));
        // fechou; depois a historia abre sem tecla: fecha
        j.celular = 0;
        p.tick(5010, &mut j);
        j.celular = 1;
        j.chamadas.clear();
        p.tick(9000, &mut j);
        assert!(j.chamadas.iter().any(|c| c.0.contains("DESTROY")));
    }

    #[test]
    fn celular_v48_pad_sem_fechar_e_sonda() {
        let mut c = so("celular", "1");
        for (k, v) in [("cru_controles", "INPUT_PHONE/1"), ("cru_controles_pad", "2"), ("cru_celular_fechar", "0")] {
            assert!(c.set(k, v), "{k}");
        }
        for (k, v) in [("cru_controles_pad", "3"), ("cru_celular_fechar", "2"), ("cru_sonda", "121"), ("cru_sonda", "x")] {
            assert!(!c.set(k, v), "{k} = {v}");
        }
        let mut p = Plano::novo(c.clone());
        assert!(!p.usadas().contains(&id::DESTROY_MOBILE_PHONE_FOR_PED));
        assert!(!p.usadas().contains(&id::IS_CONTROL_JUST_PRESSED), "sonda desligada");
        let mut j = jogo();
        j.celular = 1;
        p.tick(0, &mut j);
        assert!(!j.chamadas.iter().any(|c| c.0.contains("DESTROY")), "fechar = 0");
        assert!(j.chamadas.iter().any(|c| c.0 == "PAD::DISABLE_CONTROL_ACTION" && c.1 == [2, 0x2541_8315, 1]));
        // sonda: 2 s, reports the press with the name, the phone state, and stops
        assert!(c.set("cru_sonda", "2"));
        let mut p = Plano::novo(c);
        assert!(p.usadas().contains(&id::IS_CONTROL_JUST_PRESSED));
        let mut j = jogo();
        j.apertado = Some((0, 0x2541_8315));
        let log = p.tick(0, &mut j);
        assert!(log.iter().any(|l| l.contains("pad 0 apertou 0x25418315 (#56 INPUT_PHONE)")), "{log:?}");
        assert!(log.iter().any(|l| l.contains("celular ativo=0")), "{log:?}");
        let n = j.chamadas.iter().filter(|c| c.0 == "PAD::IS_CONTROL_JUST_PRESSED").count();
        assert_eq!(n, 3 * crate::entradas::ENTRADAS.len());
        j.chamadas.clear();
        let log = p.tick(2000, &mut j);
        assert!(log.iter().any(|l| l.contains("sonda: acabou")));
        assert!(!j.chamadas.iter().any(|c| c.0 == "PAD::IS_CONTROL_JUST_PRESSED"));
    }

    #[test]
    fn ler_threads_da_memoria() {
        use crate::game::scripts::*;
        let base = 0x1_4000_0000u64;
        let mut m = FakeMem::default();
        m.put_u64(base + THREAD_ARRAY as u64, 0x5000_0000);
        m.put(base + THREAD_COUNT as u64, vec![2, 0]);
        m.put_u64(0x5000_0000, 0x6000_0000);
        m.put_u64(0x5000_0008, 0x7000_0000);
        for (t, id, st, nome) in [(0x6000_0000u64, 9u32, 2u8, 0xAAu32), (0x7000_0000, 0, 0, 0xBB)] {
            let mut b = vec![0u8; 0x430];
            b[T_NAME as usize..T_NAME as usize + 4].copy_from_slice(&nome.to_le_bytes());
            b[T_STATE as usize] = st;
            b[T_ID as usize..T_ID as usize + 4].copy_from_slice(&id.to_le_bytes());
            m.put(t, b);
        }
        assert_eq!(ler_threads(&m, base), Some(vec![th(0x6000_0000, 9, 2, 0xAA), th(0x7000_0000, 0, 0, 0xBB)]));
        m.put_front(0x5000_0008, 1u64.to_le_bytes().to_vec());
        assert_eq!(ler_threads(&m, base), None, "ponteiro absurdo");
    }

    #[test]
    fn bloquear_por_tick_pede_saida_e_depois_encerra() {
        let corrida = joaat("vehicleracing");
        let mut c = so("missoes", "1");
        for (k, v) in [("cru_matar", "vehicleracing"), ("cru_matar_modo", "1"), ("cru_bloquear", "1"), ("cru_matar_jeito", "2")] {
            assert!(c.set(k, v), "{k}");
        }
        assert!(!c.set("cru_bloquear", "5") && !c.set("cru_matar_jeito", "3") && !c.set("cru_missao_flag", "x"));
        let mut j = jogo();
        j.tabela = Some(vec![th(0x100, 3, 2, 0x1), th(0x200, 7, 2, corrida)]);
        j.ptrs = [0x100, 0];
        let mut p = Plano::novo(c.clone());
        assert!(p.usadas().contains(&id::REQUEST_THREAD_EXIT) && p.usadas().contains(&id::TERMINATE_THREAD));
        let pedidos = |j: &Falso, n: &str| j.chamadas.iter().filter(|c| c.0 == n).map(|c| c.1.clone()).collect::<Vec<_>>();
        p.tick(0, &mut j);
        assert_eq!(pedidos(&j, "SCRIPT::_REQUEST_THREAD_EXIT"), [vec![7u64]]);
        p.tick(8, &mut j); // every tick, not every 5 s: no second request
        assert_eq!(pedidos(&j, "SCRIPT::_REQUEST_THREAD_EXIT").len(), 1);
        assert!(pedidos(&j, "SCRIPT::TERMINATE_THREAD").is_empty());
        let log = p.tick(SAIDA_ESPERA_MS, &mut j);
        assert_eq!(pedidos(&j, "SCRIPT::TERMINATE_THREAD"), [vec![7u64]], "{log:?}");
        // a new one appears and leaves by itself
        j.tabela = Some(vec![th(0x100, 3, 2, 0x1), th(0x300, 9, 2, corrida)]);
        p.tick(SAIDA_ESPERA_MS + 8, &mut j);
        j.tabela = Some(vec![th(0x100, 3, 2, 0x1)]);
        let log = p.tick(SAIDA_ESPERA_MS + 300, &mut j);
        assert!(log.iter().any(|l| l.contains("id 9 saiu 292 ms")), "{log:?}");

        // jeito 1: never TERMINATE_THREAD
        assert!(c.set("cru_matar_jeito", "1"));
        let p = Plano::novo(c);
        assert!(!p.usadas().contains(&id::TERMINATE_THREAD) && p.usadas().contains(&id::REQUEST_THREAD_EXIT));
    }

    #[test]
    fn flag_de_missao() {
        let mut c = so("missoes", "1");
        assert!(c.set("cru_missao_flag", "1"));
        let mut j = jogo();
        j.flag = Some(0);
        let mut p = Plano::novo(c.clone());
        assert!(!p.usadas().contains(&id::SET_MISSION_FLAG));
        let log = p.tick(0, &mut j);
        assert!(log.iter().any(|l| l.contains("flag (RVA 0x09E40E38) = 0")));
        assert!(!nomes(&j).contains(&"SET_MISSION_FLAG"));
        assert!(c.set("cru_missao_flag", "2"));
        let mut p = Plano::novo(c);
        assert!(p.usadas().contains(&id::SET_MISSION_FLAG));
        let mut j = jogo();
        j.flag = Some(0);
        p.tick(0, &mut j);
        p.tick(500, &mut j);
        j.flag = Some(1);
        let log = p.tick(1000, &mut j);
        let postas: Vec<_> = j.chamadas.iter().filter(|c| c.0 == "MISC::SET_MISSION_FLAG").collect();
        assert_eq!(postas.len(), 1);
        assert_eq!(postas[0].1, vec![1u64]);
        assert!(log.iter().any(|l| l.contains("= 1")));
    }

    #[test]
    fn largada_slot_e_linhas() {
        use crate::game::scripts::*;
        let base = 0x1_4000_0000u64;
        let mut m = FakeMem::default();
        let disp = (START_SLOT as i64 - (START_CALL_SITE as i64 + 6)) as i32;
        let mut site = vec![0xFF, 0x15];
        site.extend(disp.to_le_bytes());
        m.put(base + START_CALL_SITE as u64, site);
        m.put(base + START_REAL as u64, vec![0x56, 0x48, 0x83, 0xEC, 0x20, 0x4C, 0x8B, 0x05]);
        m.put_u64(base + START_SLOT as u64, base + START_REAL as u64);
        assert_eq!(conferir_largada(&m, base, 0x7777), Ok(Slot::Pronto));
        m.put_front(base + START_SLOT as u64, (base + START_STUB as u64).to_le_bytes().to_vec());
        assert_eq!(conferir_largada(&m, base, 0x7777), Ok(Slot::Cedo));
        m.put_front(base + START_SLOT as u64, 0x7777u64.to_le_bytes().to_vec());
        assert_eq!(conferir_largada(&m, base, 0x7777), Ok(Slot::Nosso));
        m.put_front(base + START_SLOT as u64, 0x1234u64.to_le_bytes().to_vec());
        assert_eq!(conferir_largada(&m, base, 0x7777), Ok(Slot::Estranho(0x1234)));
        m.put_front(base + START_REAL as u64, vec![0xE9, 0, 0, 0, 0, 0x90, 0x90, 0x90]);
        assert!(conferir_largada(&m, base, 0x7777).is_err(), "funcao com gancho de outro");

        let story = joaat("story000");
        assert_eq!(largada_linha(largada_empacotar(story, 0, 41, false)), "cru: largada: 0x5b5eeffe(story000) [nome] -> thread id 41");
        assert!(largada_linha(largada_empacotar(story, 1, 0, false)).contains("delegate") );
        assert!(largada_linha(largada_empacotar(joaat("vehicleracing"), 0, 0, true)).contains("RECUSADA: 0x"));
        for n in ["nieauthored", "billionaireprecinctassault", "vehicleracing", "drivethrumeltdown", "storyhubs", "acthub"] {
            assert!(SEMPRE_RECUSADOS.contains(&joaat(n)), "{n}");
        }
        for h in SEMPRE_RECUSADOS {
            assert!(!SEMPRE_PERMITIDOS.contains(h) && !permitir_padrao().contains(h));
        }
    }

    #[test]
    fn repetido_vira_recusado() {
        let mut c = Vec::new();
        let h = 0x1234_5678;
        assert!(!repetido(h));
        assert!(!contar_encerrado(&mut c, h), "1a vez: ainda roda");
        assert!(contar_encerrado(&mut c, h), "2a vez: passa a ser recusado");
        assert!(repetido(h));
        assert!(!contar_encerrado(&mut c, h), "so avisa uma vez");
        assert!(!repetido(0x5B5E_EFFE));
    }

    #[test]
    fn matar_por_ponteiro() {
        let story = joaat("vehicleracing");
        let ts = vec![th(0x100, 0, 2, story), th(0x200, 5, 2, story), th(0x300, 6, 4, story), th(0x400, 7, 2, 0x1), th(0x500, 8, 2, story)];
        assert_eq!(decidir_matar_ptr(&ts, &|h| h == story, [0x500, 0], false), Ok(vec![5]), "nunca id 0, estado 4..7, o nosso");
        assert!(decidir_matar_ptr(&ts, &|h| h == story, [0x999, 0x998], false).is_err(), "sem nos achar: modo 1 nao mata");
        assert_eq!(decidir_matar_ptr(&ts, &|h| h == story, [0x999, 0x998], true), Ok(vec![5, 8]));

        let mut c = so("missoes", "1");
        assert!(c.set("cru_matar", "vehicleracing") && c.set("cru_matar_modo", "1"));
        assert!(!c.set("cru_matar_modo", "3"));
        let mut j = jogo();
        j.tabela = Some(ts.clone());
        j.ptrs = [0x100, 0x777];
        let mut p = Plano::novo(c.clone());
        let log = p.tick(0, &mut j);
        let mortes: Vec<&Vec<u64>> = j.chamadas.iter().filter(|c| c.0 == "SCRIPT::TERMINATE_THREAD").map(|c| &c.1).collect();
        assert_eq!(mortes, [&vec![5u64], &vec![8u64]]);
        assert!(log.iter().any(|l| l.contains("threads do jogo (5)") && l.contains("<- ESTE")), "{log:?}");
        assert!(!nomes(&j).contains(&"GET_ID_OF_THIS_THREAD"));
        // not found + mode 1: warn once, kill nothing
        let mut j = jogo();
        j.tabela = Some(ts);
        j.ptrs = [0x999, 0];
        let mut p = Plano::novo(c);
        let log = p.tick(0, &mut j);
        assert!(log.iter().any(|l| l.contains("nao esta na lista")));
        assert!(!nomes(&j).contains(&"TERMINATE_THREAD"));
        assert!(!p.tick(5000, &mut j).iter().any(|l| l.contains("nao esta na lista")), "aviso uma vez so");
    }

    #[test]
    fn tabela_de_threads_so_quando_muda_ou_30s() {
        let story = joaat("story000");
        let mut c = so("missoes", "1");
        assert!(c.set("cru_bloquear", "4") && c.set("cru_matar_modo", "1"));
        let mut p = Plano::novo(c);
        let mut linhas = 0;
        let mut t = 0;
        while t < 20_000 {
            let mut j = jogo();
            // o thread rodando alterna 2 <-> 3 a cada tick (visto no log v47)
            let e = if (t / 15) % 2 == 0 { 3 } else { 2 };
            j.tabela = Some(vec![th(0x100, 7, e, story), th(0x200, 8, 2, joaat("regions"))]);
            j.ptrs = [0x100, 0];
            linhas += p.tick(t, &mut j).iter().filter(|l| l.contains("threads do jogo")).count();
            t += 15;
        }
        assert_eq!(linhas, 1, "so a primeira em 20 s");
        let mut j = jogo();
        j.tabela = Some(vec![th(0x100, 7, 2, story)]);
        j.ptrs = [0x100, 0];
        assert_eq!(p.tick(t, &mut j).iter().filter(|l| l.contains("threads do jogo")).count(), 1, "mudou a lista");
        let mut j = jogo();
        j.tabela = Some(vec![th(0x100, 7, 2, story)]);
        j.ptrs = [0x100, 0];
        assert_eq!(p.tick(t + 31_000, &mut j).iter().filter(|l| l.contains("threads do jogo")).count(), 1, "30 s");
    }

    #[test]
    fn lista_branca_v47() {
        let mut c = so("missoes", "1");
        assert!(c.set("cru_bloquear", "4") && c.set("cru_matar_modo", "1") && c.set("cru_matar_jeito", "1"));
        let story = joaat("story000");
        let reg = joaat("regions");
        let bil = joaat("billionaireprecinctassault");
        assert!(!c.alvo(story) && !c.alvo(reg) && c.alvo(bil) && !c.alvo(0));
        assert!(c.set("cru_permitir", "billionaireprecinctassault") && !c.alvo(bil) && c.alvo(reg) && !c.alvo(story));
        let mut c = so("missoes", "1");
        assert!(c.set("cru_bloquear", "4") && c.set("cru_matar_modo", "1") && c.set("cru_matar_jeito", "1"));
        let ts = vec![th(0x100, 1, 2, story), th(0x200, 2, 2, reg), th(0x300, 3, 2, bil), th(0x400, 4, 2, 0x1234)];
        let mut j = jogo();
        j.tabela = Some(ts);
        j.ptrs = [0x100, 0];
        let mut p = Plano::novo(c);
        p.tick(0, &mut j);
        let pedidos: Vec<&Vec<u64>> = j.chamadas.iter().filter(|c| c.0 == "SCRIPT::_REQUEST_THREAD_EXIT").map(|c| &c.1).collect();
        assert_eq!(pedidos, [&vec![3u64], &vec![4u64]]);
        p.permitir(0x1234);
        assert!(!p.cfg.alvo(0x1234) && p.cfg.alvo(bil));
    }

    fn cfg(linhas: &[(&str, &str)]) -> Config {
        let mut c = Config::default();
        for (k, v) in linhas {
            assert!(c.set(k, v), "{k} = {v}");
        }
        c
    }

    fn so(recurso: &str, nivel: &str) -> Config {
        let mut c = cfg(&[("cru", "1")]);
        for (_, n) in RECURSOS {
            assert!(c.set(&format!("cru_{n}"), if n == recurso { nivel } else { "0" }));
        }
        c
    }

    fn jogo() -> Falso {
        Falso { jogador: (0xAAAA, 0xBBBB), maximo: 5, atual: Some(1), ..Default::default() }
    }

    fn nomes(f: &Falso) -> Vec<&'static str> {
        f.chamadas.iter().map(|c| c.0.split("::").nth(1).unwrap()).collect()
    }

    #[test]
    fn tabela_e_coerente() {
        for (i, n) in TABELA.iter().enumerate() {
            assert!(n.rva >= game::BUILD.text_rva.0 && n.rva < game::BUILD.text_rva.1, "{}", n.nome);
            assert!(TABELA[..i].iter().all(|o| o.rva != n.rva && o.hash != n.hash && o.nome != n.nome), "repetida: {}", n.nome);
            if n.risco == Risco::HandlerScript {
                assert_eq!(n.estado, Estado::Desconhecido, "{} chega no handler do script e nao pode ser chamada", n.nome);
            }
        }
        assert_eq!(TABELA[id::PLAYER_PED_ID].rva, game::native::PLAYER_PED_ID);
        assert_eq!(TABELA[id::CLEAR_AREA_OF_PEDS].nome, "MISC::CLEAR_AREA_OF_PEDS", "o modulo id acompanha a tabela");
    }

    #[test]
    fn so_chama_nativa_liberada() {
        let passos: Vec<usize> = PASSOS.iter().flat_map(|(_, ids)| ids.iter().copied()).collect();
        for i in AJUSTES.iter().map(|a| a.nativa).chain(passos) {
            let n = &TABELA[i];
            assert_ne!(n.estado, Estado::Desconhecido, "{}", n.nome);
            assert_eq!(n.risco, Risco::Nenhum, "{}", n.nome);
        }
        for (r, ids) in PASSOS {
            assert!(ids.iter().all(|i| TABELA[*i].recurso == *r && TABELA[*i].estado == Estado::Confirmado));
        }
        // Natives that delete peds would delete the other players' puppets: never in use.
        let tudo = cfg(&[("cru", "1"), ("cru_transito", "2"), ("cru_matar", "story000")]);
        let usadas = Plano::novo(tudo).usadas();
        for proibida in [id::CLEAR_ALL_PED_POPULATION, id::CLEAR_AREA_OF_PEDS, id::CLEAR_AMBIENT_VEHICLE_POPULATION] {
            assert!(!usadas.contains(&proibida));
        }
        for a in AJUSTES {
            let celulas: usize = a.args.iter().map(|x| if *x == Arg::Jogador { 2 } else { 1 }).sum();
            assert!(celulas <= 8);
        }
    }

    #[test]
    fn tabela_confere_com_o_catalogo() {
        // Only where the VISE checkout exists (the development machine); skipped elsewhere.
        let Ok(texto) = std::fs::read_to_string("/home/claude/ref/VISE/profiles/natives.1.0.2.1.json") else { return };
        for n in TABELA {
            let nome = format!("\"name\": \"{}\"", n.nome);
            let pos = texto.find(&nome).unwrap_or_else(|| panic!("{} nao esta no catalogo", n.nome));
            let bloco = &texto[pos.saturating_sub(45)..(pos + nome.len() + 40).min(texto.len())];
            assert!(bloco.contains(&format!("\"hash\": \"0x{:016X}\"", n.hash)), "hash de {}", n.nome);
            assert!(bloco.contains(&format!("\"rva\": \"0x{:08X}\"", n.rva)), "rva de {}", n.nome);
        }
    }

    #[test]
    fn config_padrao_desligada_e_chaves() {
        let c = Config::default();
        assert!(RECURSOS.iter().all(|(r, _)| c.nivel(*r) == 0));
        // sub-keys alone do nothing while cru = 0
        let c = cfg(&[("cru_policia", "2")]);
        assert_eq!(c.nivel(Recurso::Policia), 0);
        // cru = 1: everything at level 1, police and traffic included
        let c = cfg(&[("cru", "1")]);
        assert!(RECURSOS.iter().all(|(r, _)| c.nivel(*r) == 1));
        let c = cfg(&[("cru", "1"), ("cru_transito", "0"), ("cru_hud", "2")]);
        assert_eq!((c.nivel(Recurso::Transito), c.nivel(Recurso::Hud), c.nivel(Recurso::Celular)), (0, 2, 1));
        let ini = crate::net::parse_ini("cru = 1\ncru_blips = 0 # comentario\nCRU_MATAR = story000\ncru_hud = 9\n");
        assert_eq!((ini.cru.cru, ini.cru.nivel(Recurso::Blips), ini.cru.nivel(Recurso::Hud)), (true, 0, 1));
        assert_eq!(ini.cru.matar, [0x5B5E_EFFE]);
        assert_eq!(crate::net::parse_ini("server = 127.0.0.1:1\n").cru, Config::default());
        let mut c = Config::default();
        assert!(!c.set("cru", "sim") && !c.set("cru_hud", "3") && !c.set("cru_nada", "1") && !c.set("server", "1"));
        assert_eq!(c, Config::default());
    }

    #[test]
    fn transito_pelo_servidor() {
        let c = cfg(&[("cru", "1"), ("cru_transito", "0")]);
        assert_eq!(c.nivel(Recurso::Transito), 0);
        assert!(evento_transito("__lv:transito", "[2]").is_some());
        assert_eq!(c.nivel(Recurso::Transito), 2);
        assert!(evento_transito("__lv:transito", "[-1]").is_some());
        assert_eq!(c.nivel(Recurso::Transito), 0);
        assert!(evento_transito("__lv:outro", "[1]").is_none());
    }

    #[test]
    fn joaat_e_lista_de_matar() {
        assert_eq!(joaat("story000"), 0x5B5E_EFFE);
        assert_eq!(joaat("Story000"), 0x5B5E_EFFE);
        assert_eq!(nome_de_script(0x5B5E_EFFE), Some("story000"));
        assert_eq!(parse_matar("story000, 0xDEADBEEF ,story000"), Some(vec![0x5B5E_EFFE, 0xDEAD_BEEF]));
        assert_eq!(parse_matar(""), Some(vec![]));
        assert_eq!(parse_matar("0xZZ"), None);
        assert_eq!(parse_matar("a b"), None);
        assert_eq!(parse_matar("0x0"), None);
        let lista = [(1, 10), (2, 20), (3, 20), (0, 20), (4, 0)];
        assert_eq!(decidir_matar(&lista, &[20], 3), vec![2], "nunca o script atual, nunca id 0");
        assert!(decidir_matar(&lista, &[], 9).is_empty());
        assert!(decidir_matar(&lista, &[0], 9).is_empty());
    }

    #[test]
    fn desligado_nao_chama_nada() {
        let mut j = jogo();
        let mut p = Plano::novo(cfg(&[("cru_celular", "2"), ("cru_matar", "story000")]));
        assert!(p.tick(0, &mut j).is_empty() && p.tick(10_000, &mut j).is_empty());
        assert!(j.chamadas.is_empty() && p.usadas().is_empty());
    }

    #[test]
    fn celular_fecha_so_quando_aberto() {
        let mut j = jogo();
        let mut p = Plano::novo(so("celular", "1"));
        p.tick(0, &mut j);
        assert_eq!(nomes(&j), ["PLAYER_PED_ID", "_IS_PED_MOBILE_PHONE_ACTIVE"]);
        assert_eq!(j.chamadas[1].1, [0xAAAA, 0xBBBB]);
        p.tick(100, &mut j);
        assert_eq!(nomes(&j).iter().filter(|n| **n == "_IS_PED_MOBILE_PHONE_ACTIVE").count(), 2, "lido em todo tick");
        j.celular = 1;
        let log = p.tick(250, &mut j);
        assert_eq!(j.chamadas.last().unwrap(), &("MOBILE::_DESTROY_MOBILE_PHONE_FOR_PED", vec![0xAAAA, 0xBBBB, 0, 0]));
        assert_eq!(log.len(), 1);
    }

    #[test]
    fn sem_jogador_nada_que_precisa_dele_e_chamado() {
        let mut j = Falso { maximo: 5, ..Default::default() };
        let mut p = Plano::novo(cfg(&[("cru", "1"), ("cru_missoes", "0"), ("cru_policia", "2")]));
        p.tick(0, &mut j);
        p.tick(250, &mut j);
        for (nome, celulas) in &j.chamadas {
            let n = TABELA.iter().find(|n| n.nome == *nome).unwrap();
            assert!(!n.celulas.starts_with("(Ped"), "{nome} {celulas:?}");
        }
        assert_eq!(nomes(&j).iter().filter(|n| **n == "PLAYER_PED_ID").count(), 2, "uma pergunta por tick");
    }

    #[test]
    fn resultado_estranho_para_tudo() {
        let mut j = jogo();
        j.celular = 0x1234;
        let mut p = Plano::novo(cfg(&[("cru", "1")]));
        let log = p.tick(0, &mut j);
        assert!(log.last().unwrap().contains("PARADO"), "{log:?}");
        assert!(p.parado().is_some());
        let antes = j.chamadas.len();
        assert!(p.tick(10_000, &mut j).is_empty());
        assert_eq!(j.chamadas.len(), antes, "depois do primeiro erro nada mais e chamado");

        let mut j = jogo();
        j.maximo = 99;
        let mut p = Plano::novo(so("policia", "1"));
        p.tick(0, &mut j);
        assert_eq!(nomes(&j), ["GET_MAX_WANTED_LEVEL"], "parou antes de trocar qualquer coisa");

        let mut j = jogo();
        j.sem_fim = true;
        let mut p = Plano::novo(so("missoes", "1"));
        p.tick(0, &mut j);
        assert!(p.parado().unwrap().contains("iterador"));
    }

    #[test]
    fn policia_niveis_e_frequencia() {
        let mut j = jogo();
        j.procurado = 3;
        let mut p = Plano::novo(so("policia", "1"));
        let log = p.tick(0, &mut j);
        assert_eq!(
            nomes(&j),
            [
                "GET_MAX_WANTED_LEVEL",
                "SET_MAX_WANTED_LEVEL",
                "SET_CREATE_RANDOM_COPS",
                "PLAYER_PED_ID",
                "SET_POLICE_IGNORE_PLAYER",
                "GET_PLAYER_WANTED_LEVEL",
                "CLEAR_PLAYER_WANTED_LEVEL"
            ]
        );
        assert_eq!(j.chamadas[1].1, [0]);
        assert_eq!(j.chamadas[4].1, [0xAAAA, 0xBBBB, 1]);
        assert!(log[0].contains("era 5"));
        let antes = j.chamadas.len();
        p.tick(500, &mut j);
        assert_eq!(j.chamadas.len(), antes, "nada vence antes de 1 s");
        j.procurado = 0;
        p.tick(1000, &mut j);
        assert_eq!(nomes(&j)[antes..], ["PLAYER_PED_ID", "GET_PLAYER_WANTED_LEVEL"]);
        // level 2 adds the uncertain ones, the per-frame one on every tick
        let mut j = jogo();
        let mut p = Plano::novo(so("policia", "2"));
        p.tick(0, &mut j);
        p.tick(4, &mut j);
        assert_eq!(nomes(&j).iter().filter(|n| **n == "_DISABLE_INCIDENTS_THIS_FRAME").count(), 2);
        assert_eq!(nomes(&j).iter().filter(|n| **n == "_SET_WANTED_SUPPRESSED").count(), 1);
    }

    #[test]
    fn transito_zera_densidade_todo_tick() {
        let mut j = jogo();
        let mut p = Plano::novo(so("transito", "1"));
        for t in [0, 4, 8] {
            p.tick(t, &mut j);
        }
        let n = nomes(&j);
        assert_eq!(n.iter().filter(|x| x.ends_with("DENSITY_MULTIPLIER_THIS_FRAME")).count(), 5 * 3);
        assert_eq!(n.iter().filter(|x| x.starts_with("SET_RANDOM_")).count(), 2 + 3, "trens e barcos uma vez, RANDOM_VEHICLE em todo tick");
        assert!(j.chamadas.iter().filter(|c| c.0.contains("DENSITY")).all(|c| c.1 == [0]), "0.0f em uma celula");
        assert!(!n.contains(&"PLAYER_PED_ID"), "transito nao precisa do jogador");
        assert!(!n.iter().any(|x| x.contains("CAP") || x.contains("CLEAR")));
        p.tick(2000, &mut j);
        assert_eq!(nomes(&j).iter().filter(|x| **x == "SET_RANDOM_TRAINS").count(), 2);
    }

    #[test]
    fn missoes_lista_scripts_e_so_mata_o_que_esta_na_lista() {
        let story = joaat("story000");
        let mut j = jogo();
        j.threads = vec![(1, story), (2, 0x1111), (3, story)];
        let mut p = Plano::novo(so("missoes", "1"));
        let log = p.tick(0, &mut j);
        assert!(log[0].contains("3 threads, 2 nomes") && log[0].contains("(story000)"), "{log:?}");
        assert!(!nomes(&j).contains(&"TERMINATE_THREAD"), "lista vazia nao mata nada");
        assert!(p.tick(5000, &mut j).is_empty(), "sem mudanca, sem linha nova");
        assert!(!p.usadas().contains(&id::TERMINATE_THREAD));

        let mut c = so("missoes", "1");
        assert!(c.set("cru_matar", "story000"));
        let mut j = jogo();
        j.threads = vec![(1, story), (2, 0x1111), (3, story)];
        let mut p = Plano::novo(c.clone());
        p.tick(0, &mut j);
        let mortes: Vec<&Vec<u64>> = j.chamadas.iter().filter(|c| c.0 == "SCRIPT::TERMINATE_THREAD").map(|c| &c.1).collect();
        assert_eq!(mortes, [&vec![3u64]], "o thread 1 e o script em que estamos");
        // unknown current thread: nothing is terminated
        let mut j = jogo();
        j.atual = None;
        j.threads = vec![(2, story)];
        Plano::novo(c).tick(0, &mut j);
        assert!(!nomes(&j).contains(&"TERMINATE_THREAD"));
    }

    #[test]
    fn blips_e_eventos_nao_tem_nativa_no_nivel_1() {
        let p = Plano::novo(cfg(&[("cru", "1")]));
        let usadas = p.usadas();
        assert!(usadas.iter().all(|i| TABELA[*i].recurso != Recurso::Blips && TABELA[*i].recurso != Recurso::Eventos));
        let r = p.resumo();
        assert!(r.iter().any(|l| l.contains("blips") && l.contains("NENHUMA")), "{r:?}");
        assert!(Plano::novo(so("blips", "2")).usadas().is_empty(), "blips: tudo desconhecido");
        assert_eq!(Plano::novo(so("eventos", "2")).usadas().len(), 3);
    }

    #[test]
    fn conferir_exige_o_hash_no_handler() {
        let base = 0x7ff6_0000_0000u64;
        let n = &TABELA[id::SET_MAX_WANTED_LEVEL];
        let mut code = vec![0x90u8; 0x100];
        code[0x39] = 0x48;
        code[0x3A] = 0xB9;
        code[0x3B..0x43].copy_from_slice(&n.hash.to_le_bytes());
        let mut m = FakeMem::default();
        m.put(base + n.rva as u64, code.clone());
        assert!(conferir(&m, base, n));
        code[0x40] ^= 1;
        let mut m = FakeMem::default();
        m.put(base + n.rva as u64, code);
        assert!(!conferir(&m, base, n));
        assert!(!conferir(&FakeMem::default(), base, n));
    }
}

/// Runs the plan on a game script thread, from the interpreter hook.
#[cfg(windows)]
pub mod vivo {
    use super::*;
    use crate::hook;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;

    // ---- start slot (cru_bloquear >= 2). Read by `largada` on game threads: atomics only. ----
    const LISTA_MAX: usize = 128;
    static LISTA: [AtomicU32; LISTA_MAX] = [const { AtomicU32::new(0) }; LISTA_MAX];
    static LISTA_N: AtomicUsize = AtomicUsize::new(0);
    /// 3 = refuse `cru_matar` names; 2 = only log.
    static RECUSAR: AtomicBool = AtomicBool::new(false);
    /// v47 `cru_bloquear = 4`: LISTA is the allowlist; refuse every start NOT in it.
    static BRANCA: AtomicBool = AtomicBool::new(false);
    /// The game's function that was in the slot (0 = ours is not in it).
    static ORIG: AtomicU64 = AtomicU64::new(0);
    static SLOT: AtomicU64 = AtomicU64::new(0);
    /// mundo_branco: false = the slot was taken before the player exists and only LOGS (boot set
    /// measurement); `ligar(true)` turns refusing on. True in every other path (old behaviour).
    static IMPOR: AtomicBool = AtomicBool::new(true);
    /// v90c: até o jogador ficar livre (controle + tela clara, primeira.rs) a lista branca NÃO recusa nada:
    /// o story000 precisa lançar o que monta o mundo / clareia a tela. `true` = plano B (recusa desde já).
    pub static PORTA_FECHADA: AtomicBool = AtomicBool::new(false);
    /// mundo_branco early install: 0 = not tried, 1 = waiting for the game to write the slot, 2 = done/gave up.
    static CEDO: AtomicU32 = AtomicU32::new(0);
    static CEDO_ESPERAS: AtomicU32 = AtomicU32::new(0);
    const ANEL: usize = 256;
    static ANEL_V: [AtomicU64; ANEL] = [const { AtomicU64::new(0) }; ANEL];
    static ANEL_ESCRITO: AtomicUsize = AtomicUsize::new(0);

    /// Sits in the game's start slot. Same signature as the game's function (read from its three
    /// callers): ecx = name hash, rdx = descriptor, eax = thread id or 0.
    unsafe extern "system" fn largada(hash: u32, desc: *mut u8) -> u32 {
        // SAFETY: every caller passes the address of a 0x28-byte descriptor on its own stack.
        let tipo = if desc.is_null() { 0x7F } else { (unsafe { std::ptr::read_unaligned(desc as *const u32) }) as u8 };
        let n = LISTA_N.load(Ordering::Acquire).min(LISTA_MAX);
        let na_lista = LISTA[..n].iter().any(|h| h.load(Ordering::Relaxed) == hash);
        let orig = ORIG.load(Ordering::Acquire);
        let aberto = !PORTA_FECHADA.load(Ordering::Acquire) && !crate::primeira::jogador_pronto();
        let branca = BRANCA.load(Ordering::Acquire);
        let recusar = super::abertura_encerrada(hash) || branca && (super::SEMPRE_RECUSADOS.contains(&hash) || super::repetido(hash)) || !aberto && IMPOR.load(Ordering::Acquire) && if BRANCA.load(Ordering::Acquire) { !na_lista && hash != STORY000 } else { na_lista && RECUSAR.load(Ordering::Acquire) };
        let (id, recusada) = if recusar || orig == 0 {
            (0, true)
        } else {
            // SAFETY: `orig` is the game's own function that was in the slot (checked by
            // `conferir_largada` before we took its place); same signature.
            let f: unsafe extern "system" fn(u32, *mut u8) -> u32 = unsafe { std::mem::transmute(orig as usize) };
            (unsafe { f(hash, desc) }, false)
        };
        let i = ANEL_ESCRITO.fetch_add(1, Ordering::AcqRel);
        ANEL_V[i % ANEL].store(largada_empacotar(hash, tipo, id, recusada), Ordering::Release);
        id
    }

    const STORY000: u32 = 0x5B5E_EFFE;

    fn lista_por(h: u32) -> bool {
        let n = LISTA_N.load(Ordering::Acquire);
        if LISTA[..n.min(LISTA_MAX)].iter().any(|x| x.load(Ordering::Relaxed) == h) {
            return true;
        }
        if n >= LISTA_MAX {
            return false;
        }
        LISTA[n].store(h, Ordering::Relaxed);
        LISTA_N.store(n + 1, Ordering::Release);
        true
    }

    /// `N permitir <nome|0xhash>` (v47).
    pub fn permitir(v: &str) -> String {
        let Some(l) = parse_matar(v).filter(|l| l.len() == 1) else { return "permitir: nome ou 0xHASH invalido".into() };
        let h = l[0];
        let Ok(mut g) = ESTADO.lock() else { return "permitir: ocupado".into() };
        let Some(vivo) = g.as_mut() else { return "permitir: cru desligado".into() };
        vivo.plano.permitir(h);
        vivo.recusados.retain(|(x, _)| *x != h);
        let ok = lista_por(h);
        format!("permitir: {h:#010x}({}) {}", nome_de_script(h).unwrap_or("?"), if ok { "liberado" } else { "lista cheia" })
    }

    /// `N scripts` (v47): current threads (memory read only) + refused summary.
    pub fn listar(base: u64) -> String {
        let mut out = match ler_threads(&crate::win::SelfMem, base) {
            None => "scripts: lista ilegivel\n".to_string(),
            Some(ts) => {
                let mut t = format!("scripts: {} threads\n", ts.len());
                for x in ts {
                    t += &format!("id {} estado {} {:#010x}({}){}\n", x.id, x.estado, x.nome, nome_de_script(x.nome).unwrap_or("?"), if x.saida != 0 { format!(" saida {}", x.saida) } else { String::new() });
                }
                t
            }
        };
        if let Ok(g) = ESTADO.lock() {
            if let Some(v) = g.as_ref() {
                out += &v.resumo_recusados();
                out.push('\n');
            }
        }
        let n = LISTA_N.load(Ordering::Acquire).min(LISTA_MAX);
        let l: Vec<String> = LISTA[..n].iter().map(|h| h.load(Ordering::Relaxed)).map(|h| format!("{h:#010x}({})", nome_de_script(h).unwrap_or("?"))).collect();
        out += &format!("lista ({}): {}", if BRANCA.load(Ordering::Acquire) { "permitidos" } else { "cru_matar" }, l.join(" "));
        out
    }

    fn slot_atomico(base: u64) -> &'static AtomicU64 {
        // SAFETY: 8-byte aligned u64 in the game's writable .data (RVA 0x06C32278 is in .data,
        // 0x067E2000..0x06E04E00); the game itself only writes it once at start-up.
        unsafe { &*((base + crate::game::scripts::START_SLOT as u64) as *const AtomicU64) }
    }

    /// mundo_branco (`branco.rs`): takes the start slot from the client thread as soon as the game has
    /// written its function there, before any script tick with a player. Same checks as the tick path
    /// (`conferir_largada`: call site -> slot, first 8 bytes of 0x029DE990, slot == the real function).
    /// `impor` false = only log until `ligar(true)`. Call every loop; returns a log line when something happens.
    pub fn largada_cedo(base: u64, impor: bool) -> Option<String> {
        if CEDO.load(Ordering::Acquire) >= 2 || !BRANCA.load(Ordering::Acquire) || LISTA_N.load(Ordering::Acquire) == 0 {
            return None;
        }
        CEDO.store(1, Ordering::Release);
        let nosso = largada as *const () as u64;
        match conferir_largada(&crate::win::SelfMem, base, nosso) {
            Ok(Slot::Cedo) => {
                CEDO_ESPERAS.fetch_add(1, Ordering::Relaxed);
                None
            }
            Ok(Slot::Pronto) => {
                if !impor && !LIGADO.load(Ordering::Acquire) {
                    IMPOR.store(false, Ordering::Release);
                }
                let real = base + crate::game::scripts::START_REAL as u64;
                ORIG.store(real, Ordering::Release);
                let a = slot_atomico(base);
                CEDO.store(2, Ordering::Release);
                if a.compare_exchange(real, nosso, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                    SLOT.store(a as *const AtomicU64 as u64, Ordering::Release);
                    Some(format!(
                        "mundo_branco: largada CEDO: nossa funcao no slot {:#x} (o slot estava vazio em {} conferencias antes; 0 = o cliente chegou depois do jogo gravar). {}",
                        a as *const AtomicU64 as u64,
                        CEDO_ESPERAS.load(Ordering::Relaxed),
                        if IMPOR.load(Ordering::Acquire) { "Recusa ja ligada." } else { "So LOG ate existir jogador." }
                    ))
                } else {
                    IMPOR.store(true, Ordering::Release);
                    Some("mundo_branco: largada CEDO: o slot mudou durante a troca; fica para o tick".into())
                }
            }
            Ok(Slot::Nosso) => {
                CEDO.store(2, Ordering::Release);
                None
            }
            Ok(Slot::Estranho(v)) => {
                CEDO.store(2, Ordering::Release);
                Some(format!("mundo_branco: largada CEDO: o slot tem {v:#x}, nem o jogo nem nos; nao mexo"))
            }
            Err(e) => {
                CEDO.store(2, Ordering::Release);
                Some(format!("mundo_branco: largada CEDO: {e}; nao mexo"))
            }
        }
    }

    /// Puts the game's function back in the slot (reload). Does nothing when ours is not there.
    pub fn soltar() -> Option<String> {
        IMPOR.store(true, Ordering::Release);
        CEDO.store(0, Ordering::Release);
        CEDO_ESPERAS.store(0, Ordering::Release);
        let slot = SLOT.load(Ordering::Acquire);
        let orig = ORIG.load(Ordering::Acquire);
        if slot == 0 || orig == 0 {
            return None;
        }
        // SAFETY: same address as `slot_atomico` used at install time.
        let a = unsafe { &*(slot as *const AtomicU64) };
        let nosso = largada as *const () as u64;
        let r = a.compare_exchange(nosso, orig, Ordering::AcqRel, Ordering::Acquire);
        SLOT.store(0, Ordering::Release);
        Some(match r {
            Ok(_) => "cru: largada: funcao do jogo devolvida ao slot".into(),
            Err(v) => format!("cru: largada: o slot ja tinha outra coisa ({v:#x}); nada devolvido"),
        })
    }

    #[derive(PartialEq)]
    enum Largada {
        Desligada,
        Esperando,
        Instalada,
        Desistiu,
    }

    /// Script threads tick many times per frame; one tick of ours per 4 ms is enough to reach
    /// every frame's burst of script updates and bounds the "this frame" natives.
    const TICK_MINIMO_MS: u64 = 4;
    const MAX_LINHAS: usize = 256;

    struct Vivo {
        plano: Plano,
        inicio: Instant,
        log: Vec<String>,
        largada: Largada,
        anel_lido: usize,
        /// v47: refused starts (hash, count); each hash logged in full once.
        recusados: Vec<(u32, u32)>,
    }

    impl Vivo {
        fn resumo_recusados(&self) -> String {
            let t: Vec<String> = self.recusados.iter().map(|(h, n)| format!("{h:#010x}({}) x{n}", nome_de_script(*h).unwrap_or("?"))).collect();
            format!("cru: recusados ate agora ({}): {}", t.len(), t.join(" "))
        }

        fn largada_tick(&mut self, base: u64) {
            let nosso = largada as *const () as u64;
            match self.largada {
                Largada::Esperando => match conferir_largada(&crate::win::SelfMem, base, nosso) {
                    Ok(Slot::Cedo) => {}
                    Ok(Slot::Pronto) => {
                        let real = base + crate::game::scripts::START_REAL as u64;
                        ORIG.store(real, Ordering::Release);
                        let a = slot_atomico(base);
                        if a.compare_exchange(real, nosso, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                            SLOT.store(a as *const AtomicU64 as u64, Ordering::Release);
                            self.largada = Largada::Instalada;
                            let modo = if BRANCA.load(Ordering::Acquire) { "LISTA BRANCA: recusa tudo fora de cru_permitir" } else if RECUSAR.load(Ordering::Acquire) { "recusa os nomes de cru_matar" } else { "so escreve no log" };
                            self.log.push(format!("cru: largada: nossa funcao no slot {:#x} ({modo})", a as *const AtomicU64 as u64));
                        }
                    }
                    Ok(Slot::Nosso) => self.largada = Largada::Instalada,
                    Ok(Slot::Estranho(v)) => {
                        self.largada = Largada::Desistiu;
                        self.log.push(format!("cru: largada: o slot tem {v:#x}, nem o jogo nem nos; nao mexo (cru_bloquear 2/3 desligado)"));
                    }
                    Err(e) => {
                        self.largada = Largada::Desistiu;
                        self.log.push(format!("cru: largada: {e}; nao mexo (cru_bloquear 2/3 desligado)"));
                    }
                },
                Largada::Instalada => {
                    if slot_atomico(base).load(Ordering::Acquire) != nosso {
                        self.log.push("cru: largada: o jogo trocou o slot de novo; vou conferir e por de volta".into());
                        SLOT.store(0, Ordering::Release);
                        self.largada = Largada::Esperando;
                    }
                }
                _ => {}
            }
            let escrito = ANEL_ESCRITO.load(Ordering::Acquire);
            if escrito.saturating_sub(self.anel_lido) > ANEL {
                self.log.push(format!("cru: largada: {} linha(s) perdidas", escrito - self.anel_lido - ANEL));
                self.anel_lido = escrito - ANEL;
            }
            while self.anel_lido < escrito && self.log.len() < MAX_LINHAS {
                let v = ANEL_V[self.anel_lido % ANEL].load(Ordering::Acquire);
                self.anel_lido += 1;
                if v & 1 == 1 {
                    let h = (v >> 32) as u32;
                    match self.recusados.iter_mut().find(|(x, _)| *x == h) {
                        Some(r) => r.1 += 1,
                        None => {
                            self.recusados.push((h, 1));
                            self.log.push(largada_linha(v));
                            let r = self.resumo_recusados();
                            self.log.push(r);
                        }
                    }
                } else {
                    self.log.push(largada_linha(v));
                }
            }
        }
    }

    static LIGADO: AtomicBool = AtomicBool::new(false);
    static ULTIMO_MS: AtomicU64 = AtomicU64::new(0);
    static ESTADO: Mutex<Option<Vivo>> = Mutex::new(None);

    struct Real {
        base: u64,
        thread: u64,
    }
    /// v42: `hud::PAUSA` checked in the live image by `iniciar`.
    static PAUSA_OK: AtomicBool = AtomicBool::new(false);

    impl Jogo for Real {
        fn chamar(&mut self, n: &'static Nativa, celulas: &[u64]) -> [u64; 4] {
            // SAFETY: `n` is a catalogue handler whose live bytes were checked by `iniciar`, the
            // cells follow the layout read from that handler, and we are on a script thread.
            unsafe { hook::call_native(self.base, n.rva, celulas) }
        }
        fn id_thread_atual(&self) -> Option<u32> {
            // [file 0x04F61F00] current thread = TLS+0x1478 (the interpreter argument we get); its id is
            // the u32 at +0x348 of the object pointed by +8. [game 2026-12-15] +0x348 of the argument itself reads 0.
            let m = crate::win::SelfMem;
            m.u64(self.thread + 8)
                .filter(|p| *p > 0x10000 && *p % 8 == 0)
                .and_then(|p| m.u32(p + THREAD_ID_OFF))
                .filter(|id| *id != 0)
                .or_else(|| m.u32(self.thread + THREAD_ID_OFF).filter(|id| *id != 0))
        }
        fn threads(&self) -> Option<Vec<Thread>> {
            ler_threads(&crate::win::SelfMem, self.base)
        }
        fn tempo_ler(&self) -> Option<[f32; 8]> {
            use crate::game::tempo::*;
            let m = crate::win::SelfMem;
            let mut v = [0f32; 8];
            for i in 0..7 {
                v[i] = f32::from_bits(m.u32(self.base + SLOTS as u64 + i as u64 * 4)?);
            }
            v[7] = f32::from_bits(m.u32(self.base + FINAL as u64)?);
            Some(v)
        }
        fn tempo_forcar(&mut self) {
            use crate::game::tempo::*;
            // SAFETY: .data floats of the game image (checked by `conferir_tempo` in `iniciar`);
            // the game's own reset (0x05A55240) writes 1.0 to the same addresses.
            unsafe {
                for i in 0..7u64 {
                    std::ptr::write_volatile((self.base + SLOTS as u64 + i * 4) as *mut f32, 1.0);
                }
                std::ptr::write_volatile((self.base + FINAL as u64) as *mut f32, 1.0);
            }
        }
        fn pausa(&mut self) -> Option<u8> {
            if !PAUSA_OK.load(Ordering::Acquire) {
                return None;
            }
            // SAFETY: handler checked by `iniciar` (hash in the live image); no cells; script thread.
            Some(unsafe { hook::call_native(self.base, crate::hud::PAUSA.rva, &[]) }[0] as u8)
        }
        fn missao_flag(&self) -> Option<u8> {
            crate::win::SelfMem.u8(self.base + crate::game::scripts::MISSION_FLAG as u64)
        }
        fn atual_ptrs(&self) -> [u64; 2] {
            let m = crate::win::SelfMem;
            [self.thread, m.u64(self.thread + crate::game::scripts::ARG_THREAD).unwrap_or(0)]
        }
    }

    /// Checks every native the configuration will use against the live image and prepares the
    /// plan. Returns (ready, log lines). Nothing is called until `ligar(true)`.
    pub fn iniciar(cfg: &Config, mem: &dyn Mem, base: u64) -> (bool, Vec<String>) {
        LIGADO.store(false, Ordering::Release);
        let mut cfg = cfg.clone();
        if cfg.lista_branca() && cfg.matar_modo == 0 {
            cfg.matar_modo = 1; // v47: allowlist always uses the thread array (never touches our thread)
        }
        let mut aviso_tempo = None;
        if cfg.cru && cfg.tempo >= 1 && !conferir_tempo(mem, base) {
            cfg.tempo = 0;
            aviso_tempo = Some("cru: tempo: o codigo do SET_TIME_SCALE nao bate com o medido; cru_tempo desligado".to_string());
        }
        let plano = Plano::novo(cfg.clone());
        let mut linhas = vec![format!("cru: {} (experimental)", cfg.descrever())];
        let pausa_ok = crate::hud::conferir(mem, base, &crate::hud::PAUSA);
        PAUSA_OK.store(pausa_ok, Ordering::Release);
        if !pausa_ok {
            linhas.push("cru: _GET_PAUSE_STATE_FLAGS nao bate na imagem; sem protecao do menu de pausa".into());
        }
        linhas.extend(aviso_tempo);
        if cfg.lista_branca() {
            linhas.push("cru: cru_bloquear 4 = LISTA BRANCA: so scripts de cru_permitir rodam (story000 e 0xf024c932 sempre, v91c: sem 0xf024c932 o story000 fica na tela preta); N scripts / N permitir <nome>".into());
        } else if cfg.bloquear >= 1 && (cfg.matar.is_empty() || cfg.matar_modo == 0) {
            linhas.push("cru: cru_bloquear 1 so age com cru_matar preenchido e cru_matar_modo >= 1 (o 2/3 so registra/recusa)".into());
        }
        linhas.extend(plano.resumo());
        let usadas = plano.usadas();
        if let Some(ruim) = usadas.iter().map(|i| &TABELA[*i]).find(|n| !conferir(mem, base, n)) {
            linhas.push(format!("cru: PARADO antes de comecar: o codigo em {:#010x} nao tem o hash de {}; nada sera chamado", ruim.rva, ruim.nome));
            return (false, linhas);
        }
        if usadas.is_empty() && cfg.tempo == 0 {
            linhas.push("cru: nada a chamar com esta configuracao".into());
            return (false, linhas);
        }
        linhas.push(format!("cru: {} nativas conferidas na imagem do jogo", usadas.len()));
        // Written before anything is called: after a crash this is the list of suspects.
        let nomes: Vec<&str> = usadas.iter().map(|i| TABELA[*i].nome.split("::").nth(1).unwrap_or(TABELA[*i].nome)).collect();
        linhas.push(format!("cru: vai chamar: {}", nomes.join(", ")));
        let largada = if cfg.cru && cfg.bloquear >= 2 && cfg.nivel(Recurso::Missoes) >= 1 {
            let lista = if cfg.lista_branca() { cfg.permitidos() } else { cfg.matar.clone() };
            let n = lista.len().min(LISTA_MAX);
            BRANCA.store(cfg.lista_branca(), Ordering::Release);
            for (i, h) in lista.iter().take(n).enumerate() {
                LISTA[i].store(*h, Ordering::Relaxed);
            }
            LISTA_N.store(n, Ordering::Release);
            RECUSAR.store(cfg.bloquear >= 3, Ordering::Release);
            match conferir_largada(mem, base, largada as *const () as u64) {
                Err(e) => {
                    linhas.push(format!("cru: largada: {e}; cru_bloquear 2/3 desligado"));
                    Largada::Desligada
                }
                Ok(s) => {
                    linhas.push(format!("cru: largada: slot conferido ({s:?}); a funcao entra no primeiro tick com jogador"));
                    Largada::Esperando
                }
            }
        } else {
            Largada::Desligada
        };
        match ESTADO.lock() {
            Ok(mut e) => *e = Some(Vivo { plano, inicio: Instant::now(), log: Vec::new(), largada, anel_lido: ANEL_ESCRITO.load(Ordering::Acquire), recusados: Vec::new() }),
            Err(_) => return (false, linhas),
        }
        ULTIMO_MS.store(0, Ordering::Release);
        (true, linhas)
    }

    /// The worker turns this on while the local player exists and the hook is installed.
    pub fn ligar(sim: bool) {
        if sim && !IMPOR.swap(true, Ordering::AcqRel) {
            if let Ok(mut g) = ESTADO.try_lock() {
                if let Some(v) = g.as_mut() {
                    v.log.push("mundo_branco: jogador existe; a lista branca passa a RECUSAR largadas (as de antes estao acima, so no log)".into());
                }
            }
        }
        LIGADO.store(sim, Ordering::Release);
    }

    pub fn drenar() -> Vec<String> {
        ESTADO.try_lock().ok().and_then(|mut e| e.as_mut().map(|v| std::mem::take(&mut v.log))).unwrap_or_default()
    }

    /// Called from the interpreter hook on every script tick. Returns at once unless due.
    pub fn script_tick(base: u64, thread: u64) {
        if !LIGADO.load(Ordering::Acquire) {
            return;
        }
        // try_lock: script threads run in parallel; one takes the tick, none waits.
        let Ok(mut guarda) = ESTADO.try_lock() else { return };
        let Some(v) = guarda.as_mut() else { return };
        let agora = v.inicio.elapsed().as_millis() as u64 + TICK_MINIMO_MS;
        if agora < ULTIMO_MS.load(Ordering::Relaxed) + TICK_MINIMO_MS {
            return;
        }
        ULTIMO_MS.store(agora, Ordering::Relaxed);
        v.largada_tick(base);
        let linhas = v.plano.tick(agora, &mut Real { base, thread });
        if v.log.len() < MAX_LINHAS {
            v.log.extend(linhas);
        }
        if v.plano.parado().is_some() {
            LIGADO.store(false, Ordering::Release);
        }
    }
}
