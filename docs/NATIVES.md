# Nativas do jogo disponíveis para client_script (gerado)

Gerado por `multiplayer/tools/gen_natives.py` a partir de `crates/client/src/game.rs` + catálogo VISE 1.0.2.1.
Só existem as nativas que o projeto já mediu. Qualquer outro hash devolve erro claro.

Nível 1: liberada com `scripts_natives = 1` (ou 2) no `sixm.ini`. Nível 2: só com `scripts_natives = 2`. Nível 0: nunca.

| Nativa | Hash | Nível | Observação |
|---|---|---|---|
| `INVENTORY::_ADD_INVENTORY_ITEM_TO_PED` | `0xCB938A84ADA7AA53` | 0 | coleção de roupas: ciclo de vida próprio |
| `PLAYER::_CHANGE_PLAYER_TO_PED` | `0x0AB768C90340657C` | 0 | troca o personagem do jogador (módulo modelo) |
| `MISC::_CONTINUE_STORY_MODE` | `0x5A927AB28C7653A7` | 0 | muda o modo de jogo |
| `MISC::_COPY_PED_OUTFIT_TO_COLLECTION` | `0xB50C7619AE6B8700` | 0 | coleção de roupas: ciclo de vida próprio |
| `PED::_CREATE_PED_OUTFIT_VARIANT` | `0x84FAC91ED5FE7B56` | 0 | cria ped: tarefa assíncrona |
| `PED::_CREATE_PED_WITH_FLAGS` | `0x0565F19B487129C6` | 0 | cria ped: tarefa assíncrona que precisa ser fixada (crash se não for) |
| `PED::DELETE_PED` | `0x066C9A3A33F10EBF` | 0 | usa o handler do script chamador, nulo no nosso gancho |
| `ENTITY::DOES_ENTITY_EXIST` | `0xD1F0E9882BD42914` | 1 | chamada no jogo ([runtime] em game.rs) |
| `MISC::_FETCH_OUTFIT_COLLECTION_KITS_ASYNC` | `0x7CB2C44217AD78A0` | 0 | assíncrona com token |
| `PED::GET_CLOSEST_PED` | `0x58807E9B3CC54789` | 0 | escreve num ponteiro de saída |
| `ENTITY::GET_ENTITY_COORDS` | `0x6C660BB25792A0F9` | 1 | chamada no jogo ([runtime] em game.rs) |
| `ENTITY::GET_ENTITY_HEADING` | `0x91D0AAF83DCF226A` | 1 | chamada no jogo ([runtime] em game.rs) |
| `ENTITY::GET_ENTITY_MODEL` | `0x6DEF2C9A2589560C` | 2 | só conferida no arquivo |
| `DLC::GET_IS_INITIAL_LOADING_SCREEN_ACTIVE` | `0x24BA3073F323F757` | 2 | só conferida no arquivo |
| `DLC::GET_IS_LOADING_SCREEN_ACTIVE` | `0x6F9A64F38E2B40A7` | 2 | só conferida no arquivo |
| `GRAPHICS::GET_SCREEN_COORD_FROM_WORLD_COORD` | `0x3374F13934AF2850` | 0 | formato de resultado próprio (use pelo módulo look) |
| `STREAMING::HAS_MODEL_LOADED` | `0x622A2E49ED7C4747` | 2 | só conferida no arquivo |
| `MISC::_INSERT_OUTFIT_COLLECTION_ITEM` | `0x702229C7017811F7` | 0 | coleção de roupas: ciclo de vida próprio |
| `ANIMSCENE::_IS_CUTSCENE_PLAYING` | `0x5729033625EDA6F2` | 2 | só conferida no arquivo |
| `ENTITY::IS_ENTITY_DEAD` | `0x18AFB44582A4E077` | 1 | chamada no jogo ([runtime] em game.rs) |
| `MISC::_IS_FIRST_GAME_SESSION` | `0x16EB5DC7B31C08F6` | 2 | só conferida no arquivo |
| `STREAMING::IS_LOAD_SCENE_LOADED` | `0xA3F8F868F6F608E4` | 2 | só conferida no arquivo |
| `STREAMING::IS_MODEL_A_PED` | `0x292E82253C0F6216` | 2 | só conferida no arquivo |
| `STREAMING::IS_MODEL_VALID` | `0xF848F103C6D37271` | 2 | só conferida no arquivo |
| `PED::IS_PED_HUMAN` | `0x566D8862467FF9E2` | 1 | chamada no jogo ([runtime] em game.rs) |
| `PED::IS_PED_IN_ANY_VEHICLE` | `0xE2DA35F466854298` | 1 | chamada no jogo ([runtime] em game.rs) |
| `STREAMING::IS_PLAYER_SWITCH_IN_PROGRESS` | `0xAD6886E212DF34E0` | 2 | só conferida no arquivo |
| `CAMERA::IS_SCREEN_FADED_IN` | `0x0430B50DC8065BD9` | 2 | só conferida no arquivo |
| `CAMERA::IS_SCREEN_FADED_OUT` | `0x20D007B80AB8D37F` | 2 | só conferida no arquivo |
| `PLAYER::PLAYER_PED_ID` | `0x6471F11FF69D8A77` | 1 | chamada no jogo ([runtime] em game.rs) |
| `MISC::_RELEASE_OUTFIT_COLLECTION` | `0x8D7FC24751107432` | 0 | coleção de roupas: ciclo de vida próprio |
| `STREAMING::REQUEST_MODEL` | `0x9DB903CF05D701C5` | 2 | só conferida no arquivo |
| `MISC::_REQUEST_OUTFIT_COLLECTION` | `0xF3C87E2F9F2FF6B1` | 0 | coleção de roupas: ciclo de vida próprio |
| `PED::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS` | `0x9268240B607556B2` | 1 | chamada no jogo ([runtime] em game.rs) |
| `ENTITY::SET_ENTITY_ALPHA` | `0xE2618458F20896D4` | 2 | só conferida no arquivo |
| `ENTITY::SET_ENTITY_AS_MISSION_ENTITY` | `0xF7D1A79123E63D77` | 0 | derrubou o jogo num ped criado |
| `ENTITY::_SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED` | `0x15BCF836160842C5` | 2 | só conferida no arquivo |
| `ENTITY::_SET_ENTITY_COORDS_NO_OFFSET_DEFERRED` | `0x8A3BB2FCB3507760` | 1 | chamada no jogo ([runtime] em game.rs) |
| `ENTITY::SET_ENTITY_VISIBLE` | `0x37B27ED0E86B4B03` | 2 | só conferida no arquivo |
| `PED::SET_PED_KEEP_TASK` | `0xF043FD1068E2C789` | 2 | só conferida no arquivo |
| `SCRIPT::SHUTDOWN_LOADING_SCREEN` | `0x7779252003E86281` | 0 | efeito no jogo não observado |
| `MISC::_START_NEW_STORY_MODE` | `0x0AA7656EB23C0C68` | 0 | muda o modo de jogo |
| `STREAMING::STOP_PLAYER_SWITCH` | `0xF96536DD12A0B022` | 0 | efeito no jogo não observado |
| `TASK::TASK_GO_STRAIGHT_TO_COORD` | `0xB0E190742894A84B` | 0 | recebe struct de 80 bytes |
