# Gizbox Creator Guide (`runtime-gizbox` v1.0)

Build true-3D 2.5D games for Desktop (macOS / Linux) and **Gizlet OS ARM64 handhelds (R36S V30 `640×480 @ 30 FPS`)** using **pure JSON + Lua 5.4** — zero Rust/C++ compilation needed!

Your entire game ships as a single portable **`.gbx`** package run by the shared Gizlet runtime `io.gizlet.runtime-gizbox`.

---

## 1. Quick Start (60 Seconds to First Playable 3D Game)

```bash
# Inspect all 16 built-in 3D cast entries & 9 swappable hand weapons
gizbox cast

# Scaffold a new project (templates: coop | arpg | shooter | tactics | sushi)
gizbox init ./my-dungeon --template arpg

# Run live from folder on desktop (edit scripts/main.lua & rerun instantly!)
gizbox run ./my-dungeon

# Pack into a standalone handheld-optimized .gbx archive
gizbox pack --profile handheld ./my-dungeon -o game.gbx

# Capture automated 640x480 verification screenshots headlessly
gizbox run --quality handheld --shot ./shots ./game.gbx
```

---

## 2. Project Layout (`.gbx` Package)

```
my-game/
├── game.json          # Game manifest (id, title, mode, input_mode, lighting, bgm)
├── scenes/
│   └── main.json      # Terrain preset & static/mutable props
├── scripts/
│   └── main.lua       # Complete game logic in sandboxed Lua 5.4
└── assets/            # Optional custom textures / glTF models / WAV clips
```

### `game.json` Fields

```json
{
  "id": "dev.creator.ember-dungeon",
  "name": "Ember Dungeon",
  "name_zh": "余烬地牢",
  "version": "0.1.0",
  "entry_script": "scripts/main.lua",
  "initial_scene": "scenes/crypt.json",
  "window_title": "Ember Dungeon",
  "mode": "scripted",
  "input_mode": "single",
  "lighting": "dungeon",
  "bgm": "dungeon",
  "camera_distance": 24.0,
  "camera_pitch_deg": 56.0
}
```

- `mode`: `"scripted"` (recommended for all new games: 100% Lua-driven actors, combat, co-op, camera & HUD) or `"adventure"` (legacy Little Hunter template).
- `input_mode`: `"single"` | `"twin_stick"` | `"coop"` (auto-detects 2 physical gamepads, or seamlessly splits 1 handheld into Left-Stick P1 + Right-Stick P2!).
- `lighting`: `"tropical"` | `"dungeon"` | `"neon"` | `"temple"` | `"tactics"` | `"sushi"` | `"sushi_dark"`.
- `bgm`: `"island"` | `"dungeon"` | `"neon"` | `"coop"` | `"tactics"` | `"sushi"`.

---

## 3. Built-in Character Cast & Swappable Weapons

Just like Nintendo's shared cast, every `.gbx` game can immediately spawn any of **13 built-in 3D characters/creatures** and equip **9 swappable right-hand socket weapons** with zero modeling work:

| Model ID | Name (ZH) | Role | Default Weapon |
| --- | --- | --- | --- |
| `ranger` | 小猎人 · 林恩 | Exploration / Survival Hero | `axe` |
| `merchant` | 商队老板 · 老周 | Merchant / NPC Guide | `staff` |
| `spark_red` | 星火 · 焰红 | Co-op Hero A (Warm Ember) | `wrench` |
| `spark_cyan` | 星火 · 蔚蓝 | Co-op Hero B (Cobalt Volt) | `wrench` |
| `knight` | 余烬骑士 · 艾伦 | Melee ARPG Hero | `sword` |
| `mage` | 星辉法师 · 莉娜 | Arcane ARPG Hero | `staff` |
| `gunner` | 霓虹特工 · 凯 | Twin-Stick Shooter Hero | `blaster` |
| `fox` | 灵狐伙伴 · 绒尾 | Real glTF 2.0 Skinned Companion | `none` |
| `skeleton` | 骸骨战士 | Dungeon / Melee Enemy | `sword` |
| `slime` | 晶核史莱姆 | Bouncy Tinted Slime Enemy | `none` |
| `drone` | 安保机兵 | Hovering Ranged Security Drone | `none` |
| `boss_golem` | 黑曜石巨像 | Large Boss Guardian | `greatsword` |
| `chef` | 寿司主厨 | Sushi Chef / Kitchen NPC (white toque!) | `none` |
| `rogue` | 夜宵游侠 · 旅人 | Hooded Agile / Eater Hero | `none` |
| `hen` | 农场小鸡 | Tameable Farm Hen | `none` |
| `sheep` | 棉绒小羊 | Fluffy Tameable Pasture Sheep | `none` |
| `deer` | 林间小鹿 | Shy Woodland Antlered Deer | `none` |
| `boar` | 丛林野猪 | Wild Charging Jungle Boar (tameable with bait) | `none` |
| `wolf` | 深林灰狼 | Fierce Guardian Forest Wolf (tameable with bait) | `none` |
| `plate` | 回转寿司盘 | Sculpted Glazed Ceramic Sushi Plate (tintable) | `none` |
| `assets/models/*.glb` | 自定义 3D 模型 | Any custom glTF 2.0 / GLB prop or actor inside `.gbx`! | `none` |

