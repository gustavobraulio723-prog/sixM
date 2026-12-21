//! Everything that depends on one exact game build lives in this file.
//!
//! All offsets are RVAs (relative to the mapped image base, preferred base
//! 0x140000000). `None` means "not measured yet", which is different from 0.
//!
//! Provenance key:
//!  [file]   measured from the user's game_scarlett_master.exe on 2026-12-14
//!  [vodka]  taken from skuza-oss/vodka commit eeb86aee, crates/larp-hle/src/vehicle.rs,
//!           which targets this same build (same BLAKE3). Not yet observed at runtime by us.

use crate::mem::Mem;

pub struct Build {
    pub version: &'static str,
    /// BLAKE3 of the original executable. [file]
    pub blake3: &'static str,
    /// PE TimeDateStamp. [file]
    pub timestamp: u32,
    /// PE SizeOfImage. [file]
    pub size_of_image: u32,
    /// `.data` section RVA range; every global below must fall inside it. [file]
    pub data_rva: (u32, u32),
    /// `.text` section RVA range. [file]
    pub text_rva: (u32, u32),
}

pub const BUILD: Build = Build {
    version: "1.0.2.1 (Xbox Series, game_scarlett_master.exe)",
    blake3: "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93",
    timestamp: 0x6AF7_83D4,
    size_of_image: 0x0B06_D000,
    data_rva: (0x067E_2000, 0x067E_2000 + 0x043E_C398),
    text_rva: (0x0000_1000, 0x0000_1000 + 0x05F3_F966),
};

/// Entry of the script interpreter, `void interp(scrThread*)`, called for every script thread.
/// RVA and prologue from the VISE profile for this same file (profiles/1.0.2.1.json, same SHA-256).
/// [file] the 19 bytes match in the user's executable. [runtime] 2026-12-14: the live bytes in
/// the running game were identical, so the layer does not patch this spot.
/// The bytes are pushes and a stack adjustment only, so they can be moved to a trampoline.
pub const SCRIPT_INTERP: u32 = 0x03DE_2550;
pub const SCRIPT_INTERP_PROLOGUE: [u8; 19] =
    [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0xD8, 0x04, 0x00, 0x00];

/// Native handlers used so far. RVAs and hashes from the VISE native catalogue
/// (profiles/natives.1.0.2.1.json). [file] every one of the 6829 catalogue entries was
/// checked against the user's executable: the hash embedded in each handler matches.
/// Argument shapes from ragetools/vi-natives; an Entity and a Vector3 take two cells each.
/// [runtime] 2026-12-14, called through the script-thread hook in the running game:
///  - PLAYER_PED_ID returned a two-cell Entity (0xf36b53de8926a188 : 0x000200036b2024d0).
///  - GET_ENTITY_COORDS(entity, 1) returned (-1766.38, -4374.56, 1.25) while our own memory
///    read gave (-1766.42, -4374.53, 1.26). Vector result: cell 0 = x | y << 32, cell 1 low half = z.
///  - _SET_ENTITY_COORDS_NO_OFFSET_DEFERRED(player, coords, 0, 1, 1, -1.0) moved the player:
///    asked for +3 m in x, the position 1.5 s later was 2.3 m further in x (and the ped had
///    dropped off the boat into the water, so the end point is not exact).
///  - The same native called 240 times at 20 per second on an ambient ped ran without a crash;
///    whether the ped was visibly held next to the player is NOT confirmed, and afterwards
///    GET_ENTITY_COORDS for that ped returned zeros.
///  - Puppet run (2026-12-14, free roam): DOES_ENTITY_EXIST, SET_ENTITY_AS_MISSION_ENTITY and
///    SET_BLOCKING_OF_NON_TEMPORARY_EVENTS were called; a ped taken with GET_CLOSEST_PED was held at the
///    target for 190 s (2831 deferred moves), still existed, and GET_ENTITY_COORDS read back the target
///    within 0.2 m while the target moved. It was not a human (IS_PED_HUMAN = 0), so nothing human-shaped
///    was seen next to the player.
///  - CREATE_PED_WITH_FLAGS has NOT been called. Per the VISE source, ped creation returns an
///    async task object that must be pinned or the game crashes; see `spawn` below.
pub mod native {
    pub const PLAYER_PED_ID: u32 = 0x0450_4480;
    pub const GET_ENTITY_COORDS: u32 = 0x03C0_9D00;
    pub const SET_ENTITY_COORDS_NO_OFFSET_DEFERRED: u32 = 0x03CD_7220;
    /// (Entity, Vector3, f32 heading, BOOL, BOOL, f32) queued like the call above; shape from
    /// ragetools/vi-natives. We pass (heading in radians, 1, 1, -1.0): the two flags and the last
    /// float mirror the call above; their meaning here is not measured.
    pub const SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED: u32 = 0x03CD_7190;
    /// (Entity) -> f32. [runtime] 2026-12-14: values between 0 and 5.x on a walking ped, so radians.
    pub const GET_ENTITY_HEADING: u32 = 0x03C0_9ED0;
    /// (Ped, then an 80-byte packed struct; see `motion::go_straight_args`). [file] layout read
    /// from the callee at RVA 0x044E7260. [runtime] 2026-12-14: 24 tasks in 20 s on a created ped,
    /// no crash; the ped stayed within about 2 m of a moving target with no teleports.
    pub const TASK_GO_STRAIGHT_TO_COORD: u32 = 0x044C_5BE0;
    /// (Ped, Vector3 to, Vector3 aim, f32 move ratio, f32 near, i32 raise, i32 flags, u32 firing, Entity) — cells as
    /// `motion::aim_while_going_args`. Hash 0xC7A4753FEECEA54C; RVA and cell offsets from VISE (MIT)
    /// `streaming-physics-ai-1.0.2.1.md`; raise 1 + flags 16 = gun raised, no firing (FasterMP's notes, fact only).
    /// The handler's hash is checked in the image before the first call (`puppet::aim_handler_ok`).
    pub const TASK_GO_TO_COORD_WHILE_AIMING_AT_COORD: u32 = 0x044C_5F80;
    pub const CREATE_PED_WITH_FLAGS: u32 = 0x04BC_9040;
    /// (Entity) -> BOOL. Not called by us yet.
    pub const DOES_ENTITY_EXIST: u32 = 0x03C0_7510;
    /// (Vector3, f32 radius, 1, 1, Entity* out, 0, 0, 0, 0) -> BOOL; flag values from the VISE
    /// npc_director script. [runtime] 2026-12-14: returned 1 and wrote a two-cell Entity to the
    /// out buffer with these flags; with the sixth flag set to 1 it returned 0.
    pub const GET_CLOSEST_PED: u32 = 0x04BC_A8C0;
    /// (Entity, BOOL, BOOL). Not called by us yet.
    pub const SET_ENTITY_AS_MISSION_ENTITY: u32 = 0x03C1_2F00;
    /// (Ped, BOOL).
    pub const SET_BLOCKING_OF_NON_TEMPORARY_EVENTS: u32 = 0x04BD_5CB0;
    /// (Ped) -> BOOL. [runtime] returned 0 for the ped the first puppet run had taken (a non-human at z 27.8).
    pub const IS_PED_HUMAN: u32 = 0x04BD_0A10;
    /// (Entity) -> BOOL. [runtime] called once, returned 0 for a live ped.
    pub const IS_ENTITY_DEAD: u32 = 0x03C0_DDB0;
    /// (Ped, BOOL, BOOL, BOOL) -> BOOL. [runtime] called once with zeros, returned 0.
    pub const IS_PED_IN_ANY_VEHICLE: u32 = 0x04BF_5E90;
    /// (Hash model, Vector3, f32 heading, 9 constant cells, u32 task token) -> async task object.
    /// [file] the handler reads cells 0..13 (last read is a u32 at +0x68). Cell values from VISE
    /// `ped_spawn.cpp`. [runtime] not called yet.
    pub const CREATE_PED_OUTFIT_VARIANT: u32 = 0x04BC_8CF0;
    /// (Hash, BOOL). VISE passes the hash only. [runtime] not called yet.
    pub const REQUEST_MODEL: u32 = 0x0446_1060;
    /// (Entity) -> 64-bit model hash. [runtime] not called yet.
    pub const GET_ENTITY_MODEL: u32 = 0x03C0_A460;
    /// (Entity, BOOL). [runtime] not called yet.
    pub const SET_ENTITY_VISIBLE: u32 = 0x03C1_4F80;
    /// (Entity, int alpha, BOOL). [runtime] not called yet.
    pub const SET_ENTITY_ALPHA: u32 = 0x03C1_2E30;
    /// (Entity* in/out). Not called: [file] it fetches the calling script's handler (0x140A54D90)
    /// like SET_ENTITY_AS_MISSION_ENTITY, which crashed on a created ped because that handler
    /// is null in our hook.
    pub const DELETE_PED: u32 = 0x04BC_9280;
}

/// Personagem próprio (`modelo.rs`, `modelo = 1`). [file] 2026-12-15, capstone no exe do dono
/// (SHA-256 e95020b2...8993). [runtime] nada disto foi chamado ainda.
pub mod modelo {
    /// _CHANGE_PLAYER_TO_PED 0x0AB768C90340657C. [file] stub lê: célula 0 byte (jogador, 0),
    /// células 1..2 = Ped (16 bytes), 3/4/5 = BOOL (`cmp dword != 0`); resultado = BOOL (movzx al).
    /// Impl 0x0451BC50 -> jmp 0x0284A940 (velho = [0x0AB56E38] = LOCAL_PLAYER) -> 0x05C72EF0
    /// (põe 1 em 0x0A9515A0, chama 0x01EBA830, põe 0). O núcleo chama 0x04F61E80 (id do script
    /// atual) mas testa id 0 / ponteiro nulo antes de usar (0x01EBABED..0x01EBAC0A) — diferente do
    /// crash do SET_ENTITY_AS_MISSION_ENTITY. Busca de 4 níveis a partir do stub: nenhum caminho perigoso.
    pub const CHANGE_PLAYER_TO_PED: u32 = 0x044F_CEA0;
    pub const H_CHANGE_PLAYER_TO_PED: u64 = 0x0AB7_68C9_0340_657C;
    /// Byte "troca de personagem em andamento" escrito só por 0x05C72EF0 (1 antes, 0 depois).
    pub const SWITCH_IN_PROGRESS: u32 = 0x0A95_15A0;
    /// HAS_MODEL_LOADED / IS_MODEL_A_PED / IS_MODEL_VALID: célula 0 = u64 hash do modelo inteiro
    /// (`mov rcx, [rax]`), resultado BOOL. Busca de 4 níveis limpa.
    pub const HAS_MODEL_LOADED: u32 = 0x0446_95E0;
    pub const H_HAS_MODEL_LOADED: u64 = 0x622A_2E49_ED7C_4747;
    pub const IS_MODEL_A_PED: u32 = 0x0446_04E0;
    pub const H_IS_MODEL_A_PED: u64 = 0x292E_8225_3C0F_6216;
    pub const IS_MODEL_VALID: u32 = 0x0445_F9B0;
    pub const H_IS_MODEL_VALID: u64 = 0xF848_F103_C6D3_7271;
    /// Hash de nomes de modelo: MurmurHash3 x64 (constantes no código de 0x04F66DE0). Não chamado;
    /// o cliente calcula igual (`modelo::model_hash`). GET_HASH_KEY (0x03E85A60) NÃO serve: devolve 32 bits.
    pub const MODEL_HASH_FN: u32 = 0x04F6_6DE0;
}

/// Lista de TODOS os modelos registrados (CModelInfo), para achar peds genéricos sem nome (freemode).
/// [file] 2026-12-16, capstone no exe (SHA-256 e95020b2...8993):
/// - `CModelInfo::GetByIndex` 0x04E929D0: `and ecx,0x3fffff`; bitmap = [rip] -> 0x076D5CC0 (bit `i&7` do byte `i>>3`);
///   base = [rip] -> 0x076D5C98; `imul ecx,[rip]` -> 0x076D5CA0 (u32 passo); `mov rax,[base+i*passo]` = info.
/// - `GetMaxModelSlots` 0x026777A0: `mov eax,[rip]` -> 0x076D5CA8 (u32).
/// - IS_MODEL_A_PED impl 0x020F31C0: `(byte [info+0x99] & 7) == 6` = ped.
/// - Predicado "é protagonista" 0x00051B90: `mov rax,[info+0x60]`, compara com 0x6B13B6B43F959856 / 0xFBF1DAE41545B75D
///   (então +0x60 = hash u64 do modelo).
/// [runtime] nada lido no jogo ainda.
pub mod modelinfo {
    pub const SLOT_BASE: u32 = 0x076D_5C98;
    pub const SLOT_PASSO: u32 = 0x076D_5CA0;
    pub const SLOT_MAX: u32 = 0x076D_5CA8;
    pub const SLOT_BITMAP: u32 = 0x076D_5CC0;
    pub const INFO_TIPO: u64 = 0x99;
    pub const TIPO_PED: u8 = 6;
    pub const INFO_HASH: u64 = 0x60;
}

