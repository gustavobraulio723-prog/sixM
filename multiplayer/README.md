# 6M network core

Game-agnostic multiplayer core: wire protocol, dedicated server, load bot. Nothing here
knows about GTA VI. The only game-specific piece (the *adapter*: read the local ped, create/move/remove
remote peds) is not written yet and lives in a future `client` crate.

## Layout

| Crate | What it is |
| --- | --- |
| `crates/proto` | Packet encode/decode, quantization, sequence math. Pure, no I/O. |
| `crates/server` | UDP server: handshake, per-client validation, rate limit, interest culling, snapshots. |
| `crates/loadbot` | N fake players on one thread; checks every received position against where that bot should be. |
| `crates/client` | In-game DLL for the `mods` folder of larp/VODKA. `game.rs` holds every build-specific value. Today: read-only probe that records memory around the local ped to `sixm-probe.bin`. |

## Build, test, run

```
cargo build --release
cargo test --release
./target/release/sixm-server --bind 0.0.0.0:30120 --max-players 64 --snapshot-hz 20 --radius-m 300 --near-m 100 --always 8 --budget 24 --compress 1
./target/release/sixm-loadbot --server 127.0.0.1:30120 --bots 64 --seconds 15 --spacing-m 5 [--loss-pct 5] [--observers 4] [--interp-delay-ms 0]
```

The loadbot also runs the client interpolation buffer (`proto::interp`) in its first `--observers` bots and
prints how far the drawn position is from where each bot really was, per send-rate class.

`--spacing-m 5` puts all bots in view of each other (worst case). `--spacing-m 60` spreads them so culling kicks in.

Client DLL (cross-built from Linux; needs `pip install ziglang cargo-zigbuild` and `rustup target add x86_64-pc-windows-gnu`):

```
./build-windows.sh
```

It fills `bin/`. Copy into `<VODKA folder>\mods\`:

- `sixm_client.dll` — a small loader; VODKA loads it and it stays loaded until the game closes.
- `sixm-core.bin` — the client itself. It can be replaced while the game runs: write the new file, then put
  `<number> reload` in `sixm-cmd.txt` and the loader starts the new one (old copies stay in memory, idle).
- `sixm.ini` (`server = ip:port`, `name = ...`, `protocol`, `puppets`, `spawn`, `probe`, `entrada`), read again on every reload.
  `entrada = 0|1|2` (default 0) is the direct map entry module; plan and measuring recipe in `docs/entrada-direta.md`.
  `entrada_sessao = 0|1|2|3` (default 0) reads how the game starts its session and can ask for a new story once; measured in the executable, not tested in the game.

Logs: `sixm-client.log` (client), `sixm-loader.log` (loader). The loader leaves `sixm-core-run-*.bin` copies and
removes old ones at the next game start. To remove 6M, delete the DLL and the `.bin` files.
`tools/analyze_probe.py` searches a probe recording for position candidates.

## Measured on game build 1.0.2.1 (BLAKE3 b99f876b...), 2026-12-14

- Local player global and ped component tables: RVAs from the Vodka source, confirmed at runtime (the probe found a ped with entity type 3 and a ped-kind handle).
- Ped world position: f32 x,y,z at +0x70 of ped ECS component 0x32. Confirmed live (straight boat run).
- Heading: forward vector f32 x,y at +0x50 of the same component; z is up. Confirmed live (heading equals direction of travel).
- Ped pool header: element size 0x100, u32 at +0x0C = 600 (read as capacity), u32 at +0x10 = 147 (read as used). One dump.
- The local ped had 49 ECS components, an ambient ped 36; only 27 of 112 scanned peds had component 0x32 (a position).
- In game: the client loaded, connected to sixm-server.exe on the same PC and answered console commands (`sixm-cmd.txt`).
- Writing a new position into component 0x32 +0x70 of an ambient ped does NOT move it: the value stayed for about 3 s, then the ped was back on its own path (one test, player stationary). That field is a copy, not the authority.
- Native handlers: RVAs/hashes from the VISE catalogue (letilav0/VISE, MIT, same SHA-256 as this file) with argument shapes from ragetools/vi-natives. Checked on the user's file: all 6829 handlers embed the catalogued hash. Script interpreter entry at RVA 0x03DE2550, prologue identical in the file and in the running game. No native has been called by this client yet.
- Not measured: how to create or move a remote ped, how the game starts a session (to enter the map without the story intro).

## Protocol (version 1)

UDP, little-endian, header `M6 | version | kind`. Position is i32 centimetres in the game's own
coordinate system (the protocol never assumes which axis is up), yaw is u16 turns, velocity is i16 in 1/16 m/s.
One player entry in a snapshot is 25 bytes; one datagram carries at most 47 entries (1200-byte cap).
Compressed snapshot (kind 20, default): a 12-byte origin (the viewer's position) and i16 centimetre offsets,
19 bytes per entry, still exact to 1 cm; the server falls back to the full form beyond 327 m on an axis.

Scaling (server `select_entries`): nothing beyond `--radius-m`; within `--near-m` every snapshot, up to twice
that every 2nd, beyond every 4th; the `--always` nearest players every snapshot; when a viewer would get more
than `--budget` entries per snapshot on average (a crowd) everyone else is sent 2x/4x/8x less often, never
less than once per 8 snapshots. `proto::interp` is the matching client buffer: it renders each player one
send gap plus one snapshot behind, so the pose is interpolated between two samples at every rate, and
extrapolates from velocity for at most 0.25 s after a loss. It is not wired into the in-game puppets yet.

Server sends: Accept / Reject, Snapshot (tick, ack of the client's last state seq, entries), Roster (names, 1 Hz and on join/leave).
Client sends: Connect (retried until Accept), State (session, seq, state), Disconnect.

## Status

Measured 2026-12-14 on loopback, 2 vCPU VM shared with other jobs, bots and server on the same machine, 20 Hz,
bots walking 5 m/s on 10 m circles. "Before" = `--always 0 --budget 100000 --compress 0`.

| Bots, layout | Download per bot before | after | Server CPU (one core) | Drawn position vs truth (after) |
|---|---|---|---|---|
| 32, all together | 128 kbit/s | 65 kbit/s | 0.5% | mean 10 cm, p95 15 cm, 0-0.1% extrapolated |
| 32, 60 m apart | 59 kbit/s | 51 kbit/s | 0.5% | mean 6-8 cm, p95 11 cm |
| 64, all together | 259 kbit/s | 73 kbit/s | 1.2% | mean 9 cm, p95 15 cm, 0-2% extrapolated |
| 64, 60 m apart | 82 kbit/s | 63 kbit/s | 0.9% | mean 11-13 cm, p95 16 cm |

64 together: compression alone is 92 -> 73 kbit/s; `--budget 16` gives 52 kbit/s; with 5% simulated loss the
error stays at mean 9.5 cm (max 60 cm). A fixed 100 ms delay instead of the adaptive one extrapolates 50% of the
frames of players sent every 4th snapshot. No lost snapshots and no wrong positions in any run.

Not built yet:
- Reliable/ordered channel. Roster is resent every second instead; events like chat or damage need a real one.
- Delta compression against the last acked snapshot.
- Speed limit is only *counted* (`suspect_moves`), not enforced.
- Master server, launcher page, Lua scripting.
- Showing remote players in the game (creating and moving peds). Needs reverse engineering of the build; nothing measured yet.
- Heading (yaw) is sent as 0 until the rotation is measured.
- No encryption or auth: anyone who can reach the port can connect.