**Swappable hand weapons (`gbx.actor.set_weapon(id, name)`):**
`none`, `axe`, `staff`, `sword`, `greatsword`, `blaster`, `shotgun`, `laser`, `wrench`.

---

## 4. Built-in Terrain Presets & Architectural Prefabs

- **Terrain presets (`terrain_preset` in `scenes/*.json`)**:
  `island_cove`, `interior`, `flat_meadow`, `dungeon_crypt`, `neon_arena`, `coop_temple`, `tactics_grid`, `sushi_room`.
- **Built-in props (`prefab` in `scenes/*.json` or `gbx.world.place_prop`)**:
  - Island/Camp: `palm`, `broadleaf`, `hut`, `tent`, `campfire`, `fence`, `jetty`, `barrel`, `crate`, `chest`, `log_pile`, `stump`, `boulder`, `notice_board`
  - Dungeon ARPG: `stone_wall`, `stone_pillar`, `torch_sconce`, `portal_gate`
  - Sci-Fi Shooter: `neon_wall`, `neon_crate`, `energy_barrier`
  - Co-op Temple: `pressure_plate`, `bridge_tile` (walkable deck over water!), `energy_crystal`, `temple_wall`
  - Tactics & Izakaya Sushi: `tactics_cover`, `conveyor_seg`, `sushi_stool`, `paper_lantern`, `tatami_mat`

---

## 5. Lua 5.4 `gbx.*` API Reference

### Lifecycle Callbacks
- `on_init()` — runs once on startup.
- `on_update(dt)` — runs every frame (`dt` in seconds, clamped to `<= 0.05`).
- `on_actor_damaged(id, dmg, team, tag, hp_left)` — fired on melee/projectile/manual damage.
- `on_actor_died(id, team, tag, x, z)` — fired when an actor's HP reaches 0.
- `on_projectile_hit(proj_tag, target_id, x, z)` — fired when a projectile hits an actor.
- `on_ui_event(kind, panel_id, arg1, arg2)` — dialog/menu/trade/pause actions.

### Input (`gbx.input`)
- `local p1 = gbx.input.player(1)` / `local p2 = gbx.input.player(2)`
  - Fields: `move_x`, `move_y`, `aim_x`, `aim_y`, `a`, `b`, `x`, `y`, `l1`, `r1`, `l2`, `r2`, plus rising-edge `*_pressed` (`a_pressed`..`r2_pressed`, `up_pressed`, `down_pressed`, `left_pressed`, `right_pressed`).
- `gbx.input.pad_count()` — number of connected physical gamepads (`>= 2` enables true 2-controller co-op automatically!).
- `gbx.input.is_coop_shared()` — true when single handheld is in Left-Stick P1 + Right-Stick P2 mode.

### Actors (`gbx.actor` & `gbx.cast`)
- `local id = gbx.actor.spawn({ model, team, tag, x, z, yaw, scale, hp, max_hp, radius, weapon, color, label, show_hp, fast_lod })`
- `gbx.actor.despawn(id)` / `gbx.actor.clear()`
- `gbx.actor.get(id)` / `gbx.actor.list(team_or_nil)`
- `gbx.actor.move(id, vx, vz, dt, face_move)` — moves with automatic wall collision sliding & bridge walking!
- `gbx.actor.move_toward(id, tx, tz, speed, dt)`
- `gbx.actor.set_pos(id, x, z, yaw)` / `set_weapon(id, w)` / `set_model(id, m)` / `set_hp(id, hp, max_hp)` / `set_color(id, r, g, b)` / `set_label(id, text)` / `set_anim(id, speed_blend, swing_t, flash_t)` / `set_scale_xyz(id, sx, sy, sz)` / `set_y_offset(id, y_off)`
- `gbx.world.height_at(x, z)` — synchronous 3D terrain elevation lookup (for Tactics High Ground / chasm detection!).
- `gbx.world.nearest_prop(x, z, max_dist, tag_or_nil)` — synchronous lookup of the closest interactable world prop (trees, berry bushes, tents, custom `.glb` barns, chests!).
- `gbx.actor.damage(id, amount, kx, kz, is_crit)`

