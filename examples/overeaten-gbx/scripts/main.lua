-- 自助大胃王 · Overeaten (runtime-gizbox Remake)
-- Faithful rules from gizlet/overeaten/DESIGN.md:
-- 7 Sushi Dishes, 6 Playable Heroes with distinct traits, 4 Rooms (Opening / Order-Color / Tatami / Dark Ferry),
-- 5s different-dish combo (up to x2.0), belly swelling + red flush, >100% slowdown, >120% red-line hospital countdown,
-- side goals, end-of-meal bill + 1..3 Star rating + persistent save progress!

local DISHES = {
  { id = "salmon",  name = "三文鱼",   grp = "红", pts = 18, full = 0.22, col = { 0.98, 0.42, 0.24 }, weight = 20 },
  { id = "tuna",    name = "金枪鱼",   grp = "红", pts = 17, full = 0.20, col = { 0.88, 0.16, 0.22 }, weight = 19 },
  { id = "octopus", name = "章鱼握",   grp = "白", pts = 12, full = 0.15, col = { 0.94, 0.86, 0.90 }, weight = 18 },
  { id = "shrimp",  name = "鲜虾握",   grp = "白", pts = 13, full = 0.17, col = { 1.00, 0.62, 0.46 }, weight = 18 },
  { id = "tamago",  name = "玉子烧",   grp = "黄", pts =  9, full = 0.18, col = { 1.00, 0.88, 0.24 }, weight = 16 },
  { id = "uni",     name = "海胆军舰", grp = "黄", pts = 22, full = 0.18, col = { 0.96, 0.64, 0.14 }, weight = 12 },
  { id = "gold",    name = "金箔刺身", grp = "金", pts = 30, full = 0.16, col = { 1.00, 0.90, 0.22 }, weight =  0 },
}

local HEROES = {
  { id = "rogue",      name = "旅人",     desc = "均衡全能",         speed = 6.2, cap = 1.00, digest = 0.048, red_s = 5.0, pts_m = 1.00, fill_m = 1.00, steady = false, scale = 1.02 },
  { id = "knight",     name = "铁胃骑士", desc = "+25%胃容量/抗晃船", speed = 5.5, cap = 1.25, digest = 0.045, red_s = 7.0, pts_m = 1.00, fill_m = 1.00, steady = true,  scale = 1.08 },
  { id = "mage",       name = "消化法师", desc = "1.6×超快消化",     speed = 5.9, cap = 0.86, digest = 0.078, red_s = 5.0, pts_m = 1.00, fill_m = 1.00, steady = false, scale = 1.02 },
  { id = "ranger",     name = "夜宵游侠", desc = "疾行抢盘/消化慢",   speed = 7.7, cap = 1.00, digest = 0.036, red_s = 5.0, pts_m = 1.05, fill_m = 1.00, steady = false, scale = 1.00 },
  { id = "boss_golem", name = "狼吞蛮王", desc = "+15%得分/易撑爆",   speed = 5.6, cap = 1.08, digest = 0.044, red_s = 5.0, pts_m = 1.15, fill_m = 1.18, steady = false, scale = 1.14 },
  { id = "skeleton",   name = "骷髅食客", desc = "饱腹减半/得分减半", speed = 6.4, cap = 1.00, digest = 0.056, red_s = 5.0, pts_m = 0.50, fill_m = 0.50, steady = false, scale = 1.02 },
}

local ROOMS = {
  { id = 1, name = "开张·单环回转",   time = 75, belt_spd = 2.0, lighting = "sushi",      stars = {120, 185, 245}, goal = "连续吃出 4 种不同菜(+40分)" },
  { id = 2, name = "双环·色彩顺序",   time = 75, belt_spd = 2.6, lighting = "sushi",      stars = {145, 215, 285}, goal = "完成 2 轮 红→白→黄(+40分)" },
  { id = 3, name = "榻榻米·金箔VIP",  time = 80, belt_spd = 2.3, lighting = "sushi",      stars = {160, 235, 310}, goal = "吃下 2 盘金箔刺身(+40分)" },
  { id = 4, name = "暗夜灯笼·渡船",   time = 85, belt_spd = 2.5, lighting = "sushi_dark", stars = {170, 250, 330}, goal = "全程不超 100% 饱腹(+50分)" },
}

