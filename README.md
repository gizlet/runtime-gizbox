# `gizlet/runtime-gizbox` (`io.gizlet.runtime-gizbox`)

Shared **2.5D true-3D game engine runtime** for **Gizlet OS** (ARM64 OpenGL ES 3.0, Mali-G31 MC1 optimized for native `640×480` @ locked `30.0 FPS`) and **Desktop** (macOS / Linux OpenGL 3.3 Core PBR), built on [`gizlet/game-kit`](https://github.com/gizlet/game-kit).

Just like Godot runs `.pck` packages or LÖVE runs `.love` archives, `runtime-gizbox` runs standalone **`.gbx` game packages** (or loose project directories during development) containing data-driven scenes, 3D/HD-2D assets, and sandboxed **Lua 5.4** scripts — with zero per-game Rust cross-compilation!

## Using `runtime-gizbox` in a Gizlet OS Game

A Gizbox game ships only its `.gbx` payload (plus icon and metadata) and declares `runtime-gizbox` as its Schema 3 `runner`:

```toml
[[packages]]
target = "aarch64-unknown-linux-gnu"
tier = "lite"
runner = "github.com/gizlet/runtime-gizbox"
entry = "game.gbx"
```

## Architecture (4 Engine Layers)

1. **Stage 1 — Runtime Core, `.gbx` VFS & Schema 3 Runner (`gizbox-core`, `gizbox-render`, `gizbox-app`, `gizbox-launch`)**
   - Dual rendering profiles: Desktop PBR (`2048×2048` shadows, full normal/roughness maps) and Handheld Mali-G31 (`640×480` 1:1 native, Early-Z opaque/cutout split, `448×448` tightened shadow map, `384px` textures, `GL_LINEAR_MIPMAP_NEAREST`).
   - Zero-dependency static `aarch64-unknown-linux-musl` `bin/launch` launcher executing `bin/gizbox` via Runtime 1 `gizlet-run`.
2. **Stage 2 — Chunked Large Worlds, Live Editing & Pathfinding (`gizbox-world`)**
   - `16m × 16m` frustum-culled static prop chunks with localized dirty-chunk GPU rebuilds (chop trees, place fences/campfires/crates live without rebuilding the world).
   - Automatic `NavGrid` + 8-directional A* pathfinding with line-of-sight smoothing for click-to-move, NPCs, companions, and wildlife.
   - Data-driven `scenes/*.json` world specs, proximity triggers, and multi-scene portals.
3. **Stage 3 — glTF 2.0 Skeletal Animation, HD-2D Sprites & RPG Interactions (`gizbox-anim`)**
   - Standard glTF/GLB `skins` (`JOINTS_0`, `WEIGHTS_0`, `inverseBindMatrices`) + keyframe animation clip player with crossfade blending + named bone socket attachments + handheld 1-bone fast skinning & distance LOD throttling.
   - Shadow-casting HD-2D billboard sprites and terrain-conforming glowing ground interaction rings.
4. **Stage 4 — Gamepad UI, 3D Audio, Lua 5.4 Scripting & `.gbx` Cooker (`gizbox-ui`, `gizbox-audio`, `gizbox-script`, `gizbox-pack`)**
   - Focus-navigable gamepad + mouse UI: RPG portrait + typewriter dialog with choices, inventory/craft/build menu, manual arithmetic coin-counting trade counter, radar minimap, world-space badges & floating popups, pause & multi-slot save menu, startup CJK glyph pre-seeding.
   - Procedural tropical island soundscape + 3D spatial SFX + WAV/OGG/MP3 playback via `game-kit-host::audio`.
   - Sandboxed Lua 5.4 (`gbx.*` API) + atomic JSON save slots (`GIZLET_SAVE_DIR`).
   - Offline `gizbox pack` cooker (`game-kit-pack` ETC2/texture resizing/normal-map stripping).

## Quick Start (Desktop)

```sh
# Run the flagship example directly from source directory
cargo run --release -p gizbox-app -- run examples/little-hunter

# Cook & pack a handheld .gbx game file
cargo run --release -p gizbox-app -- pack --profile handheld examples/little-hunter -o dist/little-hunter.gbx

# Run the packed .gbx file
cargo run --release -p gizbox-app -- run dist/little-hunter.gbx

# Run headless visual regression screenshots
cargo run --release -p gizbox-app -- run --shot shots/ examples/little-hunter
```
