-- 星火战棋 · Ember Tactics (3D Turn-Based Strategy RPG on runtime-gizbox)
-- Features: 10×10 terraced 3D chessboard, BFS move/attack tiles, High Ground +25% bonus,
-- Knockback-into-chasm instant KO, Mage 3×3 AoE Fireball, smooth L1/R1 90° board orbit, Enemy AI!

local GRID = 10
local TILE = 2.0

local function tpos(gx, gz)
  return (gx - 4.5) * TILE, (gz - 4.5) * TILE
end

local function in_bounds(gx, gz)
  return gx >= 0 and gx < GRID and gz >= 0 and gz < GRID
end

local function is_chasm(gx, gz)
  if not in_bounds(gx, gz) then return true end
  local x, z = tpos(gx, gz)
  return gbx.world.height_at(x, z) < 0.0
end

local function is_high_ground(gx, gz)
  if not in_bounds(gx, gz) then return false end
  local x, z = tpos(gx, gz)
  return gbx.world.height_at(x, z) > 0.90
end

local function key(gx, gz)
  return gx * 16 + gz
end

local G = {
  turn = 1,
  phase = "move",      -- "browse" | "move" | "act" | "enemy" | "victory" | "defeat"
  cx = 3, cz = 8,
  cam_idx = 0,         -- 0..3 -> 90° orbit increments
  units = {},
  sel = nil,           -- selected hero unit table
  orig_gx = 0, orig_gz = 0,
  use_skill = false,
  move_tiles = {},     -- key -> {gx, gz}
  atk_tiles = {},      -- key -> {gx, gz}
  enemy_queue = {},
  enemy_timer = 0.0,
  score = 0,
  best_turns = 99,
  sim_t = 0.0,
  beam_fx = nil,       -- {x0,y0,z0, x1,y1,z1, r,g,b, t}
  hold_dir_t = 0.0,
}

local function unit_at(gx, gz)
  for _, u in ipairs(G.units) do
    if u.alive and u.gx == gx and u.gz == gz then
      return u
    end
  end
  return nil
end

local function sync_unit_pos(u, yaw)
  local x, z = tpos(u.gx, u.gz)
  gbx.actor.set_pos(u.id, x, z, yaw or u.yaw)
  if yaw then u.yaw = yaw end
end

