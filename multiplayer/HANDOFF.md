# 6M handoff (2026-12-14)

## Request
The two authors want their own FiveM-style multiplayer ("6M") for GTA VI running under VODKA/larp:
dedicated server, server list launcher, 32 to 64 players, players enter the map directly (no story,
no cutscenes), written by them (not a fork of VI:MP / ReVIvedMP), portable to a native PC release later.
Keep game restarts to a minimum.

## Machine and build
- Game: `<game folder>\game_scarlett_master.exe`
  version 1.0.2.1, SHA-256 e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993,
  BLAKE3 b99f876b74d4a77f..., PE timestamp 0x6AF783D4, SizeOfImage 0xB06D000.
- Layer: `%LOCALAPPDATA%\VODKA` (vodka.exe). Mods are DLLs in `VODKA\mods`, loaded with
  LoadLibraryW before the game image is mapped; the game image is found by PE id.
- In `VODKA\mods`: `sixm_client.dll` (current build, with script hook and console), `sixm.ini`,
  `sixm-server.exe`, `sixm-cmd.txt` (console input), `sixm-out-<n>.txt/.bin` (console output), `sixm-client.log`.
- The DLL cannot be replaced while the game runs (file locked). Close the game before swapping it.
- Console: write one line `<seq> <command>` to `sixm-cmd.txt`; sequence numbers must increase.

## Measured (see crates/client/src/game.rs for provenance of every value)
- Local player global, ped pool, ECS component tables: RVAs from the Vodka source, confirmed live.
- Position f32 xyz at component 0x32 +0x70; forward vector at +0x50; z up. Confirmed live (boat run).
- Ped pool: element 0x100, capacity read as 600, used 147 (one dump).
- Writing the position field of an ambient ped does not move it.
- Native call frame {args*, result*, i32 argc}; handlers by RVA from the VISE catalogue; all 6829 handlers
  in the user's file embed the catalogued hash. Script interpreter entry RVA 0x03DE2550 hooked live without a crash.
- Live native calls that worked: PLAYER_PED_ID, GET_ENTITY_COORDS, _SET_ENTITY_COORDS_NO_OFFSET_DEFERRED (moved the player).

## Built and tested
- `cargo test --release`: 37 tests, exit 0. `cargo zigbuild --release -p sixm-client -p sixm-server --target x86_64-pc-windows-gnu`: exit 0.
- Server load test (Linux loopback): 64 bots, 1-2% CPU, no loss.
- Scale work (2026-12-14, loopback only, nothing in game): Rust server 64 bots together 259 -> 73 kbit/s per bot
  (crowd budget + i16 relative positions), interpolation buffer `proto::interp` mean error 9 cm / p95 15 cm at 5 m/s;
  C++ `leonida-server` 64 bots together 256 -> 181 kbps per bot with the adaptive rate (`rateBudget`), drawn-lag p95
  556 -> 310 ms. Tables in multiplayer/README.md and online/README.md. The in-game puppets do not use `proto::interp` yet.
- In game: client loads, reads position/heading, connected to the local server (first run), console works, natives work.
- Not verified: second run did not log "connected" (server window may have been closed); Windows server under load.

## Puppet milestone (2026-12-14, free roam, server in mirror test mode)
- With `puppets = 1` the client took a human ambient ped (GET_CLOSEST_PED probes + IS_PED_HUMAN / IS_ENTITY_DEAD /
  IS_PED_IN_ANY_VEHICLE) and held it at the mirrored position 4 m from the local player with
  _SET_ENTITY_COORDS_NO_OFFSET_DEFERRED at 20 Hz: 373+ moves, GET_ENTITY_COORDS read back the target exactly,
  and a screenshot from the player shows a person standing there. An earlier run did the same with a bird.
- Seen in the same run and not explained: the first ped taken stopped existing after 9 moves; the client logged
  "server went silent; reconnecting" once and recovered by itself.
- Not done for puppets: heading, walking animation, releasing the ped when the remote player leaves, vehicles.