/// Puppets that look like the remote player: name tag projection, calm AI, outfit copy.
/// Every handler below: [file] 2026-12-15 objdump/capstone of the user's exe (SHA-256 e95020b2...),
/// the negative-arg-count path writes the catalogue hash (checked), and a 4-level direct-call
/// search from the handler does NOT reach 0x00A54D90 / 0x04F61E80 / 0x04F61F00 (the "calling
/// script" lookups that crashed SET_ENTITY_AS_MISSION_ENTITY) unless said otherwise.
/// [runtime] none of these was called by us yet, except SET_BLOCKING_OF_NON_TEMPORARY_EVENTS
/// (`native::`, used live on borrowed ambient peds since v13).
pub mod look {
    /// GET_SCREEN_COORD_FROM_WORLD_COORD 0x3374F13934AF2850. Cells: 0 = x | y<<32, 1 = z
    /// (16 bytes copied as one vector), 2 = f32* screen x, 3 = f32* screen y; result cell 0 = BOOL
    /// (low byte). [file] 0x03C2DD40 -> 0x029E3070: projects, writes x/y, returns 1 only when
    /// 0 <= x <= 1 and 0 <= y <= 1 (constant 1.0 at RVA 0x05FC6ED8); otherwise both outputs = -1.0.
    pub const GET_SCREEN_COORD_FROM_WORLD_COORD: u32 = 0x03C0_C570;
    /// SET_PED_KEEP_TASK 0xF043FD1068E2C789: (Entity 2 cells, BOOL cell 2). [file] reads [+0x10] != 0.
    pub const SET_PED_KEEP_TASK: u32 = 0x04BD_95E0;
    /// _REQUEST_OUTFIT_COLLECTION 0xF3C87E2F9F2FF6B1: no argument; result cell 0 = u32 handle
    /// (slot in the low 16 bits, generation in the high 16). [file] 0x03E8F4C7 -> 0x03E99A40.
    pub const REQUEST_OUTFIT_COLLECTION: u32 = 0x03E8_F4A0;
    /// _RELEASE_OUTFIT_COLLECTION 0x8D7FC24751107432: (u32 handle cell 0).
    pub const RELEASE_OUTFIT_COLLECTION: u32 = 0x03E8_EE50;
    /// _COPY_PED_OUTFIT_TO_COLLECTION 0xB50C7619AE6B8700: (Entity 2 cells, u32 handle cell 2) -> BOOL.
    pub const COPY_PED_OUTFIT_TO_COLLECTION: u32 = 0x03E8_3710;
    /// _INSERT_OUTFIT_COLLECTION_ITEM 0x702229C7017811F7: (u32 handle cell 0, u64 item cell 1) -> BOOL.
    pub const INSERT_OUTFIT_COLLECTION_ITEM: u32 = 0x03E8_2810;
    /// _FETCH_OUTFIT_COLLECTION_KITS_ASYNC 0x7CB2C44217AD78A0: (u32 handle, u64 cancel token,
    /// u32 type token) -> task pointer. [file] reads cells 0 (32 bit), 1 (64 bit), 2 (32 bit).
    pub const FETCH_OUTFIT_COLLECTION_KITS_ASYNC: u32 = 0x03E8_40E0;
    /// _ADD_INVENTORY_ITEM_TO_PED 0xCB938A84ADA7AA53: (Entity 2 cells, u32 handle cell 2,
    /// u64 cancel token cell 3, u32 type token cell 4) -> task pointer. [file] reads exactly those.
    pub const ADD_INVENTORY_ITEM_TO_PED: u32 = 0x03E8_29C0;

    /// Outfit collection pool. [file] 0x02772490 (handle -> collection, used by
    /// _GET_ELEMENTS_OF_OUTFIT through 0x01143140): `movzx eax, cx; cmp eax, [0x1478A34D4]; jae null;
    /// entry = 0x1478A34D0 + 8 + slot*0x80; null unless u16 [entry+0x78] == handle >> 16`;
    /// 0x01143140 returns entry + 0x48. In that object 0x03EB2870.. reads u32 count at +4 and the
    /// u64 item array pointer at +8 (each item = kit hash low 32 | state hash high 32).
    /// Reading it ourselves avoids _GET_ELEMENTS_OF_OUTFIT, whose script-array result needs the
    /// current script id (0x04F61F00 in its call tree) and a 24-byte out buffer.
    pub const COLL_POOL: u32 = 0x078A_34D0;
    pub const COLL_POOL_COUNT: u64 = 4;
    pub const COLL_FIRST_ENTRY: u64 = 8;
    pub const COLL_ENTRY_SIZE: u64 = 0x80;
    pub const COLL_ENTRY_GEN: u64 = 0x78;
    pub const COLL_ENTRY_OBJECT: u64 = 0x48;
    pub const COLL_OBJ_COUNT: u64 = 4;
    pub const COLL_OBJ_ITEMS: u64 = 8;

    /// NOT measured by us — VISE docs/re-deep/outfits-and-peds-tasks-1.0.2.1.md (their in-game
    /// notes): type hash of the outfit task (for the type token of FETCH/ADD above), task status
    /// u8 at +0x12 with 5 = done, and the order REQUEST -> INSERT items -> FETCH -> ADD -> RELEASE.
    /// Used only behind `aparencia_vestir = 1` (default off).
    pub const OUTFIT_TASK_TYPE_HASH: u64 = 0xAF22_FD63_D109_E336;
    pub const TASK_STATUS: u64 = 0x12;
    pub const TASK_DONE: u8 = 5;
}

/// Natives for entering the map directly (module `entrada`). RVA and hash from the VISE native
/// catalogue (profiles/natives.1.0.2.1.json); argument and result cell counts from
/// ragetools/vi-natives. [file] covered by the catalogue-wide check above (handler embeds the hash).
/// [runtime] NONE of these has been called by us. Notes marked [vi-natives] are that project's
/// observations, not ours.
pub mod entry {
    /// () -> BOOL. 0 args, 1 result cell.
    pub const GET_IS_LOADING_SCREEN_ACTIVE: u32 = 0x03CC_E040; // 0x6F9A64F38E2B40A7
    /// () -> BOOL. 0 args, 1 result cell.
    pub const GET_IS_INITIAL_LOADING_SCREEN_ACTIVE: u32 = 0x03CC_DFF0; // 0x24BA3073F323F757
    /// () -> BOOL. Named _IS_CUTSCENE_PLAYING in the ANIMSCENE namespace (rage.tools "iter1-medium").
    pub const IS_CUTSCENE_PLAYING: u32 = 0x04BF_56C0; // 0x5729033625EDA6F2
    /// () -> BOOL. [vi-natives] idle state observed: true with the world visible.
    pub const IS_SCREEN_FADED_IN: u32 = 0x03CD_48C0; // 0x0430B50DC8065BD9
    /// () -> BOOL. [vi-natives] idle state observed: false.
    pub const IS_SCREEN_FADED_OUT: u32 = 0x03CD_4910; // 0x20D007B80AB8D37F
    /// () -> BOOL. [vi-natives] idle state observed: false.
    pub const IS_PLAYER_SWITCH_IN_PROGRESS: u32 = 0x0445_FE00; // 0xAD6886E212DF34E0
    /// () -> BOOL.
    pub const IS_LOAD_SCENE_LOADED: u32 = 0x0445_FA60; // 0xA3F8F868F6F608E4
    /// () -> BOOL. Name is a rage.tools "estimate low"; meaning not trusted.
    pub const IS_FIRST_GAME_SESSION: u32 = 0x03C0_EB60; // 0x16EB5DC7B31C08F6
    /// () -> nothing. 0 args. Effect in this game not observed by anyone we know of.
    pub const SHUTDOWN_LOADING_SCREEN: u32 = 0x0446_2B40; // 0x7779252003E86281
    /// () -> nothing. [vi-natives] no-op when no switch runs (observed); effect on a running switch not seen.
    pub const STOP_PLAYER_SWITCH: u32 = 0x0446_4E70; // 0xF96536DD12A0B022
}

/// Script threads (module `cru`, key `cru_matar_modo`).
/// [file 2026-12-15, SHA-256 e95020b2...8993, objdump] NOT yet read in the running game.
pub mod scripts {
    /// Global pointer to the array of script thread pointers (u64 each).
    /// [file] SCRIPT_THREAD_ITERATOR_GET_NEXT_THREAD_ID (handler 0x04461F50) -> 0x05A286E0 ->
    /// 0x01CD35B0: `mov rdx,[0x149df7858]; mov rcx,[rdx+idx*8]`.
    pub const THREAD_ARRAY: u32 = 0x09DF_7858;
    /// u16 number of entries in that array ([file] 0x01CD35B6 `movzx edx, word [0x149df7860]`).
    pub const THREAD_COUNT: u32 = 0x09DF_7860;
    /// u32 thread id ([file] the iterator returns it; TERMINATE_THREAD and the id->thread map at
    /// 0x04F61F30 key on it). The iterator skips id 0.
    pub const T_ID: u64 = 0x348;
    /// u8 state ([file] the iterator skips 4, 5, 6; GET_NAME_OF_SCRIPT_WITH_THIS_ID also refuses 7).
    pub const T_STATE: u64 = 0x344;
    /// u32 script name hash ([file] GET_NAME_OF_SCRIPT_WITH_THIS_ID 0x0445E410 -> 0x05E52510
    /// returns `[thread + 0x2b8]`).
    pub const T_NAME: u64 = 0x2B8;
    /// The interpreter argument (= TLS+0x1478 per HANDOFF) holds at +8 the object whose +0x348 the
    /// game reads as "current thread id" ([file] 0x04F61F00). [game 2026-12-15] that value was
    /// 8/15/18/24, not in the iterator's list; the argument's own +0x348 read 0.
    pub const ARG_THREAD: u64 = 0x8;
    /// u32 "exit requested" ([file] _REQUEST_THREAD_EXIT 0x04461290 -> core 0x044815E0 writes 3
    /// here and 0 to the byte at +0x39D; it only does so when the value is 0 or already 3).
    pub const T_EXIT: u64 = 0x3A8;
    /// u32 third part of the thread's program GUID ([file] 0x03E921F0 -> 0x019075A0 reads 16 bytes
    /// at +0x410 and the u32 at +0x420). VISE (not measured by us): launcher and mission share the
    /// GUID and this part is the mission id; 0 on ordinary scripts is our guess, logged to check.
    pub const T_GUID_ID: u64 = 0x420;

    /// Every script start goes through ONE function pointer in .data ([file] 2026-12-15):
    /// START_NEW_SCRIPT_WITH_NAME_HASH core 0x03DDF4F0 (`call [rip]` at 0x03DDF5CD),
    /// _START_NEW_SCRIPT_WITH_DELEGATE core 0x02098C60 (0x02098D56, 0x02098E1D) and an engine
    /// path 0x0362F000 -> thunk 0x03DEC100 (`jmp [slot]`). Signature read from the callers:
    /// ecx = script name hash (for the delegate path: the CALLER's own hash, [thread+0x2B8]),
    /// rdx = 0x28-byte descriptor (+0 u32 kind 0 name-hash / 1 delegate, +8 entry, +0x10 args,
    /// +0x18 arg count), eax = new thread id, 0 = not started. Not covered: 0x02F5A23A calls the
    /// real function directly (an engine object with the hash at +0x1C).
    pub const START_SLOT: u32 = 0x06C3_2278;
    /// The real start function, stored in the slot at start-up ([file] 0x029DEF1C/0x029DEF3F).
    /// It returns 0 itself when the hash is not in the script store or not loaded.
    pub const START_REAL: u32 = 0x029D_E990;
    /// The slot's value in the file before start-up: `xor eax, eax; ret` at 0x00004810.
    pub const START_STUB: u32 = 0x0000_4810;
    /// `FF 15 disp32` at this RVA must point at `START_SLOT` (checked live before swapping).
    pub const START_CALL_SITE: u32 = 0x03DD_F5CD;

    /// The byte SET_MISSION_FLAG writes ([file] handler 0x03E90DF0 -> 0x03E95DE0
    /// `mov [rip], cl` -> RVA 0x09E40E38); 30 other places in the code read it.
    pub const MISSION_FLAG: u32 = 0x09E4_0E38;
}

/// Time scale (slow motion), key `cru_tempo`. [file] objdump of the user's executable, 2026-12-15:
/// SET_TIME_SCALE (handler 0x03E91720) -> 0x03E957B0: unless the lock byte 0x098F8278 is set,
/// stores its float in slot 1 (`SLOTS + 4`), then the minimum of the 7 slots (maximum when the
/// u32 at 0x0AB778B0 is non-zero) into `FINAL`. Every other writer of a slot recomputes `FINAL` the
/// same way. Writers found: slot 0 0x00F52140 (`[obj+0x5c]`), slot 2 0x022592D5 / 0x01F68F83
/// (0.1, next to the "HUD_Map_Expand" strings), slot 3 0x00C4A8DC / 0x01D5D689; slots 4..6 only
/// by the resets (0x02226246, 0x05A55240, which also write 1.0 to `FINAL`). `.data` starts as
/// seven 1.0. NOT measured: which slot the weapon wheel (TAB = LB in VODKA's bindings) uses.
pub mod tempo {
    pub const SLOTS: u32 = 0x06DD_88F0;
    pub const FINAL: u32 = 0x06DF_5B80;
    /// `vmovss [rip+disp], xmm0` into slot 1 inside 0x03E957B0.
    pub const SITE_SLOT_SCRIPT: u32 = 0x03E9_57C2;
    /// `vmovss [rip+disp], xmm0` into `FINAL` inside 0x03E957B0.
    pub const SITE_FINAL: u32 = 0x03E9_5835;
}