local ORDER_SEQ = { "红", "白", "黄" }

-- Oval conveyor loop perimeter: x in [-4.2, 4.2] (len 8.4), z in [-2.6, 2.6] (len 5.2) -> total 27.2m
local LOOP_LEN = 27.2
local function belt_pos(s)
  local u = s % LOOP_LEN
  if u < 8.4 then
    return -4.2 + u, -2.6, 0.0
  elseif u < 13.6 then
    return 4.2, -2.6 + (u - 8.4), math.pi * 0.5
  elseif u < 22.0 then
    return 4.2 - (u - 13.6), 2.6, math.pi
  else
    return -4.2, 2.6 - (u - 22.0), -math.pi * 0.5
  end
end

local G = {
  hero_idx = 1,
  room_idx = 1,
  player_id = nil,
  chef_id = nil,
  vip_plate = nil,     -- Room 3 Tatami Golden Sashimi VIP platter!
  plates = {},
  score = 0,
  eaten = 0,
  fullness = 0.0,
  red_timer = 0.0,
  alarm_cd = 0.0,
  eat_lock = 0.0,
  time_left = 75.0,
  sim_t = 0.0,
  gold_cd = 12.0,
  -- Combo & side-goal state
  last_dish = nil,
  combo_n = 0,
  combo_max = 0,
  combo_t = 0.0,
  order_step = 1,
  order_done = 0,
  gold_eaten = 0,
  ever_over100 = false,
  side_done = false,
  finished = false,
  -- Save data
  best_stars = { 0, 0, 0, 0 },
  best_scores = { 0, 0, 0, 0 },
  rng = 1337,
}

local function rand01()
  G.rng = (G.rng * 1103515245 + 12345) % 2147483648
  return G.rng / 2147483648
end

local function pick_dish(force_gold)
  if force_gold then return DISHES[7] end
  local total = 0
  for i = 1, 6 do total = total + DISHES[i].weight end
  local r = rand01() * total
  for i = 1, 6 do
    r = r - DISHES[i].weight
    if r <= 0 then return DISHES[i] end
  end
  return DISHES[1]
end

local function spawn_plate_on_belt(s_pos, force_gold)
  local dish = pick_dish(force_gold)
  local x, z, yaw = belt_pos(s_pos)
  local id = gbx.actor.spawn({
    model = "plate",
    team = "neutral",
    tag = dish.id,
    x = x, z = z, y_offset = 0.96, yaw = yaw,
    scale = dish.id == "gold" and 1.25 or 1.05,
    color = dish.col,
    show_hp = false,
    fast_lod = true,
  })
  return { id = id, s = s_pos, dish = dish, respawn_t = 0.0, active = true }
end