local function compute_move_tiles(u)
  local vis = {}
  local q = { { gx = u.gx, gz = u.gz, d = 0 } }
  vis[key(u.gx, u.gz)] = { gx = u.gx, gz = u.gz }
  local head = 1
  local dirs = { {1,0}, {-1,0}, {0,1}, {0,-1} }
  while head <= #q do
    local cur = q[head]
    head = head + 1
    if cur.d < u.move then
      for _, dd in ipairs(dirs) do
        local nx, nz = cur.gx + dd[1], cur.gz + dd[2]
        local k = key(nx, nz)
        if in_bounds(nx, nz) and not is_chasm(nx, nz) and not vis[k] then
          local occ = unit_at(nx, nz)
          if not occ or occ.team == u.team then
            vis[k] = { gx = nx, gz = nz }
            q[#q + 1] = { gx = nx, gz = nz, d = cur.d + 1 }
          end
        end
      end
    end
  end
  -- Cannot stop on another ally's tile
  for k, cell in pairs(vis) do
    local occ = unit_at(cell.gx, cell.gz)
    if occ and occ ~= u then
      vis[k] = nil
    end
  end
  return vis
end

local function compute_atk_tiles(u)
  local out = {}
  local rmin = u.rmin or 1
  local rmax = u.range
  for gx = 0, GRID - 1 do
    for gz = 0, GRID - 1 do
      local md = math.abs(gx - u.gx) + math.abs(gz - u.gz)
      if md >= rmin and md <= rmax and not is_chasm(gx, gz) then
        out[key(gx, gz)] = { gx = gx, gz = gz }
      end
    end
  end
  return out
end

local function select_hero(u)
  G.sel = u
  G.orig_gx, G.orig_gz = u.gx, u.gz
  G.cx, G.cz = u.gx, u.gz
  G.use_skill = false
  G.move_tiles = compute_move_tiles(u)
  G.atk_tiles = compute_atk_tiles(u)
  G.phase = "move"
end

local function count_alive(team)
  local n = 0
  for _, u in ipairs(G.units) do
    if u.alive and u.team == team then n = n + 1 end
  end
  return n
end

local function check_battle_end()
  if count_alive("enemy") == 0 then
    G.phase = "victory"
    G.score = G.score + math.max(100, 600 - G.turn * 45)
    if G.turn < G.best_turns then
      G.best_turns = G.turn
      gbx.save.write("tactics_best", { best_turns = G.best_turns, best_score = G.score })
    end
    gbx.audio.play_sfx("win", 0.95)
    gbx.ui.show_dialog({
      id = "battle_end",
      speaker = "战棋捷报 · 完胜",
      badge = "胜",
      color = { 0.92, 0.72, 0.22 },
      text = string.format("第 %d 回合全歼星火要塞敌军！\n战果总分：%d 分（历史最快 %d 回合）", G.turn, G.score, G.best_turns),
      choices = {
        { id = "retry", label = "再战一局" },
        { id = "quit",  label = "退出游戏" },
      },
    })
    return true
  elseif count_alive("player") == 0 then
    G.phase = "defeat"
    gbx.audio.play_sfx("hurt", 0.9)
    gbx.ui.show_dialog({
      id = "battle_end",
      speaker = "战局失利",
      badge = "败",
      color = { 0.72, 0.22, 0.22 },
      text = "我方小队全员阵亡……试试抢占高地（+25% 伤害）或用狙击手将敌军推入深渊！",
      choices = {
        { id = "retry", label = "重新挑战" },
        { id = "quit",  label = "退出游戏" },
      },
    })
    return true
  end
  return false
end

local function apply_damage(att, def, base_dmg, knockback)
  if not def or not def.alive then return end
  local high_bonus = (is_high_ground(att.gx, att.gz) and not is_high_ground(def.gx, def.gz)) and 1.25 or 1.0
  local dmg = math.floor(base_dmg * high_bonus + 0.5)
  local ax, az = tpos(att.gx, att.gz)
  local dx, dz = tpos(def.gx, def.gz)
  local yaw = math.atan2(dx - ax, dz - az)
  sync_unit_pos(att, yaw)
  gbx.actor.set_anim(att.id, 0.0, 0.32, 0.0)

  -- Beam visual for ranged / magic strikes
  if att.range > 1 then
    local col = att.role == "mage" and { 1.0, 0.48, 0.14 } or { 0.22, 0.94, 1.0 }
    G.beam_fx = {
      x0 = ax, y0 = gbx.world.height_at(ax, az) + 1.15, z0 = az,
      x1 = dx, y1 = gbx.world.height_at(dx, dz) + 1.05, z1 = dz,
      r = col[1], g = col[2], b = col[3], t = 0.28,
    }
  end

  def.hp = def.hp - dmg
  gbx.actor.set_hp(def.id, math.max(0, def.hp), def.max_hp)
  gbx.actor.set_anim(def.id, 0.0, nil, 0.20)
  local hy = gbx.world.height_at(dx, dz) + 1.8
  if high_bonus > 1.0 then
    gbx.ui.popup(dx, hy, dz, string.format("高地 -%d!", dmg), 1.0, 0.88, 0.24)
    gbx.audio.play_sfx("crit", 0.88)
  else
    gbx.ui.popup(dx, hy, dz, string.format("-%d", dmg), 1.0, 0.94, 0.84)
    gbx.audio.play_sfx("hit", 0.82)
  end
  gbx.world.spawn_particles(att.role == "mage" and "explosion" or "gold", dx, hy - 0.8, dz, 10)
  gbx.fx.shake(0.32, 0.16)

  if def.hp <= 0 then
    def.alive = false
    gbx.actor.despawn(def.id)
    if def.team == "enemy" then G.score = G.score + (def.is_boss and 220 or 90) end
    gbx.world.spawn_particles("fire", dx, hy - 0.6, dz, 14)
    return
  end

  -- Into-the-Breach style Knockback! Pushing into a chasm = instant KO!
  if knockback and def.alive then
    local sx, sz = 0, 0
    if math.abs(def.gx - att.gx) >= math.abs(def.gz - att.gz) then
      sx = (def.gx >= att.gx) and 1 or -1
    else
      sz = (def.gz >= att.gz) and 1 or -1
    end
    local ngx, ngz = def.gx + sx, def.gz + sz
    if is_chasm(ngx, ngz) then
      def.gx, def.gz = ngx, ngz
      local kx, kz = tpos(ngx, ngz)
      def.alive = false
      def.hp = 0
      gbx.actor.despawn(def.id)
      G.score = G.score + 160
      gbx.ui.popup(kx, 1.4, kz, "坠崖秒杀!", 0.28, 0.94, 1.0)
      gbx.world.spawn_particles("cyan", kx, 0.2, kz, 16)
      gbx.audio.play_sfx("crit", 0.95)
      gbx.fx.shake(0.55, 0.24)
    elseif in_bounds(ngx, ngz) and not unit_at(ngx, ngz) then
      def.gx, def.gz = ngx, ngz
      sync_unit_pos(def)
      local kx, kz = tpos(ngx, ngz)
      gbx.ui.popup(kx, gbx.world.height_at(kx, kz) + 1.6, kz, "击退!", 0.45, 0.92, 1.0)
    else
      -- Wall/Unit collision bonus damage!
      def.hp = def.hp - 12
      gbx.actor.set_hp(def.id, math.max(0, def.hp), def.max_hp)
      gbx.ui.popup(dx, hy + 0.35, dz, "撞击 -12", 1.0, 0.66, 0.24)
      if def.hp <= 0 then
        def.alive = false
        gbx.actor.despawn(def.id)
        G.score = G.score + 90
      end
    end
  end
end

local function finish_unit_turn(u)
  u.acted = true
  gbx.actor.set_color(u.id, 0.62, 0.65, 0.72)
  G.sel = nil
  G.move_tiles = {}
  G.atk_tiles = {}
  G.use_skill = false
  if check_battle_end() then return end

  -- Auto-select next ready hero, or start Enemy Turn if all acted!
  for _, h in ipairs(G.units) do
    if h.alive and h.team == "player" and not h.acted then
      select_hero(h)
      return
    end
  end
  G.phase = "enemy"
  G.enemy_queue = {}
  for _, e in ipairs(G.units) do
    if e.alive and e.team == "enemy" then
      G.enemy_queue[#G.enemy_queue + 1] = e
    end
  end
  G.enemy_timer = 0.45
  gbx.ui.toast("敌方回合 · 小心高地与包围！", 1.6)
end

local function start_player_turn()
  G.turn = G.turn + 1
  local first = nil
  for _, u in ipairs(G.units) do
    if u.alive and u.team == "player" then
      u.acted = false
      gbx.actor.set_color(u.id, 1.0, 1.0, 1.0)
      if not first then first = u end
    end
  end
  gbx.audio.play_sfx("turn_start", 0.82)
  gbx.ui.toast(string.format("第 %d 回合 · 我方行动", G.turn), 1.8)
  if first then select_hero(first) end
end

local function spawn_squads()
  gbx.actor.clear()
  G.units = {}
  G.turn = 1
  G.score = 0
  G.sel = nil
  G.use_skill = false
  G.beam_fx = nil

  local roster = {
    -- Player Squad (South side)
    { name = "余烬骑士", role = "knight", model = "knight", weapon = "sword", team = "player", gx = 3, gz = 8, hp = 140, move = 4, range = 1, atk = 38, skill = "冲锋击退", knock = true,  scale = 1.08 },
    { name = "星辉法师", role = "mage",   model = "mage",   weapon = "staff", team = "player", gx = 6, gz = 8, hp = 95,  move = 3, range = 3, atk = 34, skill = "3×3火球",  aoe = true,    scale = 1.04 },
    { name = "霓虹狙击", role = "gunner", model = "gunner", weapon = "blaster",team= "player", gx = 2, gz = 7, hp = 105, move = 4, range = 4, atk = 30, skill = "震荡推射", knock = true,  scale = 1.04 },
    { name = "灵狐斥候", role = "fox",    model = "fox",    weapon = "none",  team = "player", gx = 7, gz = 7, hp = 90,  move = 5, range = 1, atk = 34, skill = "疾风突袭", knock = false, scale = 1.00 },
    -- Enemy Squad (North Dais & Twin Citadels + Chasm bait!)
    { name = "黑曜石统领", role = "boss", model = "boss_golem", weapon = "greatsword", team = "enemy", gx = 4, gz = 1, hp = 185, move = 2, range = 1, atk = 36, is_boss = true, scale = 1.24 },
    { name = "骸骨剑士",   role = "skel", model = "skeleton",   weapon = "sword",      team = "enemy", gx = 2, gz = 4, hp = 85,  move = 3, range = 1, atk = 26, scale = 1.02 },
    { name = "骸骨卫兵",   role = "skel", model = "skeleton",   weapon = "sword",      team = "enemy", gx = 7, gz = 4, hp = 85,  move = 3, range = 1, atk = 26, scale = 1.02 },
    { name = "晶核史莱姆", role = "slime",model = "slime",      weapon = "none",       team = "enemy", gx = 3, gz = 2, hp = 70,  move = 3, range = 1, atk = 20, scale = 1.05, color = {0.32, 0.88, 1.0} },
    { name = "赤焰史莱姆", role = "slime",model = "slime",      weapon = "none",       team = "enemy", gx = 5, gz = 5, hp = 70,  move = 3, range = 1, atk = 20, scale = 1.05, color = {1.0, 0.44, 0.24} },
  }

  for _, r in ipairs(roster) do
    local x, z = tpos(r.gx, r.gz)
    local yaw = r.team == "player" and math.pi or 0.0
    local id = gbx.actor.spawn({
      model = r.model,
      team = r.team,
      tag = r.role,
      x = x, z = z, yaw = yaw,
      scale = r.scale,
      hp = r.hp, max_hp = r.hp,
      weapon = r.weapon,
      color = r.color or { 1.0, 1.0, 1.0 },
      label = r.name,
      show_hp = true,
      fast_lod = (r.team == "enemy" and not r.is_boss),
    })
    r.id = id
    r.max_hp = r.hp
    r.yaw = yaw
    r.alive = true
    r.acted = false
    G.units[#G.units + 1] = r
  end

  -- Start immediately on our Ember Knight with move range highlighted!
  select_hero(G.units[1])
  gbx.audio.play_sfx("turn_start", 0.8)
  gbx.ui.toast("第 1 回合 · 占领高地(+25%)或击退敌人坠崖！", 3.0)
end

function on_init()
  local saved = gbx.save.read("tactics_best")
  if saved and saved.best_turns then G.best_turns = saved.best_turns end
  gbx.ui.set_minimap(false)
  spawn_squads()
end

function on_ui_event(kind, id, choice)
  if kind == "dialog_choice" and id == "battle_end" then
    gbx.ui.close()
    if choice == "retry" then
      spawn_squads()
    else
      gbx.quit()
    end
  end
end

local function step_enemy_ai(dt)
  G.enemy_timer = G.enemy_timer - dt
  if G.enemy_timer > 0 then return end
  if #G.enemy_queue == 0 then
    start_player_turn()
    return
  end
  local e = table.remove(G.enemy_queue, 1)
  if not e or not e.alive then
    G.enemy_timer = 0.05
    return
  end

  -- Pick nearest alive hero
  local target, best_d = nil, 999
  for _, h in ipairs(G.units) do
    if h.alive and h.team == "player" then
      local d = math.abs(h.gx - e.gx) + math.abs(h.gz - e.gz)
      if d < best_d then best_d = d; target = h end
    end
  end
  if not target then
    check_battle_end()
    return
  end

  -- BFS move to best tile closest to target (with High Ground tie-breaker!)
  local reach = compute_move_tiles(e)
  local best_gx, best_gz, best_score = e.gx, e.gz, -9999
  for _, cell in pairs(reach) do
    local d = math.abs(cell.gx - target.gx) + math.abs(cell.gz - target.gz)
    local sc = -d * 10 + (is_high_ground(cell.gx, cell.gz) and 3 or 0)
    if d == 1 then sc = sc + 25 end
    if sc > best_score then
      best_score = sc
      best_gx, best_gz = cell.gx, cell.gz
    end
  end
  e.gx, e.gz = best_gx, best_gz
  local tx, tz = tpos(target.gx, target.gz)
  local ex, ez = tpos(e.gx, e.gz)
  sync_unit_pos(e, math.atan2(tx - ex, tz - ez))
  G.cx, G.cz = e.gx, e.gz

  if math.abs(e.gx - target.gx) + math.abs(e.gz - target.gz) <= e.range then
    apply_damage(e, target, e.atk, false)
  end
  if check_battle_end() then return end
  G.enemy_timer = 0.50
end

local function screen_dir_to_grid(sx, sz)
  -- Rotate input direction cleanly to match the current 90° camera orbit!
  local k = G.cam_idx % 4
  if k == 0 then return sx, sz
  elseif k == 1 then return sz, -sx
  elseif k == 2 then return -sx, -sz
  else return -sz, sx end
end

local function cycle_next_hero()
  local start_i = 1
  if G.sel then
    for i, u in ipairs(G.units) do
      if u == G.sel then start_i = i + 1; break end
    end
  end
  for off = 0, #G.units - 1 do
    local u = G.units[((start_i + off - 1) % #G.units) + 1]
    if u.alive and u.team == "player" and not u.acted then
      select_hero(u)
      gbx.audio.play_sfx("tile_move", 0.72)
      return
    end
  end
end

local function draw_board_overlays()
  -- Subtle cyan markers on central chasm traps so Knockback-KO opportunities pop!
  for _, ch in ipairs({ {4,2}, {5,2}, {4,7}, {5,7} }) do
    local x, z = tpos(ch[1], ch[2])
    gbx.fx.ring(x, z, 0.72, 0.20, 0.84, 1.0)
  end

  if G.phase == "move" then
    for _, c in pairs(G.move_tiles) do
      local x, z = tpos(c.gx, c.gz)
      gbx.fx.tile(x, z, 1.84, 0.22, 0.62, 1.0)
    end
  elseif G.phase == "act" then
    for _, c in pairs(G.atk_tiles) do
      local x, z = tpos(c.gx, c.gz)
      gbx.fx.tile(x, z, 1.84, 1.0, 0.26, 0.22)
    end
    -- Mage 3×3 AoE preview on cursor
    if G.sel and G.sel.aoe and G.use_skill and G.atk_tiles[key(G.cx, G.cz)] then
      for dx = -1, 1 do
        for dz = -1, 1 do
          if in_bounds(G.cx + dx, G.cz + dz) and not is_chasm(G.cx + dx, G.cz + dz) then
            local x, z = tpos(G.cx + dx, G.cz + dz)
            gbx.fx.tile(x, z, 1.90, 1.0, 0.56, 0.14)
          end
        end
      end
    end
  end

  -- Active cursor tile + ready ally rings
  local cx, cz = tpos(G.cx, G.cz)
  local pulse = 0.85 + 0.15 * math.sin(G.sim_t * 6.0)
  gbx.fx.tile(cx, cz, 1.92, 1.0 * pulse, 0.86 * pulse, 0.20)
  gbx.fx.ring(cx, cz, 0.96, 1.0, 0.92, 0.30)

  for _, u in ipairs(G.units) do
    if u.alive and u.team == "player" and not u.acted then
      local ux, uz = tpos(u.gx, u.gz)
      gbx.fx.ring(ux, uz, 0.68, 0.28, 0.96, 0.52)
    end
  end

  if G.beam_fx then
    local b = G.beam_fx
    gbx.fx.beam(b.x0, b.y0, b.z0, b.x1, b.y1, b.z1, b.r, b.g, b.b, 0.18)
  end
end

function on_update(dt)
  G.sim_t = G.sim_t + dt
  if G.beam_fx then
    G.beam_fx.t = G.beam_fx.t - dt
    if G.beam_fx.t <= 0 then G.beam_fx = nil end
  end

  local p = gbx.input.player(1)

  -- Smooth L1 / R1 90° board orbit anytime!
  if p.l1_pressed then
    G.cam_idx = (G.cam_idx + 3) % 4
    gbx.audio.play_sfx("tile_move", 0.65)
  elseif p.r1_pressed then
    G.cam_idx = (G.cam_idx + 1) % 4
    gbx.audio.play_sfx("tile_move", 0.65)
  end

  if G.phase == "enemy" then
    step_enemy_ai(dt)
  elseif G.phase == "browse" or G.phase == "move" or G.phase == "act" then
    -- Discrete tile movement (edge press or held auto-repeat every 0.16s)
    local dx, dz = 0, 0
    if p.left_pressed then dx = -1
    elseif p.right_pressed then dx = 1
    elseif p.up_pressed then dz = -1
    elseif p.down_pressed then dz = 1
    elseif math.abs(p.move_x) > 0.65 or math.abs(p.move_y) > 0.65 then
      G.hold_dir_t = G.hold_dir_t + dt
      if G.hold_dir_t >= 0.18 then
        G.hold_dir_t = 0.0
        if math.abs(p.move_x) >= math.abs(p.move_y) then
          dx = p.move_x > 0 and 1 or -1
        else
          dz = p.move_y > 0 and -1 or 1
        end
      end
    else
      G.hold_dir_t = 0.0
    end

    if dx ~= 0 or dz ~= 0 then
      local gx_d, gz_d = screen_dir_to_grid(dx, dz)
      local nx = math.max(0, math.min(GRID - 1, G.cx + gx_d))
      local nz = math.max(0, math.min(GRID - 1, G.cz + gz_d))
      if nx ~= G.cx or nz ~= G.cz then
        G.cx, G.cz = nx, nz
        gbx.audio.play_sfx("tile_move", 0.60)
      end
    end

    if p.y_pressed then
      cycle_next_hero()
    end

    if p.x_pressed and G.sel then
      if G.phase == "move" then
        -- Stay in place & switch to Attack/Skill directly
        G.atk_tiles = compute_atk_tiles(G.sel)
        G.use_skill = true
        G.phase = "act"
        gbx.audio.play_sfx("ui_ok", 0.72)
      elseif G.phase == "act" then
        G.use_skill = not G.use_skill
        gbx.audio.play_sfx("ui_move", 0.68)
      end
    end

    if p.b_pressed then
      if G.phase == "act" and G.sel then
        G.sel.gx, G.sel.gz = G.orig_gx, G.orig_gz
        sync_unit_pos(G.sel)
        G.move_tiles = compute_move_tiles(G.sel)
        G.phase = "move"
        G.use_skill = false
        gbx.audio.play_sfx("ui_cancel", 0.65)
      elseif G.phase == "move" and G.sel then
        G.sel = nil
        G.move_tiles = {}
        G.atk_tiles = {}
        G.phase = "browse"
        gbx.audio.play_sfx("ui_cancel", 0.65)
      end
    end

    if p.a_pressed then
      if G.phase == "browse" then
        local u = unit_at(G.cx, G.cz)
        if u and u.team == "player" and not u.acted then
          select_hero(u)
          gbx.audio.play_sfx("ui_ok", 0.75)
        end
      elseif G.phase == "move" and G.sel then
        local target_u = unit_at(G.cx, G.cz)
        if target_u and target_u.team == "player" and not target_u.acted and target_u ~= G.sel then
          select_hero(target_u)
          gbx.audio.play_sfx("ui_ok", 0.72)
        elseif G.move_tiles[key(G.cx, G.cz)] then
          G.sel.gx, G.sel.gz = G.cx, G.cz
          sync_unit_pos(G.sel)
          G.atk_tiles = compute_atk_tiles(G.sel)
          G.phase = "act"
          gbx.audio.play_sfx("tile_move", 0.80)
          -- Snap cursor onto an enemy in range if one exists for snappy gamepad UX!
          for _, e in ipairs(G.units) do
            if e.alive and e.team == "enemy" and G.atk_tiles[key(e.gx, e.gz)] then
              G.cx, G.cz = e.gx, e.gz
              break
            end
          end
        end
      elseif G.phase == "act" and G.sel then
        local u = G.sel
        if G.atk_tiles[key(G.cx, G.cz)] then
          if u.aoe and G.use_skill then
            local hit_any = false
            for _, e in ipairs(G.units) do
              if e.alive and e.team == "enemy" and math.abs(e.gx - G.cx) <= 1 and math.abs(e.gz - G.cz) <= 1 then
                apply_damage(u, e, u.atk + 6, false)
                hit_any = true
              end
            end
            if hit_any then finish_unit_turn(u) else gbx.ui.toast("范围内没有敌人，按[A]原地待机", 1.5) end
          else
            local enemy = unit_at(G.cx, G.cz)
            if enemy and enemy.team == "enemy" then
              apply_damage(u, enemy, u.atk, u.knock and (G.use_skill or u.role == "gunner"))
              finish_unit_turn(u)
            elseif G.cx == u.gx and G.cz == u.gz then
              finish_unit_turn(u)
            else
              gbx.ui.toast("请选中红色格内的敌人，或点自身待机", 1.5)
            end
          end
        elseif G.cx == u.gx and G.cz == u.gz then
          finish_unit_turn(u)
        end
      end
    end
  end

  draw_board_overlays()

  -- Smooth orbit camera tracking cursor
  local cx, cz = tpos(G.cx, G.cz)
  local cam_yaw = 0.62 + (G.cam_idx % 4) * (math.pi * 0.5)
  gbx.camera.set(cx * 0.42, 0.85, cz * 0.42, 27.5, 55.0, cam_yaw)

  -- Dynamic HUD
  local focus = unit_at(G.cx, G.cz) or G.sel or G.units[1]
  local boss = G.units[5]
  local elev = is_chasm(G.cx, G.cz) and "深渊(坠崖秒杀)" or (is_high_ground(G.cx, G.cz) and "高地(+25%伤)" or "平地")
  local phase_zh = ({ browse = "选人", move = "选蓝格移动", act = "选红格攻击/待机", enemy = "敌方回合", victory = "完胜", defeat = "阵亡" })[G.phase] or ""
  gbx.ui.set_hud({
    title = "星火战棋",
    scene_label = string.format("第%d回合 · %s", G.turn, phase_zh),
    time_label = elev,
    hp = focus and focus.hp or 0,
    max_hp = focus and focus.max_hp or 100,
    p1_label = focus and string.format("%s ATK:%d 移:%d 射:%d", focus.name, focus.atk, focus.move, focus.range) or "",
    custom_left = string.format("我方:%d  敌军:%d  战果:%d", count_alive("player"), count_alive("enemy"), G.score),
    boss_name = (boss and boss.alive) and "黑曜石统领 (高地Boss)" or nil,
    boss_hp = (boss and boss.alive) and boss.hp or nil,
    boss_max_hp = (boss and boss.alive) and boss.max_hp or nil,
    quest_line = G.sel and string.format("当前:%s · 技能[%s] · [A]确认 [B]撤回", G.sel.name, G.sel.skill) or "移动光标选我方单位 · [Y]切人",
    skills = {
      { key = "A", label = G.phase == "act" and "攻击" or "确认", active = true, color = { 1.0, 0.82, 0.24 } },
      { key = "X", label = G.sel and (G.use_skill and "战技开" or "战技") or "待机", active = G.use_skill, color = { 1.0, 0.46, 0.20 } },
      { key = "Y", label = "切英雄", active = false, color = { 0.30, 0.88, 1.0 } },
      { key = "L/R", label = "转棋盘", active = false, color = { 0.64, 0.78, 1.0 } },
    },
  })
end