/// How the game starts a session (module `entrada`, key `entrada_sessao`).
/// [file] every item below was read from the disassembly of the user's executable on 2026-12-14
/// (capstone, file SHA-256 e95020b2...8993). NOTHING here has been read or called in the running
/// game. Details and addresses of the evidence: `multiplayer/docs/entrada-direta.md`.
pub mod session {
    use crate::mem::Mem;

    /// Global holding the pointer to the game-mode manager (0x1E8 bytes, allocated at RVA
    /// 0x01DB28AC). [file] `_GET_CURRENT_GAME_MODE_HASH` (impl 0x03C313E0) returns `[mgr + 0x40]`.
    pub const GAME_MODE_MANAGER: u32 = 0x0AAE_3B70;
    /// Mode table: u32 group count at +0x30 (power of two), group array pointer at +0x38.
    /// A group is 0x290 bytes: 16 control bytes (bit 7 set = empty slot, else hash & 0x7F), then
    /// 16 slots of 0x28 bytes; slot i has the mode hash at 0x10 + i * 0x28. [file] lookup at 0x02AFCA30.
    pub const GMM_TABLE_GROUPS: u64 = 0x30;
    pub const GMM_TABLE_PTR: u64 = 0x38;
    pub const GMM_GROUP_SIZE: u64 = 0x290;
    pub const GMM_SLOT_SIZE: u64 = 0x28;
    pub const GMM_SLOT_KEY: u64 = 0x10;
    /// Current / previous mode hash. [file] 0x02AFCAE0 copies +0x40 to +0x44, then stores the new one.
    pub const GMM_CURRENT: u64 = 0x40;
    pub const GMM_PREVIOUS: u64 = 0x44;
    /// Mode chosen at start-up by 0x01B6B6B0 (in this build always the one parsed from the boot URI).
    pub const GMM_BOOT: u64 = 0x48;
    /// Four u32 of the request state machine written by 0x02AFC890. Meaning of the values NOT known.
    pub const GMM_STATE: u64 = 0x70;
    /// Byte set to 1 at start-up when the save-slot count is above 0. [file] 0x01B6B700..0x01B6B70B.
    pub const GMM_HAD_SAVE_AT_BOOT: u64 = 0x1B1;

    /// Global holding the pointer to the deeplink manager. [file] getter at 0x0154C9A0.
    /// +0x00 active request (`_IS_PENDING_DEEPLINK`), +0x08 queued request (`_HAS_QUEUED_DEEPLINK`),
    /// +0x10 byte read by `_IS_AWAITING_DEEPLINK` / written by `_SET_AWAITING_DEEPLINK`; while it
    /// is 1 a new request is refused (0x02931870).
    pub const DEEPLINK_MANAGER: u32 = 0x07BB_4F18;
    pub const DL_ACTIVE: u64 = 0x00;
    pub const DL_QUEUED: u64 = 0x08;
    pub const DL_AWAITING: u64 = 0x10;
    /// Request (0x28 bytes): u32 context at +0, u32 content hash at +4. [file] `_GET_DEEPLINK_CONTEXT` (0x03CE2CF0).
    pub const DL_REQ_CONTEXT: u64 = 0x00;
    pub const DL_REQ_CONTENT: u64 = 0x04;

    /// u32: number of save slots (files `SARC%04d`). [file] 0x02894BB0 hands its address to the
    /// storage enumeration (the code accepts up to 32 there); 0x02895818 then stores the popcount
    /// of the 16 valid slots; the start-up code at 0x01B6B700 only tests "above 0".
    pub const SAVE_SLOT_COUNT: u32 = 0x09DF_77D0;

    /// `void _START_NEW_STORY_MODE()` 0x0AA7656EB23C0C68: 0 argument cells, 0 result cells.
    /// [file] the handler reads no argument and writes no result; its body (0x03CDC210) builds the
    /// arguments {mode = "Story000", newgame = ""} and posts a deeplink for content `story000`
    /// through 0x02931C20. It does not read the script thread from TLS (call tree checked 5 deep).
    pub const START_NEW_STORY_MODE: u32 = 0x03CD_9150;
    /// `void _CONTINUE_STORY_MODE()` 0x5A927AB28C7653A7: same, without `newgame`. Not used by the client.
    pub const CONTINUE_STORY_MODE: u32 = 0x03CC_F820;

    /// joaat (lower case) of names found in the executable.
    pub const HASH_STORY000: u32 = 0x5B5E_EFFE;
    pub const HASH_BASIC: u32 = 0xFF2E_93E0;
    pub const HASH_TOOLS: u32 = 0x609A_E393;
    pub const HASH_DEFAULT_GAME_MODE: u32 = 0x31B2_2B23;
    pub const HASH_CURRENT: u32 = 0xA297_6DEC;

    /// At most this many groups are walked (16 modes each).
    const MAX_GROUPS: u32 = 64;

    #[derive(Clone, Debug, PartialEq, Eq, Default)]
    pub struct State {
        pub current: u32,
        pub previous: u32,
        pub boot: u32,
        pub state: [u32; 4],
        pub had_save_at_boot: bool,
        pub save_slots: u32,
        /// (context, content hash) of the active and of the queued deeplink.
        pub active: Option<(u32, u32)>,
        pub queued: Option<(u32, u32)>,
        pub awaiting: bool,
        /// Hashes of the modes the game has in its table, sorted.
        pub modes: Vec<u32>,
    }

    fn request(mem: &dyn Mem, mgr: u64, off: u64) -> Option<Option<(u32, u32)>> {
        let p = mem.u64(mgr + off)?;
        if p == 0 {
            return Some(None);
        }
        if !super::ptr_ok(p) {
            return None;
        }
        Some(Some((mem.u32(p + DL_REQ_CONTEXT)?, mem.u32(p + DL_REQ_CONTENT)?)))
    }

    /// Mode hashes in the manager's table. `None` when the table does not look like one.
    pub fn mode_hashes(mem: &dyn Mem, gmm: u64) -> Option<Vec<u32>> {
        let groups = mem.u32(gmm + GMM_TABLE_GROUPS)?;
        if groups == 0 {
            return Some(Vec::new());
        }
        let table = mem.u64(gmm + GMM_TABLE_PTR)?;
        if !groups.is_power_of_two() || groups > MAX_GROUPS || !super::ptr_ok(table) {
            return None;
        }
        let mut out = Vec::new();
        for g in 0..groups as u64 {
            let group = mem.bytes(table + g * GMM_GROUP_SIZE, GMM_GROUP_SIZE as usize)?;
            for i in 0..16usize {
                if group[i] & 0x80 != 0 {
                    continue;
                }
                let o = GMM_SLOT_KEY as usize + i * GMM_SLOT_SIZE as usize;
                let key = u32::from_le_bytes([group[o], group[o + 1], group[o + 2], group[o + 3]]);
                // The control byte is the low 7 bits of the hash; anything else is not this table.
                if (key & 0x7F) as u8 != group[i] {
                    return None;
                }
                out.push(key);
            }
        }
        out.sort_unstable();
        Some(out)
    }

    /// `None` until both managers exist and every read succeeds.
    pub fn read_state(mem: &dyn Mem, base: u64) -> Option<State> {
        let gmm = mem.u64(base + GAME_MODE_MANAGER as u64)?;
        let dl = mem.u64(base + DEEPLINK_MANAGER as u64)?;
        if !super::ptr_ok(gmm) || !super::ptr_ok(dl) {
            return None;
        }
        let save_slots = mem.u32(base + SAVE_SLOT_COUNT as u64)?;
        if save_slots > 64 {
            return None;
        }
        let mut state = [0u32; 4];
        for (i, s) in state.iter_mut().enumerate() {
            *s = mem.u32(gmm + GMM_STATE + 4 * i as u64)?;
        }
        Some(State {
            current: mem.u32(gmm + GMM_CURRENT)?,
            previous: mem.u32(gmm + GMM_PREVIOUS)?,
            boot: mem.u32(gmm + GMM_BOOT)?,
            state,
            had_save_at_boot: mem.u8(gmm + GMM_HAD_SAVE_AT_BOOT)? != 0,
            save_slots,
            active: request(mem, dl, DL_ACTIVE)?,
            queued: request(mem, dl, DL_QUEUED)?,
            awaiting: mem.u8(dl + DL_AWAITING)? != 0,
            modes: mode_hashes(mem, gmm)?,
        })
    }

    /// Name of a hash when the executable has it in clear text.
    pub fn hash_name(h: u32) -> &'static str {
        match h {
            HASH_STORY000 => "story000",
            HASH_BASIC => "basic",
            HASH_TOOLS => "tools",
            HASH_DEFAULT_GAME_MODE => "defaultgamemode",
            HASH_CURRENT => "current",
            0 => "none",
            _ => "?",
        }
    }
}

/// Values needed to create a ped. Source: VISE `core/src/core_dll.cpp` and `profiles/1.0.2.1.json`
/// (same executable hash). What was checked on the user's executable is marked [file]; the rest
/// is taken from the VISE source and has not been measured by us. Nothing here has run in the game yet.
/// Objetos (props) criados pelo cliente (`objeto.rs`).
/// [ViceHook docs/SPAWNING.md, MIT; VISE core/src/object_spawn.cpp, MIT] VI_CREATE_OBJECT_ASYNC 0x04C129C0, 11 células:
/// modelo (u64 MM3-64), pos xy, pos z, 0 (não-rede), 1 (script host), 0 (célula 5 não lida), dinâmico, 0, 0, 0, token
/// do tipo de tarefa "objeto" do programa atual. Tarefa pronta: status 5, entidade em +0x28 (igual carro/boneco).
/// [runtime] NÃO medido por nós (só por eles, 2026-12-01). Hashes conferidos na imagem viva antes de ligar.
pub mod objeto {
    pub use crate::blip::Nat;
    pub const OBJECT_TASK_TYPE_HASH: u64 = 0x5A67_CA80_1EB4_3EC7;
    pub const CREATE_OBJECT_ASYNC: Nat = Nat { nome: "VI_CREATE_OBJECT_ASYNC", hash: 0xB5D9_3148_0F97_5EE7, rva: 0x04C1_29C0 };
    pub const IS_MODEL_VALID: Nat = Nat { nome: "IS_MODEL_VALID", hash: 0xF848_F103_C6D3_7271, rva: 0x0445_F9B0 };
    pub const GET_WEAPON_OBJECT_FROM_PED: Nat = Nat { nome: "GET_WEAPON_OBJECT_FROM_PED", hash: 0x4BFA_2EE3_3959_8764, rva: 0x04A8_7B70 };
    pub const SET_ENTITY_HEADING: Nat = Nat { nome: "SET_ENTITY_HEADING", hash: 0xBA3B_9AE4_30D4_63F9, rva: 0x03C1_3B80 };
    pub const GET_ENTITY_MODEL: Nat = Nat { nome: "GET_ENTITY_MODEL", hash: 0x6DEF_2C9A_2589_560C, rva: 0x03C0_A460 };
    pub const FREEZE_ENTITY_POSITION: Nat = Nat { nome: "FREEZE_ENTITY_POSITION", hash: 0x294E_68AB_8261_0485, rva: 0x03C0_8A00 };
    pub const SET_ENTITY_VISIBLE: Nat = Nat { nome: "SET_ENTITY_VISIBLE", hash: 0x37B2_7ED0_E86B_4B03, rva: 0x03C1_4F80 };
    pub const DOES_ENTITY_EXIST: Nat = Nat { nome: "DOES_ENTITY_EXIST", hash: 0xD1F0_E988_2BD4_2914, rva: 0x03C0_7510 };
    pub const PLAYER_PED_ID: Nat = Nat { nome: "PLAYER_PED_ID", hash: 0x6471_F11F_F69D_8A77, rva: 0x0450_4480 };
    pub const GET_CURRENT_PED_WEAPON: Nat = Nat { nome: "GET_CURRENT_PED_WEAPON", hash: 0x465F_E2AB_C578_1BB4, rva: 0x04A8_2950 };
    pub const TODAS: [Nat; 11] = [
        CREATE_OBJECT_ASYNC,
        IS_MODEL_VALID,
        GET_WEAPON_OBJECT_FROM_PED,
        SET_ENTITY_HEADING,
        GET_ENTITY_MODEL,
        FREEZE_ENTITY_POSITION,
        SET_ENTITY_VISIBLE,
        DOES_ENTITY_EXIST,
        PLAYER_PED_ID,
        GET_CURRENT_PED_WEAPON,
        crate::dev::SET_COORDS_DEFERRED,
    ];
}

