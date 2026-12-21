//! 6M in-game client. Loaded as a DLL from the `mods` folder of larp/VODKA.
//!
//! `game.rs` is the only file that knows build-specific values. The client is read-only towards the
//! game: it reads the local ped position and sends it to the server. Showing
//! remote players in the game is not implemented yet.

pub mod appearance;
pub mod armas;
pub mod armas_catalogo;
pub use sixm_update as atualizar;
pub mod autosave;
pub mod opcoes;
pub mod protagonista;
pub mod vida;
pub mod combustivel;
pub mod roupa;
pub mod primeira;
pub mod proprio;
pub mod servidor_cfg;
pub mod blip;
pub mod branco;
pub mod canais;
pub mod icones;
pub mod historia_save;
pub mod mundo_vazio;
pub mod mapa_inteiro;
pub mod chat;
pub mod camera;
pub mod cena;
pub mod clima;
pub mod cmd;
pub mod combat;
pub mod conta;
pub mod continuar;
pub mod cru;
pub mod despejo;
pub mod discord;
pub mod chao;
pub mod dev;
pub mod painel;
pub mod palco;
pub mod entrada;
pub mod entradas;
pub mod esc;
pub mod estado;
pub mod game;
pub mod hud;
pub mod inimigos;
pub mod atividades;
pub mod link;
pub mod look;
pub mod lv;
pub mod mem;
pub mod menu;
pub mod modelo;
pub mod morte;
pub mod npc;
pub mod npc_catalogo;
pub mod objeto;
pub mod rostos;
pub mod freemode;
pub mod pausa;
pub mod motion;
pub mod net;
pub mod nomelongo;
pub mod nui;
pub mod onesync;
pub mod pe;
pub mod probe;
pub mod pvp;
pub mod pvpraio;
pub mod scripts;
pub mod natives_table;
pub mod nui_html;
pub mod nui_vetor;
pub mod spawn;
pub mod sync2;
pub mod tela;
pub mod tripla;
pub mod carregando;
pub mod carro;
pub mod vehicle;
pub mod veiculo;
pub mod fivem_nomes;
pub mod projecao;
pub mod voz;
pub mod zerado;
pub mod esquiva;

#[cfg(windows)]
mod hook;
#[cfg(windows)]
mod puppet;
#[cfg(windows)]
mod win;