## Two servers in this repository
`online/` (C++, by the launcher's author: delta snapshots, chat, launcher integration, `IGameAdapter`) and
`multiplayer/crates/server` (Rust). They use different protocols. The in-game client here speaks only the Rust one.
Decision (2026-12-14): the in-game client moves to the `online/` protocol; the Rust server stays only until that is
confirmed in the game. Done so far: `crates/client/src/lv.rs` implements the protocol (Hello/Welcome/State/delta
Snapshot/Chat ack/Bye), `link.rs` hides which server is used, `sixm.ini` selects it with `protocol = lv|sixm`
(default lv). `cargo test` runs the client against the real `leonida-server` when `./build-linux.sh` was run:
two clients see each other, and `sixm-ghost` (a fake second player that follows the real one) stays 4 m away.
Not yet run in the game with this protocol.

## Not done
1. Create a ped for a remote player. References: VISE `core/src/ped_spawn.cpp` and `profiles/1.0.2.1.json`
   (`ped_spawn.locate` patterns for pin_task / unpin_task). REQUEST_MODEL, then _CREATE_PED_OUTFIT (13 cells,
   RVA 0x04BC8DC0), then pin the returned task object; an unpinned task crashed for them. A model hash can
   come from GET_ENTITY_MODEL(player). Needs a new DLL (the console can only call one-argument handlers).
2. Drive that ped from server snapshots with _SET_ENTITY_COORDS_NO_OFFSET_DEFERRED each tick (interpolated).
3. Enter the map without the story (how the game starts a session: not investigated).
4. Reliable channel, delta compression, master server, launcher page, integration with the launcher in this repository.
5. "Skip all missions" key: no known game function; public research reports crashes when skipping. Declined for now.

## Next verifiable step
Implement ped creation in the client (item 1), swap the DLL with the game closed, then from the console create one
ped 3 m from the player and confirm it appears and survives 60 s.

## 2026-12-14 13:28 — lv path confirmed in game
Measured from `sixm-client.log` (client v8, `leonida-server.exe` on 127.0.0.1:30121, `sixm-ghost.exe --offset 4`) plus the user's "foi":
- Connected as player 2, protocol lv, 30 snapshots/s; saw remote "Fantasma".
- Puppet: human ped taken at 102.8 s, 1565+ moves, readback equals target within ~1–5 m while moving, exact when still.
- Open issues seen in this run:
  - 5 s after the first connect the server kicked the client: "Movimento inválido (velocidade acima do permitido)". The client reconnected by itself. Cause not yet confirmed (probably the position jump when the save finishes loading).
  - 55 s passed before a usable person was found (46 attempts, mostly "6 empty spots"). Borrowing ambient peds depends on people being nearby; real ped creation is still the fix.
  - The ghost's first position was a stale one (-2782,-2094), 180 m away, before it started following.

## 2026-12-14 13:40 — ped creation written, NOT run in game
- New: `crates/client/src/spawn.rs` (token search, argument cells, pin), `game::spawn` (values + provenance), puppet state machine (`spawn = 1` in `sixm.ini`), console command `<seq> spawn` (test player 2 m from the local player for 60 s, no server needed).
- Flow: GET_ENTITY_MODEL(local ped) -> REQUEST_MODEL -> `_CREATE_PED_OUTFIT_VARIANT` (14 cells, last = ped task token of the running script program) -> pin the returned task -> poll GET_CLOSEST_PED (5 m) for a ped with the same model -> visible, alpha 255, mission entity. Falls back to borrowing an ambient ped after 5 s without a token or 10 s without the ped.
- Checked on the user's executable (static): pin helper pattern matches once at RVA 0x0381A110; unpin at 0x0205D410; the variant handler reads cells 0..13; handler hashes of the natives used match.
- Taken from the VISE source, not measured by us: program layout offsets (0x144/0x148, 24-byte range entries, records at module+0x30, stride 136, hash at +0x10), vtable slot 0x20, task type hash, the constant argument cells.
- Known gaps: pinned holders are never released (limit 32 created peds per session); no fault guard around game calls (a wrong value crashes the game); a ped requested for a player who leaves before it arrives is not deleted.
- Next verifiable step: game closed -> copy `bin/sixm_client.dll` and set `spawn = 1`; in game write `36 spawn` to `sixm-cmd.txt` and read `sixm-client.log` for "the game accepted the request" and "new ped ... is in the world".

## 2026-12-14 13:45 — first in-game run of ped creation (client v9)
- No crash. GET_ENTITY_MODEL(local ped) returned 0xfbf1dae41545b75d. No ped was created: "no running script could create a ped within 5 s"; the client fell back to borrowing.
- Measured through the console on one script thread (0x134462910): vtable at image+0x6560430; frame stack base at thread+0x40, current frame at +0x48, frames 0x38 bytes growing upward, frame+8 = program; the program's type table matched the VISE layout (1 range, 1451 records, sorted hashes) and did NOT contain the ped task type hash. So only some scripts can create peds; which ones run in free roam is not known yet.
- v10 changes: program taken from the interpreter's own argument (not TLS); waits 15 s; logs how many distinct script programs were seen, how many have the token, and whether the thread pointer in TLS equals the interpreter argument (the pin helper needs it); creation is skipped when TLS has no thread pointer.
- Server kick "Movimento inválido" reproduced twice, 5 s after the first connect. Reading `online/server/server.cpp`: a move longer than maxSpeed*dt+5 is ignored and the stored position stays old, so every following packet is a violation and the client is removed after 60. Client now sets flags bit 1 (teleport) for 10 packets after a jump. Not yet confirmed in game.

## 2026-12-14 13:55 — second run (client v10) and the TLS finding
- No crash, no server kick this time (jump flag in place; one run only).
- Survey over 15 s: 10 distinct script programs seen, 9 contain the ped task type. Thread pointer at TLS slot 0 +0x1478: empty on all 37896 ticks.
- Cause, measured live: VODKA maps the game as a DLL, so the game's TLS block is not slot 0. The load at RVA 0x3DE25C7 reads `E8 34 DA 20 FC 0F 1F 40 00` in the running game (a call to image base - 0x10000), and the 17 bytes there are the rax thunk `mov rax, gs:[0x58]; lea rax, [rax+0x78]; ret` (bytes 65488b042558000000488d8078000000c3), i.e. slot 15 on this run. Matches `larp-loader/src/tls.rs`.
- v11: `spawn::title_tls_slot` reads the slot from that rewritten instruction; creation only proceeds when TLS thread == interpreter argument and the collector pointer is set.

## 2026-12-14 14:00 — loader + reloadable client (v12), NOT run in game
- User complaint: too many game restarts. New crate `crates/loader` (shipped as `sixm_client.dll`) copies `sixm-core.bin` to `sixm-core-run-<pid>-<n>.bin`, loads it and calls its export `sixm_run(n)`. Console command `<seq> reload` makes the client remove its script hook and return 1; the loader then loads the newest `sixm-core.bin`. Old copies are never unloaded.
- Not carried over a reload: puppets held by the old client (a created ped stays in the world, a borrowed one stays where it was), pinned-holder count (each copy has its own 32).
- Checked: both DLLs build (exit 0); `sixm_run` is in the export table of the client DLL. The loader could not be executed here (no Windows); first real run is in the game.
- `build-windows.sh` fills `bin/`.

## 2026-12-14 13:58 — first real creation (v12): accepted, then crash
- Loader worked: log line "load 0, built v12".
- Log: "the game accepted the request (token 3521, task 0x1302949c8, pin handle 0xb0003c92; ... game TLS slot 16; thread pointer in TLS: same 29 / different 0 / empty 0)". So token search, TLS slot lookup, the create native and the pin helper all ran.
- About 0.5 s later the game crashed: `crashes.log` 0xC0000005 read 0x0 at image+0x1852C69, called from image+0x3C12F42 (inside SET_ENTITY_AS_MISSION_ENTITY), called from sixm-core. Disassembly: that function gets "the calling script's handler" (0x140A54D90) in r14 and dereferences it when the entity already has a script owner; the handler is null in our hook. Ambient peds have no owner, which is why the same call was fine on borrowed peds.
- v13: created peds are not passed to SET_ENTITY_AS_MISSION_ENTITY, SET_BLOCKING_OF_NON_TEMPORARY_EVENTS or DELETE_PED; a ped is adopted only after two sightings 0.5 s apart; when its player leaves it is hidden and kept as a spare for the next player.
- Whether the created ped was visible before the crash is not known (the user reported only the crash).

## 2026-12-14 14:03 — ped creation works in game (v13)
- Log: request accepted at 85.14 s (token 3521, pin handle 0xb0003ed2, TLS slot 16), "new ped 0x1df21bf14e4462d8:0x200de6b206797 is in the world" 1.0 s later, then held at the target for 280+ deferred moves with readback == target, no crash. Model = the local player's (0xfbf1dae41545b75d).
- Visual confirmation by the user: pending at the time of writing.

## 2026-12-14 14:07 — seen by the user; live reload works; heading added (v14)
- User screenshot: a clone of the player model (default outfit) standing behind his character. With `6M-teste.bat` running he reported the clone follows, sliding. So created ped + friend's server + ghost works end to end.
- Live reload confirmed: `52 reload` -> "script hook removed", loader log "client 0 asked for a reload", new log header "load 1, built v14", reconnected and hooked again within 0.5 s, game kept running.
- Known flaw seen in that reload: the new client asked for a ped and then adopted the OLD client's ped (same model, within 5 m), so one extra clone is probably left standing there. Fix idea: ignore same-model peds that were already near the spot before the request.
- v14 moves puppets with `_SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED` (heading from the direction of travel) and reads GET_ENTITY_HEADING back. While standing: sent 0, read 0. Turning while moving: not yet observed.
- Earlier experiment (inconclusive): SET_ENTITY_HEADING 0 then 90 on the puppet both left the memory forward vector at atan2 = 90, while the puppet was being moved 20 times a second by the coords-only call.

## 2026-12-14 14:12 — walking with a game task works (v15)
- `walk = 1`: `motion::decide` chooses teleport / walk / stay; walking uses TASK_GO_STRAIGHT_TO_COORD (packed 80-byte struct decoded from the callee at RVA 0x044E7260; see `motion::go_straight_args`), renewed at most every 400 ms.
- In game after `53 reload`: 24 walk tasks in 20 s, 0 jumps, readback within ~2 m of the moving target, no crash. Reload adopted a NEW ped this time (the same-model ped already standing there is now ignored).
- GET_ENTITY_HEADING returned 0..5.x: radians. v14 had sent degrees to the coords-and-heading call; v16 sends radians (built, not yet loaded in the game).
- Not yet confirmed by the user's eyes: that the legs animate and the clone turns.

## 2026-12-14 14:16 — user confirms walking; tuning (v17)
- User: "agora sim ele segue", but the clone jumps forward when it falls a little behind. Log of v15: remote at ~3.5 m/s, puppet 3-7 m behind at ratio 1-2, 7 jumps in 40 s (threshold was 8 m).
- v17: jump only beyond 20 m (or remote faster than 9 m/s); gait steps up earlier (run above 1.8 m/s, sprint above 3.0, +1 level at 2 m lag, +1 at 6 m); goal 1.0 s ahead of the remote; a task is repeated only when the gait changed, the goal moved 1.5 m or 2 s passed.

## 2026-12-14 14:14 — second crash, same function (while loading v17)
- `crashes.log`: again read 0x0 at image+0x1852C69 from SET_ENTITY_AS_MISSION_ENTITY (image+0x3C12F42), called from sixm-core (load 3).
- Sequence from the client log: after the reload the new ped was requested and accepted, but never adopted (the clone left by the previous client was the closest same-model ped and is ignored, so the look-up kept returning it); after 10 s the client fell back to borrowing an ambient ped, GET_CLOSEST_PED returned a leftover clone (script-owned), and the borrow path called SET_ENTITY_AS_MISSION_ENTITY on it.
- v18: SET_ENTITY_AS_MISSION_ENTITY is not called anywhere any more; the borrow path rejects peds with the local player's model; created peds are handed over a reload through `sixm-peds.txt` (pid + handles) and reused, so reloads no longer leave stray clones.
- Still open: if another same-model ped stands closer to the spawn point than the new one, the new one is not found (GET_CLOSEST_PED returns only one ped).

## 2026-12-14 14:30 — "6M opens the game by itself" (user request: turn VODKA into 6M, code stays open)
User: "ja q o vodka e open source ... a gnt usa o vodka de source modifica pra virar o sixm e a gnt deixa o codigo aberto". He wants to open 6M and land in the server without seeing VODKA.

Measured / read:
- VODKA source at tag v0.7.2 (`/home/claude/ref/vodka` in the cloud workspace): GPL-3.0-or-later; binary `vodka` in `apps/larp`; Tauri launcher in `launcher/`; build needs MSVC, Windows SDK and DXC (`apps/larp/build.rs` compiles `shaders/replace/*.hlsl` with dxc into `target/shader-replace`).
- Build attempt from Linux (`cargo xwin build --release -p larp --target x86_64-pc-windows-msvc`): exit 101. Two causes: (1) clang-cl 18 vs MSVC STL wanting Clang 19 (fixable with a define or newer clang); (2) no DXC: downloads from github.com/microsoft/DirectXShaderCompiler and from github.com/skuza-oss/vodka releases are refused by this workspace's network policy (HTTP 403). So a rebuilt VODKA cannot be produced in this workspace as it is.
- `vodka-launcher.exe --play` ("quick play", `launcher/src-tauri/src/quick_play.rs`, added in 0.7.2 per CHANGELOG) starts the game with the saved settings and shows no window unless the start fails. The user has 0.7.1 installed (0.7.3 offered by the updater).
- The Vodka launcher turns its settings into many environment variables for `vodka.exe` (`launcher/src-tauri/src/process/environment.rs`); starting `vodka.exe run ... --execute` by hand would skip them.
- The repository's C++ launcher runs `manifest.executable` with `launchArgs` (`-online -connect {host}:{port} -name {player} -gamepath {gamepath}`), after downloading a client package from a hosted manifest (URL not set up yet).

Built now: `crates/play` -> `bin/sixm-play.exe`. It accepts exactly those launcher arguments, writes server/name into `mods\sixm.ini` (other lines kept), and starts `vodka-launcher.exe --play`. Not run on Windows yet. It is the piece the C++ launcher's manifest should name as `executable`.

Open decisions / next steps:
- A real rebrand (exe name, window title, icon, no VODKA updater) needs a rebuilt VODKA. Proposed: keep VODKA as upstream at a pinned tag plus a small patch set in this repo, built by GitHub Actions on windows-latest (has MSVC + Windows SDK with dxc.exe). Needs the user's OK (adds a workflow to the shared repo).
- User must update VODKA to 0.7.2+ for quick play. Our client has only been run on 0.7.1.

## 2026-12-14 14:45 — invisible clone (v18) and fix (v20)
- User: the clone is invisible; he can pick up its dead body. Cause (by reading, matches vi-natives' note that SET_ENTITY_VISIBLE keeps a request map keyed by the calling script): the spare was hidden with SET_ENTITY_VISIBLE(false) from one script's tick and "shown" from another's.
- v20: spares are hidden with SET_ENTITY_ALPHA 0 only; a reused spare gets "visible + alpha 255" on 200 consecutive ticks (reaches the script that hid it); a dead puppet is dropped and a new ped is created; dead spares are not reused. Loaded with `55 reload`; result not yet reported.
- Also in this session: `port/` + `.github/workflows/6m-port.yml` (VODKA v0.7.2 + patches built on GitHub Actions); first run 49410134036 in progress at the time of writing.

## 2026-12-14 15:00 — first 6M build on GitHub succeeded
- Run 49410134036 of `.github/workflows/6m-port.yml`: all steps green (VODKA v0.7.2 + `port/patches/0001`, VODKA's own `build-release.ps1 -SkipInstaller`, multiplayer files added). Artifact `6M-windows`, 65 MB: `vodka.exe`, `vodka-launcher.exe`, `sixm-play.exe`, `mods/` (loader, core, ini), 182 shader files, licence and LEIA-ME.
- Checked in the artifact: `vodka-launcher.exe` contains the UTF-16 string "6M" and the 6M repository name. Not run on Windows yet.
- A second run (49412231253) started by a push to `multiplayer/bin` was cancelled; the workflow no longer triggers on that path.

## 2026-12-14 15:05 — 6M build installed on the user's PC (not opened yet)
- With the user's OK ("fechei" after the question): backup of the 0.7.1 `vodka.exe` (28,335,616 bytes) and `vodka-launcher.exe` (15,437,824) in `C:\Users\Oliveira\AppData\Local\VODKA\backup-vodka-0.7.1\`; then the artifact's `vodka.exe` (30,080,000), `vodka-launcher.exe` (18,304,000), all 182 `shader-replace` files, `LEIA-ME-6M.txt`, `LICENSE-VODKA.txt` written into the VODKA folder. Sizes checked by listing.
- Files of 0.7.1 that 0.7.2 no longer ships were left in `shader-replace` (this channel cannot delete); VODKA has its own retired-shader list (`crates/larp-gpu/src/retired_shaders.rs`).
- To undo: copy the two files from `backup-vodka-0.7.1` back over the ones in the VODKA folder.
- Next verifiable step: user opens `vodka-launcher.exe` (window should say 6M), then `sixm-play.exe` (game should start without the launcher window and connect).

## 2026-12-14 15:12 — the 6M build runs on the user's PC
- User ran `sixm-play.exe`: "abriu sim, direto". `sixm-play.log`: "ok: started VODKA quick play ...". `sixm-client.log` (new session): host image id 6b2070c1-45f0000 (the exe built by our workflow, different from 0.7.1's 6b1f3747-4444000), game image found, client v20 loaded with the ini settings. So: GitHub-built VODKA 0.7.2 + patches starts the game through quick play with our mod loaded.
- Not yet confirmed in this session: connection + clone in the new build; the launcher window showing "6M".

## 2026-12-14 15:20 — menu (the repo's C++ launcher) wired to the game
- User: opening `sixm-play.exe` goes straight into the game; he wants a FiveM-like menu, pick a server, then a custom loading screen while GTA loads.
- `hosting/` (new): `manifest.json` (client = `cliente/sixm-play.exe`), `gamecheck.json` (game exe, size + SHA-256), served by raw.githubusercontent.com (HTTP 200 checked). `launcher.config.json` now points at them and has a second server entry for the local test (127.0.0.1:30121).
- On the user's PC: `C:\Users\Oliveira\AppData\Local\VODKA\6M-launcher\6M.exe` (= `LeonidaVI-Online.exe` from build run 49414513173, unchanged) and a `launcher.config.json` with `game.path` set to his game folder. Not opened yet.
- Not built: custom loading screen; the launcher still says "Leonida VI Online" (the friend's branding, not changed).
- User also reported the name "americas" showing in the game; source not identified (VODKA's gamertag constant is "Player"; he imported a save pack earlier).

## 2026-12-14 15:25 — launcher redesigned and renamed 6M (friend's C++ launcher, src/)
- Approved design: claude.ai canvas "6M launcher - opções de design" (FiveM layout, user's city photo, translucent panels, Barlow / Barlow Condensed, pink accent #ff5fa2).
- Code: `res/fundo.jpg` (user's photo) as RCDATA 110, decoded with WIC into a D3D11 texture (`art::loadBackground/drawBackground`); Barlow fonts replace Inter in resources 101-105 (OFL licence in `res/Barlow-LICENSE.txt`); new `pageHome` (Jogar, Favoritos/Histórico/Por IP, featured server, Modo história, Meu servidor, 4 shortcuts, Novidades); header restyled; exe renamed `6M.exe` (CMake OUTPUT_NAME, build.yml, build-mingw.sh, app.rc strings).
- New `Page::Loading`: after a successful Conectar the window maximizes and stays on top, shows the server name, description, players, and a 4-step bar driven by `%LOCALAPPDATA%\VODKA\mods\sixm-client.log` ("game image found" / "local player position available" / "connected to"); on connection it un-tops and minimizes; Cancelar or 20 min also exit.
- Marked not done: "Modo história" and "Meu servidor" tiles only show a toast saying they are not ready.
- Build: GitHub Actions run (MSVC) success; also linked locally with zig (x86_64-windows-gnu). Never rendered on Windows by me.
- On the user's PC: `...\VODKA\6M-launcher\6M-novo.exe` (the old 6M.exe was open).

## 2026-12-14 — direct map entry: module `entrada` (off by default, never run in the game)
- `crates/client/src/entrada.rs` (decision logic, unit-tested), `win.rs::entry_tick`, `game::entry` (10 catalogue RVAs, none called by us yet). `sixm.ini`: `entrada = 0|1|2` (default 0), `entrada_pos = x, y, z`.
- 1 = only reads state natives (loading screen, cutscene, fade, player switch) every 500 ms and logs changes; 2 = also SHUTDOWN_LOADING_SCREEN, STOP_PLAYER_SWITCH and one teleport with the measured deferred-coords native.
- UNKNOWN, no code: starting without a save/menu, stopping a cutscene, fade in, SET_PLAYER_CONTROL arguments. Plan and exact measuring recipe (strings, xrefs, breakpoints): `docs/entrada-direta.md`.

## 2026-12-14 — session start read from the executable (`entrada_sessao`, off by default) — measured in the file, NOT tested in the game
- The game executable IS on this machine: `/mnt/user-data/uploads/GTA VI +Executavel by The Fox/game_scarlett_master.exe` (SHA-256 = `hosting/gamecheck.json`). Disassembled with capstone. The game scripts and data files are not here.
- Content starts through deeplinks: `americas://Story000/startContent?MODE=Story000[&NEWGAME]#Code` (builder 0x02AFD3E0, parser 0x02930890, which compares against six literal URIs). joaat lower case: story000 0x5B5EEFFE, mode 0x68155C83, newgame 0x2B57C86D.
- Deeplink manager: pointer at RVA 0x07BB4F18; +0 active request, +8 queued, +0x10 "awaiting" byte (1 = new request refused); request = u32 context, u32 content hash, arg map, string (0x28 bytes). Submit: 0x02931C20 -> 0x02931860 -> 0x0292FE50. Scripts consume it with the `_GET_DEEPLINK_*` natives (not in the exe).
- `_START_NEW_STORY_MODE` (0x03CD9150) and `_CONTINUE_STORY_MODE` (0x03CCF820): `void f()`, no argument read, no result written; they post the story000 deeplink with / without `newgame`. Their call tree does not read the script thread from TLS (+0x1478). They are the only two callers of 0x02931C20.
- Game-mode manager: pointer at RVA 0x0AAE3B70; +0x30/+0x38 mode table (groups of 0x290, hash at 0x10 + i*0x28), +0x40 current mode, +0x44 previous, +0x48 boot mode, +0x70..0x7C request state (values not understood), +0x1B1 "had a save at boot". Request function 0x02AFC890 (`_PROCESS_GAME_MODE_REQUEST(Hash, BOOL)` wraps it).
- Start-up (0x01B6B6B0): save-slot count at RVA 0x09DF77D0 (`SARC%04d`); above 0 -> "continue" URI, 0 -> `&NEWGAME` URI; then requests mode story000. So with no save the game itself asks for a new game. What the scripts show after that is unknown.
- Mode names found by hash: `basic` 0xFF2E93E0, `tools` 0x609AE393, `defaultgamemode` 0x31B22B23 (dev-build start-up branch only; build constant at 0x0694A030 is 1 here). Whether the shipped data has a `basic` mode is unknown.
- Client: `sixm.ini` `entrada_sessao = 0|1|2|3` (default 0). 1 = read both managers + save count from memory every 500 ms, log changes (`sessao: ...`, includes the list of mode hashes). 2 = also call `_START_NEW_STORY_MODE` once when: no player yet, no save, story000 in the table, no active/queued deeplink, awaiting = 0. 3 = same even with saves (back them up). Code: `game::session`, `entrada::SessionPlan`, `win.rs::session_tick`.
- Still unknown: what follows the NEWGAME deeplink (intro, cutscene, first mission), how to skip the landing screen, a controllable player without the first mission. Test order and the exact list of files needed (logs, the `story000`/`gamemodes` scripts, game-mode data, memory dumps): `docs/entrada-direta.md`, "Rodada 2".

## 2026-12-14 — "jogo cru": module `cru` (off by default, never run in the game)
- `crates/client/src/cru.rs` (native table, config, `Plano` decision logic with tests, `vivo` = runs it from the script hook), one line in `hook.rs`, `win.rs` start-up/log glue, `net.rs` keys. `sixm.ini`: `cru = 0|1`, `cru_celular|missoes|blips|hud|eventos|policia|transito = 0|1|2`, `cru_matar = names/hashes`.
- The game executable was available in the cloud workspace this time (same SHA-256). For the 68 natives in `cru::TABELA` the argument cells were read from the handler's disassembly. Every handler writes its own hash with `mov rcx, imm64` (48 B9) on the negative-arg-count path; the client checks that in the live image before the first call.
- [file] RVA 0x00A54D90 (the crash of SET_ENTITY_AS_MISSION_ENTITY) = current thread id (0x04F61E80, TLS +0x1478) -> thread -> `[thread + 0x378]`. Thread id is the u32 at thread+0x348. A 3-level direct-call search flags REMOVE_BLIP, DOES_BLIP_EXIST, _SET_OBJECTIVE_BLIP_ACTIVE, _REQUEST_THREAD_EXIT (and DELETE_PED) with the same pattern; they stay locked.
- Usable now: phone closed when seen open; script survey + TERMINATE_THREAD for names in `cru_matar` (empty by default); objective text cleared; wanted level off; vehicle/ped density 0 every frame. UNKNOWN: blips (no confirmed native at all), which scripts are missions, stopping the phone from opening, cutscenes.
- Table, puppet risk, test order and measuring recipes: `docs/jogo-cru.md`.

## 2026-12-14 — junção dos 17 branches `agente/*` (client v21)

Tudo abaixo está em `main`. Nada foi testado no jogo.
- Juntados: bonecos, veiculos, personagem-dados, entrada-direta (2 rodadas), jogo-cru, escala, chat, contas, admin, combate, resources, base-vrp, lista-servidores, carregamento, personagem-tela, meu-servidor, instalador.
- Decisões da junção: `Msg::Account = 11`, combate renumerado para `Vitals = 12`, `Loadout = 13`, `Shot = 14` (C++ `protocol.h` e Rust `lv.rs`). Hello: `nonce, nome, versão [, licença str8 (pode ser vazia) [, senha str8]]`. Identificador `license:<sha256>` vale para ban/whitelist/grupos. Limite de chat configurável (`chatBurst`, `chatRefillMs` no server.json).
- Verificado depois da junção: `./build-linux.sh` saída 0; `net_tests` 34/0, `script_tests` 14/0, `voice_tests` 5/0, `base6m_tests` 8/0 (rodar da raiz do repo); `cargo test --release` saída 0; `build-windows.sh v21` saída 0.
- Pendências de ligação: launcher não chama `loadOrCreateLicense` nem manda licença/senha/personagem; cliente Rust não manda licença no Hello nem fala `Msg::Account`; base-6m identifica por nome (trocar por `license:`); `loadingScreen` não é enviado pelos servidores; conferir se `sixm-play` acha o VODKA em `{app}\jogo` do instalador; workflow `installer.yml` nunca rodou.
- Primeiro teste no jogo (uma abertura): `entrada_sessao = 1` + `cru = 1` com save normal, mandar `sixm-client.log`; depois o mesmo sem saves (copiar a pasta antes). Ver `docs/entrada-direta.md` e `docs/jogo-cru.md`.

## 2026-12-15 — primeiro teste no jogo depois da junção (client v21→v24)

Medido NO JOGO (build 1.0.2.1, save normal, servidor `server-data/base-6m` local):
- `cru = 1` nível 1 roda sem crash. Polícia: sem procurado ao atirar (confirmado pelo dono). Pedestres somem com `cru_transito = 2` + `_ENABLE_AMBIENT_POPULATION_TYPE(0, 0..3)` + `SET_VEHICLE_POPULATION_BUDGET(0)` (v22). Carros: quase todos somem, ainda passa um ou outro. Celular: `_DESTROY_MOBILE_PHONE_FOR_PED` fecha, mas a cada 250 ms o celular chegava a aparecer na mão e reabria (~1 vez a cada 0,6 s).
- `entrada_sessao = 1`: os offsets do gerenciador de modos batem. Tabela de modos no jogo = `[defaultgamemode 0x31B22B23, story000 0x5B5EEFFE]`; `saves=2`; estado em jogo `[2,3,4,7]`. Não existe modo `basic` nos dados.
- Scripts rodando (hash do thread = joaat do nome, conferido): `regions`, `story000`, `nieauthored` 0x71BD9CF7, `storyhubs` 0x074C5C69, `coppatdown` 0x354022B2, `drivethrumeltdown` 0x5CC8BB14. Sem nome ainda: 0xA84E304A (sempre rodando), 0x6BF9FB5B, 0x8E304CE4, 0xF0E8FC3E.
- Servidor move o jogador: evento `__lv:teleport` aplicado com `SET_ENTITY_COORDS_NO_OFFSET_DEFERRED` no ped local (log `server teleport: moved to -2403.3 -3507.6 9.2`, posição lida depois = igual). `/registrar` enviado por `sixm-cmd.txt` foi aceito pelo base-6m.
- Posição medida usada como `Config.spawn` do base-6m: x=-2403.33 y=-3507.56 z=9.24 heading 246°.
- Reload a quente (`N reload`) continua funcionando com o cru ligado; trocar `sixm-core.bin` com o jogo aberto funciona.

Medido NO ARQUIVO nesta rodada:
- Pedido de modo 0x02AFC890: `cmp edx, 0x31B22B23; jne; int3` — pedir `defaultgamemode` cai num `int3`. NÃO chamar `_PROCESS_GAME_MODE_REQUEST` com esse hash. O caminho "modo vazio" por troca de modo está descartado; entrar sem save continua sendo `story000` + NEWGAME e depois calar os scripts da história.
- `_CLEAR_ALL_AMBIENT_POPULATION_OF_TYPE(tipo 0..3)` (0x044FCF70, núcleo 0x0451BBF0): só marca um byte global de limpeza pendente por tipo.

Mudanças v24 (ainda NÃO vistas no jogo): `_CLEAR_ALL_AMBIENT_POPULATION_OF_TYPE(0..3)` a cada 2 s no nível 2 do trânsito (para os carros que sobram; risco: não se sabe se poupa os bonecos criados por script); celular lido em todo tick; mensagens `chat:addMessage` do servidor entram no histórico do chat (`sixm-chat.txt`).

Cuidado operacional: `device_commit_files` com o mesmo `stagedPath` reescrito logo antes pode mandar a versão ANTIGA do arquivo (aconteceu com o `sixm.ini`: `cru` chegou desligado). Usar nome de arquivo novo a cada envio e reler o arquivo do PC para conferir.

### 2026-12-15 (continuação) — v24 a v26 no jogo
- v24 no jogo: passa "bem pouco carro" (1 perto, 2 ao fundo, dito pelo dono); boneco criado (`N spawn`) ficou 14 s com `_CLEAR_ALL_AMBIENT_POPULATION_OF_TYPE` rodando a cada 2 s (readback igual): a limpeza não apaga ped criado por script. `chat:addMessage` aparece no log ("Base: Bem-vindo de volta, Ian Oliveira (#1)").
- Celular: abre na SETA PARA CIMA do controle (dito pelo dono); com leitura em todo tick ainda sobe e desce. Falta o hash da ação de controle dessa tecla para `DISABLE_CONTROL_ACTION` (0x04BC94F0, células `(int, Hash ação, BOOL)`, 1º int não medido).
- `cru_matar` NÃO encerra nada ainda: `thread+0x348` lê 0; `GET_ID_OF_THIS_THREAD` devolve 0 (filtra por estado/lookup em 0x04F61E80); `[thread+8]+0x348` dá 8/15/18/24, que não aparecem na lista do `SCRIPT_THREAD_ITERATOR_GET_NEXT_THREAD_ID`. Próximo passo: logar os ids da lista ao lado dos hashes e comparar.
- Scripts sem nome vistos: 0xA84E304A (sempre), 0x6BF9FB5B, 0x8E304CE4, 0xF0E8FC3E, 0xD934E3EC, 0xEA6A7C88, 0x9866AF61.

### 2026-12-15 — ligações do lado de fora do jogo (launcher, servidor, base-6m)
Feito (nada disto roda dentro do jogo; nada foi visto no jogo):
- Launcher: cria/lê a licença em `%APPDATA%\LeonidaVIOnline\license.key` (`loadOrCreateLicense`); pergunta a senha quando o `info.json` traz `"password": true` (fica só na memória); conexão direta lê o `info.json` antes. Novos placeholders em `launchArgs`: `{license}`, `{password}`, `{character}`, `{charactername}` (vazio = some com a opção anterior). **O padrão de `launchArgs` não mudou**, porque o `sixm-play` recusa argumentos desconhecidos (teste `-wat`). Para ligar: o `sixm-play`/`lv.rs` precisam aceitar e mandar no Hello/`Msg::Account`; depois acrescentar `"-license","{license}"` etc. no `launcher.config.json`.
- Servidor: `info.json` ganhou `"password"`, `"requireLicense"` e `"loadingScreen"` (do `server.json`: objeto ou URL https). Natives `GetPlayerIdentifiers`, `GetNumPlayerIdentifiers`, `GetPlayerIdentifier(src, i)` (base 0), `GetPlayerIdentifierByType(src, 'license')`; ordem `license:`, `name:`, `ip:`.
- base-6m: chave da conta = `license:<sha256>`; sem licença continua `nome:<nome>`. `Config.migrarPorNome` (padrão true) move o personagem antigo do nome para a licença uma vez; `Config.exigirLicenca` (padrão false).
- `LeonidaClient.exe` (teste): usa a mesma licença sozinho; `-password`, `-license`; F8 `connect ip:porta senha`.
- Testes: `net_tests` 34/0, `script_tests` 16/0 (+info.json, +identificadores), `voice_tests` 5/0, `base6m_tests` 9/0 (+migração e licença), launcher `tests.exe` 16/0 (wine), `cargo test --release` ok.
Não feito nesta rodada: 2 (`lv.rs`), 5 (instalador/VODKA), 6 (chat na tela) e os itens de dentro do jogo (`cru_matar`, celular, entrar sem save).

### 2026-12-15 — item 2: licença, senha e personagem no cliente `lv` (client v27) — NÃO visto no jogo
- `lv.rs`: Hello com `licença str8` e `senha str8` opcionais, na mesma ordem do C++ (`online/net/client.cpp`); licença só vai se tiver o formato `lv1-`+64 hex. `Msg::Account = 11` (rid, op, JSON) nos dois sentidos, confiável com RelAck. `Credentials` não aparece em log (Debug mostra só "set/none").
- `conta.rs` (sem nada de jogo, com testes): licença lida de `%APPDATA%\LeonidaVIOnline\license.key` (o arquivo do launcher); senha lida uma vez de `mods\sixm-senha.txt` e apagada; personagem = `personagem = Nome` no `sixm.ini`. Depois do Welcome: List → Load se existe, senão Create → Load. JSON mínimo próprio (o crate não tem dependências).
- `win.rs`: só a ligação (credenciais no `link::connect`, respostas de conta no laço). Linha nova no `sixm-client.log`: `conta: licença lida|não encontrada, senha sim|não, personagem "..."` e `conta: personagem #N "..." carregado`.
- `sixm-play` aceita `-password` (vai para `mods\sixm-senha.txt`; sem senha apaga um arquivo antigo), `-charname` (vira `personagem` no ini), `-license` e `-character` (aceitos e não usados). `launchArgs` padrão do launcher agora inclui `-password {password} -charname {charactername}` (some quando vazio). `hosting/cliente/sixm-play.exe` e `hosting/manifest.json` atualizados pelo `build-windows.sh v27`.
- Testes: `cargo test --release` ok (lv: Hello opcional e Account; conta: 6; play: 4; `tests/lv_server.rs` contra o servidor C++ de verdade: licença+conta cria na 1ª e carrega na 2ª, sem licença dá erro, senha certa/errada/nenhuma). C++: net 34, script 16, voice 5, base6m 9, launcher 16 (wine).
- Para conferir no jogo: abrir pelo launcher com um personagem escolhido e ver no `sixm-client.log` as linhas `conta:`. Se a licença aparecer como "não encontrada", o jogo está rodando com outro `%APPDATA%` que o launcher.

## Item 5 — instalador acha o VODKA (15/12, cliente v28)

- O instalador (installer/6M.iss) põe o launcher em `{app}` e o VODKA do 6M + sixm-play em `{app}\jogo`
  (padrão `%LOCALAPPDATA%\Programs\6M`). O sixm-play que o launcher baixa (hosting/cliente) fica na pasta
  de instalação do launcher, não em `jogo`, e antes só procurava o VODKA ao lado dele, uma pasta acima e em
  `%LOCALAPPDATA%\VODKA` — não achava.
- Agora: o launcher manda `-vodka {launcherdir}\jogo` (novo placeholder `{launcherdir}` = pasta do 6M.exe;
  está nos launchArgs padrão e no launcher.config.json), e o `find_vodka` do sixm-play também tenta
  `%LOCALAPPDATA%\Programs\6M\jogo` antes de `%LOCALAPPDATA%\VODKA`. `-vodka` apontando para pasta sem VODKA
  cai para os outros candidatos (teste `find_vodka`).
- Testado: testes unitários (sixm-play e launcher). NÃO testado num Windows com o instalador rodado.

## Item 6 — chat na tela do jogo (15/12, cliente v29)

- Não desenha dentro do jogo. `6M-chat.exe` (online/chat/overlay_win.cpp + chat_core.h) é uma janela
  à parte, transparente e sempre por cima, alinhada com a janela do jogo (em cima à esquerda).
  Lê `mods\sixm-chat.txt` (que o cliente já grava) e manda pelo `mods\sixm-cmd.txt`
  ("N say texto" / "N /comando", que o cliente já lê a cada 500 ms). Nada mudou no cliente.
- T abre (só com o jogo em primeiro plano; `-tecla F6` troca), Enter manda, Esc fecha, ↑/↓ repete,
  PageUp/PageDown e roda do mouse rolam, Ctrl+V cola. Mensagem nova aparece 10 s e some.
- O jogo é a janela em primeiro plano cujo programa está na pasta do VODKA ou na do jogo
  (`-gamepath`). Fecha sozinho 60 s depois que o jogo some. Log: `mods\6M-chat.log` (diz qual
  programa estava em primeiro plano e se o Windows deixou o chat pegar o teclado).
- Quem abre: o sixm-play, depois do VODKA, se achar o 6M-chat.exe ao lado dele, na pasta do VODKA
  ou uma acima (o instalador põe em `{app}`). O sixm-play.log diz "chat ..." com o resultado.
- Limites: em tela cheia exclusiva o Windows não mostra janela por cima — usar janela ou tela cheia
  sem borda. Enquanto digita, o jogo perde o foco (o personagem não anda).
- Testado: chat_tests (8), teste de cmd.rs com as linhas do chat, e no wine: mostra o histórico com
  as cores, abre com T, digita e grava "N say ..." no sixm-cmd.txt. No wine o foco do teclado não
  passou sozinho para a janela (limitação do wine sem gerenciador de foco do Windows); no Windows
  real ainda NÃO foi visto.

## Voz dentro do jogo (15/12, cliente v30)

- O cliente Rust agora fala `Msg::Voice` (10): `lv::encode_voice` / `Incoming::Voice`, `Link::send_voice`,
  `Events.voice`. O áudio é o motor de `online/voice` compilado como `mods\sixm_voice.dll`
  (`online/voice/voice_dll.cpp`, feito pelo `./build-mingw.sh`; cópia em `multiplayer/bin`, levada ao
  mods pelo 6m-port.yml). `voz.rs` carrega o DLL e passa: posição e direção do jogador local (as que o
  laço já lê para mandar ao servidor; `compass_from_game` converte a direção), posições dos outros
  (snapshots), o evento `__lv:voice` (voz ligada e alcances do servidor) e os pacotes nos dois sentidos.
- Configuração: a do launcher (`%LOCALAPPDATA%\LeonidaVI\voice.json`), relida a cada 1 s. Aperte para
  falar (padrão N) ou automático; F11 troca o alcance; avisos ("Voz: alcance Gritar (20 m)", microfone
  aberto/erro) vão para o log e para o sixm-chat.txt (aparecem no 6M-chat).
- O laço lê a rede a cada 50 ms, então a voz chega em rajadas: o Mixer ganhou `setBuffering` e o DLL usa
  6 pacotes (120 ms) de início e segura até 200 ms de atraso no meio da fala.
- Log: `voz: sixm_voice.dll carregado` ou `voz: desligada (motivo)`, e `voz: servidor liga alcances [...]`.
- Testado: lv_server `voice_goes_only_to_players_in_range` (servidor real: chega a quem está a 4 m com
  id/seq/alcance certos, não chega a quem está a 60 m), testes de voz.rs e lv.rs, o DLL no wine (abre,
  recebe pacotes, fecha; sem placa de som avisa "não consegui abrir a saída de som"). NÃO testado no jogo.

### 2026-12-15 tarde — teste no jogo da v30 (dono sozinho, servidor base-6m local)
Visto no jogo / no log: conta pela licença (base-6m migrou "Ian Oliveira" do nome para a licença); servidor levou à última posição salva; rua vazia (cru); 6M-chat.exe mostra o chat por cima e manda mensagens e comandos (`/money 1 1999` ok); voz carregou (`sixm_voice.dll`, microfone padrão), não testada sem segundo jogador; morte detectada (`IS_ENTITY_DEAD`) e respawn pelo servidor perto de onde morreu; fantasma (sixm-ghost v30, porta 30120) aparece como boneco. Não dá para atirar no boneco: o jogo o trata como alvo proibido (tiro/dano entre jogadores ainda não existe no cliente).
Pedido do dono: TODA tela do servidor deve ser dentro do jogo, como script (FiveM): chat, tela de carregamento, criação/escolha de personagem. O launcher fica só para escolher servidor e conectar. Peça que falta: desenhar UI dentro do jogo (hook do present do VODKA/D3D12).
Combate no começo: "no script tick took the job" por ~2 s até o jogo carregar; depois ok.

## 2026-12-15 — telas dentro do jogo, passo 1: chat desenhado no quadro (cliente v31) — NÃO visto no jogo
- VODKA (`port/patches/0002-6m-mod-overlay.patch`, `larp-gpu/src/modlayer.rs`): abre a memória `Local\6M-overlay-<pid>` que o mod cria (cabeçalho de 64 bytes + até 3840x2160 RGBA pré-multiplicado; seq ímpar enquanto escreve), sobe a imagem para uma textura quando o seq muda e a mistura sobre o back buffer com `planes::record(..., blend = true)` no `Host::present`, antes dos painéis do próprio VODKA. Escreve no cabeçalho o tamanho da saída (32/36) e um contador de presents (40). Com `input` = 1, `gameinput::menu_input` trata como o F10 aberto: o jogo não recebe teclas. Conferido: `cargo xwin check -p larp-gpu -p larp-hle` (com `-D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH`) sem erro; o patch aplica sobre v0.7.2 depois do 0001. Caminho da geração de quadros (dlssfg) ainda não desenha a camada.
- Cliente (`tela.rs`): desenho no processador (fontdue + Barlow do `res/`), chat no estilo do launcher (painel roxo translúcido, autor do servidor em #ff5fa2), T abre (subclasse da janela do jogo, a maior janela visível do processo), Enter manda pelo `send_chat`, Esc fecha, setas repetem; sem mensagem nova some em 10 s. Reload devolve o procedimento da janela. Log: `tela: ...` (aviso se o VODKA não ler a imagem em 60 s).
- `sixm-play` só abre o `6M-chat.exe` com `chat_janela = 1` no sixm.ini.
- Testes: `tela` 6 (retângulo, cantos, digitar/mandar/repetir, autor, desenho a 1080p, quebra de linha); prévia renderizada conferida.
- Riscos: a subclasse da janela vem de uma DLL recarregável (devolvida no reload); se o VODKA usar outra janela para o teclado o T não abre (ver log). Formato HDR: a pass dos planos converte (flags do `planes::record`).
- Próximos passos do mesmo pedido: tela de carregamento do servidor dentro do jogo; criação de personagem como script com tela no jogo (scripts Lua do cliente + NUI dentro do jogo).
- (15/12) Patch 0002 ampliado para uma troca só do `vodka.exe`: a camada também é desenhada nos presents da geração de quadros própria (`dlssfg.rs`, sem subir imagem nova nessa fila); e o "warm manifest" dos pipelines passa a ser identificado por `"VODKA v0.7.2 + 6M pipelines 1"` em vez do hash do executável, para que um vodka.exe novo do 6M da mesma versão do VODKA não refaça os pipelines (dono reclamou de recompilar tudo a cada troca). Subir `SIXM_PIPELINES` se um patch do 6M mexer em tradução de shaders, pipelines ou assinatura raiz. `cargo xwin check -p larp-gpu -p larp-hle` sem erro.
- (15/12) Ainda no patch 0002, para não precisar trocar o vodka.exe de novo nas próximas telas: imagem de até 7680x2160 (ultrawide/4K lado a lado; memória de 66 MB) e "retângulo sujo" no cabeçalho (48..64: x, y, w, h): o VODKA só sobe a parte que mudou quando viu a entrega anterior (seq - 2); senão sobe tudo. O cliente (v32) manda só a região do chat (`Chat::region`). Entrada: qualquer valor ≠ 0 em `input` = como o F10 aberto (teclado e mouse do jogo parados, cursor livre) — serve para chat, menus e telas com mouse.

### 2026-12-15 — cru v34: `cru_matar_modo` (lista de threads do jogo) e `cru_controles` (bloquear a tecla do celular). NADA disto rodou no jogo.
Medido NO ARQUIVO (exe SHA-256 e95020b2...8993, objdump, nesta rodada):
- Lista de threads de script: ponteiro global em RVA `0x09DF7858` (array de ponteiros u64), contagem u16 em `0x09DF7860`. O iterador (`0x01CD35B0`) devolve `[t+0x348]` e pula id 0 e estado `[t+0x344]` = 4/5/6. `GET_NAME_OF_SCRIPT_WITH_THIS_ID` devolve `[t+0x2B8]` (também recusa estado 7). `TERMINATE_THREAD` → `0x03DE0EF0(id)` (mapa id→thread em `0x098C1848`, trava `0x098C1878`).
- "Thread atual" do jogo (`0x04F61F00`): `[[TLS+0x1478]+8]+0x348`. Explica o que foi visto: o argumento do interpretador tem id 0 em +0x348, e o iterador pula id 0 — por isso o nosso thread nunca aparecia na lista.
- `DISABLE_CONTROL_ACTION` (`0x04BC94F0` → `0x04BED290`): o 1º int só é comparado com 2 (se 2, grava 1 byte global); o hash é procurado num mapa de entradas (`0x00B1B050`); o BOOL vai adiante. `INPUT_PHONE` = 0x25418315 (valor 56) e `INPUT_CELLPHONE_CANCEL` = 0x43D3B373 (375): par (hash, valor) achado na tabela de enum do próprio exe (offsets 0x618DA90 / 0x618E984). NÃO medido: se a seta para cima é `INPUT_PHONE`.
Novo no `sixm.ini` (relido no `N reload`, tudo desligado por padrão):
- `cru_matar_modo = 0|1|2`: 1 = lê a lista de threads direto da memória, loga uma tabela (`cru: threads do jogo (...)`, ponteiro, id, estado, nome, e `<- ESTE (nosso tick)` no thread em que o gancho roda) e encerra por id só os nomes de `cru_matar`, nunca id 0, estado 4..7 ou o nosso thread; só encerra se achar o nosso thread na lista (senão loga `nao esta na lista` uma vez). 2 = encerra mesmo sem se achar (risco de encerrar o thread em que estamos).
- `cru_controles = INPUT_PHONE[/1], 0xHASH[/0|1], ...`: `DISABLE_CONTROL_ACTION(0, hash, bool)` todo tick (precisa de `cru_celular >= 1`).
Receita (uma sessão de jogo, sem reiniciar; copiar `sixm-core.bin` novo para `VODKA\mods`, depois `N reload` a cada troca do ini):
1. ini: `cru = 1`, `cru_transito = 2`, `cru_matar_modo = 1`, `cru_matar = vehicleracing, drivethrumeltdown, nieauthored, coppatdown, 0x9055121a, 0x9866af61`, `cru_controles = INPUT_PHONE`. Mandar o `sixm-client.log`: linha `threads do jogo` (tem `<- ESTE`?), linhas `TERMINATE_THREAD`, e se a lista `scripts rodando` encolhe 5 s depois.
2. Seta para cima. Abriu? Trocar para `cru_controles = INPUT_PHONE/1`, `N reload`, testar. Ainda abre? `INPUT_PHONE/1, INPUT_CELLPHONE_CANCEL/1`. Sem mexer no ini também dá: `N nativeloop 4bc94f0 2000 60 0 25418315 1` (33 s de bloqueio).
3. Se o log disse `nao esta na lista`: por último na sessão, `cru_matar_modo = 2` + `N reload` (pode derrubar o jogo; `crashes.log`).
4. Só no fim: acrescentar `story000` e depois `regions` ao `cru_matar`, um de cada vez (são o modo de jogo / regiões; podem levar junto o mapa ou o jogador).
Não feito: blips (nenhuma nativa confirmada), eventos aleatórios (só via `cru_matar` quando os nomes forem conhecidos).

## 2026-12-15 — loja de roupas no base-6m — NÃO vista no jogo
- `server-data/base-6m/resources/[base]/base-6m/`: `roupas.lua` (regras puras), `server/roupas.lua`, `client_roupas.lua`, bloco no `config.lua` (`Config.lojasRoupa` a ~8 m do spawn, `Config.roupaPartes`, `Config.roupaNatives` todas nil). Detalhes, eventos e receitas: `multiplayer/docs/loja-roupas.md`.
- Funciona com servidor real + clientes de teste: distância conferida no servidor, menu, validação, cobra só o que mudou, salva em `p.roupa` (mesmo formato das listas clothes/props do proto), `base6m:roupas:aplicar` para todos, reenvio ao nascer e depois de reiniciar.
- DESCONHECIDO/desligado: blip (nenhuma native de criar), aplicar roupa (sem SET_PED_COMPONENT_VARIATION no catálogo do VI), contagem de modelos, significado dos slots, teclas no jogo. Cliente escrito contra a API de hoje (DrawText2D/comandos `roupas_*`) e dentro do jogo usa a tela de `docs/scripts-nui.md` (SetUi/RegisterKeyMapping E); `Citizen.InvokeNative` é nil lá, então natives ficam desligadas.
- Bonecos: falta o cliente Rust repassar `base6m:roupas:aplicar` ao ped do boneco e reaplicar quando ele é recriado.
- Testes: `./build-linux.sh` exit 0; `./build-linux/base6m_tests` 12 ok, exit 0 (3 novos, incl. `online/tests/roupas_test.lua`).

## WIP (paused 2026-12-15): admin menu resource for base-6m — nothing written yet
Survey only. Already exists: C++ admin console/in-game commands (kick, ban with duration+reason, unban, bans,
say, players, perms, audit, whitelist) in `online/server/server.cpp` adminCommand; Lua `IsPlayerAceAllowed`,
`SetEntityCoords` (sends `__lv:teleport`), `ExecuteCommand` (runs as console, deferred); base-6m `server/admin.lua`
(/tp /car /money /group /kick /item /salvar). Plan when resumed: server/adminmenu.lua with per-action permission
check (`command.<acao>`, `admin.immune`), client_admin.lua (SetUi menu on F7), new C++ `RevivePlayer` reusing the
combatTick respawn path (combat_.respawn + `__lv:respawn` + `lv:playerRespawned`; `SetEntityHealth` does not revive),
waypoint and noclip gated (no measured natives), tests in online/tests/base6m_tests.cpp.
## 2026-12-15 — veículos estilo FiveM: só levantamento (PAUSADO pelo dono, nada de código)
- Já existe: Rust `proto/vehicle.rs` + `server/vehicle.rs` (dono, assentos, controlador, limites; teste `vehicles_loopback`), cliente `client/src/vehicle.rs` (só interpolação, `GAME_VEHICLES_ENABLED = false`), base-6m `server/garagem.lua` (`/garagem`, `/retirar`, `/guardar`, `CreateVehicle` só no servidor), exemplo `online/server/resources/[exemplos]/garagem-nui`. No protocolo lv os veículos de script vão no snapshot como `EntityKind::Vehicle` (servidor manda; cliente ainda não desenha nem reporta).
- Fontes para medir (NÃO medido por nós ainda): VISE `core/src/vehicle_create.cpp` (fila de criação do jogo, pedido 0xC0, padrão `hooks.vehicle_create.submit` em `profiles/1.0.2.1.json`); RVAs do catálogo VISE: SET_PED_INTO_VEHICLE 0x04BF8EA0, GET_VEHICLE_PED_IS_USING 0x04BF5050, GET_PED_IN_VEHICLE_SEAT 0x04A85110, SET_VEHICLE_DOORS_LOCKED 0x04A92FE0, GET_VEHICLE_DOOR_LOCK_STATUS 0x04A86480, GET/SET_ENTITY_ROTATION 0x03C0A7B0/0x03C14D00, GET/SET_ENTITY_VELOCITY 0x03C0AAB0/0x03C14F10, DELETE_VEHICLE 0x04A80530, GET_CLOSEST_VEHICLE 0x04A824C0.
- Próximo passo quando voltar: achar o padrão `submit` no exe e ler as células de cada handler (método objdump), cliente com `veiculos = 0` por padrão + comando de console para criar um carro ao lado, uma sessão de teste.
## 2026-12-15 — HUD de RP: WIP PAUSADO (dono pausou scripts/base)
- Feito só o gancho da voz: `sixm_voice.dll` ganhou `sixm_voice_state(&alcance, &metros, &falando, &bits)` (bits 1 ligada, 2 mic mudo, 4 som mudo); `voz.rs` carrega como opcional (DLL antigo segue funcionando), `voz::Estado::evento_json()` monta o evento local `6m:voz` (`{alcance (1..), nome, metros, falando, ligada, mudo}`). `win.rs` só loga `voz: estado 6m:voz ...` quando muda — falta entregar aos scripts quando o runtime Lua do cliente existir.
- NÃO feito: recurso Lua do HUD (dinheiro/emprego vindo do servidor, toasts `notify`), vida/colete (continua não lido; ficaria escondido).
- Testes: `cargo test --release -p sixm-client` ok (+`estado_vira_evento`), `cargo check` windows-gnu ok, `voice_dll.cpp` compila no mingw (sintaxe). Precisa `./build-mingw.sh` para o DLL novo.
## 2026-12-15 — cru v37: `cru_tempo` (sem câmera lenta no TAB) e padrões do jogo cru — NÃO visto no jogo
Medido NO ARQUIVO (objdump, exe SHA-256 e95020b2...8993):
- Velocidade do jogo = 7 "vagas" float em RVA `0x06DD88F0` (+0..+0x18) e o valor final em `0x06DF5B80`. Quem escreve numa vaga recalcula o final = MENOR das 7 (MAIOR se o u32 em `0x0AB778B0` ≠ 0). `SET_TIME_SCALE` (0x03E91720 → 0x03E957B0) escreve a vaga 1, a não ser que o byte `0x098F8278` (trava) esteja ligado. Vaga 2: 0.1 perto das strings `HUD_Map_Expand` (0x022592D5) e uma rampa (0x01F68F83). Vaga 0: 0x00F52140. Vaga 3: 0x00C4A8DC / 0x01D5D689. Vagas 4..6: só os resets do jogo (0x02226246 e 0x05A55240, que também põem o final em 1.0). NÃO medido: qual vaga a roda de armas (TAB = LB no bindings.ini do VODKA) usa.
- `cru_tempo = 1` só escreve no log quando alguma vaga fica < 1 (`cru: tempo: lento: 2(mapa/ui 0.1)=0.100 ...`). `cru_tempo = 2` também põe as 7 vagas e o final em 1.0 naquele tick (os mesmos endereços e valor que o reset do próprio jogo). Antes, o cliente confere no jogo vivo os 2 `vmovss` do SET_TIME_SCALE (0x03E957C2, 0x03E95835); se não baterem, `cru_tempo` desliga sozinho.
- Risco: se o código da roda reescrever a vaga todo quadro DEPOIS do nosso tick, a lentidão pode só diminuir (ou piscar). O log diz qual vaga é; com isso dá para atacar só ela.
- Seta para cima = `DpadUp = Up` no `bindings.ini` do VODKA (lido no arquivo enviado). No GTA V, DpadUp = INPUT_PHONE; no VI não foi medido. MEDIDO depois: o bloqueio dentro do jogo não pega (IS_CONTROL_JUST_PRESSED não viu nada); `DpadUp = none` resolve. Automático: `sixm-play` (antes de abrir o VODKA, pasta `-gamepath` e a pasta de dados do VODKA; log em `mods\sixm-play-bindings.txt`) e o `6M-Setup` (depois de escolher a pasta do jogo) trocam só essa linha, cópia única `bindings-backup-multisix.ini`. Sem arquivo: nada (o VODKA cria no 1º uso; o próximo início corrige). Seta direita = troca para a Lucia (`DpadRight = E, Right`); STOP_PLAYER_SWITCH no jogo congela ~30 s, então o mesmo patch tira `Right` (fica `DpadRight = E`). TESTAR: o E ainda pode disparar ações de DpadRight (inclusive a troca). Teclas: noclip F6 -> F3 (F5..F10 recusados, são do VODKA), voz N (buzina do VODKA) -> B (`voice_settings.h`; quem já salvou N no launcher continua com N).
Padrões novos no `bin/sixm.ini`: `cru = 1`, `cru_transito = 2`, `cru_tempo = 2`, `cru_controles = INPUT_PHONE`, `cru_matar_modo = 1`, `cru_matar = drivethrumeltdown, nieauthored, coppatdown, vehicleracing, worldevents` (o modo 1 não encerra nada se não achar o nosso thread na lista).
Missões: `story000` NÃO está no padrão. Ele é o modo de jogo (deeplink `americas://Story000`, modo `story000` na tabela de modos): é ele que lança as missões, mas encerrar pode levar junto o jogador/mapa. Não dá para saber sem o jogo.

### Teste de uma sessão (dono) — copiar `sixm-core.bin` novo para `VODKA\mods`, `N reload` a cada troca do ini
1. Jogar normal com o ini acima. Segurar TAB. Ainda fica lento? Mandar o `sixm-client.log` (linhas `cru: tempo:` e `threads do jogo`).
2. Seta para cima abre o celular? Trocar para `cru_controles = INPUT_PHONE/1`, `N reload`. Ainda abre? Jeito garantido: no `bindings.ini` do VODKA trocar `DpadUp = Up` por `DpadUp = none` (com o jogo fechado).
3. Missões, no fim da sessão (pode derrubar o jogo): acrescentar `story000` no fim do `cru_matar`, `N reload`, esperar 10 s. Andar, atirar, entrar num carro. Mandar o log e dizer se o boneco continua mexendo. Se cair: tirar `story000` de novo.
4. Se o passo 3 deu certo, para tirar tudo de missão: `cru_matar = drivethrumeltdown, nieauthored, coppatdown, vehicleracing, worldevents, story000, storyhubs`.
## WIP (pausado): tela de carregamento com arquivos locais, música e dicas
- FEITO (servidor): `loadingScreen.image`/`music` no server.json podem ser caminhos relativos à pasta do server.json
  (ex. `"loading/fundo.jpg"`). `Config::load` confere (`isLocalLoadingPath`: sem `..`, sem barra inicial, sem esquema),
  troca no info.json por `/server-files/<caminho>` e o servidor serve SÓ esses arquivos em HTTP simples (Content-Type
  por extensão, máx. 32 MB). Arquivo que falta vira "" com aviso. Teste em `online/tests/script_tests.cpp`.
  O cliente já baixa imagem com caminho `/...` (carregando.rs `image_location`), então a imagem local já funciona.
- FALTA: imagem de exemplo em `server-data/base-6m/loading/`; cliente tocar `music` (ideia: symphonia mp3/ogg/wav +
  winmm waveOut, volume `carregando_volume` no sixm.ini, fade junto com `opacity()`); carrossel de `loadingScreen.tips[]`.
  O launcher (`src/core/launcher.h`) ainda espera https em image/music.
## 2026-12-15 — entrar sem save e pular o "aperte SHIFT" — NADA visto no jogo
Detalhes e receita de UMA abertura: `docs/entrar-sem-save.md`.
- Caminho medido: com save o jogo vai de `story000` "continuar" direto ao mapa (visto); sem save pede NEWGAME (prólogo); não há modo sem história nos dados e `defaultgamemode` cai num `int3`. Então "sem save" = dar um save base antes do jogo abrir.
- `sixm-play`: `save_base = 1` (padrão 0) copia `mods\sixm-save\` (árvore da pasta `saves`) para `<dados VODKA>\7952987A\saves` só se lá não houver `SARC*`; nunca sobrescreve. Pasta de dados: `save_base_dados`, `LARP_DATA_DIR`, `<VODKA>\data`, `%LOCALAPPDATA%\app.skuza.vodka\data`, `%LOCALAPPDATA%\larp\data` (só a que tem `7952987A`; caminho real no PC do dono NÃO conferido: `vodka.exe config`). Resultado em `mods\sixm-play-save.txt`. Save não vai no git.
- Cliente `continuar.rs`: `auto_continuar = 1` (padrão 0) aperta SHIFT esquerdo por `SendInput` a cada 1,5 s com a janela do jogo na frente, para com jogador no mundo / 40 toques / 150 s. Base: `bindings.ini` (`A = Shift, Enter`) e imports do `vodka.exe` (`GetAsyncKeyState`, raw input). Não sabido se o jogo aceita tecla injetada.
- Não feito: ped "freemode" (sem native de modelo do jogador medida); prólogo continua se não houver save base.
- `cargo test --release -p sixm-client -p sixm-play` ok; zigbuild windows ok.
## 2026-12-15 — PvP: módulo `pvp.rs` (tudo desligado por padrão) — NADA rodou no jogo
- Medido NO ARQUIVO (capstone, exe e95020b2...8993): células de 13 nativas de combate (vida, vida máx, colete = **f32**, arma 32 bits, IS_PED_SHOOTING, mira livre, pode-levar-dano, SET_ENTITY_HEALTH = 7 células, limpar último dano, dano-por-entidade, alvo, grupos de relação). Árvore de 4 níveis sem 0x00A54D90. GET_ENTITY_PLAYER_IS_FREE_AIMING_AT: jogador 0 = global do jogador local (RVA 0x0AB56E38, o mesmo LOCAL_PLAYER), saída = Entity 16 bytes por ponteiro. Tabela e riscos em `docs/combate-pvp.md`.
- Não existe GIVE_WEAPON_TO_PED no jogo; `_GIVE_WEAPON_TO_PED_WITH_OPTIONS` usa uma struct de 48 bytes desconhecida → armas pelo servidor NÃO feitas (só documentadas).
- Cliente: `pvp::Plano` (lógica testada, 9 testes) roda no gancho a cada 100 ms; `puppet::entidades()` dá (id, ped). Acerto = vida do boneco caiu (`combate_pvp`) ou tiro mirando nele (`combate_mira`) → `Msg::Shot` (alvo, arma, origem/direção lidas com GET_ENTITY_COORDS, zona 0). `combate_aplicar` + `combate_morto_em` → dano/morte do servidor viram SET_ENTITY_HEALTH no ped local. `combate_ler` manda a arma (e a vida, se `combate_morto_em`) no Loadout. Hashes conferidos na imagem viva antes de chamar (`cru::conferir_hash`).
- DESCONHECIDO: valor de vida "morto", significado dos BOOL do SET_ENTITY_HEALTH, 3º argumento de _SET_ENTITY_TARGETTABLE, valor de relação "ódio", ids de osso (zona sempre corpo), escala do colete.
- Próximo passo: receita de 6 passos em `docs/combate-pvp.md` numa sessão só (reload entre passos), começando com `combate_ler = 1`.
- Testes: `cargo test --release -p sixm-client` ok; `cargo zigbuild ... x86_64-pc-windows-gnu` exit 0.
## 2026-12-15 — bonecos parecidos com o jogador (cliente v35) — NADA disto rodou no jogo
Pedido: boneco com o mesmo modelo e roupa do jogador remoto, animação, nome em cima, sem IA ambiente.
Medido NO ARQUIVO (exe SHA-256 e95020b2...8993, capstone; detalhes e células em `game.rs` `look`):
- `GET_SCREEN_COORD_FROM_WORLD_COORD` 0x03C0C570: células (x|y<<32, z, f32* sx, f32* sy) -> BOOL; devolve 0..1 e
  só 1 quando dentro da tela, senão sx = sy = -1.0 (0x029E3070). Usado no lugar da matriz da câmera (não precisa medir matriz).
- Coleções de roupa: `_REQUEST_OUTFIT_COLLECTION` 0x03E8F4A0 (sem célula, u32), `_COPY_PED_OUTFIT_TO_COLLECTION` 0x03E83710
  (ped, coleção) -> BOOL, `_INSERT_OUTFIT_COLLECTION_ITEM` 0x03E82810 (coleção, item u64), `_RELEASE_OUTFIT_COLLECTION` 0x03E8EE50,
  `_FETCH_OUTFIT_COLLECTION_KITS_ASYNC` 0x03E840E0 (coleção, cancel, token), `_ADD_INVENTORY_ITEM_TO_PED` 0x03E829C0 (ped, coleção, cancel, token).
- Pool de coleções (0x02772490): base RVA 0x078A34D0, contagem u32 em +4, entrada = base+8+slot*0x80, geração u16 em +0x78,
  objeto em +0x48 com contagem u32 em +4 e ponteiro dos itens u64 em +8. O cliente lê os itens direto daí (evita
  `_GET_ELEMENTS_OF_OUTFIT`, que usa o id do script atual 0x04F61F00 e um buffer de 24 bytes que já derrubou o jogo na VISE).
- `SET_BLOCKING_OF_NON_TEMPORARY_EVENTS`, `SET_PED_KEEP_TASK` 0x04BD95E0, e todas as acima: busca de chamadas diretas
  4 níveis NÃO chega em 0x00A54D90/0x04F61E80/0x04F61F00 (o caminho do crash do SET_ENTITY_AS_MISSION_ENTITY, que a busca acha).
- NÃO medido por nós (VISE `docs/re-deep/outfits-and-peds-tasks-1.0.2.1.md`): hash do tipo da tarefa de roupa 0xAF22FD63D109E336,
  status da tarefa em +0x12 (5 = pronto), e a ordem pedir -> inserir itens (flag 1 = com corpo/cabeça) -> fetch -> add -> soltar.
Código:
- `look.rs` (puro, testado): `Look {model, items}`, evento `6m:aparencia`, leitura do pool, posição/tamanho do nome.
- `lv.rs`: `encode_event` / `Link::send_event` (Msg::Event C->S, igual ao `Client::sendEvent` do C++).
- base-6m: `server/aparencia.lua` repassa a aparência a todos e manda a de quem já está para quem chega (teste em `base6m_tests`).
- `spawn.rs`: token por (programa, hash de tipo), `outfit_task`, `task_status`; 96 seguradores (cada vestida gasta 2).
- `puppet.rs`: `set_look`, vestir (`dress_step`), calmo, nomes (`screen_tags`). `tela.rs`: `draw_tags` (etiqueta no estilo do chat).
- `win.rs`: lê a própria aparência a cada 10 s e manda quando muda; aplica as que chegam; desenha os nomes na camada.
`sixm.ini` (tudo 0 por padrão): `aparencia_ler`, `aparencia` (modelo do remoto na criação), `aparencia_vestir`, `boneco_calmo`,
`nomes`, `nomes_altura` (metros acima da coordenada do boneco; padrão 1.0, ajuste visual).
Não feito: veículo do boneco (o protocolo `lv` não manda em que carro/assento o jogador está), pulo/queda (`JUMP_TASK_KNOWN`
continua falso), animação além de andar/correr/parar (já existia com `walk = 1`).

Receita — UMA sessão de jogo, dois clientes (ou o `sixm-ghost`, que não manda aparência: para o teste de roupa precisa de
um 2º jogador de verdade; sozinho dá para testar 1, 2 e 4 com `N spawn`). Copiar `sixm-core.bin` novo, depois `N reload` a cada troca do ini:
1. `aparencia_ler = 1`. Log: `aparencia: model 0x..., N item(s) enviada ao servidor`. Esperado 3+ itens (VISE: Lucia = 3 roupas).
   Se der `not found in the pool` -> o layout do pool difere; mandar o log e parar o item 3.
2. `nomes = 1`, `puppets = 1`, `spawn = 1`, depois `N spawn`. Ver o nome em cima do boneco de teste. Se ficar alto/baixo,
   ajustar `nomes_altura` (0.9 a 1.2) e `N reload`. Se não aparecer: log `tela:` e se o boneco existe.
3. (com 2º jogador) `aparencia = 1` + `aparencia_vestir = 1`. Log esperado: `dressing: X/Y items ... fetch task`, depois
   `dressed with Y items`. Se `timed out in the fetch step (task status Some(n))` -> anotar n. Se o jogo cair: `crashes.log`
   e desligar `aparencia_vestir`.
4. `boneco_calmo = 1`, atirar para o alto perto do boneco: ele não deve fugir. Log `set to ignore events`. Se cair, `crashes.log`.
Testes desta rodada: `cargo test --release -p sixm-client` ok (112 + integração); `cargo zigbuild` windows ok.
O caso novo do `base6m_tests` (aparência) foi escrito mas NÃO rodou: `./build-linux.sh` passou do tempo nesta máquina.

## 2026-12-15 — blips e GPS (`blip.rs`, `blips = 0` por padrão) — medido NO ARQUIVO, NADA rodou no jogo
- Natives achadas no catálogo VISE e lidas no handler (capstone): BLIP_ADD_FOR_COORDS 0x044BBFE0 (Hash, Vector3 2 células) -> int; SET_BLIP_SPRITE, SET_BLIP_SCALE, _BLIP_OVERRIDE_COLOUR, REMOVE_BLIP (célula 0 = ponteiro), _SET_NEW_WAYPOINT_AT_COORD (x, y, z em 3 células + int), SET_WAYPOINT_OFF, _SET_BLIP_TYPE_ENABLED, _SET_SHOW_MINIMAP_OVERRIDE. Tabela e células: `multiplayer/docs/blips.md`.
- [file] BLIP_ADD_FOR_COORDS, REMOVE_BLIP e _BLIP_OVERRIDE_COLOUR passam por 0x00A54D90 (handler do script atual) e 0x00D3B910 lê `[handler]` sem testar nulo. Trava: no mesmo tick o cliente chama 0x00A54D90 (47 bytes conferidos na imagem viva) e só segue com handler != 0.
- DESCONHECIDO: o hash de estilo do BLIP_ADD_FOR_COORDS (dados `fwuiAreaBlipStyle`, fora do exe) → sem `blip_estilo` nada é criado; sprites, cores, tipos de ícone da história; nome do blip não chega ao jogo.
- Servidor: eventos `__lv:blip [id,x,y,z,sprite,cor,escala,estilo]`, `__lv:blip_remove [id]`, `__lv:waypoint [x,y,z]|[]`. Console: `N blip id x y z [estilo]`, `N blipoff id`, `N gps x y z|off`. ini: `blips`, `blip_estilo`, `blip_gps`, `blip_esconder`, `blip_minimapa`.
- Lua de cliente (`online/script/client_resources.cpp`): AddBlipForCoord, SetBlipSprite/Colour/Scale/Name/Coords, Begin/AddTextComponentString/EndTextCommandSetBlipName, RemoveBlip, DoesBlipExist, GetBlipCoords, SetNewWaypoint, SetWaypointOff → `ClientHost::blipSet/blipRemove/waypoint` (padrão vazio). Quem fizer o Lua dentro do jogo liga isso a `blip::vivo::pedir`. Teste em `script_tests`.
- base-6m loja de roupas: cliente usa AddBlipForCoord; servidor manda `__lv:blip` (id 1000+i) ao nascer.
- Receita de UMA sessão (GPS, achar estilo, tirar blip, minimapa): `multiplayer/docs/blips.md`.
## 2026-12-15 — scripts de cliente + telas dos scripts (WIP, PAUSADO pelo dono) — NÃO visto no jogo
- `crates/client/src/scripts.rs`: ao conectar (protocolo lv) baixa `/resources.json` + `/files/...` do próprio servidor (TCP, mesma porta), confere SHA-256, cache em `mods\sixm-cache\`, roda shared+client `.lua` de cada recurso num Lua 5.4 (mlua vendored) isolado: sem io/os/require/debug, `load` só texto, 64 MB, chamada parada após 2 s (hook global, vale em coroutines). API: eventos (RegisterNetEvent/AddEventHandler/TriggerEvent/TriggerServerEvent), CreateThread/Wait/SetTimeout, RegisterCommand/ExecuteCommand/RegisterKeyMapping, SetUi/RemoveUi/SetNuiFocus/RegisterNuiCallback, PlayerId/GetEntityCoords etc. (posições do cliente/snapshots, sem natives), json, vector3.
- `crates/client/src/nui.rs`: tela declarativa (coluna, linha, texto, botao, entrada, lista, espaco), layout 1080p escalado, hit-test, foco, Tab/Enter/Esc/setas/roda, cursor próprio desenhado.
- `lv.rs`: `encode_event` + `Link::send_event` (Msg::Event cliente->servidor). `tela.rs`: gancho também trata teclas/mouse com foco de script (`set_nui`), teclas mapeadas (`set_watch`, sem engolir), `cursor()`. `win.rs`: ligação (download ao conectar, eventos, poll, desenho junto com o chat, publish inteiro quando há tela de script).
- Testado: `cargo test --release -p sixm-client --lib -- scripts:: nui:: lv:: tela::` 37 ok; `cargo zigbuild --release -p sixm-client --target x86_64-pc-windows-gnu` saída 0.
- Falta: recurso de exemplo na base, doc final (`docs/scripts-nui.md` é o esboço da API, já vale), teste com o servidor C++ real, ver no jogo (mouse com `input`=1 do VODKA não confirmado).

### 2026-12-15 — escolha/criação de personagem DENTRO do jogo (base-6m) — NÃO visto no jogo
- Juntei `agente/nui` (scripts Lua do cliente + telas, cfcf23a) no main: conflitos resolvidos mantendo `carregando.rs` (tela de carregamento) em `win.rs` e o `any_input` em `tela.rs`; a tela dos scripts só desenha quando a de carregamento já saiu.
- base-6m: vários personagens por conta (`Config.personagensMax = 3`). `dados/personagens.json` agora é `[chave] = { personagem, ... }`; o formato antigo (um por conta) é convertido sozinho ao carregar.
- Ao entrar o servidor NÃO carrega mais ninguém sozinho: manda `base6m:personagens {lista, max, erro}`; `client.lua` desenha a tela (lista / Novo: nome, sobrenome, idade, sexo M/F / Apagar com tela de confirmação). Eventos ao servidor: `base6m:criarPersonagem {nome,sobrenome,idade,sexo}`, `base6m:escolherPersonagem id`, `base6m:apagarPersonagem id, true` (sem `true` recusa; só sem personagem carregado), `base6m:pedirPersonagens`. Chat de reserva: `/personagem [id]`, `/registrar Nome Sobrenome Idade [M/F]`.
- Não usa o sistema de contas C++ (`accounts.cpp`/`Msg::Account`, que o launcher/`lv` usam): o base-6m tem o próprio banco Lua por licença. Funciona sem o launcher escolher personagem.
- Aparência: botão "Aparência (em breve)" desligado — não há natives medidas de rosto/corpo/modelo por sexo. Para ligar: medir a native de trocar modelo/rosto e ligar em `base6m:nasceu`.
- Testes: `base6m_tests` (14 ok, caso novo "tela de personagens") e `scripts.rs::base6m_tela_de_personagens` (roda o client.lua de verdade). Windows build ok.
- Conferir no jogo: entrar no servidor base-6m -> tem que aparecer a tela PERSONAGENS com o cursor; criar, entrar, reconectar e ver a lista.
## 2026-12-15 — hora e clima do servidor (`clima.rs`, `clima = 0` por padrão) — medido NO ARQUIVO, NADA rodou no jogo
- Medido (capstone, exe e95020b2...8993; células e caminhos no topo de `crates/client/src/clima.rs`): SET_CLOCK_TIME 0x03CD69A0 (h, m, s, BOOL; BOOL≠0 dispara evento "pular tempo" → mandamos 0), GET_CLOCK_HOURS/MINUTES, SET_WEATHER_TYPE 0x03E920D0 (7 células; `(hash,1,1,0,0,0,0)` = troca na hora e fica, `(hash,0,0,1,seg,0,0)` = transição), GET_PREV/NEXT_WEATHER_TYPE_HASH_NAME, CLEAR_WEATHER_TYPE_PERSIST, CLEAR_OVERRIDE_WEATHER. Busca de 4 níveis: nenhuma chega em 0x00A54D90. **PAUSE_CLOCK chega (0x03CE0480 → 0x00A54D90): não é usada**; hora parada = o cliente repõe a hora 1x/s quando o relógio anda.
- Não existe NETWORK_OVERRIDE_CLOCK_TIME nem SET_OVERRIDE_WEATHER no catálogo deste jogo. Nomes de clima: só nos dados do jogo; conhecidos por hash THUNDER 0xB677829F, HAIL 0x75A9E268, RAIN 0x54A69840 (=joaat "RAIN"). O cliente loga a tabela viva (RVA 0x0AB45E80 contagem, 0x0AB45EB8 ponteiro, passo 0x38) e recusa hash que não está nela.
- Servidor: `__lv:clock [h,m,s,ms_por_min]` (0 = parada), `__lv:weather ["NOME"|"0xHASH", seg]` / `["off"]`. base-6m `server/clima.lua`: manda ao nascer e a hora a cada 30 s; `/hora 12 30 [parada]`, `/clima NOME [seg]`, `/clima off` (admin). `Config.hora`, `Config.clima`.
- Console: `N hora 12 0` (parada), `N hora off`, `N clima RAIN`, `N clima 0xB677829F 10`, `N clima off`. ini: `clima = 1`, `hora_fixa = 12:00`, `clima_fixo = NOME|0xHASH` (ganham do servidor).

### Teste de uma sessão (dono, sozinho; copiar `sixm-core.bin` novo para `VODKA\mods`, `N reload` depois de mudar o ini)
1. No `sixm.ini` pôr `clima = 1` e dar `N reload`. No `sixm-client.log` tem que aparecer `clima: tabela de climas do jogo (...)` — manda essa linha (é a lista de climas que existem).
2. Escrever `N hora 0 0` no `sixm-cmd.txt`: tem que ficar de noite e continuar de noite. Depois `N hora 12 0`: dia. Se o jogo cair: mandar o `crashes.log` e parar aqui.
3. `N clima 0xB677829F` (tempestade). Depois `N clima off`. Depois testar outros hashes da linha do passo 1.
4. Com o servidor base-6m: entrar e digitar `/hora 20 0` e `/clima 0xB677829F` no chat: todo mundo conectado tem que ver igual.
## 2026-12-15 — sem história: barrar missões (cru v38) — medido NO ARQUIVO, NADA rodou no jogo
- Medido: toda largada de script (START_NEW_SCRIPT_WITH_NAME_HASH, _DELEGATE, um caminho do motor) passa pelo ponteiro
  em `.data` RVA `0x06C32278` (função real `0x029DE990`, devolve 0 = não começou). `SET_MISSION_FLAG` = byte RVA `0x09E40E38`.
  `_REQUEST_THREAD_EXIT` NÃO chega em 0x00A54D90 (a marca antiga era da função vizinha 0x04481650) → liberado.
  Thread +0x3A8 = pedido de saída, +0x420 = parte 3 do GUID. Detalhes: `docs/jogo-cru.md`, seção "Sem história".
- story000 fica: ele é o modo de jogo; quem começa a missão é ele, chamado pelo lançador de cada missão (VISE).
  Plano: deixar story000 e barrar os lançadores/missões pelo nome.
- Código (`cru.rs`, `game::scripts`): `cru_matar_jeito` 0/1/2 (encerrar / pedir saída / pedir e encerrar após 5 s),
  `cru_bloquear` 0..3 (lista a cada tick; registrar toda largada; recusar largada dos nomes de `cru_matar` trocando o
  ponteiro, conferido na imagem viva e devolvido no reload), `cru_missao_flag` 0..2 (log do byte; pôr 1).
  Tudo 0 por padrão; `bin/sixm.ini` não mudou. Teste de uma sessão (5 passos, do mais seguro): `docs/jogo-cru.md`.
- Testes: `cargo test --release -p sixm-client` ok (+3: pedir/encerrar, flag, slot/linhas); zigbuild windows ok.
## 2026-12-15 — ferramentas de dev do jogador (`dev.rs`, `dev = 1`) — medido NO ARQUIVO, NADA rodou no jogo
- Noclip (tecla F3 por padrão, `dev_tecla`; F5..F10 do VODKA e T recusados), `N noclip|god|invis|freeze [on|off]`, `N heal`, `N tpm`, `N dev` (estado). Só com `dev = 1` no `sixm.ini`; o servidor ainda não decide quem pode.
- [file] Células de FREEZE_ENTITY_POSITION, SET_ENTITY_COLLISION, SET_ENTITY_INVINCIBLE, SET_ENTITY_ALPHA, RESET_ENTITY_ALPHA, GET_GAMEPLAY_CAM_ROT (ordem 2 = radianos), IS_WAYPOINT_ACTIVE, _GET_WAYPOINT_COORDS, GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD: lista no topo de `crates/client/src/dev.rs`. Nenhuma chega em 0x00A54D90 (4 níveis). FREEZE/COLLISION/INVINCIBLE usam o id do script atual como chave de um mapa de pedidos (como o SET_ENTITY_VISIBLE): o cliente repete "ligado" todo tick e "desligado" por 3 s.
- Noclip: congela, tira colisão, move com `_SET_ENTITY_COORDS_AND_HEADING_NO_OFFSET_DEFERRED` (WASD relativo ao giro z da câmera, E sobe, Q desce, SHIFT x5; `noclip_vel` 10 m/s, `noclip_rapido`, `noclip_giro` em graus). Invisível = alpha 0 (só o que o jogo desenha; os outros veem o boneco do servidor). God = INVINCIBLE + CAN_BE_DAMAGED 0 + vida cheia a cada 250 ms. tpm: vai para (x, y, 800) congelado, procura o chão a partir de z 1000 a cada 100 ms por 8 s; sem chão usa o z do marcador, ou fica congelado no alto.
- DESCONHECIDO: se o deferred move o ped congelado; qual eixo/sinal da câmera é o giro; quanto o chão demora a carregar longe.

### Teste de UMA sessão (copiar `sixm-core.bin` novo para `VODKA\mods`; pôr `dev = 1` no `sixm.ini`; `N reload`)
1. Olhar o `sixm-client.log`: tem que aparecer `dev: ligado`. Se aparecer `dev: PARADO`, mandar o log e parar.
2. Apertar F3. Segurar W. O boneco voa para onde a câmera olha? Se for para trás, pôr `noclip_giro = 180`; se for de lado, `90` ou `-90`; `N reload` e testar de novo. Se não se mexer nada, mandar o log (linhas `dev: noclip em ...`). E sobe, Q desce, SHIFT rápido. F3 de novo: o boneco cai e anda normal?
3. Marcar um ponto no mapa e escrever `N tpm`. Foi parar lá, no chão? Mandar as linhas `dev: tpm`.
4. `N god`, pular de um prédio alto: não morreu? `N god` de novo para desligar.
5. `N invis`: o personagem sumiu? `N invis` de novo: voltou?
6. `N freeze`: não anda mais? `N freeze` de novo: anda? Tomar dano e `N heal`: vida encheu?
Se o jogo cair em qualquer passo: mandar o `crashes.log` e dizer o passo.
## 2026-12-15 — carros no jogo (`carro.rs`, `carros = 0` por padrão) — medido NO ARQUIVO, NADA rodou no jogo
Retoma o "veículos estilo FiveM" pausado acima. Detalhes e receita: `docs/carros.md`.
- Medido (objdump, exe e95020b2...8993; tabela em `game.rs` `mod carro`): células de REQUEST_MODEL, HAS_MODEL_LOADED,
  IS_MODEL_A_VEHICLE, `_CREATE_VEHICLE_FROM_SETUP_ASYNC` (14 células: bloco 0x60 + célula por ponteiro + token u32 que vai ao
  resolvedor 0x0192D3C0, o mesmo dos bonecos), SET_PED_INTO_VEHICLE (ped, carro, assento), `_GET_DRIVER_SEAT_INDEX`,
  SET_VEHICLE_DOORS_LOCKED / GET_VEHICLE_DOOR_LOCK_STATUS, GET_VEHICLE_PED_IS_USING (ped, BOOL; 0 = só o carro atual),
  GET_SEAT_PED_IS_USING, DELETE_VEHICLE (célula 0 = ponteiro; o caminho do "handler do script" só compara, não lê nulo),
  `_WARP_PED_OUT_OF_VEHICLE`, GET_CLOSEST_VEHICLE (pos, raio, modelo u64, flags). Busca de 4 níveis até 0x00A54D90/0x04F61E80/
  0x04F61F00: só a criação (0x04F61E80, igual à criação de boneco que funciona) e o DELETE (comparação, ver acima).
- Hash de modelo = MurmurHash3_x64_128 (0x04F66DE0, tabela de minúsculas 0x065B23B0), conferido no arquivo; `carro::model_hash`
  bate com 8 hashes que a VISE viu no jogo. 77 nomes de veículo achados no exe (`carro::MODELOS`).
- Da VISE, não medido por nós: valores do bloco de criação, hash do tipo da tarefa `0xB160382E3F59FF92` (não está no exe),
  layout da tarefa (+0x12 status, +0x20 erro, +0x28 entidade).
- Console: `N carro <modelo|0xHASH>`, `N apagarcarro`, `N trancarcarro <n>`. ini: `carros`, `carros_remotos`, `carro_trancar`.
- Veículos do servidor (lv `EntityKind::Vehicle`, modelo no campo nome) viram carros no jogo com `carros_remotos = 1`.
  `link::split_world`: objetos/peds do servidor não ganham mais boneco. Jogador remoto dentro de carro: o protocolo lv não
  diz qual carro/assento — não feito.
- Não feito: soltar os seguradores de tarefa (cada carro gasta 1 dos 96 compartilhados com os bonecos); carros criados ficam
  no mundo depois de um `N reload`.

### Teste de UMA sessão (dono) — copiar `sixm-core.bin`, `carros = 1`, `N reload`
1. `N carro stanierg2`. Ver no log: `carregado`, `o jogo aceitou`, `novo veiculo`, `jogador DENTRO do carro`. Dizer se viu o carro.
   Se não carregar: `N carro akane` / `N carro sanchez` / `N carro banshee`. Se cair: `crashes.log`, `carros = 0`.
2. Sair e entrar no carro: linhas `carro: jogador num veiculo ... assento N` / `a pe`.
3. `N trancarcarro 2`, tentar entrar; `N trancarcarro 1`. Mandar as linhas `SET_VEHICLE_DOORS_LOCKED`.
4. Dentro do carro: `N apagarcarro` → `sumiu (apagado)` esperado.
5. Com base-6m: `carros_remotos = 1`, `N reload`, `/car akane` no chat. Deve aparecer o carro do servidor.
## 2026-12-15 — personagem próprio (`modelo.rs`, `modelo = 0` por padrão) — medido NO ARQUIVO, NADA rodou no jogo
- `SET_PLAYER_MODEL` não serve (VISE: fila que ninguém lê). Caminho escolhido: criar um ped do modelo (mesmo `spawn::create` dos bonecos, já visto) e `_CHANGE_PLAYER_TO_PED` 0x044FCEA0.
- [file] stub: célula 0 = byte jogador (0), 1..2 = Ped, 3/4/5 = BOOL; resultado BOOL. Impl 0x0451BC50 -> 0x0284A940 (velho = LOCAL_PLAYER 0x0AB56E38) -> 0x05C72EF0 (byte "troca em andamento" 0x0A9515A0 = 1/0) -> núcleo 0x01EBA830. O núcleo chama 0x04F61E80 (id do script atual), mas testa id 0 e nulo antes (0x01EBABED..). HAS_MODEL_LOADED 0x044695E0, IS_MODEL_A_PED 0x044604E0, IS_MODEL_VALID 0x0445F9B0: célula 0 = hash u64; busca de 4 níveis sem caminho perigoso. Hashes dos 4 handlers conferidos na imagem viva antes de usar.
- Nome -> hash: MurmurHash3 x64 (constantes achadas em 0x04F66DE0); semente 0 + minúsculas vêm da VISE (bate com os 2 exemplos deles). GET_HASH_KEY devolve 32 bits: não serve.
- Nomes de ped NÃO existem no exe (procurei `a_m_`, `mp_`, `freemode`... nada) e os dados do jogo não estão aqui. Hashes fixos no código: 0xFBF1DAE41545B75D (o modelo do jogador, visto no jogo) e 0x6B13B6B43F959856 (o outro protagonista). Lista de modelos genéricos: `N modelos` no jogo.
- Não medido: se o jogo aceita trocar para um ped de rua (VISE: flag "pode ser jogador" em 0x056FACA0; se recusar, a native devolve false); câmera e controles depois da troca; roupa no ped novo (mesmo caminho do `aparencia_vestir`, que também nunca rodou).
- sixm.ini: `modelo = 1` libera; `modelo_por_sexo = 1` + `modelo_m = 0x...` / `modelo_f = 0x...` (+ `modelo_roupa_m/_f = 0xITEM, ...`) troca ao receber `base6m:identidade` (campo `sexo`); `modelo_esconder = 0` mantém o protagonista visível (padrão: some com alpha 0).
- Console: `N modelos`, `N modelo <nome|0xhash>`, `N modelo volta`, `N vestir 0xITEM ...`. Log: linhas `modelo:`.

### Receita — UMA sessão de jogo (copiar `sixm-core.bin` novo, `N reload` a cada troca do ini)
1. No ini: `modelo = 1`. `N reload`. Ir para uma rua com gente (sem `cru_transito = 2`, senão não tem ninguém).
2. `N modelos`. No log aparece "o seu = 0x..." e a lista de modelos por perto. Escolher um humano (sem "nao humano").
3. `N modelo 0x<esse>`. Esperado: "valido e ped", "jogo aceitou criar", "_CHANGE_PLAYER_TO_PED devolveu true ... e o ped novo". Andar, mirar, entrar num carro: câmera e controles ok? Se devolver false: anotar e parar aqui.
4. `N modelo volta` deve voltar ao protagonista. Se o jogo cair: mandar `crashes.log`.
5. Com outro jogador ou sozinho: `N vestir 0x<item>` (itens do `aparencia_ler`). Log "vestido" ou "passou do tempo".
6. Só se 3 deu certo: `modelo_por_sexo = 1`, `modelo_m`/`modelo_f` com os modelos achados, entrar com um personagem no base-6m.

## 6M-Setup.exe — instalador pequeno que baixa tudo (15/12)

- Problema: amigo recebeu só um zip com a pasta VODKA e extraiu no lugar errado; faltava `%LOCALAPPDATA%\VODKA`.
- `src/setup/setup.cpp` (+ `setup_plan.h`, testado em `tests/tests.cpp`): `6M-Setup.exe` (~1,6 MB, `./build-mingw.sh setup`)
  baixa `hosting/setup-manifest.json` (raw.githubusercontent.com, WinHTTP do `src/core`) e cada arquivo de `hosting/setup/`
  para `%LOCALAPPDATA%\VODKA` (vodka.exe, vodka-launcher.exe, sixm-play.exe, mods\..., `6M-launcher\6M.exe` + config + WebView2Loader.dll),
  confere tamanho + SHA-256 (`.part` e troca no fim), pula o que já está igual, **nunca sobrescreve** arquivos `"keep": true`
  (`mods/sixm.ini`, `6M-launcher/launcher.config.json`) e recusa caminhos com conta/licença. Depois pede a pasta do GTA VI
  (tem que ter `game_scarlett_master.exe`; grava em `game.path` do launcher.config.json com `saveConfigGamePath`, igual ao launcher)
  e cria o atalho "6M" na área de trabalho. O VODKA guarda a pasta do jogo dele mesmo (README do VODKA: escolhe em Play na 1ª vez) —
  o instalador não mexe nisso. Opções: `-manifest URL`, `-dest PASTA`.
- `scripts/pack-installer.sh <6M-windows> <sixm-core.bin> [pasta do launcher]` regenera `hosting/setup/` + manifest (recusa >100 MB).
  Hoje: VODKA v32 (6m-port), core v40, 6M.exe compilado aqui; maior arquivo vodka.exe 30 MB, total 81 MB — cabe no git, sem Releases.
- Launcher: antes de abrir o jogo, `findVodkaDir` (launcher\jogo, launcher, pasta acima, Programs\6M\jogo, %LOCALAPPDATA%\VODKA);
  se não achar, mostra "rode o 6M-Setup.exe" (`kVodkaMissingMsg`).
- Link para o amigo: `hosting/6M-Setup.exe` no GitHub. NÃO testado num Windows (sem wine aqui; testes só compilados).
## 2026-12-15 — HUD limpo de RP (`hud.rs`, `hud = 0` por padrão) — medido NO ARQUIVO, NADA rodou no jogo
- [file] Células e caminhos no topo de `crates/client/src/hud.rs` (objdump + capstone; busca de 4 níveis sem 0x00A54D90/0x04F61E80/0x04F61F00, controle PAUSE_CLOCK achado). Usadas: `_SET_SHOW_MINIMAP_OVERRIDE` (BOOL -> byte `[g_minimapMgr+0x488]`; quem lê NÃO achado, efeito de 0/1 desconhecido), `_STOP_ALL_HUD_MESSAGES_OF_TYPE` (põe {3, tipo} na fila hudMsgMgr+0x1418; hudMsgMgr = u64 em RVA 0x09E249B0), `_SET_MISSION_HUD_OBJECTIVE/LIST/NOTIFICATION_VISIBLE` (BOOL; só agem se o HUD de missão existe, u64 RVA 0x09E24DE0), `_SET_IDENTITY_DISCOVERY_FEED_ENABLED`, `_CLEAR_CACHED_OBJECTIVE`, `_GET_PAUSE_STATE_FLAGS` (só log).
- [file] Lista de mensagens ativas do HUD: contagem u32 em hudMsgMgr+0x143C, array u64 em +0x1440, tipo u32 em entrada+0x48. O laço lê a cada 200 ms e loga os tipos na tela. NÃO medido: se é o mesmo número que o STOP recebe.
- NÃO existem neste jogo: HIDE_HUD_COMPONENT_THIS_FRAME, DISPLAY_RADAR/HUD, THEFEED_*, CLEAR_HELP, bigmap, nome de rua/área. Sem nativa: mapa grande, nome de rua, dinheiro da história, itens do menu de pausa (não feito). Estrelas de procurado: já some com `cru_policia` (visto). CLEAR_FLOATING_HELP não usada (id = chave de tabela desconhecida).
- ini: `hud`, `hud_radar -1|0|1`, `hud_missao`, `hud_feed`, `hud_mensagens 0|1|2`, `hud_parar = 3, 7 | todos`, `hud_pausa`. Console: `N hud`, `N radar 0|1|off`, `N hudmsg <tipos>|todos|off`, `N hudmissao 0|1`.

### Teste de UMA sessão (copiar `sixm-core.bin` novo para `VODKA\mods`, `N reload` depois de mudar o ini)
1. No `sixm.ini`: `hud = 1`, `hud_mensagens = 1`, `hud_pausa = 1`. `N reload`. No log tem que aparecer `hud: hud=1 ...`. Se aparecer `hud: PARADO`, mandar o log e parar.
2. Jogar até aparecer um balão de ajuda / texto de missão / aviso na tela. Mandar as linhas `hud: tipos de mensagem na tela agora: [...]` (dizer o que estava na tela naquela hora).
3. Escrever `N hudmsg todos`. A mensagem some na hora e não volta? Se o jogo cair: mandar `crashes.log`, e trocar por um tipo só (`N hudmsg 3`, um número da linha do passo 2).
4. `N radar 0`: o minimapa sumiu? `N radar 1`: voltou / ficou sempre? `N radar off` devolve ao jogo. Dizer o que viu.
5. Com uma missão ou objetivo na tela: `N hudmissao 1`. O texto do objetivo sumiu?
6. Abrir e fechar o menu de pausa (ESC): mandar as linhas `hud: pausa bits`.
## 2026-12-15 — jogador remoto dentro de carro + pulo (`carros_jogadores`, `corpo`, `boneco_pulo`) — NADA rodou no jogo
- Protocolo (compatível): extensão do State (str8 no fim) repassada pelo servidor C++ no bit `kExt` 0x80 do
  snapshot, só para clientes que mandam extensão. Formato em `crates/client/src/estado.rs` (modelo u64,
  assento, motorista, pos/rot/vel do carro, bits pulo/queda/ragdoll/mira). `lv.rs`: `encode_state_ext`,
  `Entity.ext`, `Link::set_ext`, `Remote.ext`. Servidor: `Client.ext/extCapable`, `writeEntityDelta(..., withExt)`.
- Medido no arquivo: GET/SET_ENTITY_ROTATION (rad, ordem 2), GET/SET_ENTITY_VELOCITY, IS_PED_JUMPING/FALLING/
  RAGDOLL, IS_PLAYER_FREE_AIMING, TASK_JUMP (células e caminho seguro em `game.rs` `mod carro`).
  IS_PED_DUCKING é stub (sempre 0): agachar não dá. Ragdoll/mira no boneco: sem native, só log.
- `carro.rs`: lê o próprio carro/assento/pose a cada tick e manda; cria o carro de cada jogador remoto, senta o
  boneco (puppet.rs para de mover um boneco sentado: `puppet::set_in_vehicle`), move suave (`estado::Suave`,
  Hermite, 150 ms); passageiro usa o carro do motorista; saiu = desce e o carro é apagado. TASK_JUMP na subida do pulo.
- Fantasma: `sixm-ghost --carro akane [--assento N] [--raio 12] [--vel 8]` dirige em círculo; `--pulo 3` pula a pé.
- Testes: `cargo test --release -p sixm-client` ok (+estado 3, carro 4, lv 1, lv_server ghost-no-carro com o
  servidor C++ real); `net_tests` 35/0 (+kExt); zigbuild windows ok.
- Receita de UMA sessão (sozinho com o fantasma): `docs/carros.md`, seção "Jogador no carro".

## 2026-12-15 — menu de pausa sem parar o mundo (`pausa.rs`, `menu_sem_pausa = 0` por padrão, cliente v44) — medido NO ARQUIVO, NADA rodou no jogo
- [file] Relógios por quadro em 0x022264D0: andam só se `0x0ABBE2E0 == 0` (SET_GAME_PAUSED, pedidos 0x0744627A/B) `&& 0x07446278 == 0` ("jogo pausado?" 0x04F7B6A0, ~450 chamadas; bits 1/2 ligados só na transição da contagem de pausadores registrados u32 0x074462F0/0x074462F4, registro 0x022269B0) `&& 0x0ABBE2E1 == 0` (cópia por quadro de 0x07446279, que só 0x00878890 liga — parece foco da janela) — OU `(vaga 1 0x06DD88F4 < 1.0) && trava 0x098F8278` (o jogo já usa esse caminho em 0x028BB4A0). Detalhe no topo de `crates/client/src/pausa.rs`.
- NÃO medido: qual pausador é o menu do ESC; se o nosso gancho roda com o menu aberto (VISE viu nativas de script chegando); se zerar os bits faz a física/bonecos andarem ou só os relógios.
- Código: roda da linha do cliente (não depende do gancho), a cada 50 ms; confere 6 trechos de código do jogo antes (`pausa: PARADO` se não bater). Nível 1 só loga; 2 zera 0x07446278 e 0x0ABBE2E0; 3 também trava + vaga 1 = 0.5 (também a cada tick do gancho), devolve a trava ao fechar; `menu_sem_pausa_foco = 1` zera 0x07446279. Não mexe no dev.rs.
### Teste de UMA sessão (copiar `sixm-core.bin` novo para `VODKA\mods`, `N reload` depois de mudar o ini)
1. No `sixm.ini`: `menu_sem_pausa = 1`. `N reload`. Log: `pausa: menu_sem_pausa 1 ... conferido`. Se `pausa: PARADO`, mandar o log e parar.
2. Abrir o ESC, esperar 5 s, fechar. Abrir o mapa, 5 s, fechar. Mandar as linhas `pausa:` (dizem quais bits ligaram, se o relógio do jogo andou e quantos ticks o nosso gancho rodou).
3. `menu_sem_pausa = 2`, `N reload`. Ficar perto de um carro andando (ou do boneco `N spawn`), abrir o ESC: o mundo continua mexendo atrás do menu? O menu ainda funciona? Fechar e dizer.
4. Se no 3 o mundo ainda parou: `menu_sem_pausa = 3`, `N reload`, repetir. Se o jogo cair: `crashes.log` e voltar para 1.
5. Opcional: `menu_sem_pausa_foco = 1`, clicar fora da janela do jogo: continua rodando?

## 2026-12-15 — pedido: menu ESC só com Mapa + Configurações (`menu_limpo`) — NADA feito no código (não medido)
- [file] Procurado no exe (e95020b2...8993) o padrão `48 B9 <hash>` de 18 nativas de menu de pausa/frontend do GTA V (ACTIVATE_FRONTEND_MENU, SET_PAUSE_MENU_ACTIVE, PAUSE_MENU_ACTIVATE_CONTEXT, RESTART_FRONTEND_MENU, GET_PAUSE_MENU_STATE...): nenhuma existe (nem o hash cru). Controle: `_GET_PAUSE_STATE_FLAGS` achado (0x03E86C1E).
- [file] Os itens (Mapa, Jogo, Loja, Ajuda, Estúdio de fotos, Configurações; abas Jason e Lucia/Mapa/Registro/Progresso, painel esquerdo, dinheiro) NÃO estão como texto/tabela no exe. A interface é Scaleform (`scaleform.gfx`, `rockstar.fwui.*`) e as regras de "mostrar/esconder" vêm de dados fora do exe: `platform:/data/ui/loose/uiConditionStore`, `.../feeds/uiFeedConditions`, `.../helpDataset_core`. Esses arquivos não estão aqui.
- Receita: pegar no PC do dono (pelo VODKA, que lê os RPF do jogo) `data/ui/loose/uiConditionStore` e os `.gfx` do menu de pausa/mapa; achar as condições de cada item; depois ou (a) substituir o arquivo de dados pelo VODKA (como os shader-replace), ou (b) achar no exe quem lê o uiConditionStore e forçar a condição. Sem esses arquivos, qualquer `menu_limpo` seria chute.
### 2026-12-15 — cru v48: celular — sonda de teclas, pad do DISABLE_CONTROL_ACTION, fechar opcional. NADA disto rodou no jogo.
Medido:
- [log teste41, jogo] `DISABLE_CONTROL_ACTION(0, INPUT_PHONE, 0)` todo tick desde 34,95 s e o celular abriu em 203 s: essa combinação NÃO bloqueia. A lista de threads logo depois (204,88 s) não tem script novo: o celular não é um script separado (matar script não resolve).
- [arquivo] tabela de ações (rage__InputType) em 0x618D7F0..0x618FA48: 858 entradas (hash, valor, 0); hash = joaat SEM baixar a caixa. Só duas de celular: INPUT_PHONE (56) e INPUT_CELLPHONE_CANCEL (375); 557 nomes achados. Lista em `crates/client/src/entradas.rs`.
- [arquivo] DISABLE_CONTROL_ACTION e IS_CONTROL_JUST_PRESSED (0x04BCF540 -> 0x04BE8280) usam o mesmo mapa hash->ação (0x00B1B050). O 1º int escolhe o objeto de controle (0x00A335D0: 0, 1 e outros vão para 3 funções diferentes), então o pad importa.
- Não achado: nativa "desligar celular" (MOBILE:: só tem estado/criar/destruir; _ADD_CONTROL_REQUEST usa presets de dados, nomes de celular não medidos).
Novo no ini (relido no `N reload`): `cru_sonda = segundos` (loga `cru: sonda: ... pad P apertou 0xHASH (#valor NOME)` e `celular ativo=.. estado=..`, máx. 400 linhas; ~2574 chamadas por tick só durante a sonda), `cru_controles_pad = 0|1|2`, `cru_celular_fechar = 0|1` (0 = sem _DESTROY_MOBILE_PHONE_FOR_PED).
Receita (uma sessão): `cru_sonda = 30`, `cru_celular_fechar = 0`, `cru_controles =` (vazio), `N reload`, apertar a seta para cima 2 vezes com 3 s entre elas e mandar as linhas `cru: sonda:`. Depois `cru_controles = 0xHASH` e `cru_controles_pad = P` que a sonda mostrou antes do `celular ativo=1`, `cru_sonda = 0`, `N reload`, testar; se abrir, `0xHASH/1`.
## 2026-12-15 — personagem zerado (`zerado.rs`, `zerado = 0` por padrão, cliente v48z) — medido NO ARQUIVO, NADA rodou no jogo
- A cada nascimento (ped novo ou volta da morte, IS_ENTITY_DEAD) zera em +0,5 s, +2 s, +5 s: `_REMOVE_PED_WEAPONS_OF_TYPE` (tipos 1,2,3 = os que os scripts usam; não existe REMOVE_ALL_PED_WEAPONS) + `SET_CURRENT_PED_WEAPON` desarmado 0x5595784F; habilidade especial desligada e barra 0; vida = máx; sangue/molhado/procurado limpos. Todo tick: `DISABLE_CONTROL_ACTION(0, h, 1)` para INPUT_CHARACTER_WHEEL 0x799A5B50, INPUT_SWITCH_CHARACTER 0xA081CCED, INPUT_SPECIAL_ABILITY 0x6ED1217C, _ACTION 0x6481AF93, _PC 0xDDB90CF0 (pares hash/valor achados na tabela de enum do exe). A cada 250 ms: habilidade ativa -> desliga; troca de personagem só log (`zerado_troca = 2` chama STOP_PLAYER_SWITCH).
- Células, hashes e busca de 4 níveis (nenhuma chega em 0x00A54D90/0x04F61E80/0x04F61F00): topo de `crates/client/src/zerado.rs`.
- Gancho para `armas.rs`: `crate::zerado::liberar_armas(true)` = zerado para de tirar armas.
- Dinheiro da história (mapa: banco + carteira): NÃO feito. Carteira = item Cash 0x7C407083 do inventário; mudar = transação de inventário com struct não medida e grava no save. Sem nativa de esconder. Caminho: save base de jogo novo.
- ini: `zerado`, `zerado_armas 0|1|2`, `zerado_armas_tipos`, `zerado_controles 0|1|lista`, `zerado_habilidade`, `zerado_troca 0|1|2`, `zerado_vida`. Console: `N zerar`.
- Também: a linha `cru: threads do jogo` agora só sai quando a lista muda (estado 2/3 do thread rodando não conta) ou a cada 30 s (o log v47 tinha 14 MB disto).
- v47 no jogo (log): lista branca recusou 0x9513bb24 (rodava sempre, saiu 254 ms após o pedido) e 0x5a4d41dc (largado 12,6 s após entrar, junto do "Bem-vindo"); nomes desconhecidos; dono: nenhuma missão, nada quebrou.

## 2026-12-15 — v49d: despejos da memória (`despejo.rs`), só leitura, NADA rodou no jogo ainda
- Console: `N dumpscripts` -> `mods\multisix-scripts.txt` (joaat(raiz) raiz nome); `N dumparquivos` -> `mods\multisix-data-files.txt`;
  `N dumpui` -> `mods\multisix-ui.txt` + `mods\multisix-ui-<n>.bin` (±64 KB em volta de até 24 ocorrências). Status/tamanhos em `mods\multisix-dump-status.txt`.
- Método (NÃO segue structs; 0x01FB2600/0x00FC2240 não foram seguidos): varre por ReadProcessMemory todas as regiões COMMIT legíveis fora de
  imagens, pedaços de 64 MB, numa linha própria (um despejo por vez). Acha âncoras (`story000`, `worldevents`... / `uiConditionStore`,
  `helpDataset_core`, `uiFeedConditions`, `fwuiAreaBlipStyle`, `main_colortable`) e expande para a tabela de nomes (textos terminados em 0 em sequência).
  Validação: scripts = tabela com 10+ nomes e 3+ de `NOMES_DE_SCRIPT`; arquivos = 20+ nomes. Senão grava `RECUSADO: ...` no status.
  dumpui também lista cabeçalhos `GFX`/`CFX` (Scaleform) e nomes `*.gfx`/`*.swf` vistos na memória.
- Se recusar: o TOC decifrado não fica como tabela de texto (ou já foi liberado); próximo passo seria seguir 0x00FC2240 no exe.
## 2026-12-15 — armas pelo servidor (`armas.rs`, `armas = 0` por padrão, cliente v48a) — medido NO ARQUIVO, NADA rodou no jogo
- Struct de 48 bytes do `_GIVE_WEAPON_TO_PED_WITH_OPTIONS` (0x04A87F20 -> 0x0192CE10) lida em 0x0192DA80: +0x10 hash da arma
  (JOAAT minúsculo, `weapon_xxx`), +0x14 hash de item (0 = usa a arma), +0x18 modo da munição (0 = pentes x N, 1 = N balas,
  3 = infinita, 4 = pente infinito), +0x1C N, +0x24 motivo (o exe usa 0x066532DD = joaat "loadout"), +0x28 modo 0|1|2 (sentido
  não medido), +0x2C sem espaço (0 = recusa). +0x00..+0x0F não lidos. Detalhes e offsets do pedido no topo de `armas.rs`.
- A native cria uma tarefa de script com um TOKEN de tipo (0x0192D3C0) cujo tipo não está no exe (token errado derruba o jogo,
  VISE). Por isso o cliente NÃO chama a native: chama as duas funções de dentro dela (0x0192DA80 monta, 0x0192D2A0 entrega
  ao inventário) com a mesma trava (0x0AAD44E0); pula só a tarefa. 7 trechos de bytes conferidos na imagem viva antes.
- Tirar: `_REMOVE_ALL_PED_WEAPONS_OF_CATEGORY` classes 1, 2, 3. Na mão: GET_CURRENT_PED_WEAPON. Lista: tabela de armas do jogo
  ([0x0A922FC0] +0x14 contagem, [+0x18] offsets, [0x0AB83EC0]+off+0x20 hash) + HAS_PED_GOT_WEAPON. Munição: GET_PED_AMMO_TYPE_FROM_WEAPON
  + SET/GET_PED_AMMO_BY_TYPE. Busca de 4 níveis sem 0x00A54D90/0x04F61E80/0x04F61F00 em tudo que é chamado.
- Nomes: só 9 hashes `weapon_*` estão no exe; o resto (pistol, smg...) são nomes do GTA V NÃO conferidos. `N armas todas` loga a tabela real.
- Console: `N arma <nome|0xHASH> [municao]`, `N tirararmas`, `N armas [todas]`, `N municao <nome> <n>`. ini: `armas = 1`,
  `arma_modo`, `arma_sem_espaco`, `arma_motivo`. Servidor: `TriggerClientEvent('__lv:arma', id, 'weapon_pistol', 100)` /
  `('__lv:arma', id, 'tirar')` / `('__lv:arma', id, 'municao', 'weapon_pistol', 50)`; base-6m `server/armas.lua` (`/arma`, `/tirararmas`, admin).
- Com `armas = 1` o cliente chama `zerado::liberar_armas(true)`: o `zerado` para de tirar armas no nascimento.
- NÃO medido: se a arma vai para a mão, limites de porte (VISE: 2 longas/2 curtas/1), significado de `arma_modo`.
- Teste (uma sessão): `armas = 1`, copiar `sixm-core.bin`, `N reload`; `N armas todas` (manda as linhas `armas:`); `N arma minigun 500`;
  `N armas`; `N tirararmas`; `N armas`. Se `RECUSADO` sem espaço: `arma_sem_espaco = 1` + reload. Se cair: `crashes.log`, `armas = 0`.

## 2026-12-15 — v53d: `N dumpscripts` lê o REGISTRO de scripts do jogo (medido no exe, só leitura)
- v49d (varredura de textos) foi RECUSADO no jogo: 31098 tabelas, 20,9 GB lidos, nenhuma com nomes de script. Os nomes não ficam na memória.
- Medido em 0x029DE990 (função real atrás do ponteiro de largada 0x06C32278): tabela hash. `qtd = u32 [RVA 0x09DD7C60]`,
  `baldes = [RVA 0x09DD7C58]` (u32 por balde, -1 = vazio), `entradas = [RVA 0x09DD7C48]`, entrada 12 bytes {hash, valor, próxima}.
  `valor & 0x3FFFFF` = índice no streaming (0x3FFFFF = não carregável); o jogo pega o programa com 0x04DA24A0(RVA 0x09DD7BC8, (u32[0x09DD7BD4]&0x3F)<<22 | índice).
- `N dumpscripts` agora: lista TODOS os hashes registrados -> `mods\multisix-scripts.txt` (hash, carregável, índice, nome se for dos 75 conhecidos).
  Valida: qtd 1..1M, cada hash no balde certo, sem laço. Senão `RECUSADO` em `mods\multisix-dump-status.txt`.
- Só hash: para nomes, testar listas de palavras contra os hashes fora do jogo (joaat). NÃO feito: gancho na largada (escreveria no jogo) e TOC de 0x00FC2240.

### 2026-12-15 — cliente v73c: combate pelo tick do script, linha perf, onesync no log — NÃO visto no jogo
- Log do teste a dois (v72L): `combat: cannot read the local player: timeout: no script tick took the job` vinha junto com a queda
  do ritmo do gancho (~1800 ticks/s no começo, ~210 ticks/s no fim = FPS baixo). O combate pedia 5 `run_native` seguidos com
  250 ms cada, a cada 2 s, e o laço principal ficava parado esperando; com poucos quadros nenhum tick caía na janela.
  Agora `combat::vivo` lê PLAYER_PED_ID / IS_ENTITY_DEAD (e vida/colete quando medidos) dentro do gancho a cada 200 ms, e o
  respawn (SET_ENTITY_COORDS_NO_OFFSET_DEFERRED, mesmas células) roda no próximo tick. O laço só pega a última leitura.
- Linha `perf:` a cada 10 s (`perf = 0` desliga): tempo do laço principal, ticks/s do gancho, ms/s do nosso trabalho por
  módulo (total/pior tick), job pendente, bonecos, linhas de log. Serve para achar quem derruba o FPS.
- Linha `puppets: #..` a cada 10 s (era 2 s). Linha `config: onesync on|off` no começo do log.
- `carros_jogadores` estava 0 no log do Ian (`carro: ... carros_jogadores=0`): por isso a moto não aparecia para o amigo.
- Autosave: NADA medido no repo para desligar. Ver `docs/combate-pvp.md` (receita).

### 2026-12-16 — cliente (tag autosave1): `sem_autosave` (autosave.rs), desligado por padrão — NÃO visto no jogo
- Medido no exe (capstone, SHA-256 e95020b2...8993): o "autosave ligado" é o byte `objeto + 0x410` (0x0447F5E0; objeto vem do método virtual
  +0x48 de `[[RVA 0x0AAD3CE0]+8]`). 0x044817F0 (só `_REQUEST_SCRIPT_SAVE`) exige esse byte == 1. `_REQUEST_AUTO_SAVE` NÃO olha esse byte.
  Segundo bloqueio de salvamento por script: byte RVA 0x078B2778 (0x028BB4E0), escrito em 0x0289B475/0x02876FEE (1) e 0x01E3D93B (0). NÃO usado.
- Chave nova `sem_autosave = 0|1|2` (padrão 0). 1 = log das 4 nativas de salvar; 2 = também zera +0x410 (devolve no reload). Se o motor respeita: NÃO VERIFICADO.
- Correção: o RVA do global é 0x0AAD3CE0 (não 0x06AD3CE0, erro de conta em notas anteriores desta sessão; o código usa 0x0AAD3CE0 e confere os bytes de 0x0447F5E0).
- Linha `perf:` ganhou o módulo `autosave` (16 slots).
- Ainda sem trabalho nesta rodada: ícone só no mapa, nome de qualquer tamanho, dano PvP, ESC só com Mapa/Configurações (precisam de medida no jogo ou dados de UI).

### 2026-12-16 — auto-update do cliente (`atualizar.rs`, `.github/workflows/core.yml`) — NÃO rodou no Windows
- Push em `multiplayer/**` -> GitHub Actions compila o `sixm-core.bin` e publica no release `core-latest` com `core-update.json`
  (`scripts/core-manifest.py`). O cliente (`auto_update = 0|1|2`, padrão 0; `auto_update_intervalo`) confere o SHA-256, baixa por WinHTTP,
  troca o arquivo e (nível 2) recarrega sozinho. Reversão automática se o jogo cair em 30 s. Tudo em `docs/auto-update.md`.
- Medido/feito: 10 testes isolados passam (Linux); build Windows exit 0; DLL importa as 9 funções WinHTTP e exporta `sixm_run`; o
  `core-update.json` gerado do DLL real passa no validador do cliente. NÃO feito: rodar no Windows, rodar o workflow no GitHub.

### 2026-12-16 — versão obrigatória (bloqueio total) + crate `sixm-update` — NÃO rodou no Windows
- `atualizar.rs` virou a crate `crates/update` (`sixm-update`), usada pelo cliente e pelo `sixm-play`. Nova chave `versao_obrigatoria`
  (padrão LIGADA, pedido explícito do dono; `= 0` desliga). Dentro do jogo: `win.rs::portao_versao` roda antes de tudo; sem a versão
  oficial (e sem conseguir baixar) mostra aviso e encerra o jogo em 15 s. `sixm-play` não abre o jogo sem a versão oficial.
  Detalhes e limites em `docs/auto-update.md`. Testes: `cargo test --release -p sixm-update` (18).


### 2026-12-16 — nome de blip de qualquer tamanho (`nomelongo.rs`, `blip_nome_longo = 0` por padrão) — medido NO ARQUIVO, NADA rodou no jogo
- Medido (capstone, exe e95020b2...8993): o valor da tabela de texto é um OBJETO com vtable; `[vtable+8](obj, 0, saída)` grava o ponteiro do
  texto em `saída+0x18`. Classe SIMPLES (vtable RVA 0x06501A20, slot +8 = 0x03756770): ponteiro em `objeto+8`. Classe LOCAL (vtable RVA
  0x06501A60, slot +8 = 0x037565C0): vetor de entradas de 0x20 bytes em `[objeto+0x10]` (contagem u32 em `+0xC`), ponteiro em `entrada+0`.
  Não há tamanho guardado: o consumidor lê até o NUL. Detalhes e receita em `docs/blips.md` (seção "Nome do blip de qualquer tamanho").
- `N textohashtroca <hash> <texto>`: se o texto não cabe no lugar e `blip_nome_longo = 1`, aponta o campo para um buffer nosso (máx. 256 bytes
  UTF-8, o que passar é cortado com aviso; até 64 hashes por sessão). `N textohashvolta <hash>` e o `N reload` devolvem o ponteiro original.
- Novo `N textolayout <hash>` (só mede: objeto, vtable, classe, 0x80 bytes com o ponteiro marcado, entradas da classe LOCAL, campo escolhido
  ou motivo da recusa) e `N textolayout <hash> teste` (troca por texto de teste, relê pelo caminho do jogo, devolve, relê).
- Só escreve com bytes do exe conferidos, vtable+slot medidos, ponteiro exatamente no campo esperado, sob a trava de texto; relê e desfaz se não bater.
- Arquivos: `crates/client/src/nomelongo.rs` (novo, 24 testes isolados), 1 linha em `lib.rs`, 3 em `net.rs` (chave do ini), `cmd.rs`
  (`TextoLayout`, limite do `textohashtroca` 200 -> 1024), `win.rs` (~15 linhas: troca/volta/dispatch/reload).
- NÃO medido: qual classe o hash de blip usa; se a UI do mapa tem buffer de tamanho fixo; o que acontece se o jogo destruir o objeto com o ponteiro nosso.
  A troca vale para o HASH (todos os blips com esse hash); nome por blip precisaria de inserção na tabela (não feita).


## 2026-12-16 — ícone só no mapa (`canais.rs`, agente-icone) — medido NO ARQUIVO, NADA rodou no jogo
- [file] +0xA9 do blip = máscara de canais de exibição (bit0 radar, bit1 pausemap, bit2 hash 0xC06E0B70 sem nome, bit3 compass,
  bit4 legend); escritor `0x01558FC0`, classificador por quadro `0x006C64B4` (exige `[+0x114] & 0x2023 == 3`), listas por canal
  em `gerente+0x998/0xB38/0xCD8/0xE78`, hash do canal de cada vista vem dos dados (RPF). Detalhes e RVAs: `docs/blips.md` ("Ícone só no mapa").
- NÃO achado: qual campo/nativa liga o ícone 3D no mundo. ASSUMIDO (não medido): é um destes canais (bit 2 ou 3). `N blipcanalteste`
  mostra qual no jogo; `N blipmundo` despeja os 0x150 bytes de um blip com e sem 3D.
- Código: `crates/client/src/canais.rs` (novo), chaves `blip_so_mapa`/`blip_mascara` em `blip.rs` (`blip_so_mapa = 0` padrão), comandos
  `blipmundo`/`blipcanal`/`blipcanalteste` em `cmd.rs` + 3 braços em `win.rs`; a chamada fica no `blip::vivo::script_tick` (sem slot novo de perf).

### 2026-12-16 — dano no PvP "por raio" (`pvpraio.rs`, `pvp.rs`, `N pvpteste`), tudo desligado — NADA rodou no jogo
- Novo `combate_tiro`: o atirador calcula o acerto (raio da câmera x cápsula do boneco) e manda o `Msg::Shot` que já existia; não precisa o jogo deixar mirar no boneco.
  Vítima: `combate_dano` -> `APPLY_DAMAGE_TO_PED` (medida no exe) em vez de `SET_ENTITY_HEALTH`. Servidor `lv` já decidia tudo; `crates/server`/`crates/proto` intactos.
- Medido no exe: vida é float truncado (>= 1 se vivo), morto = vida < 0,001 (`morto_em = 0`), ped ignora os BOOLs do `SET_ENTITY_HEALTH`, `_SET_ENTITY_TARGETTABLE` c3 é máscara
  de bits (`combate_alvo = 0` não fazia nada), relação de grupo só 0..5 (ordem relação, grupo, grupo). Detalhes e o que falta: `docs/combate-pvp.md` (seção v75).
- `N pvpteste [vida|morte|mira|raio]` (`combate_teste = 1`): mede no jogo parado e escreve linhas `pvpteste:` no log; o agente principal lê e fecha os desconhecidos.
- Arquivos mexidos fora do tema: `lib.rs` (1 linha), `cmd.rs` (variante `PvpTeste` + 2 linhas), `win.rs` (bloco de `__lv:damage` trocado por `pvp::vivo::evento`, `vitals`, ignorar
  tiro em si mesmo, comando `PvpTeste`). Nenhum slot novo de perf: o `pvp` continua no slot 3 (agora com um tique rápido de 10 ms só com `combate_tiro`/`pvpteste`).


## 2026-12-16 — menu ESC só com Mapa + Configurações (`esc.rs`, `menu_esc_so_mapa_config = 0` por padrão) — medido NO ARQUIVO, NADA rodou no jogo
- Detalhe completo: `docs/menu-esc.md`. Itens do ESC (6 linhas da lista de pausa) != abas do mapa (Jason/Lucia/Registro/Progresso, app `map` = joaat("map") 0x8646B488): só as linhas são tratadas.
- [file] Sem natives de menu de pausa no catálogo VISE. A lista de pausa é um nó-fonte de layout com 7 filhos (6 linhas + `rage__fwuiStackPanel`) lido pelo parser genérico 0x04062610 (VISE usa isto para inserir linhas; os 7 símbolos e 4 vtables dele batem com este exe). Fonte: 1º filho +0x48, irmão +0x30, flag +0x1A&0x20 = array cru; atributos [nó+8] (u16 em +0x10, entradas 0x18); widgets: u32 +0x16C, vetor +0x170.
- Código: gancho de 14 bytes no prólogo de 0x04062610 (trampolim, threads suspensas, 7 trechos + 4 vtables conferidos). `menu_esc_medir = 1` só despeja a fonte (`sixm-out-esc-fonte-N.txt`); `menu_esc_so_mapa_config = 1` reescreve só ponteiros de irmão para pular as linhas que não são Mapa (nome/hash `map`) e Configurações (linha 5); recusa se não achar exatamente essas duas. Reload devolve os ponteiros e tira o gancho.
- Console: `N esc` (ESC aberto, parado) despeja widgets-linha vivos e rótulos; `N esc estado`; `N esc volta`. Ferramenta `tools/rpf_ui_scan.py` (somente leitura) varre RPF atrás de streams zlib com marcas de UI (data.rpf tem 481 MB: a ferramenta de leitura do ambiente só entrega até 400 MB, então NÃO foi lido).
- Receita de teste: ver `docs/menu-esc.md` §5. Quem lê o log: procurar `esc:` (lista VISTA? RECUSADO? reduzida?) e o arquivo `sixm-out-esc-fonte-1.txt`.

## 2026-12-16 — mundo branco (`branco.rs`, `mundo_branco = 0` por padrão, cliente v80w) — NADA rodou no jogo
- Preset que liga junto: lista branca de scripts (`cru_bloquear = 4`), cru (celular/missões/blips/HUD/eventos/polícia/trânsito), zerado, sem_autosave 2.
- Novo: `cru::vivo::largada_cedo` toma o slot de largada (0x06C32278) assim que o jogo grava 0x029DE990, antes do jogador (`mundo_branco_cedo` 0|1|2; 1 = só log antes do jogador).
- Desconhecidos e receitas (thread próprio P6, calar story000, trânsito pelo servidor): `docs/mundo-branco.md`.

## 2026-12-18 — corpo OTHER na tela de personagem (`npc.rs`, `npc_catalogo.rs`, `rostos.rs`) — NADA rodou no jogo
- Grade OTHER no rp-personagens: 399 peds comuns (VISE `ped_catalog_data.hpp`, categorias Ambient Male/Female, de Kerosene
  `peds.txt`, MIT; sem "nude"); hash conferido com `modelo::model_hash` para todos. Prévia: `SixmStagePed(id)` cria o ped
  (spawn.rs), põe no lugar do jogador no palco e esconde o jogador (nunca troca o jogador). Entrar: `SixmSetPlayerModel(id)`
  -> CHANGE_PLAYER_PED (mesmos argumentos do protagonista.rs), antigo escondido em (4000, 4000, 2500); o palco só solta depois.
  Guarda `sixm-npc-guarda.txt`/`sixm-npc-caiu.txt` (2 quedas suspeitas = OTHER desligado na versão). Limites: 24 peds criados e
  2 trocas por sessão.
- Fotos: sem REGISTER_PEDHEADSHOT nesta build; o cliente não lê a imagem do jogo. Usa a captura do VODKA v0.7.2
  (`larp-gpu/src/capture.rs`: `LARP_CAPTURE` + arquivo `now`), ligada pelo loader (`<mods>\sixm-cache\quadros`, desliga com
  `sixm-sem-captura.txt`). A camada do 6M some (`visible` = 0) durante a foto. Fotos em `mods\sixm-cache\rostos\<id>.png`.
- Roupas: com corpo OTHER a loja mostra "NOT AVAILABLE"; `SixmWearItem` recusa tudo (`roupa::confere_npc`); servidor recusa.

## 2026-12-18 — v159: fotos dos rostos sem LARP_CAPTURE (o v158c fechou carregando)
- MEDIDO no v158c: com `LARP_CAPTURE` posto pelo loader no boot, o VODKA salvou frame-1..512 em `sixm-cache\quadros`
  durante o carregamento e o jogo fechou ~1,4 s depois do frame-512 (launcher.log para sem erro). Agora o loader só põe a
  variável com `mods\sixm-captura-vodka.txt` (opt-in); o cliente apaga os quadros velhos.
- Caminho novo: `port/patches/0003-6m-face-photo.patch` (precisa do build do VODKA no CI, 6m-port.yml): o cliente pede UM
  quadro no bloco `V2_OFF + 1024` da memória da camada (recorte + 160x160); o VODKA lê o back buffer antes da camada do 6M
  (a tela não some), converte 8/10 bits ou FP16 HDR para RGBA8 e escreve na área v1. Nunca antes de 600 presents.
  Conferido: `cargo xwin check -p larp-gpu` sem erro; conversão/redução testadas fora do VODKA. NÃO rodou no jogo.