pub mod spawn {
    /// Game helper `pin(holder: *mut [u32; 4], task)`. [file] the VISE scan pattern matches exactly
    /// once, at this RVA; the function reads the script thread from TLS slot 0 at +0x1478 and the
    /// collector at +0x1470.
    pub const PIN_TASK: u32 = 0x0381_A110;
    pub const PIN_TASK_PROLOGUE: [u8; 16] =
        [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x38, 0x48, 0x89, 0xD7];
    /// Offsets in the game's own TLS block: collector and current script thread.
    /// [file] PIN_TASK reads both; the only caller of the interpreter (RVA 0x3DE2048) stores the
    /// thread at +0x1478 before the call and restores the old value after.
    pub const TLS_COLLECTOR: u64 = 0x1470;
    pub const TLS_SCRIPT_THREAD: u64 = 0x1478;
    /// A `mov rax, gs:[0x58]` inside the script interpreter. [file] bytes 65 48 8B 04 25 58 00 00 00.
    /// VODKA rewrites these loads (the game's TLS block is not slot 0 there); the slot is read
    /// from the rewritten instruction. [runtime] 2026-12-14: reading slot 0 directly found no
    /// thread pointer on 37896 script ticks.
    pub const TLS_LOAD_SITE: u32 = 0x03DE_25C7;
    /// Script thread (the interpreter's first argument): running flag, current frame pointer;
    /// frame: program pointer. [file] the interpreter entry reads exactly these.
    /// [runtime] 2026-12-14: frames are 0x38 bytes, frame +0 = code position, +8 = program.
    pub const THREAD_RUNNING: u64 = 0x10;
    pub const THREAD_CUR_FRAME: u64 = 0x48;
    pub const FRAME_PROGRAM: u64 = 0x08;
    /// Program: u32 count of type ranges and pointer to the range table. [VISE source]
    /// [runtime] 2026-12-14, one program read through the console: count 1, one range
    /// {module = the program itself, tokens 0..1451}, records at module+0x30 with sorted 64-bit
    /// hashes at +0x10 of each 136-byte record. That program did not contain PED_TASK_TYPE_HASH.
    pub const PROGRAM_RANGE_COUNT: u64 = 0x144;
    pub const PROGRAM_RANGE_TABLE: u64 = 0x148;
    /// Range entry: module pointer, reserved u64, u32 first token, u32 end token. [VISE source]
    pub const RANGE_ENTRY_SIZE: u64 = 24;
    /// Module: pointer to its type records; record size and hash offset. [VISE source]
    pub const MODULE_RECORDS: u64 = 0x30;
    pub const RECORD_STRIDE: u64 = 136;
    pub const RECORD_HASH: u64 = 0x10;
    /// Type hash of the ped creation task. [VISE source]
    pub const PED_TASK_TYPE_HASH: u64 = 0x50C4_00F3_3D4A_0D55;
    /// Type hash of the vehicle creation task. [VISE docs/re-deep/entity-lifecycle-1.0.2.1.md 2.4]
    /// Not in the exe (it lives in the script programs). [file] the vehicle create handler passes
    /// its cell 13 to the same token resolver as the ped one (0x0192D3C0, `mov ebx, r8d`).
    pub const VEHICLE_TASK_TYPE_HASH: u64 = 0xB160_382E_3F59_FF92;
}

/// Vehicles (`carro.rs`). Every handler: [file] 2026-12-15 objdump of the user's exe
/// (SHA-256 e95020b2...8993); RVA and hash from the VISE catalogue, the hash is the `movabs rcx`
/// in each handler's negative-argc path (also checked live by `cru::conferir_hash` before use).
/// "cells" = what the handler reads from the argument array; Entity = 2 cells, Vector3 = 2 cells.
/// A 4-level direct-call search from each handler was run against 0x00A54D90 / 0x04F61E80 /
/// 0x04F61F00 (the "calling script" lookups of the SET_ENTITY_AS_MISSION_ENTITY crash); hits noted.
/// [runtime] none of these has been called by us yet.
pub mod carro {
    /// (rva, catalogue hash).
    pub type Nat = (u32, u64);
    /// (u64 model). No result. No hit.
    pub const REQUEST_MODEL: Nat = (0x0446_1060, 0x9DB9_03CF_05D7_01C5);
    /// (u64 model) -> BOOL (movzx al). No hit.
    pub const HAS_MODEL_LOADED: Nat = (0x0446_95E0, 0x622A_2E49_ED7C_4747);
    /// (u64 model) -> BOOL. No hit.
    pub const IS_MODEL_A_VEHICLE: Nat = (0x0446_0540, 0xD218_24F5_CAB0_9D98);
    /// 14 cells: cells 0..11 = a 0x60-byte setup block copied as 3 ymm loads, cell 12 = a qword passed
    /// by pointer to the token resolver (VISE: 0 in every working call), cell 13 = u32 type token.
    /// Returns a task object pointer. Inside (0x04AB82C0) the block's +0x20 is read as the 16-byte
    /// position, +0x38/+0x39/+0x48 as bytes. Values of the block: VISE 2.3 (see `carro::bloco`).
    /// Hit: 0x04AB82C0 -> 0x04F61E80 (script id; null-safe, returns 0). The ped create native that
    /// works in game reaches the same function.
    pub const CREATE_VEHICLE_FROM_SETUP_ASYNC: Nat = (0x04A8_0260, 0xE964_9529_58DE_F7B3);
    /// (Ped 2, Vehicle 2, int seat @+0x20). No result. No hit.
    pub const SET_PED_INTO_VEHICLE: Nat = (0x04BF_8EA0, 0x61E3_F9C2_08A4_F29D);
    /// (Vehicle 2) -> int (cdqe). No hit. Used for the seat number instead of guessing -1 / 0.
    pub const GET_DRIVER_SEAT_INDEX: Nat = (0x04BF_3F30, 0x6CAB_0930_19D8_AB2F);
    /// (Vehicle 2, int @+0x10). No hit. What the int values mean is NOT measured (GTA V: 1 open, 2 locked).
    pub const SET_VEHICLE_DOORS_LOCKED: Nat = (0x04A9_2FE0, 0xF8A2_AA26_6908_7595);
    /// (Vehicle 2) -> int (cdqe). No hit.
    pub const GET_VEHICLE_DOOR_LOCK_STATUS: Nat = (0x04A8_6480, 0xB0DB_962C_3798_02EB);
    /// (Ped 2, BOOL @+0x10) -> Entity (16 bytes). [file] with BOOL 0 only the vehicle component of the
    /// ped is looked at (0x009AD460: `xor bpl,1` skips the fallback search); we pass 0.
    pub const GET_VEHICLE_PED_IS_USING: Nat = (0x04BF_5050, 0xE5D1_5782_9F6B_52FE);
    /// (Ped 2) -> int (cdqe). No hit.
    pub const GET_SEAT_PED_IS_USING: Nat = (0x04BF_4CF0, 0xDDD5_FF1A_B189_34A8);
    /// (Vehicle 2, int seat @+0x10) -> Entity. No hit.
    pub const GET_PED_IN_VEHICLE_SEAT: Nat = (0x04A8_5110, 0x8F49_AC99_44BF_22DD);
    /// (Entity* ref): cell 0 is a POINTER to the 16-byte reference (`mov rcx,[rax]`); the callee
    /// 0x04AB70F0 zeroes the 16 bytes afterwards in every case. Hit: 0x01D291E0 -> 0x00A54D90, but
    /// [file] that path only compares the owner's handler with 0x00A54D90's result (which is null-safe,
    /// returns 0) and skips the delete when they differ: no null dereference. VISE: crashes on
    /// ambient vehicles, fine on created ones; the client only deletes vehicles it created.
    pub const DELETE_VEHICLE: Nat = (0x04A8_0530, 0x73B5_8F07_1DF5_6F62);
    /// (Ped 2). No result. No hit.
    pub const WARP_PED_OUT_OF_VEHICLE: Nat = (0x04BF_AA50, 0x44C8_8ED0_1F49_E127);
    /// (Vector3 2, f32 radius @+0x10, u64 model @+0x18 (r9, full qword), int flags @+0x20) -> Entity.
    /// No hit. Flag values NOT measured: we pass 0 and check the model of what comes back.
    pub const GET_CLOSEST_VEHICLE: Nat = (0x04A8_24C0, 0xC9BA_E7E4_AD0B_A2FC);
    /// (Entity 2) -> BOOL. No hit.
    pub const IS_ENTITY_A_VEHICLE: Nat = (0x03C0_D8E0, 0xA033_13B3_3C26_950B);
    /// (Entity 2, BOOL, BOOL, BOOL). No hit. Not called (kept for the recipe).
    pub const SET_VEHICLE_ENGINE_ON: Nat = (0x04A9_3160, 0x3465_D187_49B3_05EB);
    pub const DOES_ENTITY_EXIST: Nat = (0x03C0_7510, 0xD1F0_E988_2BD4_2914);
    pub const GET_ENTITY_MODEL: Nat = (0x03C0_A460, 0x6DEF_2C9A_2589_560C);
    pub const GET_ENTITY_COORDS: Nat = (0x03C0_9D00, 0x6C66_0BB2_5792_A0F9);
    pub const GET_ENTITY_HEADING: Nat = (0x03C0_9ED0, 0x91D0_AAF8_3DCF_226A);
    pub const PLAYER_PED_ID: Nat = (0x0450_4480, 0x6471_F11F_F69D_8A77);
    /// Hit: -> 0x04F61E80 (null-safe). Used on created peds before (puppets) without a crash.
    pub const SET_ENTITY_VISIBLE: Nat = (0x03C1_4F80, 0x37B2_7ED0_E86B_4B03);
    pub const SET_ENTITY_ALPHA: Nat = (0x03C1_2E30, 0xE261_8458_F208_96D4);
    pub const SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED: Nat = (0x03CD_7190, 0x15BC_F836_1608_42C5);

    // Jogador remoto dentro de carro e estado do corpo (2026-12-15, objdump do exe e95020b2...8993;
    // busca de chamadas diretas de 4 níveis: nenhuma chega em 0x00A54D90 / 0x04F61E80 / 0x04F61F00).
    /// (Entity 2, u32 ordem @+0x10) -> Vector3 (16 bytes: x|y<<32, z). [file] a impl 0x141B4F1D0 tem
    /// caminho próprio para ordem 2 e tabela para 0..5; usa as constantes ±pi e ±pi/2 e não multiplica
    /// por 180/pi: devolve RADIANOS. Usamos ordem 2.
    pub const GET_ENTITY_ROTATION: Nat = (0x03C0_A7B0, 0x3CD3_4B70_1F63_5079);
    /// (Entity 2, i32 @+0x10) -> Vector3. [file] 0x140A9D5A0: `cmp edi,-1` = velocidade do corpo
    /// inteiro; outro valor = de uma parte. Usamos -1. Unidade não medida (esperado m/s).
    pub const GET_ENTITY_VELOCITY: Nat = (0x03C0_AAB0, 0x2730_6B56_B7FA_2D4E);
    /// (Entity 2, Vector3 @+0x10 (2 células), u32 ordem @+0x20, BOOL @+0x28). [file] o vetor vai
    /// direto para o conversor ângulos->matriz 0x141B3AEA0 com a ordem, sem conversão de graus: radianos,
    /// como o GET. Significado do BOOL não medido (passamos 1, como no GTA V "deadCheck").
    pub const SET_ENTITY_ROTATION: Nat = (0x03C1_4D00, 0x0121_BBE1_6337_CEB2);
    /// (Entity 2, Vector3 @+0x10 (2 células)). Sem resultado.
    pub const SET_ENTITY_VELOCITY: Nat = (0x03C1_4F10, 0x9169_2E90_E366_4484);
    /// (Ped 2) -> BOOL (movzx al). Os três.
    pub const IS_PED_JUMPING: Nat = (0x04BD_0EA0, 0xFF5F_4068_3125_43A6);
    pub const IS_PED_FALLING: Nat = (0x04BD_0500, 0x0E3B_205C_046D_5EFD);
    pub const IS_PED_RAGDOLL: Nat = (0x04BD_1410, 0xA7E3_A4AA_B81B_1688);
    /// (u8 jogador @+0) -> BOOL. Jogador 0 = o local (mesmo caminho do GET_ENTITY_PLAYER_IS_FREE_AIMING_AT, pvp.rs).
    pub const IS_PLAYER_FREE_AIMING: Nat = (0x0450_3140, 0xB41E_3162_6C90_6982);
    /// (Ped 2). Sem resultado, sem outro argumento (o handler só lê 16 bytes).
    pub const TASK_JUMP: Nat = (0x044C_6EF0, 0xFB1F_984E_F51B_F79E);
    /// v195 (Ped 2, Vector3 2, int): o ped se joga para longe do ponto (mergulho "evasion@dive" do GTA VI). VISE/vi-natives.
    pub const TASK_PLAY_EVASIVE_ANIM_FROM_COORD: Nat = (0x044C_7AD0, 0x77F8_B2C3_0096_2D33);
    // NÃO usáveis (medido): IS_PED_DUCKING 0x04BD0190 grava sempre 0 (stub) -> agachar não dá para ler;
    // não há SET_PED_TO_RAGDOLL nem TASK_AIM_* no catálogo deste jogo -> ragdoll/mira só vão no log.