local function start_round()
  local h = HEROES[G.hero_idx]
  local rm = ROOMS[G.room_idx]
  gbx.actor.clear()
  gbx.world.set_lighting(rm.lighting)

  G.score = 0
  G.eaten = 0
  G.fullness = 0.0
  G.red_timer = h.red_s
  G.alarm_cd = 0.0
  G.eat_lock = 0.0
  G.time_left = rm.time
  G.gold_cd = (rm.id == 3) and 8.0 or 14.0
  G.last_dish = nil
  G.combo_n = 0
  G.combo_max = 0
  G.combo_t = 0.0
  G.order_step = 1
  G.order_done = 0
  G.gold_eaten = 0
  G.ever_over100 = false
  G.side_done = false
  G.finished = false

  -- Spawn Hero right at the front of the south conveyor bar
  G.player_id = gbx.actor.spawn({
    model = h.id,
    team = "player",
    tag = "eater",
    x = 0.0, z = 4.05, yaw = math.pi,
    scale = h.scale,
    hp = 100, max_hp = 100,
    weapon = "none",
    label = h.name,
    show_hp = false,
    fast_lod = false,
  })

  -- Spawn Master Chef inside the central sunken kitchen well
  G.chef_id = gbx.actor.spawn({
    model = "chef",
    team = "neutral",
    tag = "chef",
    x = 0.0, z = 0.2, yaw = 0.0,
    scale = 1.05,
    weapon = "none",
    label = "板前主厨",
    show_hp = false,
    fast_lod = false,
  })

  -- Spawn 14 sushi plates around the oval conveyor belt (include 1 Golden Sashimi upfront for excitement!)
  G.plates = {}
  local count = 14
  for i = 0, count - 1 do
    local s = (i / count) * LOOP_LEN
    G.plates[#G.plates + 1] = spawn_plate_on_belt(s, i == 3)
  end

  -- Room 3 Tatami VIP platter on the East raised stage table!
  G.vip_plate = nil
  if rm.id == 3 then
    local vid = gbx.actor.spawn({
      model = "plate",
      team = "neutral",
      tag = "gold",
      x = 7.6, z = 0.0, y_offset = 0.82, yaw = 0.0,
      scale = 1.32,
      color = DISHES[7].col,
      label = "VIP金箔刺身",
      show_hp = false,
      fast_lod = true,
    })
    G.vip_plate = { id = vid, x = 7.6, z = 0.0, dish = DISHES[7], active = true, respawn_t = 0.0 }
  end

  gbx.audio.play_sfx("turn_start", 0.78)
  gbx.ui.toast(string.format("%s · %s（目标 %d 分）", rm.name, h.name, rm.stars[1]), 3.0)
end

local function open_hero_menu()
  local items = {}
  for i, h in ipairs(HEROES) do
    items[#items + 1] = {
      id = "hero_" .. i,
      title = (i == G.hero_idx and "★ " or "") .. h.name,
      subtitle = h.desc,
      enabled = true,
    }
  end
  gbx.ui.open_menu({
    id = "hero_pick",
    title = "选择大胃王角色",
    subtitle = "6 位特色食客 · 切换后立刻重新开席",
    items = items,
  })
end

local function open_room_menu()
  local items = {}
  for i, rm in ipairs(ROOMS) do
    local st = G.best_stars[i] or 0
    local star_str = string.rep("★", st) .. string.rep("☆", 3 - st)
    items[#items + 1] = {
      id = "room_" .. i,
      title = string.format("%d. %s  %s", i, rm.name, star_str),
      subtitle = string.format("目标 %d 分 · 副目标：%s", rm.stars[1], rm.goal),
      enabled = true,
    }
  end
  gbx.ui.open_menu({
    id = "room_pick",
    title = "选择包厢关卡",
    subtitle = "共 4 间不同机制包厢",
    items = items,
  })
end

local function finish_meal(hospitalized)
  if G.finished then return end
  G.finished = true
  local rm = ROOMS[G.room_idx]
  local h = HEROES[G.hero_idx]

  -- Room 4 Restraint side goal check
  if not hospitalized and rm.id == 4 and not G.ever_over100 and not G.side_done then
    G.side_done = true
    G.score = G.score + 50
  end

  local final_score = hospitalized and 0 or G.score
  local stars = 0
  if not hospitalized then
    for i = 1, 3 do
      if final_score >= rm.stars[i] then stars = i end
    end
  end

  if stars > (G.best_stars[rm.id] or 0) then G.best_stars[rm.id] = stars end
  if final_score > (G.best_scores[rm.id] or 0) then G.best_scores[rm.id] = final_score end
  gbx.save.write("overeaten_save", { best_stars = G.best_stars, best_scores = G.best_scores })

  if hospitalized then
    gbx.audio.play_sfx("alarm", 0.95)
    gbx.ui.show_dialog({
      id = "meal_bill",
      speaker = "急诊救护车 · 撑爆进院！",
      badge = "危",
      color = { 0.85, 0.18, 0.18 },
      text = string.format(
        "%s 在【%s】超过 120%% 红线太久被抬进医院！\n本局吃了 %d 盘（最高 %d 连），账单作废 0 分。",
        h.name, rm.name, G.eaten, G.combo_max
      ),
      choices = {
        { id = "retry", label = "再吃一局" },
        { id = "hero",  label = "换个角色" },
        { id = "room",  label = "切换包厢" },
      },
    })
  else
    gbx.audio.play_sfx(stars >= 1 and "win" or "ui_ok", 0.92)
    local star_str = string.rep("★", stars) .. string.rep("☆", 3 - stars)
    local choices = { { id = "retry", label = "再来一局" } }
    if G.room_idx < #ROOMS then
      choices[#choices + 1] = { id = "next_room", label = "进入下一包厢" }
    end
    choices[#choices + 1] = { id = "hero", label = "换个大胃王" }
    gbx.ui.show_dialog({
      id = "meal_bill",
      speaker = "港湾寿司 · 结账账单 " .. star_str,
      badge = "账",
      color = { 0.94, 0.72, 0.22 },
      text = string.format(
        "包厢：%s   食客：%s\n总分：%d 分（评价 %s）\n进食：%d 盘 · 最高连击：%d · 副目标：%s",
        rm.name, h.name, final_score, star_str, G.eaten, G.combo_max, G.side_done and "达成!" or "未达成"
      ),
      choices = choices,
    })
  end
end

local function eat_dish(dish, px, pz, plate_x, plate_z)
  local h = HEROES[G.hero_idx]
  local rm = ROOMS[G.room_idx]
  G.eat_lock = 0.55
  G.eaten = G.eaten + 1

  -- 5-second different-dish combo (up to x2.0!)
  if G.combo_t > 0.0 and G.last_dish and G.last_dish ~= dish.id then
    G.combo_n = math.min(5, G.combo_n + 1)
  else
    G.combo_n = 1
  end
  G.last_dish = dish.id
  G.combo_t = 5.0
  if G.combo_n > G.combo_max then G.combo_max = G.combo_n end
  local mult = math.min(2.0, 1.0 + (G.combo_n - 1) * 0.25)

  local pts = math.floor(dish.pts * mult * h.pts_m + 0.5)
  local full_add = (dish.full * h.fill_m) / h.cap
  G.score = G.score + pts
  G.fullness = G.fullness + full_add
  if G.fullness > 1.0 then G.ever_over100 = true end

  -- Turn player toward plate & play bite anim + audio + burst
  gbx.actor.set_pos(G.player_id, px, pz, math.atan2(plate_x - px, plate_z - pz))
  gbx.actor.set_anim(G.player_id, 0.0, 0.30, 0.0)
  gbx.audio.play_sfx(G.combo_n >= 2 and "combo" or "eat", 0.88)
  gbx.audio.play_sfx("gulp", 0.65)
  gbx.world.spawn_particles(dish.id == "gold" and "gold" or "fire", plate_x, 1.15, plate_z, 8)

  local pop_txt = G.combo_n >= 2
    and string.format("%s +%d (×%.2f)", dish.name, pts, mult)
    or  string.format("%s +%d分", dish.name, pts)
  gbx.ui.popup(plate_x, 1.85, plate_z, pop_txt, dish.col[1], dish.col[2], dish.col[3])

  -- Side Goals & Room 2 Color Order Bonus!
  if rm.id == 1 and not G.side_done and G.combo_n >= 4 then
    G.side_done = true
    G.score = G.score + 40
    gbx.ui.toast("副目标达成：4 种连击！+40 分", 2.4)
    gbx.audio.play_sfx("win", 0.78)
  elseif rm.id == 2 then
    if dish.grp == ORDER_SEQ[G.order_step] then
      G.order_step = G.order_step + 1
      if G.order_step > 3 then
        G.order_step = 1
        G.order_done = G.order_done + 1
        G.score = G.score + 35
        gbx.ui.popup(px, 2.3, pz, "红→白→黄 +35!", 0.30, 0.96, 1.0)
        if not G.side_done and G.order_done >= 2 then
          G.side_done = true
          G.score = G.score + 40
          gbx.ui.toast("副目标达成：2 轮顺序！+40 分", 2.4)
          gbx.audio.play_sfx("win", 0.78)
        end
      end
    elseif dish.grp ~= "金" then
      G.order_step = (dish.grp == ORDER_SEQ[1]) and 2 or 1
    end
  elseif rm.id == 3 and dish.id == "gold" then
    G.gold_eaten = G.gold_eaten + 1
    if not G.side_done and G.gold_eaten >= 2 then
      G.side_done = true
      G.score = G.score + 40
      gbx.ui.toast("副目标达成：金箔盛宴！+40 分", 2.4)
      gbx.audio.play_sfx("win", 0.78)
    end
  end
end

function on_init()
  local saved = gbx.save.read("overeaten_save")
  if saved then
    if saved.best_stars then G.best_stars = saved.best_stars end
    if saved.best_scores then G.best_scores = saved.best_scores end
  end
  gbx.ui.set_minimap(false)
  start_round()
end

function on_ui_event(kind, id, choice)
  if kind == "menu_action" and id == "hero_pick" then
    local idx = tonumber(choice:match("hero_(%d+)"))
    if idx and HEROES[idx] then
      G.hero_idx = idx
      gbx.ui.close()
      start_round()
    end
  elseif kind == "menu_action" and id == "room_pick" then
    local idx = tonumber(choice:match("room_(%d+)"))
    if idx and ROOMS[idx] then
      G.room_idx = idx
      gbx.ui.close()
      start_round()
    end
  elseif kind == "dialog_choice" and id == "meal_bill" then
    gbx.ui.close()
    if choice == "retry" then
      start_round()
    elseif choice == "next_room" then
      G.room_idx = math.min(#ROOMS, G.room_idx + 1)
      start_round()
    elseif choice == "hero" then
      open_hero_menu()
    elseif choice == "room" then
      open_room_menu()
    end
  end
end

function on_update(dt)
  if G.finished then return end
  G.sim_t = G.sim_t + dt

  local h = HEROES[G.hero_idx]
  local rm = ROOMS[G.room_idx]
  local p = gbx.input.player(1)

  if p.x_pressed then open_hero_menu(); return end
  if p.y_pressed then open_room_menu(); return end
  if p.b_pressed and G.eaten > 0 then finish_meal(false); return end

  -- Round timer + combo timer + digestion
  G.time_left = math.max(0.0, G.time_left - dt)
  if G.time_left <= 0.0 then
    finish_meal(false)
    return
  end
  if G.combo_t > 0.0 then
    G.combo_t = math.max(0.0, G.combo_t - dt)
    if G.combo_t == 0.0 then G.combo_n = 0 end
  end
  if G.eat_lock > 0.0 then G.eat_lock = math.max(0.0, G.eat_lock - dt) end

  G.fullness = math.max(0.0, G.fullness - h.digest * dt)

  -- Overeaten >120% Red-Line Countdown!
  if G.fullness >= 1.20 then
    G.red_timer = G.red_timer - dt
    G.alarm_cd = G.alarm_cd - dt
    if G.alarm_cd <= 0.0 then
      G.alarm_cd = 0.85
      gbx.audio.play_sfx("alarm", 0.82)
      gbx.fx.shake(0.18, 0.12)
    end
    if G.red_timer <= 0.0 then
      finish_meal(true)
      return
    end
  else
    G.red_timer = math.min(h.red_s, G.red_timer + dt * 0.9)
  end

  -- Scheduled Golden Sashimi spawn!
  G.gold_cd = G.gold_cd - dt
  if G.gold_cd <= 0.0 then
    G.gold_cd = (rm.id == 3) and 11.0 or 16.0
    for _, pl in ipairs(G.plates) do
      if pl.active and pl.dish.id ~= "gold" then
        pl.dish = DISHES[7]
        gbx.actor.set_color(pl.id, pl.dish.col[1], pl.dish.col[2], pl.dish.col[3])
        gbx.ui.toast("★ 金箔刺身已上回转台！(+30分)", 2.2)
        gbx.audio.play_sfx("combo", 0.85)
        break
      end
    end
  end

  -- Player movement (slows down above 100% fullness; Room 4 Ferry wave gently sways non-Knights!)
  local spd = h.speed * (G.fullness >= 1.0 and 0.62 or 1.0)
  local mx = p.move_x * spd
  local mz = -p.move_y * spd
  if rm.id == 4 and not h.steady then
    mx = mx + math.sin(G.sim_t * 1.15) * 1.35
  end
  if G.eat_lock > 0.0 then
    mx = mx * 0.15
    mz = mz * 0.15
  end
  gbx.actor.move(G.player_id, mx, mz, dt, true)

  -- Signature Overeaten Belly Swelling + Rosy Overstuffed Flush!
  local bloat = math.min(1.35, G.fullness)
  gbx.actor.set_scale_xyz(G.player_id, 1.0 + bloat * 0.62, 1.0 - bloat * 0.06, 1.0 + bloat * 0.88)
  if G.fullness >= 1.20 then
    local blink = 0.65 + 0.35 * math.sin(G.sim_t * 14.0)
    gbx.actor.set_color(G.player_id, 1.0, 0.36 * blink, 0.32 * blink)
  elseif G.fullness >= 0.85 then
    local t = (G.fullness - 0.85) / 0.35
    gbx.actor.set_color(G.player_id, 1.0, 1.0 - 0.32 * t, 1.0 - 0.38 * t)
  else
    gbx.actor.set_color(G.player_id, 1.0, 1.0, 1.0)
  end

  local pa = gbx.actor.get(G.player_id)
  local px, pz = pa and pa.x or 0.0, pa and pa.z or 5.0

  -- Chef watches the player from inside the kitchen!
  gbx.actor.set_pos(G.chef_id, 0.0, 0.2, math.atan2(px, pz - 0.2))

  -- Move all conveyor plates & find closest grabbable dish
  local best_pl, best_d, best_x, best_z = nil, 2.35, 0.0, 0.0
  for _, pl in ipairs(G.plates) do
    if pl.active then
      pl.s = (pl.s + rm.belt_spd * dt) % LOOP_LEN
      local bx, bz, byaw = belt_pos(pl.s)
      gbx.actor.set_pos(pl.id, bx, bz, byaw)
      local d = math.sqrt((bx - px) * (bx - px) + (bz - pz) * (bz - pz))
      if d < best_d then
        best_d = d; best_pl = pl; best_x = bx; best_z = bz
      end
      if pl.dish.id == "gold" then
        gbx.fx.loot_beam(bx, bz, 1.0, 0.86, 0.22, 2.4)
      end
    else
      pl.respawn_t = pl.respawn_t - dt
      if pl.respawn_t <= 0.0 then
        local np = spawn_plate_on_belt(pl.s, false)
        pl.id, pl.dish, pl.active = np.id, np.dish, true
      end
    end
  end

  -- Room 3 VIP Tatami Golden Sashimi platter
  local vip_hit = false
  if G.vip_plate then
    local vp = G.vip_plate
    if vp.active then
      gbx.fx.loot_beam(vp.x, vp.z, 1.0, 0.88, 0.24, 3.0)
      local d = math.sqrt((vp.x - px) * (vp.x - px) + (vp.z - pz) * (vp.z - pz))
      if d < best_d then
        best_d = d; best_pl = vp; best_x = vp.x; best_z = vp.z; vip_hit = true
      end
    else
      vp.respawn_t = vp.respawn_t - dt
      if vp.respawn_t <= 0.0 then
        vp.id = gbx.actor.spawn({
          model = "plate", team = "neutral", tag = "gold",
          x = vp.x, z = vp.z, y_offset = 0.82, scale = 1.32, color = DISHES[7].col,
          label = "VIP金箔刺身", show_hp = false, fast_lod = true,
        })
        vp.active = true
      end
    end
  end

  -- Highlight grabbable plate with crisp floating label + glow beam & handle [A] Eat!
  for _, pl in ipairs(G.plates) do
    if pl.active then
      gbx.actor.set_label(pl.id, pl == best_pl and ("▶ " .. pl.dish.name) or nil)
    end
  end
  if best_pl then
    gbx.fx.loot_beam(best_x, best_z, 1.0, 0.90, 0.28, 2.0)
    if p.a_pressed and G.eat_lock <= 0.0 then
      gbx.actor.despawn(best_pl.id)
      best_pl.active = false
      best_pl.respawn_t = vip_hit and 12.0 or 4.5
      eat_dish(best_pl.dish, px, pz, best_x, best_z)
    end
  end

  -- Red-line danger ring under overstuffed player
  if G.fullness >= 1.20 then
    gbx.fx.ring(px, pz, 0.95, 1.0, 0.20, 0.18)
  elseif G.fullness >= 1.0 then
    gbx.fx.ring(px, pz, 0.82, 1.0, 0.62, 0.18)
  end

  -- Fixed-room oblique camera with subtle follow & Room 4 gentle ferry sway!
  local sway_yaw = (rm.id == 4) and (0.52 + math.sin(G.sim_t * 1.15) * 0.055) or 0.52
  gbx.camera.set(px * 0.28, 0.55, pz * 0.24, 21.5, 52.0, sway_yaw)

  -- Dynamic HUD
  local full_pct = math.floor(G.fullness * 100 + 0.5)
  local combo_mult = math.min(2.0, 1.0 + math.max(0, G.combo_n - 1) * 0.25)
  local hint = best_pl
    and string.format("[A] 吃 %s (+%d分 +%d%%饱)", best_pl.dish.name, best_pl.dish.pts, math.floor(best_pl.dish.full * 100))
    or  string.format("副目标：%s", rm.goal)
  if rm.id == 2 then
    hint = string.format("顺序下一个：【%s】 · %s", ORDER_SEQ[G.order_step], hint)
  end

  gbx.ui.set_hud({
    title = "自助大胃王",
    scene_label = rm.name,
    time_label = string.format("余%ds", math.ceil(G.time_left)),
    hp = math.min(120, full_pct),
    max_hp = 120,
    p1_label = string.format("%s · 饱腹 %d%% %s", h.name, full_pct, full_pct >= 120 and string.format("红线 %.1fs!", G.red_timer) or (full_pct >= 100 and "(撑住减速)" or "")),
    mp = math.floor((G.combo_t / 5.0) * 100),
    max_mp = 100,
    p2_label = G.combo_t > 0.05 and string.format("连击计时 %.1fs", G.combo_t) or "连击槽 (不同菜)",
    custom_left = string.format("得分:%d/%d  %d盘  连击×%.2f", G.score, rm.stars[1], G.eaten, combo_mult),
    quest_line = hint,
    banner = full_pct >= 120 and string.format("警告！超过120%%红线！%.1f秒后送医！", G.red_timer) or nil,
    skills = {
      { key = "A", label = best_pl and ("吃" .. best_pl.dish.name) or "吃寿司", active = best_pl ~= nil, color = { 1.0, 0.80, 0.22 } },
      { key = "X", label = "换角色", active = false, color = { 0.34, 0.88, 1.0 } },
      { key = "Y", label = "选包厢", active = false, color = { 0.54, 0.96, 0.46 } },
      { key = "B", label = "结账",   active = false, color = { 1.0, 0.46, 0.30 } },
    },
  })
end