### Combat & Projectiles (`gbx.combat`)
- `gbx.combat.melee_arc({ attacker, x, z, yaw, radius, arc_deg, damage, knockback, target_team, crit_chance, color })`
- `gbx.combat.spawn_projectile({ owner, team, tag, x, y, z, vx, vz, radius, damage, life, color, scale, pierce, explosive_radius })`
- `gbx.combat.find_nearest(x, z, team, max_dist)` -> actor table + `.dist` (great for handheld soft auto-aim!).

### 3D FX, Dynamic Lights & Camera (`gbx.fx` & `gbx.camera`)
- `gbx.fx.beam(x0, y0, z0, x1, y1, z1, r, g, b, width)` — glowing 3D energy tether / laser beam.
- `gbx.fx.ring(x, z, radius, r, g, b)` — glowing ground telegraph / plate / AoE ring.
- `gbx.fx.tile(x, z, size, r, g, b)` — glowing terrain-conforming square tile for Tactics SRPG move/attack/cursor ranges!
- `gbx.fx.loot_beam(x, z, r, g, b, height)` — vertical Diablo/Torchlight glowing rarity pillar.
- `gbx.fx.light(slot_0_or_1, x, y, z, radius, r, g, b, intensity)` — real-time GPU dynamic point light!
- `gbx.fx.shake(intensity, duration)` / `gbx.fx.hitstop(secs)`
- `gbx.camera.set(x, y, z, distance, pitch_deg, yaw)`
- `gbx.camera.follow_pair(x1, z1, x2, z2, min_dist, max_dist)` — auto-zooms to keep 2 co-op heroes in frame!

### UI, Custom 2D Canvas, Custom Audio & Save (`gbx.ui`, `gbx.audio`, `gbx.save`)
- `gbx.ui.screen_size()` -> `(w, h)` current framebuffer dimensions (`640×480` on V30 handheld).
- `gbx.ui.draw_image(path, x, y, w, h, alpha)` — draws any custom PNG/JPG inside `.gbx` (Title Cover Art, custom portraits, icons).
- `gbx.ui.draw_panel(x, y, w, h, bg_rgba, border_rgba, border_w)` / `gbx.ui.draw_rect(x, y, w, h, r, g, b, a)` / `gbx.ui.draw_text(x, y, size, text, r, g, b, a, centered)` — immediate-mode custom 2D UI drawing!
- `gbx.ui.set_hud({ custom_left, hp, max_hp, mp, max_mp, hp2, max_hp2, p1_label, p2_label, boss_name, boss_hp, boss_max_hp, skills, banner, time_label, prompt_hint })`
- `gbx.ui.toast(text, secs)` / `gbx.ui.popup(x, y, z, text, r, g, b)` / `gbx.ui.show_dialog(...)` / `gbx.ui.open_menu(...)` / `gbx.ui.open_trade(...)`
- `gbx.audio.play_bgm_file(path, gain)` / `gbx.audio.play_sfx_file(path, vol)` — stream custom `.ogg` (Ogg Vorbis) or `.wav` audio straight from `.gbx`!
- `gbx.audio.start_bgm(gain, theme)` / `gbx.audio.play_sfx(name, vol)` (presets: `slash`, `whirlwind`, `fireball`, `gun`, `shotgun`, `laser`, `hit`, `crit`, `hurt`, `dash`, `loot`, `plate`, `bridge`, `victory`, `gameover`, `coin`, `chop`, `build`, `portal`, `tile_move`, `turn_start`, `eat`, `gulp`, `combo`, `alarm`, `tame`, `sheep`, `wolf`, `sleep`)
- `gbx.save.write(slot, lua_table)` / `gbx.save.read(slot)` / `gbx.save.exists(slot)`

---

## 6. Included Cross-Genre Showcase Games (`examples/`)

All six games run on the exact same `runtime-gizbox` binary:
1. `examples/little-hunter/` — Island survival + manual arithmetic trading RPG (`ranger`, `merchant`, `fox`, `hen`)
2. `examples/twin-sparks/` — Dual-gamepad / Single-handheld Dual-Stick Co-op Puzzle (`spark_red`, `spark_cyan`, `fox`)
3. `examples/ember-dungeon/` — Torchlight/Diablo 3D Dungeon ARPG (`knight`, `mage`, `skeleton`, `slime`, `boss_golem`)
4. `examples/neon-breach/` — Top-Down 3D Twin-Stick Cover Shooter (`gunner`, `drone`, `skeleton`, `boss_golem`)
5. `examples/ember-tactics/` — 3D Terraced Turn-Based Strategy RPG (`knight`, `mage`, `gunner`, `fox`, `skeleton`, `slime`, `boss_golem`)
6. `examples/overeaten-gbx/` — Conveyor-Belt Sushi Remake of *Overeaten* (`rogue`, `knight`, `mage`, `ranger`, `boss_golem`, `skeleton`, `chef`, `plate`)