    // v140 (2026-12-17). RVA e nome: VISE `profiles/natives.1.0.2.1.json`; o mesmo RVA no NativeDB do ViceHook
    // (`tools/data/vicehook-nativedb-1794606036.json`). [file] no exe e95020b2…: cada handler tem `mov rcx,<hash>`
    // nos primeiros 0x100 bytes e lê as células como escrito em cada uma (objdump dos handlers).
    /// Sem chave ("Clone Key"): (Vehicle 2, BOOL @+0x10: `cmp dword [rax+0x10],0`). 0 limpa o bit 13 (0x2000).
    /// Kerosene (MIT) `research/vehicles/NOTES.md:196-204`, visto no jogo por eles; `src/nokey.cpp:8-12`.
    pub const SET_VEHICLE_NEEDS_KEYS: Nat = (0x04A9_3EA0, 0xE0EF_4FFB_6A7C_23C7);
    /// v165: (Vehicle 2) -> BOOL. [file] 2026-12-19 objdump do handler no exe e95020b2…: copia os 16 bytes de
    /// args[0] (`vmovups (%rax)`), chama 0x145E8B2C0 e grava `movzbl %al` no resultado; `movabs` com o hash no caminho
    /// de argc negativo. Verdadeiro enquanto um dos dois bits da chave (12/13) está ligado (FasterMP `car_keys.rs`,
    /// só o fato; o par de bits: Kerosene MIT `src/nokey.cpp`).
    pub const VEHICLE_IS_KEY_LOCKED: Nat = (0x04A9_6D60, 0x4ED3_FB8C_7EAA_94AF);
    /// Idem, bit 12 (0x1000). (Vehicle 2, BOOL @+0x10).
    pub const SET_VEHICLE_NEVER_UNLOCKS: Nat = (0x04A9_3F00, 0xEF71_85CF_3B34_C7C6);
    /// Combustível (Kerosene `research/vehicles/NOTES.md:180-193`, visto no jogo): (Vehicle 2, f32 @+0x10: `vmovss`),
    /// 0..1 = fração do tanque.
    pub const SET_PETROL_LEVEL_FRACTION: Nat = (0x04A9_0D90, 0x27AF_2B2C_B362_AC7B);
    /// (Vehicle 2, f32 @+0x10): o nível não cai abaixo de fração × capacidade; 1.0 = infinito, 0.0 = desligado.
    pub const SET_MIN_PETROL_LEVEL_FRACTION: Nat = (0x04A9_05B0, 0x6B5A_E56C_DDA2_D72A);
    /// (Vehicle 2, f32* capacidade @+0x10, f32* nível @+0x18): `mov rdx,[rax+0x10]; mov r8,[rax+0x18]`.
    /// Kerosene `src/fuel.cpp:37-44` passa dois buffers de 16 bytes alinhados e lê o primeiro f32.
    pub const GET_VEHICLE_PETROL_CAPACITY_AND_LEVEL: Nat = (0x04A8_6FC0, 0x9D38_25FF_88C2_ACF0);
    /// Tira uma peça (rastreador): (Vehicle 2, u32 item @+0x10: `mov edx,[rax+0x10]`). Kerosene
    /// `src/trackers.cpp:28-30`, `research/vehicles/NOTES.md:140-144` (visto no jogo).
    pub const REMOVE_MOD_ITEM_FROM_VEHICLE: Nat = (0x04A8_CF40, 0xBAF4_5734_DD93_7C4E);
    /// Rastreadores (joaat): basic, integrated, advanced, military, o quinto da VISE; e o nome do slot "tracker".
    /// Kerosene (MIT) `src/trackers.cpp:28-30`.
    pub const RASTREADORES: [u32; 6] = [0x8BC8_BE8D, 0x3A40_2C7E, 0xBCD8_A25F, 0x6CFD_DD3E, 0x2147_F71C, 0x8C57_0222];

    // Estado do carro (portas, pneus, janelas, saúde) — nomes/hashes: ReVIved-MP `docs/findings/a92-grey-areas.md:159-167`
    // (GPL: só os fatos); uso e escala 0..1 -> 0..250: VI:MP `client/vehsync.h:251-318`, `vehstate.h:115-118`.
    /// (Vehicle 2) -> f32 em result[0] (`vmovss [result],xmm0`). 0..1 neste jogo.
    pub const GET_VEHICLE_BODY_HEALTH: Nat = (0x04A8_6150, 0x81CC_3E91_BDEE_C47A);
    pub const GET_VEHICLE_ENGINE_HEALTH: Nat = (0x04A8_65D0, 0xBC4D_DF7E_6F24_0053);
    /// (Vehicle 2, int porta @+0x10) -> BOOL.
    pub const IS_VEHICLE_DOOR_FULLY_OPEN: Nat = (0x04A8_9FE0, 0xC385_6EF8_851E_6EEB);
    pub const IS_VEHICLE_DOOR_BROKEN: Nat = (0x04A8_9F20, 0xFD52_CBFD_1686_44A9);
    /// (Vehicle 2, int roda @+0x10, BOOL @+0x18) -> BOOL. Passamos 0 (VI:MP passa FALSE).
    pub const IS_VEHICLE_TYRE_BURST: Nat = (0x04A8_AAF0, 0x0522_993D_5719_2214);
    /// (Vehicle 2, int janela @+0x10) -> BOOL.
    pub const IS_VEHICLE_WINDOW_INTACT: Nat = (0x04A8_ABD0, 0xC1FA_4ED3_F186_EF59);
    /// (Vehicle 2, f32 @+0x10).
    pub const SET_VEHICLE_BODY_HEALTH: Nat = (0x04A9_1FD0, 0x0D73_985F_AA33_551B);
    pub const SET_VEHICLE_ENGINE_HEALTH: Nat = (0x04A9_3100, 0x74B9_AB10_7423_A466);
    /// (Vehicle 2, int @+0x10, BOOL @+0x18, BOOL @+0x20).
    pub const SET_VEHICLE_DOOR_OPEN: Nat = (0x04A9_2E20, 0x5B98_DBED_AAF3_1C6D);
    /// (Vehicle 2, int @+0x10, BOOL @+0x18).
    pub const SET_VEHICLE_DOOR_SHUT: Nat = (0x04A9_2E90, 0xE02F_15F6_95C3_DB46);
    pub const SET_VEHICLE_DOOR_BROKEN: Nat = (0x04A9_2BC0, 0x5E39_287F_6999_30DF);
    /// (Vehicle 2, int @+0x10, BOOL @+0x18, f32 @+0x20). VI:MP: (i, FALSE, 1000.0).
    pub const SET_VEHICLE_TYRE_BURST: Nat = (0x04A9_4C70, 0x7EBE_F0D1_E7E8_8C8D);
    /// (Vehicle 2, int @+0x10).
    pub const REMOVE_VEHICLE_WINDOW: Nat = (0x04A8_D2D0, 0xEA0D_220E_8BA0_EA5D);
    /// (Vehicle 2).
    pub const SET_VEHICLE_FIXED: Nat = (0x04A9_3300, 0x562E_51A9_867E_ED7D);
    /// (Vehicle 2, u32 preset @+0x10). Kerosene `research/vehicles/NOTES.md:44-47,67` (visto); só pega num carro novo
    /// (`NOTES.md:120`: num Stockade de 17 s não fez nada).
    pub const APPLY_VEHICLE_PRESET_BY_HASH: Nat = (0x04A7_E950, 0x6641_A3E9_5C5A_9BCF);

    /// As natives que este módulo chama (cada uma é conferida na imagem viva antes de ligar).
    pub const TODAS: [(&str, Nat); 53] = [
        ("_SET_VEHICLE_NEEDS_KEYS", SET_VEHICLE_NEEDS_KEYS),
        ("_SET_VEHICLE_NEVER_UNLOCKS", SET_VEHICLE_NEVER_UNLOCKS),
        ("_SET_PETROL_LEVEL_FRACTION", SET_PETROL_LEVEL_FRACTION),
        ("_SET_MIN_PETROL_LEVEL_FRACTION", SET_MIN_PETROL_LEVEL_FRACTION),
        ("_GET_VEHICLE_PETROL_CAPACITY_AND_LEVEL", GET_VEHICLE_PETROL_CAPACITY_AND_LEVEL),
        ("_REMOVE_MOD_ITEM_FROM_VEHICLE", REMOVE_MOD_ITEM_FROM_VEHICLE),
        ("GET_VEHICLE_BODY_HEALTH", GET_VEHICLE_BODY_HEALTH),
        ("GET_VEHICLE_ENGINE_HEALTH", GET_VEHICLE_ENGINE_HEALTH),
        ("IS_VEHICLE_DOOR_FULLY_OPEN", IS_VEHICLE_DOOR_FULLY_OPEN),
        ("_IS_VEHICLE_DOOR_BROKEN", IS_VEHICLE_DOOR_BROKEN),
        ("IS_VEHICLE_TYRE_BURST", IS_VEHICLE_TYRE_BURST),
        ("IS_VEHICLE_WINDOW_INTACT", IS_VEHICLE_WINDOW_INTACT),
        ("SET_VEHICLE_BODY_HEALTH", SET_VEHICLE_BODY_HEALTH),
        ("SET_VEHICLE_ENGINE_HEALTH", SET_VEHICLE_ENGINE_HEALTH),
        ("SET_VEHICLE_DOOR_OPEN", SET_VEHICLE_DOOR_OPEN),
        ("SET_VEHICLE_DOOR_SHUT", SET_VEHICLE_DOOR_SHUT),
        ("SET_VEHICLE_DOOR_BROKEN", SET_VEHICLE_DOOR_BROKEN),
        ("SET_VEHICLE_TYRE_BURST", SET_VEHICLE_TYRE_BURST),
        ("REMOVE_VEHICLE_WINDOW", REMOVE_VEHICLE_WINDOW),
        ("SET_VEHICLE_FIXED", SET_VEHICLE_FIXED),
        ("_APPLY_VEHICLE_PRESET_BY_HASH", APPLY_VEHICLE_PRESET_BY_HASH),
        ("REQUEST_MODEL", REQUEST_MODEL),
        ("HAS_MODEL_LOADED", HAS_MODEL_LOADED),
        ("IS_MODEL_A_VEHICLE", IS_MODEL_A_VEHICLE),
        ("_CREATE_VEHICLE_FROM_SETUP_ASYNC", CREATE_VEHICLE_FROM_SETUP_ASYNC),
        ("SET_PED_INTO_VEHICLE", SET_PED_INTO_VEHICLE),
        ("_GET_DRIVER_SEAT_INDEX", GET_DRIVER_SEAT_INDEX),
        ("SET_VEHICLE_DOORS_LOCKED", SET_VEHICLE_DOORS_LOCKED),
        ("GET_VEHICLE_DOOR_LOCK_STATUS", GET_VEHICLE_DOOR_LOCK_STATUS),
        ("GET_VEHICLE_PED_IS_USING", GET_VEHICLE_PED_IS_USING),
        ("GET_SEAT_PED_IS_USING", GET_SEAT_PED_IS_USING),
        ("GET_PED_IN_VEHICLE_SEAT", GET_PED_IN_VEHICLE_SEAT),
        ("DELETE_VEHICLE", DELETE_VEHICLE),
        ("_WARP_PED_OUT_OF_VEHICLE", WARP_PED_OUT_OF_VEHICLE),
        ("GET_CLOSEST_VEHICLE", GET_CLOSEST_VEHICLE),
        ("IS_ENTITY_A_VEHICLE", IS_ENTITY_A_VEHICLE),
        ("DOES_ENTITY_EXIST", DOES_ENTITY_EXIST),
        ("GET_ENTITY_MODEL", GET_ENTITY_MODEL),
        ("GET_ENTITY_COORDS", GET_ENTITY_COORDS),
        ("GET_ENTITY_HEADING", GET_ENTITY_HEADING),
        ("PLAYER_PED_ID", PLAYER_PED_ID),
        ("SET_ENTITY_VISIBLE", SET_ENTITY_VISIBLE),
        ("SET_ENTITY_ALPHA", SET_ENTITY_ALPHA),
        ("GET_ENTITY_ROTATION", GET_ENTITY_ROTATION),
        ("GET_ENTITY_VELOCITY", GET_ENTITY_VELOCITY),
        ("SET_ENTITY_ROTATION", SET_ENTITY_ROTATION),
        ("SET_ENTITY_VELOCITY", SET_ENTITY_VELOCITY),
        ("IS_PED_JUMPING", IS_PED_JUMPING),
        ("IS_PED_FALLING", IS_PED_FALLING),
        ("IS_PED_RAGDOLL", IS_PED_RAGDOLL),
        ("IS_PLAYER_FREE_AIMING", IS_PLAYER_FREE_AIMING),
        ("TASK_JUMP", TASK_JUMP),
        ("_TASK_PLAY_EVASIVE_ANIM_FROM_COORD", TASK_PLAY_EVASIVE_ANIM_FROM_COORD),
    ];

    /// Task object of the async create (VISE 2.5, not measured by us): u8 status (5 = done),
    /// error cell (non-zero = refused), result Entity (2 cells).
    pub const TASK_STATUS: u64 = 0x12;
    pub const TASK_DONE: u8 = 5;
    pub const TASK_ERROR: u64 = 0x20;
    pub const TASK_RESULT: u64 = 0x28;

    // ---- Tabela de veículos pendentes (v140) ----
    // ReVIved-MP `docs/findings/a106-pending-set-overflow.md:7-53` e VI:MP `client/pending.h:16-24`,
    // `client/pendingguard.h:34-37` (GPL: só os fatos). Conferido por nós no exe e95020b2… (2026-12-17):
    // - 0x03F302F0 grava `mov eax,0x64; mov [rsi+0x3290],rax` (capacidade 100, contagem 0) também em +0x30F8/+0x2F60;
    // - 0x00EE2BF0 (pós-criação) termina com `mov rcx,[rip→0x99AAD30]; mov rdx,rsi(veículo); call 0x03F30D40`;
    // - 0x03F30D40 só é chamada de lá; `CREATE_VEHICLE_FROM_PARAMS` 0x02363CB0 (que põe na tabela) só é chamada de
    //   0x00C2FA66, dentro do spawner do jogo 0x00C2F900 (o mesmo que leva à pós-criação via 0x00DCD860 -> 0x00EE2BE0).
    // A pós-criação 0x00EE2BF0 recebe (veículo, params) e lê params+0x264/+0x644/+0x6C4: os params são do spawner
    // do jogo; nós não temos esse bloco (criamos pelo async), então NÃO a chamamos (seria inventar o bloco).
    /// Global com o ponteiro do gerente de entidades do mundo.
    pub const PENDENTES_GERENTE: u32 = 0x099A_AD30;
    /// No gerente: tabela dos veículos `{u32 capacidade, u32 contagem, u32 ids[100]}`.
    pub const PENDENTES_VEICULOS: u64 = 0x3290;
    pub const PENDENTES_CAPACIDADE: u32 = 100;
    /// Não pedimos carro novo com tantos na tabela (o 101º escreve em cima da trava: jogo trava 30 s e fecha).
    pub const PENDENTES_MAX: u32 = 60;
    /// Um carro nosso ainda na tabela tanto tempo depois de aparecer: tiramos (VI:MP `pending.h:25-26`).
    pub const PENDENTE_TIRAR_MS: u64 = 3000;
    /// Remove (gerente, objeto do veículo). Primeiros bytes: prólogo + `mov eax,[rcx+0x3458]` (a trava da tabela).
    pub const PENDENTE_REMOVE: u32 = 0x03F3_0D40;
    pub const PENDENTE_REMOVE_CABECA: [u8; 22] =
        [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x8B, 0x81, 0x58, 0x34, 0x00, 0x00];
    /// Objeto de uma referência de script (rcx = ponteiro para os 16 bytes; nulo se não for entidade). O que o
    /// GET_ENTITY_MODEL usa (VI:MP `vimp.cpp:4798-4805`). Primeiros bytes conferidos.
    pub const OBJETO_DE_REF: u32 = 0x00C5_1680;
    pub const OBJETO_DE_REF_CABECA: [u8; 16] = [0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x46, 0x5C, 0x7E, 0xFF, 0x48, 0x85, 0xC0, 0x74, 0x1E, 0x48];
    /// Id da entidade no objeto (u32); de um veículo tem `(id & 0x3E0000) == 0x40000` (0x04E68150 testa isso).
    pub const ID_TIPO_MASCARA: u32 = 0x3E_0000;
    pub const ID_TIPO_VEICULO: u32 = 0x4_0000;
    /// Componente de aparência (0x1E) de um veículo pelo id (u32) -> endereço ou 0; puro, sem trava (objdump).
    /// O preset (u32) fica no componente +0x2E4 (VI:MP `vehsync.h:20-25`, ReVIved `docs/protocol.md:141-146`).
    pub const APARENCIA_DE_ID: u32 = 0x04E6_8150;
    pub const APARENCIA_DE_ID_CABECA: [u8; 16] = [0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D, 0x00, 0x00, 0x04, 0x00, 0x75, 0x3A, 0x81, 0xE1];
    pub const PRESET_OFF: u64 = 0x2E4;

    /// (capacidade, contagem) da tabela pelos 8 bytes do começo; None = não é a tabela deste build.
    /// Contagem acima da capacidade = já passou por cima da trava: conta como cheia.
    pub fn tabela(cab: &[u8]) -> Option<(u32, u32)> {
        let cab: [u8; 8] = cab.get(..8)?.try_into().ok()?;
        let cap = u32::from_le_bytes([cab[0], cab[1], cab[2], cab[3]]);
        let n = u32::from_le_bytes([cab[4], cab[5], cab[6], cab[7]]);
        (cap == PENDENTES_CAPACIDADE).then_some((cap, n.min(cap)))
    }

    /// Pode pedir carro novo? Tabela que não dá para ler = sim (como o VI:MP: não sabemos, não bloqueia).
    pub fn ha_espaco(t: Option<(u32, u32)>) -> bool {
        t.is_none_or(|(_, n)| n < PENDENTES_MAX)
    }

    /// The game's model-name hash. [file] 0x04F66DE0: MurmurHash3_x64_128 constants
    /// (0x87C37B91114253D5, 0x4CF5AD432745937F, 0x52DCE729, 0x38495AB5, fmix 0xFF51AFD7ED558CCD /
    /// 0xC4CEB9FE1A85EC53), seed 0, returns fmix(h1)+fmix(h2) (= h1 of the 128-bit result); every byte
    /// goes through the table at RVA 0x065B23B0, which differs from identity only in A-Z -> a-z and
    /// '\\' -> '/'. Our `carro::model_hash` reproduces the 8 values VISE lists as checked in game.
    pub const MODEL_HASH_FN: u32 = 0x04F6_6DE0;
    pub const MODEL_NAME_FOLD_TABLE: u32 = 0x065B_23B0;

    // v157 (2026-12-18): fila de criação de veículos SEM tarefa de script, como o `VISE::_CREATE_VEHICLE`
    // (VISE, MIT: core/src/vehicle_create.cpp, profiles/1.0.2.1.json hooks.vehicle_create.submit).
    // [file] capstone no exe e95020b2…8993: o padrão da VISE casa UMA vez, em 0x04ABE250.
    // submit(rcx = pedido de 0xC0 bytes, rdx = 0x60 bytes de callbacks (copiados com 3 vmovups), r8 = *i32 status)
    // -> u32 id (0xFFFFFFFF = nada). Não lê TLS, não resolve token, não cria tarefa: faz as mesmas três
    // checagens do caminho da native (0x04AB85F0 / 0x04AB8720 / 0x04AB8800, as três aceitam tarefa nula),
    // monta os params (0x04AB8920) e chama a criação 0x007920B0 — a MESMA que a native
    // `_CREATE_VEHICLE_FROM_SETUP_ASYNC` (0x04AB82C0 -> 0x04AB8450) chama depois do token.
    // O pedido é lido com `vmovaps` em +0x20 e +0xA0: precisa de alinhamento 16.
    pub const FILA_SUBMIT: u32 = 0x04AB_E250;
    /// Primeiros 24 bytes (prólogo; = começo do padrão da VISE).
    pub const FILA_SUBMIT_CABECA: [u8; 24] = [
        0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0x68, 0x08, 0x00, 0x00, 0xC5, 0x78, 0x29, 0xBC, 0x24, 0x50, 0x08, 0x00, 0x00, 0xC5,
        0x78, 0x29,
    ];
    /// Em +0x66 (0x04ABE2B6): `mov rbx,rcx; xor ecx,ecx; mov rsi,r8; mov rdi,rdx; mov dword [r8],0; call 0x04AB85F0;
    /// ... call 0x04AB8720; ... call 0x04AB8800` — os rel32 amarram o build.
    pub const FILA_SUBMIT_MEIO_OFF: u32 = 0x66;
    pub const FILA_SUBMIT_MEIO: [u8; 59] = [
        0x48, 0x89, 0xCB, 0x31, 0xC9, 0x4C, 0x89, 0xC6, 0x48, 0x89, 0xD7, 0x41, 0xC7, 0x00, 0x00, 0x00, 0x00, 0x00, 0xE8, 0x23, 0xA3, 0xFF,
        0xFF, 0x84, 0xC0, 0x0F, 0x84, 0x39, 0x04, 0x00, 0x00, 0x48, 0x89, 0xD9, 0x31, 0xD2, 0xE8, 0x41, 0xA4, 0xFF, 0xFF, 0x84, 0xC0, 0x0F,
        0x84, 0x2F, 0x04, 0x00, 0x00, 0x48, 0x89, 0xD9, 0x31, 0xD2, 0xE8, 0x0F, 0xA5, 0xFF, 0xFF,
    ];
    /// Tamanho do pedido (VISE `static_assert(sizeof == 0xC0)`; [file] o submit lê até +0xB8).
    pub const FILA_PEDIDO_TAM: usize = 0xC0;
    /// Callbacks: 12 ponteiros (0x60 bytes); todos nulos = nenhum (VISE, visto no jogo por eles).
    pub const FILA_CALLBACKS_TAM: usize = 0x60;
    /// Status gravado em *r8. [file] 0x04ABE70E/716/71E/792/6C5.
    pub const FILA_TOMADO: i32 = 5;
    /// Nome do status para o log. 1 = 0x04AB85F0 (trava/estado global da fila; a VISE chama de "ocupado"),
    /// 2 = 0x04AB8720 (modelo/posição: |x|,|y|,|z| dentro dos limites + checagem do mundo), 3 = 0x04AB8800
    /// (modelo do veículo/arquétipo), 4 = a criação 0x007920B0 devolveu -1.
    pub fn fila_status(s: i32) -> &'static str {
        match s {
            0 => "nada gravado",
            1 => "fila ocupada (0x04AB85F0)",
            2 => "posicao/mundo recusado (0x04AB8720)",
            3 => "modelo recusado (0x04AB8800)",
            4 => "criacao 0x007920B0 devolveu -1",
            5 => "tomado",
            _ => "?",
        }
    }
}

/// Global holding a pointer to the local player's ped. [vodka]
/// [file]: inside .data, referenced RIP-relative 1787 times from .text.
pub const LOCAL_PLAYER: u32 = 0x0AB5_6E38;
/// Byte in an entity that tells its type. [vodka]
pub const ENTITY_TYPE_OFF: u64 = 0x30;
pub const ENTITY_TYPE_PED: u8 = 3;
/// u32 entity handle inside the entity. [vodka]
pub const ENTITY_HANDLE_OFF: u64 = 0x9C;
/// Low 17 bits of a handle are the entity index; `(handle & 0x3E0000) == 0x60000` marks a ped. [vodka]
pub const HANDLE_INDEX_MASK: u32 = 0x0001_FFFF;
pub const HANDLE_KIND_MASK: u32 = 0x003E_0000;
pub const HANDLE_KIND_PED: u32 = 0x0006_0000;
/// Ped component tables (ECS): u32 stride, u16 map pointer, pools pointer. [vodka]
pub const PED_COMP_STRIDE: u32 = 0x0ABB_EECC;
pub const PED_COMP_MAP: u32 = 0x0ABB_EED8;
pub const PED_COMP_POOLS: u32 = 0x0ABB_EEE8;

/// Where the ped's world position is stored: three f32 (x, y, z) at +0x70 of
/// ped ECS component 0x32. Looks like the translation row of a 4x4 matrix
/// whose rotation rows start at +0x40 (rotation rows NOT confirmed).
/// [runtime] measured 2026-12-14 from one probe recording on this build
/// (239 samples): values are map-scale (x -2755..1834, y -2918..399, z 1.9..12.3),
/// move 0.3-0.6 m per half second while walking, freeze while standing, and
/// match the copy behind the pointer at ped+0xF0 within 0.18 m. The third
/// value stays near ground height, so z is taken as "up" (assumption).
/// [runtime] confirmed 2026-12-14 with the live client: straight boat run, 11
/// consecutive seconds, speed 19-25 m/s, position advancing along one line.
pub const PED_POSITION: Option<PositionLayout> =
    Some(PositionLayout { source: PositionSource::PedComponent(0x32), offset: 0x70, double_precision: false });

/// Offset, inside the same block as the position, of the ped's forward vector
/// (f32 x, y): row 1 of the 3x3 rotation that precedes the position.
/// [runtime] from the same recording: rows at +0x40/+0x50/+0x60 are unit length,
/// row 2 is (0,0,1) on flat ground (so z is up), and row 1 points along the
/// walking direction (dot product 0.97-0.99 on 1 m steps).
/// [runtime] confirmed 2026-12-14 with the live client: during a straight boat run
/// the heading read here (239-240 deg) equalled the direction of travel (239-240 deg)
/// for 11 consecutive seconds. On foot it follows the body, which can differ from
/// the direction of travel while turning.
pub const PED_FORWARD_OFFSET: Option<u32> = Some(0x50);

/// Ped pool globals. [vodka] Layout used: [pool]=storage, u32 [pool+8]=element size,
/// [pool+0x28]=flags array (u32 per slot), u32 [pool+0x30]=occupied mask.
/// [runtime] consistent with the two local peds seen (0x100 bytes apart, handle index 0 and 1).
/// [runtime] 2026-12-14 pool header dump: u32 [pool+0x0C] = 600 and u32 [pool+0x10] = 147 while the
/// scan below accepted 112 peds. Read as capacity 600 / used 147 (assumption from one dump; the 35
/// slots the scan rejected are not explained yet). Scans stay bounded by the caller.
pub const PED_POOL: u32 = 0x0ABB_6918;
pub const ENTITY_POOL_PED: u32 = 0x0ABB_E7D8;

#[derive(Clone, Copy, Debug)]
pub struct PositionLayout {
    pub source: PositionSource,
    pub offset: u32,
    pub double_precision: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum PositionSource {
    PedObject,
    PedComponent(u16),
}

pub fn ptr_ok(p: u64) -> bool {
    p >= 0x1_0000 && (p >> 47) == 0 && (p & 3) == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalPed {
    pub addr: u64,
    pub handle: u32,
}

/// Reads and validates the local player ped. `None` when there is no player
/// yet (menus, loading) or anything looks wrong.
pub fn local_ped(mem: &dyn Mem, base: u64) -> Option<LocalPed> {
    let addr = mem.u64(base + LOCAL_PLAYER as u64)?;
    if !ptr_ok(addr) || mem.u8(addr + ENTITY_TYPE_OFF)? != ENTITY_TYPE_PED {
        return None;
    }
    let handle = mem.u32(addr + ENTITY_HANDLE_OFF)?;
    Some(LocalPed { addr, handle })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Component {
    pub id: u16,
    pub addr: u64,
    pub size: u32,
}

/// Lists the ECS components attached to a ped handle. Empty if the tables
/// are not plausible. Bounded: at most 0x400 components.
pub fn ped_components(mem: &dyn Mem, base: u64, handle: u32) -> Vec<Component> {
    let mut out = Vec::new();
    if handle & HANDLE_KIND_MASK != HANDLE_KIND_PED {
        return out;
    }
    let idx = (handle & HANDLE_INDEX_MASK) as u64;
    let (Some(stride), Some(map), Some(pools)) = (
        mem.u32(base + PED_COMP_STRIDE as u64),
        mem.u64(base + PED_COMP_MAP as u64),
        mem.u64(base + PED_COMP_POOLS as u64),
    ) else {
        return out;
    };
    let stride = stride as u64;
    if idx >= 0x1_0000 || stride == 0 || stride > 0x400 || map < 0x1_0000 || (map >> 47) != 0 || !ptr_ok(pools) {
        return out;
    }
    for id in 0..stride {
        let Some(slot) = mem.u16(map + (idx * stride + id) * 2) else { continue };
        if slot == 0xFFFF {
            continue;
        }
        let (Some(pool), Some(elem)) = (mem.u64(pools + id * 16), mem.u64(pools + id * 16 + 8)) else { continue };
        if !ptr_ok(pool) || !(1..=0x4_0000).contains(&elem) {
            continue;
        }
        let addr = pool + slot as u64 * elem;
        if ptr_ok(addr) {
            out.push(Component { id: id as u16, addr, size: elem as u32 });
        }
    }
    out
}

/// World position of the ped in the game's own units and axes. `None` when the
/// layout is unset, the memory is unreadable, or a value is not finite.
pub fn read_position(mem: &dyn Mem, base: u64, ped: &LocalPed) -> Option<[f64; 3]> {
    let (origin, layout) = position_block(mem, base, ped)?;
    let width = if layout.double_precision { 8 } else { 4 };
    let raw = mem.bytes(origin + layout.offset as u64, width * 3)?;
    let mut out = [0f64; 3];
    for (i, v) in out.iter_mut().enumerate() {
        let b = &raw[i * width..(i + 1) * width];
        *v = if layout.double_precision {
            f64::from_le_bytes(b.try_into().unwrap())
        } else {
            f32::from_le_bytes(b.try_into().unwrap()) as f64
        };
        if !v.is_finite() {
            return None;
        }
    }
    Some(out)
}

fn position_block(mem: &dyn Mem, base: u64, ped: &LocalPed) -> Option<(u64, PositionLayout)> {
    let layout = PED_POSITION?;
    let origin = match layout.source {
        PositionSource::PedObject => ped.addr,
        PositionSource::PedComponent(id) => ped_components(mem, base, ped.handle).into_iter().find(|c| c.id == id)?.addr,
    };
    Some((origin, layout))
}

/// Heading of the ped in degrees, counter-clockwise from the game's +x axis,
/// in 0..360. `None` when unset, unreadable or degenerate.
pub fn read_heading_deg(mem: &dyn Mem, base: u64, ped: &LocalPed) -> Option<f32> {
    let off = PED_FORWARD_OFFSET?;
    let (origin, layout) = position_block(mem, base, ped)?;
    if layout.double_precision {
        return None;
    }
    let raw = mem.bytes(origin + off as u64, 8)?;
    let x = f32::from_le_bytes(raw[0..4].try_into().unwrap());
    let y = f32::from_le_bytes(raw[4..8].try_into().unwrap());
    if !x.is_finite() || !y.is_finite() || (x * x + y * y) < 0.01 {
        return None;
    }
    Some(y.atan2(x).to_degrees().rem_euclid(360.0))
}

/// Every occupied ped slot, scanning at most `max_slots` slots. Each entry is
/// (slot index, ped). A slot is accepted only if its flag has the occupied
/// mask, the object says it is a ped, and its handle index equals the slot.
pub fn all_peds(mem: &dyn Mem, base: u64, max_slots: u32) -> Vec<(u32, LocalPed)> {
    let mut out = Vec::new();
    let mut pool = mem.u64(base + PED_POOL as u64).unwrap_or(0);
    if !ptr_ok(pool) {
        pool = mem.u64(base + ENTITY_POOL_PED as u64).unwrap_or(0);
    }
    if !ptr_ok(pool) {
        return out;
    }
    let (Some(storage), Some(elem), Some(flags), Some(occ)) =
        (mem.u64(pool), mem.u32(pool + 8), mem.u64(pool + 0x28), mem.u32(pool + 0x30))
    else {
        return out;
    };
    if !ptr_ok(storage) || !ptr_ok(flags) || occ == 0 || !(1..=0x4_0000).contains(&elem) {
        return out;
    }
    for idx in 0..max_slots.min(0x1_0000) {
        let Some(flag) = mem.u32(flags + idx as u64 * 4) else { break };
        if flag & occ != occ {
            continue;
        }
        let addr = storage + idx as u64 * elem as u64;
        if mem.u8(addr + ENTITY_TYPE_OFF) != Some(ENTITY_TYPE_PED) {
            continue;
        }
        let Some(handle) = mem.u32(addr + ENTITY_HANDLE_OFF) else { continue };
        if handle & HANDLE_INDEX_MASK == idx && handle & HANDLE_KIND_MASK == HANDLE_KIND_PED {
            out.push((idx, LocalPed { addr, handle }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::FakeMem;

    #[test]
    fn session_state_is_read_and_validated() {
        use session::*;
        let base = 0x1_4000_0000u64;
        let (gmm, dl, table, req) = (0x2000_0000u64, 0x2100_0000u64, 0x2200_0000u64, 0x2300_0000u64);
        let build = |groups: u32, ctrl0: u8| {
            let mut m = FakeMem::default();
            m.put_u64(base + GAME_MODE_MANAGER as u64, gmm);
            m.put_u64(base + DEEPLINK_MANAGER as u64, dl);
            m.put(base + SAVE_SLOT_COUNT as u64, 2u32.to_le_bytes().to_vec());
            let mut g = vec![0u8; 0x1E8];
            g[0x30..0x34].copy_from_slice(&groups.to_le_bytes());
            g[0x38..0x40].copy_from_slice(&table.to_le_bytes());
            g[0x40..0x44].copy_from_slice(&HASH_STORY000.to_le_bytes());
            g[0x48..0x4C].copy_from_slice(&HASH_STORY000.to_le_bytes());
            g[0x74..0x78].copy_from_slice(&3u32.to_le_bytes());
            g[0x1B1] = 1;
            m.put(gmm, g);
            let mut d = vec![0u8; 0x18];
            d[8..16].copy_from_slice(&req.to_le_bytes());
            d[0x10] = 1;
            m.put(dl, d);
            let mut r = vec![0u8; 0x28];
            r[4..8].copy_from_slice(&HASH_STORY000.to_le_bytes());
            m.put(req, r);
            let mut t = vec![0x80u8; 0x290];
            t[0] = ctrl0;
            t[0x10..0x14].copy_from_slice(&HASH_STORY000.to_le_bytes());
            t[3] = (HASH_BASIC & 0x7F) as u8;
            t[0x10 + 3 * 0x28..0x14 + 3 * 0x28].copy_from_slice(&HASH_BASIC.to_le_bytes());
            m.put(table, t);
            m
        };
        let s = read_state(&build(1, (HASH_STORY000 & 0x7F) as u8), base).unwrap();
        assert_eq!((s.current, s.boot, s.save_slots, s.had_save_at_boot), (HASH_STORY000, HASH_STORY000, 2, true));
        assert_eq!((s.active, s.queued, s.awaiting), (None, Some((0, HASH_STORY000)), true));
        assert_eq!(s.state, [0, 3, 0, 0]);
        assert_eq!(s.modes, vec![HASH_STORY000, HASH_BASIC]);
        // control byte that does not match the key, a group count that is not a power of two,
        // and no memory at all: no state.
        assert_eq!(read_state(&build(1, 0x11), base), None);
        assert_eq!(read_state(&build(3, (HASH_STORY000 & 0x7F) as u8), base), None);
        assert_eq!(read_state(&FakeMem::default(), base), None);
        assert_eq!(hash_name(HASH_BASIC), "basic");
    }

    #[test]
    fn session_globals_are_inside_the_data_section() {
        for rva in [session::GAME_MODE_MANAGER, session::DEEPLINK_MANAGER, session::SAVE_SLOT_COUNT] {
            assert!(rva >= BUILD.data_rva.0 && rva + 8 <= BUILD.data_rva.1);
        }
        for rva in [session::START_NEW_STORY_MODE, session::CONTINUE_STORY_MODE] {
            assert!(rva >= BUILD.text_rva.0 && rva < BUILD.text_rva.1);
        }
    }

    #[test]
    fn all_peds_validates_each_slot() {
        let base = 0x7ff6_0000_0000u64;
        let (pool, storage, flags) = (0x4_0000_0000u64, 0x1_0003_0000u64, 0x4_1000_0000u64);
        let mut m = FakeMem::default();
        m.put_u64(base + PED_POOL as u64, pool);
        let mut hdr = vec![0u8; 0x40];
        hdr[0..8].copy_from_slice(&storage.to_le_bytes());
        hdr[8..12].copy_from_slice(&0x100u32.to_le_bytes());
        hdr[0x28..0x30].copy_from_slice(&flags.to_le_bytes());
        hdr[0x30..0x34].copy_from_slice(&0x8000_0000u32.to_le_bytes());
        m.put(pool, hdr);
        // slots: 0 ok, 1 free, 2 occupied but a vehicle, 3 occupied but handle index mismatch, 4 ok
        let fl: [u32; 5] = [0x8000_0000, 0, 0x8000_0000, 0x8000_0000, 0x8046_0000];
        m.put(flags, fl.iter().flat_map(|f| f.to_le_bytes()).collect());
        let mut objs = vec![0u8; 0x500];
        for (i, (ty, handle)) in [(3u8, 0x0046_0000u32), (3, 0x0046_0001), (2, 0x0046_0002), (3, 0x0046_0009), (3, 0x0046_0004)]
            .iter()
            .enumerate()
        {
            objs[i * 0x100 + 0x30] = *ty;
            objs[i * 0x100 + 0x9C..i * 0x100 + 0xA0].copy_from_slice(&handle.to_le_bytes());
        }
        m.put(storage, objs);
        let peds = all_peds(&m, base, 4096);
        assert_eq!(peds.iter().map(|p| p.0).collect::<Vec<_>>(), vec![0, 4], "scan stops where flags become unreadable");
        assert_eq!(peds[1].1, LocalPed { addr: storage + 0x400, handle: 0x0046_0004 });
        assert!(all_peds(&FakeMem::default(), base, 4096).is_empty());
    }

    #[test]
    fn position_is_read_from_the_configured_component() {
        let base = 0x7ff6_0000_0000u64;
        let (map, pools, pool) = (0x3_0000_0000u64, 0x3_1000_0000u64, 0x3_2000_0000u64);
        let stride = 0x40u32;
        let idx = 1u64;
        let build = |xyz: [f32; 3]| {
            let mut m = FakeMem::default();
            m.put(base + PED_COMP_STRIDE as u64, stride.to_le_bytes().to_vec());
            m.put_u64(base + PED_COMP_MAP as u64, map);
            m.put_u64(base + PED_COMP_POOLS as u64, pools);
            let mut row = vec![0xFFu8; stride as usize * 2];
            row[0x32 * 2..0x32 * 2 + 2].copy_from_slice(&3u16.to_le_bytes());
            m.put(map + idx * stride as u64 * 2, row);
            let mut p = vec![0u8; stride as usize * 16];
            p[0x32 * 16..0x32 * 16 + 8].copy_from_slice(&pool.to_le_bytes());
            p[0x32 * 16 + 8..0x32 * 16 + 16].copy_from_slice(&0x200u64.to_le_bytes());
            m.put(pools, p);
            let mut comp = vec![0u8; 0x200];
            for (i, v) in xyz.iter().enumerate() {
                comp[0x70 + i * 4..0x74 + i * 4].copy_from_slice(&v.to_le_bytes());
            }
            m.put(pool + 3 * 0x200, comp);
            m
        };
        let ped = LocalPed { addr: 0x2_0000_0000, handle: HANDLE_KIND_PED | idx as u32 };
        let m = build([-2754.8, -2917.39, 12.29]);
        let p = read_position(&m, base, &ped).unwrap();
        assert!((p[0] + 2754.8).abs() < 1e-3 && (p[1] + 2917.39).abs() < 1e-3 && (p[2] - 12.29).abs() < 1e-3);
        assert_eq!(read_heading_deg(&m, base, &ped), None, "zero forward vector is degenerate");
        let mut m2 = build([1.0, 2.0, 3.0]);
        // forward vector (0, 1) at +0x50 of the component -> 90 degrees; overlay region is searched first
        let mut fwd = Vec::new();
        fwd.extend_from_slice(&0f32.to_le_bytes());
        fwd.extend_from_slice(&1f32.to_le_bytes());
        m2.put_front(pool + 3 * 0x200 + 0x50, fwd);
        assert!((read_heading_deg(&m2, base, &ped).unwrap() - 90.0).abs() < 1e-3);
        assert_eq!(read_position(&build([f32::NAN, 0.0, 0.0]), base, &ped), None);
        assert_eq!(read_position(&FakeMem::default(), base, &ped), None);
    }

    #[test]
    fn globals_are_inside_data_section() {
        for rva in [LOCAL_PLAYER, PED_COMP_STRIDE, PED_COMP_MAP, PED_COMP_POOLS] {
            assert!(rva >= BUILD.data_rva.0 && rva + 8 <= BUILD.data_rva.1, "{rva:#x}");
            assert!(rva < BUILD.size_of_image);
        }
    }

    #[test]
    fn local_ped_requires_ped_type_and_sane_pointer() {
        let base = 0x7ff6_0000_0000u64;
        let ped = 0x2_0000_1000u64;
        let mut m = FakeMem::default();
        m.put_u64(base + LOCAL_PLAYER as u64, 0);
        assert_eq!(local_ped(&m, base), None, "null player");

        let mut m = FakeMem::default();
        m.put_u64(base + LOCAL_PLAYER as u64, ped);
        let mut obj = vec![0u8; 0x100];
        obj[0x30] = 2; // a vehicle, not a ped
        m.put(ped, obj.clone());
        assert_eq!(local_ped(&m, base), None, "wrong entity type");

        obj[0x30] = ENTITY_TYPE_PED;
        obj[0x9C..0xA0].copy_from_slice(&0x0006_0005u32.to_le_bytes());
        let mut m = FakeMem::default();
        m.put_u64(base + LOCAL_PLAYER as u64, ped);
        m.put(ped, obj);
        assert_eq!(local_ped(&m, base), Some(LocalPed { addr: ped, handle: 0x0006_0005 }));

        let mut m = FakeMem::default();
        m.put_u64(base + LOCAL_PLAYER as u64, 0x1234_5677); // misaligned
        assert_eq!(local_ped(&m, base), None);
        let mut m = FakeMem::default();
        m.put_u64(base + LOCAL_PLAYER as u64, ped); // pointer to unreadable memory
        assert_eq!(local_ped(&m, base), None);
    }

    #[test]
    fn components_follow_map_and_pools() {
        let base = 0x7ff6_0000_0000u64;
        let (map, pools, pool1) = (0x3_0000_0000u64, 0x3_1000_0000u64, 0x3_2000_0000u64);
        let stride = 3u32;
        let idx = 5u64;
        let mut m = FakeMem::default();
        m.put(base + PED_COMP_STRIDE as u64, stride.to_le_bytes().to_vec());
        m.put_u64(base + PED_COMP_MAP as u64, map);
        m.put_u64(base + PED_COMP_POOLS as u64, pools);
        // map row for entity 5: comp0 absent, comp1 slot 2, comp2 slot 7 (but its pool is bogus)
        let mut row = Vec::new();
        for s in [0xFFFFu16, 2, 7] {
            row.extend_from_slice(&s.to_le_bytes());
        }
        m.put(map + idx * stride as u64 * 2, row);
        let mut p = Vec::new();
        for (b, e) in [(0u64, 0u64), (pool1, 0x40), (0x13, 0x40)] {
            p.extend_from_slice(&b.to_le_bytes());
            p.extend_from_slice(&e.to_le_bytes());
        }
        m.put(pools, p);
        let comps = ped_components(&m, base, HANDLE_KIND_PED | idx as u32);
        assert_eq!(comps, vec![Component { id: 1, addr: pool1 + 2 * 0x40, size: 0x40 }]);
        assert!(ped_components(&m, base, 0x0004_0005).is_empty(), "vehicle handle is not a ped");
    }
}

/// Combat natives (health, armour, weapon in hand, shooting, revive).
///
/// `catalogue` holds what the VISE native catalogue (`profiles/natives.1.0.2.1.json`, kept outside this
/// repository) says for this build: handler RVA and hash. [file] the hash embedded in every catalogue
/// handler was checked against the user's executable (see `native` above). What is NOT known for any of
/// them: the argument cells and the meaning of the result on this build. None was called by us.
/// So every switch below is `None` = DESCONHECIDO, the client does not call them, and it sends
/// "unknown" (-1 / `WEAPON_UNKNOWN`); the server stays authoritative with its own numbers.
///
/// What the client does use for combat today, both called live (see `native`):
/// `IS_ENTITY_DEAD` (local death -> server) and `SET_ENTITY_COORDS_NO_OFFSET_DEFERRED` (server respawn
/// position -> local ped). [runtime] IS_ENTITY_DEAD has only ever been seen returning 0 (live ped);
/// that it returns 1 for the dead local player is expected, not seen.
///
/// Recipe to turn one on (console commands go in `sixm-cmd.txt`, numbers in hex, see `cmd.rs`):
///  1. [file] disassemble the handler at the catalogue RVA (`<seq> rva <rva> 200` dumps its bytes) and
///     write down which argument cells it reads (`[rcx]` is the cell array: +0, +8, ...) and what it
///     stores to the result (`[rcx+8]`): width, int or float. Compare with ragetools/vi-natives
///     (an Entity is two cells). If they disagree, the disassembly wins.
///  2. [runtime] in free roam: `<seq> native 4504480` (PLAYER_PED_ID) gives the two Entity cells in
///     `sixm-out-<seq>.txt`. Then `<seq> native <rva> <cell0> <cell1>` for each getter:
///       - health: at full health, after a fall (must go down), and right after dying. The value right
///         after dying is `HEALTH_DEAD_AT`; `GET_ENTITY_MAX_HEALTH` at full health gives the top of the scale.
///       - armour: without and with body armour on (`_GET_PED_TOTAL_ARMOUR`; the catalogue has no plain
///         GET_PED_ARMOUR for this game, armour is per body part).
///       - weapon: unarmed and with two different weapons; the value must change and be stable for the
///         same weapon across a game restart. Note whether the upper 32 bits are used.
///       - IS_PED_SHOOTING: call it 20 times per second while holding fire and while not.
///  3. Setters (SET_ENTITY_HEALTH, SET_PED_ARMOUR, a resurrect native): one call, then read back with
///     the getter. For resurrect: die, call it, check IS_ENTITY_DEAD goes back to 0 and the game's own
///     death screen/respawn does not also run.
///  4. Only then put `Some(catalogue::X.0)` in the switch with the date and what was seen, like `native`.
///  5. Weapon values seen in step 2 go into the server's `server.json` -> `combat.weapons` (damage/rpm/range).
///     A shot also needs the aimed-at entity mapped to a remote player: `puppet.rs` knows which ped
///     stands for which player id.
pub mod combat {
    /// (handler RVA, native hash) from the VISE catalogue for build 1.0.2.1. Not called by us.
    pub mod catalogue {
        pub const GET_ENTITY_HEALTH: (u32, u64) = (0x03C0_9F50, 0x158C_3F08_7DC9_7878);
        pub const GET_ENTITY_MAX_HEALTH: (u32, u64) = (0x03C0_A3E0, 0x92E8_F3C3_EA28_A89F);
        pub const SET_ENTITY_HEALTH: (u32, u64) = (0x03C1_3BE0, 0x7420_54EA_53D8_9812);
        pub const GET_PED_TOTAL_ARMOUR: (u32, u64) = (0x04BC_DA20, 0x6FC6_758E_4241_EB7C);
        pub const SET_PED_ARMOUR: (u32, u64) = (0x04BD_7A70, 0x3447_39AA_F8F2_9535);
        pub const GET_SELECTED_PED_WEAPON: (u32, u64) = (0x04A8_5C40, 0xA8FE_D254_7BDA_3A0F);
        pub const GET_CURRENT_PED_WEAPON: (u32, u64) = (0x04A8_2950, 0x465F_E2AB_C578_1BB4);
        pub const IS_PED_SHOOTING: (u32, u64) = (0x04BD_1930, 0x32F8_0E5E_CB9E_97D7);
        pub const GET_ENTITY_PLAYER_IS_FREE_AIMING_AT: (u32, u64) = (0x044F_F1E0, 0xF47C_F152_597E_83EE);
        pub const GET_PED_LAST_WEAPON_IMPACT_COORD: (u32, u64) = (0x04A8_5180, 0x6C87_037D_8038_A882);
        pub const GET_PED_LAST_DAMAGE_BONE: (u32, u64) = (0x04BD_CFE0, 0x4261_5B63_28A6_9F09);
        pub const APPLY_DAMAGE_TO_PED: (u32, u64) = (0x04BD_88B0, 0x29C0_E72B_968E_A831);
        pub const RESURRECT_PED: (u32, u64) = (0x04BD_5550, 0x7463_9FCA_8E43_717C);
        pub const NETWORK_RESURRECT_LOCAL_PLAYER: (u32, u64) = (0x04C1_5360, 0x557C_5304_15DC_3B61);
        pub const SET_ENTITY_INVINCIBLE: (u32, u64) = (0x03C1_4370, 0x3BD9_0347_5A3C_78C9);
    }

    /// Assumed (Entity) -> int. DESCONHECIDO until measured; candidate `catalogue::GET_ENTITY_HEALTH`.
    pub const GET_ENTITY_HEALTH: Option<u32> = None;
    /// Assumed (Entity) -> int. DESCONHECIDO; candidate `catalogue::GET_ENTITY_MAX_HEALTH`.
    pub const GET_ENTITY_MAX_HEALTH: Option<u32> = None;
    /// Raw health value at which the game considers the ped dead. DESCONHECIDO (step 2 of the recipe).
    pub const HEALTH_DEAD_AT: Option<i32> = None;
    /// Would apply the server's health to the local ped (and kill it when the server says dead).
    /// Arguments DESCONHECIDOS; candidate `catalogue::SET_ENTITY_HEALTH`. No code calls it.
    pub const SET_ENTITY_HEALTH: Option<u32> = None;
    /// Assumed (Ped) -> int, 0..=server `maxArmor` scale not known. DESCONHECIDO; candidate `catalogue::GET_PED_TOTAL_ARMOUR`.
    pub const GET_PED_ARMOUR: Option<u32> = None;
    /// Arguments DESCONHECIDOS; candidate `catalogue::SET_PED_ARMOUR`. No code calls it.
    pub const SET_PED_ARMOUR: Option<u32> = None;
    /// Weapon in hand. DESCONHECIDO: arguments, and whether the value is 32 or 64 bits (the wire has 32).
    /// Candidates `catalogue::GET_SELECTED_PED_WEAPON` / `GET_CURRENT_PED_WEAPON`. No code calls it.
    pub const GET_SELECTED_PED_WEAPON: Option<u32> = None;
    /// Shot detection. DESCONHECIDO; candidate `catalogue::IS_PED_SHOOTING`. No code calls it.
    pub const IS_PED_SHOOTING: Option<u32> = None;
    /// Which entity the player aims at. DESCONHECIDO; without it a shot cannot name a target. No code calls it.
    pub const GET_ENTITY_PLAYER_IS_FREE_AIMING_AT: Option<u32> = None;
    /// Revive the local ped on the server's respawn. DESCONHECIDO; candidates `catalogue::RESURRECT_PED` /
    /// `NETWORK_RESURRECT_LOCAL_PLAYER`. Until then the game's own respawn brings the ped back. No code calls it.
    pub const RESURRECT_LOCAL: Option<u32> = None;

    /// True when the client can read health in the server's scale.
    pub const fn health_readable() -> bool {
        GET_ENTITY_HEALTH.is_some() && GET_ENTITY_MAX_HEALTH.is_some() && HEALTH_DEAD_AT.is_some()
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::game::BUILD;

        #[test]
        fn catalogue_rvas_are_in_the_code_section_and_nothing_unmeasured_is_on() {
            let all = [
                catalogue::GET_ENTITY_HEALTH,
                catalogue::GET_ENTITY_MAX_HEALTH,
                catalogue::SET_ENTITY_HEALTH,
                catalogue::GET_PED_TOTAL_ARMOUR,
                catalogue::SET_PED_ARMOUR,
                catalogue::GET_SELECTED_PED_WEAPON,
                catalogue::GET_CURRENT_PED_WEAPON,
                catalogue::IS_PED_SHOOTING,
                catalogue::GET_ENTITY_PLAYER_IS_FREE_AIMING_AT,
                catalogue::GET_PED_LAST_WEAPON_IMPACT_COORD,
                catalogue::GET_PED_LAST_DAMAGE_BONE,
                catalogue::APPLY_DAMAGE_TO_PED,
                catalogue::RESURRECT_PED,
                catalogue::NETWORK_RESURRECT_LOCAL_PLAYER,
                catalogue::SET_ENTITY_INVINCIBLE,
            ];
            for (i, (rva, hash)) in all.iter().enumerate() {
                assert!(*rva >= BUILD.text_rva.0 && *rva < BUILD.text_rva.1, "entry {i}");
                assert!(*hash != 0 && all.iter().filter(|(r, h)| r == rva || h == hash).count() == 1, "entry {i} repeated");
            }
            // Flip these only together with a dated [runtime] note on the constant (see the recipe).
            let switches = [
                GET_ENTITY_HEALTH,
                GET_ENTITY_MAX_HEALTH,
                SET_ENTITY_HEALTH,
                GET_PED_ARMOUR,
                SET_PED_ARMOUR,
                GET_SELECTED_PED_WEAPON,
                IS_PED_SHOOTING,
                GET_ENTITY_PLAYER_IS_FREE_AIMING_AT,
                RESURRECT_LOCAL,
            ];
            assert!(switches.iter().all(Option::is_none) && HEALTH_DEAD_AT.is_none() && !health_readable());
        }
    }
}
