-- 《小猎人 · 荒岛牧场》 (Little Hunter: Island Homestead) — Gizbox v1.0 Flagship Sandbox
-- Features:
--   1. Full-screen Miniature Diorama Title Cover (`assets/ui/title_cover.jpg`) + Custom Acoustic BGM (`assets/audio/island_theme.wav`)
--   2. Custom `.glb` Miniature Animal Feeder Barn (`assets/models/animal_barn.glb`) inside wooden pasture pen
--   3. 6 Live Wild & Tameable Animals across 3 danger zones:
--      Safe Beach/Meadow: Hen (小鸡), Sheep (绵羊), Island Fox (灵狐伙伴)
--      Emerald Woods: Forest Deer (林间小鹿)
--      Deep Wilds (Danger!): Jungle Boar (丛林野猪), Forest Wolf (深林灰狼) — hostile until tamed with Bait!
--   4. Live Gathering (chop trees, pick berries), Camp Building (fences, tents, campfires, custom GLB barns), Tent Sleep -> Next Day!
--   5. Visiting Rotating Merchants (老周 杂货商 / 阿花 牧场收购商 / 黑胡子 稀奇商) arriving & departing on schedule
--   6. Manual Arithmetic & Estimation Trade Counter (NO auto-total! Underpay lowers reputation; overpay wastes coins; exact earns bonus!)

local PEN_X, PEN_Z = 4.6, 1.4
local DOCK_X, DOCK_Z = 5.65, -7.25

local MERCHANTS = {
  {
    id = "zhou", name = "杂货商 · 老周", badge = "周", model = "merchant", weapon = "staff",
    col = { 0.62, 0.38, 0.16 },
    greet = "小猎人好！我刚运来驯兽诱饵、精钢斧和麻绳。老规矩：自己心算总价摆硬币，给少了扣声誉，给多了可就亏啦！",
    orders = {
      { id = "z1", items = { { name = "驯兽诱饵", qty = 2, unit_price = 6 }, { name = "野生浆果", qty = 1, unit_price = 5 } }, bait = 2, berries = 3, wood = 0, axe_up = false },
      { id = "z2", items = { { name = "烤肉诱饵", qty = 3, unit_price = 7 }, { name = "结实木钉", qty = 2, unit_price = 4 } }, bait = 3, berries = 2, wood = 4, axe_up = false },
      { id = "z3", items = { { name = "驯兽金饵", qty = 2, unit_price = 11 }, { name = "营地干粮", qty = 3, unit_price = 6 } }, bait = 4, berries = 5, wood = 2, axe_up = false },
    },
  },
  {
    id = "hua", name = "牧场收购商 · 阿花", badge = "花", model = "chef", weapon = "none",
    col = { 0.22, 0.56, 0.42 },
    greet = "听说你的牧场养了好多可爱小动物！我高价收鸡蛋、羊毛、松露和森露，也带了牧场扩建礼包（需要你自己算账付钱哦）！",
    orders = {
      { id = "h1", items = { { name = "牧场干草包", qty = 2, unit_price = 8 }, { name = "小鸡饲料", qty = 3, unit_price = 4 } }, bait = 3, berries = 4, wood = 3, axe_up = false },
      { id = "h2", items = { { name = "高级牧草", qty = 3, unit_price = 9 }, { name = "围栏木料", qty = 2, unit_price = 6 } }, bait = 4, berries = 3, wood = 6, axe_up = false },
    },
  },
  {
    id = "pirate", name = "海盗宝物商 · 黑胡子", badge = "盗", model = "rogue", weapon = "sword",
    col = { 0.52, 0.22, 0.42 },
    greet = "哈哈！我的商船只停靠一小会儿！想驯服深林里的野猪和灰狼？买我的特制烤肉和精钢利斧吧——算错账我可不客气！",
    orders = {
      { id = "p1", items = { { name = "精钢利斧", qty = 1, unit_price = 24 }, { name = "香喷烤肉", qty = 2, unit_price = 8 } }, bait = 3, berries = 0, wood = 0, axe_up = true },
      { id = "p2", items = { { name = "秘制烤肉", qty = 4, unit_price = 9 }, { name = "狼王铃铛", qty = 1, unit_price = 13 } }, bait = 5, berries = 2, wood = 2, axe_up = false },
    },
  },
}

local SPECIES = {
  hen   = { name = "农场小鸡", model = "hen",   scale = 1.05, hostile = false, food = "berry", cost = 1, spd = 1.8, prod = "egg",     prod_zh = "鸡蛋", val = 6  },
  sheep = { name = "棉绒小羊", model = "sheep", scale = 0.96, hostile = false, food = "berry", cost = 2, spd = 1.6, prod = "wool",    prod_zh = "羊毛", val = 11 },
  fox   = { name = "岛屿灵狐", model = "fox",   scale = 0.96, hostile = false, food = "berry", cost = 1, spd = 3.6, prod = "berry",   prod_zh = "浆果", val = 5  },
  deer  = { name = "林间小鹿", model = "deer",  scale = 0.96, hostile = false, food = "berry", cost = 2, spd = 2.6, prod = "dew",     prod_zh = "森露", val = 18 },
  boar  = { name = "丛林野猪", model = "boar",  scale = 1.02, hostile = true,  food = "bait",  cost = 1, spd = 2.9, prod = "truffle", prod_zh = "松露", val = 16, dmg = 14 },
  wolf  = { name = "深林灰狼", model = "wolf",  scale = 1.06, hostile = true,  food = "bait",  cost = 1, spd = 3.4, prod = "pelt",    prod_zh = "战利品", val = 22, dmg = 18 },
}

local G = {
  screen = "title",    -- "title" | "play"
  day = 1,
  day_t = 0.0,
  time_mode = 0,
  hp = 100, max_hp = 100,
  coins = 42,
  wood = 6,
  berries = 5,
  bait = 2,
  eggs = 0,
  wool = 0,
  treasures = 0,       -- dew / truffle / pelt combined high-value farm produce
  reputation = 3,
  max_reputation = 5,
  axe_lvl = 1,
  trade_idx = 1,
  fences_built = 0,
  chest_opened = false,
  -- Live actors
  player_id = nil,
  merchant_id = nil,
  merchant_idx = 1,
  merchant_present = true,
  merchant_timer = 55.0,
  animals = {},        -- { id, kind, tamed, home_x, home_z, tx, tz, ai_t, atk_cd, ready_prod }
  picked_bushes = {},  -- prop_id -> true (refreshes every morning!)
  -- Timers & state
  sim_t = 0.0,
  swing_cd = 0.0,
  invuln_t = 0.0,
  cam_zoom = 0,        -- 0=normal(21.5), 1=close(16.5), 2=wide(26.5)
  active_order = nil,
  rng = 2026,
}

local function rand01()
  G.rng = (G.rng * 1103515245 + 12345) % 2147483648
  return G.rng / 2147483648
end

local function time_label(m)
  if m == 1 then return "暮色" end
  if m == 2 then return "星夜" end
  return "晴午"
end

local function count_tamed()
  local n = 0
  for _, a in ipairs(G.animals) do
    if a.tamed then n = n + 1 end
  end
  return n
end

local function count_ready_produce()
  local n = 0
  for _, a in ipairs(G.animals) do
    if a.tamed and a.ready_prod then n = n + 1 end
  end
  return n
end

local function spawn_merchant(idx)
  if G.merchant_id then
    gbx.actor.despawn(G.merchant_id)
    G.merchant_id = nil
  end
  G.merchant_idx = ((idx - 1) % #MERCHANTS) + 1
  local m = MERCHANTS[G.merchant_idx]
  G.merchant_id = gbx.actor.spawn({
    model = m.model, team = "neutral", tag = "merchant",
    x = DOCK_X, z = DOCK_Z, yaw = 0.35, scale = 1.02,
    weapon = m.weapon, label = m.name, show_hp = false, fast_lod = true,
  })
  G.merchant_present = true
  G.merchant_timer = 65.0
end

local function spawn_animal(kind, x, z, tamed)
  local sp = SPECIES[kind]
  local lbl = tamed and ("♥ " .. sp.name) or (sp.hostile and ("! 野生" .. sp.name) or ("野生" .. sp.name))
  local id = gbx.actor.spawn({
    model = sp.model,
    team = (sp.hostile and not tamed) and "enemy" or "neutral",
    tag = kind,
    x = x, z = z, yaw = rand01() * 6.28, scale = sp.scale,
    hp = sp.hostile and 50 or 40, max_hp = sp.hostile and 50 or 40,
    label = lbl, show_hp = (sp.hostile and not tamed), fast_lod = false,
  })
  local a = {
    id = id, kind = kind, tamed = tamed,
    home_x = tamed and PEN_X or x, home_z = tamed and PEN_Z or z,
    tx = x, tz = z, ai_t = 0.5 + rand01() * 2.0, atk_cd = 0.0,
    ready_prod = tamed,
  }
  G.animals[#G.animals + 1] = a
  return a
end

local function populate_island()
  gbx.actor.clear()
  G.animals = {}
  G.player_id = gbx.actor.spawn({
    model = "ranger", team = "player", tag = "hunter",
    x = 1.5, z = 2.6, yaw = 0.4, scale = 1.0,
    hp = G.hp, max_hp = G.max_hp, weapon = "axe",
    label = nil, show_hp = false, fast_lod = false,
  })

  -- Safe Beach & Meadow tameable friends (1 hen starts already living in the pen!)
  spawn_animal("hen",   4.2,  2.1,  true)
  spawn_animal("hen",   2.0,  5.2,  false)
  spawn_animal("sheep", 7.8,  5.8,  false)
  spawn_animal("sheep", 3.2, -4.6,  false)
  spawn_animal("fox",   2.6,  0.8,  false)
  -- Mid-woods shy deer
  spawn_animal("deer",  13.2, -1.6, false)
  spawn_animal("deer",  11.8,  6.8, false)
  -- Deep wilds fierce predators (venture far -> dangerous! Repel with [B] axe or tame with Bait!)
  spawn_animal("boar",  15.2,  3.4, false)
  spawn_animal("wolf",  14.4, -8.2, false)

  spawn_merchant(G.merchant_idx)
end

local function save_progress()
  local tamed_kinds = {}
  for _, a in ipairs(G.animals) do
    if a.tamed then tamed_kinds[#tamed_kinds + 1] = a.kind end
  end
  gbx.save.write("slot1", {
    day = G.day, coins = G.coins, wood = G.wood, berries = G.berries,
    bait = G.bait, eggs = G.eggs, wool = G.wool, treasures = G.treasures,
    reputation = G.reputation, axe_lvl = G.axe_lvl, trade_idx = G.trade_idx,
    fences_built = G.fences_built, chest_opened = G.chest_opened,
    tamed_kinds = tamed_kinds,
  })
end

local function load_progress()
  local s = gbx.save.read("slot1")
  if not s or type(s) ~= "table" then return false end
  G.day = s.day or 1
  G.coins = s.coins or 42
  G.wood = s.wood or 6
  G.berries = s.berries or 5
  G.bait = s.bait or 2
  G.eggs = s.eggs or 0
  G.wool = s.wool or 0
  G.treasures = s.treasures or 0
  G.reputation = s.reputation or 3
  G.axe_lvl = s.axe_lvl or 1
  G.trade_idx = s.trade_idx or 1
  G.fences_built = s.fences_built or 0
  G.chest_opened = s.chest_opened or false
  -- Restore extra tamed animals into pen
  if s.tamed_kinds and type(s.tamed_kinds) == "table" then
    local used = {}
    for _, tk in ipairs(s.tamed_kinds) do
      for _, a in ipairs(G.animals) do
        if a.kind == tk and not a.tamed and not used[a] then
          a.tamed = true
          a.home_x, a.home_z = PEN_X, PEN_Z
          a.ready_prod = true
          used[a] = true
          gbx.actor.set_label(a.id, "♥ " .. SPECIES[a.kind].name)
          gbx.actor.set_pos(a.id, PEN_X + (rand01()-0.5)*2.6, PEN_Z + (rand01()-0.5)*2.0)
          break
        end
      end
    end
  end
  return true
end

function on_init()
  gbx.ui.set_minimap(true)
  gbx.audio.play_bgm_file("assets/audio/island_theme.wav", 0.54)
  populate_island()
  gbx.camera.set(4.5, 0.9, 1.5, 21.5, 52.0, 0.56)
end

local function start_next_day()
  G.day = G.day + 1
  G.day_t = 0.0
  G.time_mode = 0
  G.hp = G.max_hp
  G.picked_bushes = {}
  gbx.world.set_time_mode(0)
  gbx.audio.play_sfx("sleep", 0.90)

  -- All tamed animals refresh daily produce!
  local prod_cnt = 0
  for _, a in ipairs(G.animals) do
    if a.tamed then
      a.ready_prod = true
      prod_cnt = prod_cnt + 1
    end
  end

  -- Respawn any driven-off wild boar/wolf in deep woods
  local has_boar, has_wolf = false, false
  for _, a in ipairs(G.animals) do
    if a.kind == "boar" then has_boar = true end
    if a.kind == "wolf" then has_wolf = true end
  end
  if not has_boar then spawn_animal("boar", 15.2, 3.4, false) end
  if not has_wolf then spawn_animal("wolf", 14.4, -8.2, false) end

  -- Rotate to next visiting merchant at the dock!
  spawn_merchant(G.merchant_idx + 1)
  local m = MERCHANTS[G.merchant_idx]
  save_progress()

  gbx.ui.show_dialog({
    id = "morning_report",
    speaker = string.format("第 %d 天 · 清晨牧场早报", G.day),
    badge = "晨",
    color = { 0.94, 0.72, 0.22 },
    text = string.format(
      "一觉睡到天亮，体力已全满！\n牧场里 %d 只小动物都准备好了今日产出（去草料棚按 [A] 收取）！\n商船靠岸：【%s】已抵达码头！",
      prod_cnt, m.name
    ),
    choices = { { id = "ok", label = "元气出发！" } },
  })
end

local function open_build_menu()
  local tamed_n = count_tamed()
  gbx.ui.open_menu({
    id = "build_bag",
    title = "小猎人 · 背包与营地建造",
    subtitle = string.format("木:%d 浆果:%d 诱饵:%d | 蛋:%d 羊毛:%d 珍品:%d | 驯服:%d只", G.wood, G.berries, G.bait, G.eggs, G.wool, G.treasures, tamed_n),
    items = {
      { id = "build_fence",    title = "搭建 木栅栏（圈养牧场）",  subtitle = "消耗 2 木材 · 实时立在身前并更新寻路", enabled = G.wood >= 2 },
      { id = "build_barn",     title = "搭建 草料棚 (自定义GLB)", subtitle = "消耗 4 木材 · 精致红顶木料牧场棚",   enabled = G.wood >= 4 },
      { id = "build_campfire", title = "点燃 营地篝火",            subtitle = "消耗 3 木材 · 夜间驱寒回血",         enabled = G.wood >= 3 },
      { id = "build_tent",     title = "搭起 露营帐篷",            subtitle = "消耗 5 木材 · 随时睡觉进入下一天",   enabled = G.wood >= 5 },
      { id = "eat_berry",      title = "品尝 野生浆果 (+30 体力)", subtitle = "背包里有 " .. G.berries .. " 颗浆果", count = G.berries, enabled = G.berries >= 1 and G.hp < G.max_hp },
    },
  })
end

local function open_merchant_dialog()
  local m = MERCHANTS[G.merchant_idx]
  local sell_val = G.eggs * 6 + G.wool * 11 + G.treasures * 18
  local choices = {
    { id = "open_trade", label = "手动算账买补给（锻炼数感与估算！）" },
  }
  if sell_val > 0 then
    choices[#choices + 1] = { id = "sell_produce", label = string.format("卖出全部牧场产出（共换 ¥%d）", sell_val) }
  end
  if G.wood >= 2 then
    choices[#choices + 1] = { id = "sell_wood", label = "卖出 2 份木材（换取 ¥10）" }
  end
  choices[#choices + 1] = { id = "leave", label = "下次再买" }

  gbx.ui.show_dialog({
    id = "merchant_main",
    speaker = m.name,
    badge = m.badge,
    color = m.col,
    text = m.greet,
    choices = choices,
  })
end

local function collect_barn_produce(bx, bz)
  local g_egg, g_wool, g_berry, g_tr = 0, 0, 0, 0
  for _, a in ipairs(G.animals) do
    if a.tamed and a.ready_prod then
      a.ready_prod = false
      local p = SPECIES[a.kind].prod
      if p == "egg" then g_egg = g_egg + 1
      elseif p == "wool" then g_wool = g_wool + 1
      elseif p == "berry" then g_berry = g_berry + 2
      else g_tr = g_tr + 1 end
    end
  end
  G.eggs = G.eggs + g_egg
  G.wool = G.wool + g_wool
  G.berries = G.berries + g_berry
  G.treasures = G.treasures + g_tr
  local total = g_egg + g_wool + g_berry + g_tr
  if total > 0 then
    gbx.audio.play_sfx("chest", 0.90)
    gbx.world.spawn_particles("gold", bx, 1.0, bz, 14)
    gbx.ui.popup(bx, 1.8, bz, string.format("收获 蛋+%d 羊毛+%d 珍品+%d!", g_egg, g_wool, g_tr), 1.0, 0.92, 0.36)
    gbx.ui.toast(string.format("牧场大丰收！快去码头卖给商人换金币吧！"), 2.6)
  else
    gbx.ui.show_dialog({
      id = "barn_info",
      speaker = "牧场草料棚",
      badge = "牧",
      color = { 0.72, 0.34, 0.22 },
      text = string.format(
        "当前牧场已驯服 %d 只动物（今日产出已全部收完）。\n去森林里喂食小鸡、绵羊、灵狐、小鹿或用诱饵驯服野猪/灰狼，明早睡醒会产出更多宝贝！",
        count_tamed()
      ),
      choices = { { id = "ok", label = "去驯服更多动物！" } },
    })
  end
end

function on_ui_event(kind, id, a1, a2)
  local pa = gbx.actor.get(G.player_id)
  local px, pz, pyaw = pa and pa.x or 1.5, pa and pa.z or 2.6, pa and pa.yaw or 0.0

  if kind == "dialog_choice" and id == "merchant_main" then
    local m = MERCHANTS[G.merchant_idx]
    if a1 == "open_trade" then
      local ord = m.orders[((G.trade_idx - 1) % #m.orders) + 1]
      G.active_order = ord
      gbx.ui.open_trade({
        id = ord.id,
        merchant = m.name,
        items = ord.items,
        player_coins = G.coins,
        reputation = G.reputation,
        hint = "自己心算总价后用方向键摆硬币（给少降声誉、给多亏金币！）",
      })
    elseif a1 == "sell_produce" then
      local earn = G.eggs * 6 + G.wool * 11 + G.treasures * 18
      G.eggs, G.wool, G.treasures = 0, 0, 0
      G.coins = G.coins + earn
      gbx.audio.play_sfx("coin", 0.95)
      gbx.world.spawn_particles("gold", px, 1.2, pz, 14)
      gbx.ui.popup(px, 2.0, pz, "+¥" .. earn .. " 金币!", 1.0, 0.90, 0.30)
      gbx.ui.toast(string.format("牧场特产卖出 ¥%d！腰包鼓鼓的！", earn), 2.4)
    elseif a1 == "sell_wood" and G.wood >= 2 then
      G.wood = G.wood - 2
      G.coins = G.coins + 10
      gbx.audio.play_sfx("coin", 0.90)
      gbx.ui.popup(px, 1.9, pz, "+¥10 金币", 1.0, 0.90, 0.30)
    end
    return
  end

  if kind == "trade_submit" then
    local paid = tonumber(a1) or 0
    local expected = tonumber(a2) or 0
    local m = MERCHANTS[G.merchant_idx]
    local ord = G.active_order or m.orders[1]
    if paid < expected then
      local short = expected - paid
      G.reputation = math.max(1, G.reputation - 1)
      gbx.audio.play_sfx("rep_down", 0.92)
      gbx.ui.show_dialog({
        id = "trade_res", speaker = m.name, badge = m.badge, color = { 0.78, 0.22, 0.18 },
        text = string.format("哎呀给少了！你只摆了 ¥%d，实际一共是 ¥%d（差了 ¥%d）。信誉降了 1 颗星，再认真算一遍吧！", paid, expected, short),
        choices = { { id = "ok", label = "重新心算再试" } },
      })
    elseif paid == expected then
      G.coins = math.max(0, G.coins - paid)
      G.bait = G.bait + (ord.bait or 0) + 1 -- Exact arithmetic bonus!
      G.berries = G.berries + (ord.berries or 0)
      G.wood = G.wood + (ord.wood or 0)
      if ord.axe_up then G.axe_lvl = 2 end
      G.reputation = math.min(G.max_reputation, G.reputation + 1)
      G.trade_idx = G.trade_idx + 1
      gbx.audio.play_sfx("rep_up", 0.95)
      gbx.world.spawn_particles("gold", px, 1.2, pz, 18)
      gbx.ui.popup(px, 2.0, pz, "分毫不差！声誉+1★ 赠+1诱饵", 0.36, 1.0, 0.62)
      gbx.ui.show_dialog({
        id = "trade_res", speaker = m.name, badge = m.badge, color = { 0.18, 0.56, 0.34 },
        text = string.format("分毫不差！刚好 ¥%d！算数太棒啦！\n声誉 +1★，额外赠送 1 份驯兽诱饵！", expected),
        choices = { { id = "ok", label = "谢谢老板！" } },
      })
    else
      local extra = paid - expected
      G.coins = math.max(0, G.coins - paid)
      G.bait = G.bait + (ord.bait or 0)
      G.berries = G.berries + (ord.berries or 0)
      G.wood = G.wood + (ord.wood or 0)
      if ord.axe_up then G.axe_lvl = 2 end
      G.trade_idx = G.trade_idx + 1
      gbx.audio.play_sfx("coin", 0.85)
      gbx.ui.show_dialog({
        id = "trade_res", speaker = m.name, badge = m.badge, color = { 0.68, 0.50, 0.18 },
        text = string.format("货物实际 ¥%d，你给了 ¥%d，多付了 ¥%d 当小费啦！\n下次估准一点，省下的金币还能买更多诱饵哦！", expected, paid, extra),
        choices = { { id = "ok", label = "记住啦！" } },
      })
    end
    return
  end

  if kind == "menu_action" and id == "build_bag" then
    local fx = px + math.sin(pyaw) * 1.85
    local fz = pz + math.cos(pyaw) * 1.85
    if a1 == "build_fence" and G.wood >= 2 then
      G.wood = G.wood - 2
      G.fences_built = G.fences_built + 1
      gbx.world.place_prop({ prefab = "fence", x = fx, z = fz, yaw = pyaw + 1.57, scale = 1.0, collider_radius = 0.72 })
      gbx.audio.play_sfx("build", 0.90)
      gbx.world.spawn_particles("gold", fx, 0.8, fz, 10)
      gbx.ui.close()
      gbx.ui.toast("木栅栏已搭好！围出更大的动物牧场吧！", 2.2)
    elseif a1 == "build_barn" and G.wood >= 4 then
      G.wood = G.wood - 4
      gbx.world.place_prop({ prefab = "assets/models/animal_barn.glb", x = fx, z = fz, yaw = pyaw, scale = 1.0, collider_radius = 0.88, interact_tag = "animal_barn", interact_label = "牧场草料棚" })
      gbx.audio.play_sfx("build", 0.95)
      gbx.world.spawn_particles("gold", fx, 1.0, fz, 12)
      gbx.ui.close()
      gbx.ui.toast("新的草料棚落成啦！", 2.2)
    elseif a1 == "build_campfire" and G.wood >= 3 then
      G.wood = G.wood - 3
      gbx.world.place_prop({ prefab = "campfire", x = fx, z = fz, yaw = 0.0, scale = 0.95, collider_radius = 0.95, interact_tag = "campfire", interact_label = "篝火取暖" })
      gbx.audio.play_sfx("build", 0.92)
      gbx.world.spawn_particles("fire", fx, 0.7, fz, 12)
      gbx.ui.close()
      gbx.ui.toast("营地篝火点燃啦！", 2.0)
    elseif a1 == "build_tent" and G.wood >= 5 then
      G.wood = G.wood - 5
      gbx.world.place_prop({ prefab = "tent", x = fx, z = fz, yaw = pyaw + 3.14, scale = 0.95, collider_radius = 1.35, interact_tag = "tent_sleep", interact_label = "进帐篷睡觉" })
      gbx.audio.play_sfx("build", 0.95)
      gbx.world.spawn_particles("gold", fx, 1.0, fz, 14)
      gbx.ui.close()
      gbx.ui.toast("露营帐篷搭好啦！靠近按 [A] 可睡觉进入次日！", 2.6)
    elseif a1 == "eat_berry" and G.berries >= 1 then
      G.berries = G.berries - 1
      G.hp = math.min(G.max_hp, G.hp + 30)
      gbx.actor.set_hp(G.player_id, G.hp, G.max_hp)
      gbx.audio.play_sfx("eat", 0.85)
      gbx.ui.close()
      gbx.ui.popup(px, 1.9, pz, "恢复 +30 体力!", 0.40, 1.0, 0.55)
    end
    return
  end

  if kind == "pause_action" then
    if id == "save_1" then
      save_progress()
      gbx.audio.play_sfx("rep_up", 0.85)
      gbx.ui.toast("冒险进度已保存到 存档位 1！", 2.2)
    elseif id == "load_1" then
      if load_progress() then
        gbx.audio.play_sfx("portal", 0.85)
        gbx.ui.toast("已读取存档进度！", 2.2)
      end
    end
  end
end

local function step_animals(dt, px, pz)
  -- Find a tamed guardian wolf if any
  local guard_wolf = nil
  for _, a in ipairs(G.animals) do
    if a.tamed and a.kind == "wolf" then guard_wolf = a; break end
  end

  for _, a in ipairs(G.animals) do
    local sp = SPECIES[a.kind]
    local ac = gbx.actor.get(a.id)
    if ac and ac.alive then
      if a.atk_cd > 0 then a.atk_cd = math.max(0, a.atk_cd - dt) end
      local dx, dz = px - ac.x, pz - ac.z
      local d_player = math.sqrt(dx * dx + dz * dz)

      if a.tamed then
        if a.kind == "fox" or a.kind == "wolf" then
          -- Companion Fox & Guardian Wolf follow Little Hunter loyally!
          if d_player > 2.6 then
            gbx.actor.move_toward(a.id, px - 1.2, pz + 1.0, sp.spd, dt)
          else
            gbx.actor.set_anim(a.id, 0.0, nil, nil)
          end
        else
          -- Farm Hens, Sheep, Deer & Boars graze happily around the Animal Barn pen!
          a.ai_t = a.ai_t - dt
          if a.ai_t <= 0 then
            a.ai_t = 2.5 + rand01() * 3.0
            a.tx = PEN_X + (rand01() - 0.5) * 4.2
            a.tz = PEN_Z + (rand01() - 0.5) * 3.4
          end
          gbx.actor.move_toward(a.id, a.tx, a.tz, sp.spd * 0.65, dt)
        end
        if a.ready_prod then
          gbx.fx.ring(ac.x, ac.z, 0.55, 1.0, 0.88, 0.28)
        end
      else
        -- Wild animal behavior!
        local aggro_r = (G.time_mode == 2) and 8.2 or 6.2
        if sp.hostile and d_player < aggro_r then
          -- Fierce Boar / Wolf warns and chases intruder!
          gbx.fx.ring(ac.x, ac.z, 0.82, 1.0, 0.24, 0.20)
          gbx.actor.move_toward(a.id, px, pz, sp.spd, dt)
          if d_player < 1.35 and a.atk_cd <= 0 and G.invuln_t <= 0 then
            a.atk_cd = 1.65
            G.invuln_t = 0.90
            local dmg = guard_wolf and math.floor(sp.dmg * 0.5) or sp.dmg
            G.hp = math.max(10, G.hp - dmg)
            gbx.actor.set_hp(G.player_id, G.hp, G.max_hp)
            gbx.actor.set_anim(G.player_id, 0.0, nil, 0.22)
            gbx.audio.play_sfx("wolf", 0.85)
            gbx.fx.shake(0.36, 0.18)
            gbx.ui.popup(px, 1.9, pz, string.format("被%s撞到 -%d!", sp.name, dmg), 1.0, 0.30, 0.26)
          end
        elseif a.kind == "deer" and d_player < 3.4 and d_player > 2.2 then
          -- Shy deer gently steps away if rushed
          a.ai_t = a.ai_t - dt
          if a.ai_t <= 0 then
            a.ai_t = 2.0
            a.tx = math.min(18.0, ac.x + (ac.x - px) * 0.8)
            a.tz = math.max(-10.0, math.min(10.0, ac.z + (ac.z - pz) * 0.8))
          end
          gbx.actor.move_toward(a.id, a.tx, a.tz, sp.spd * 0.55, dt)
        else
          -- Peaceful roaming near habitat
          a.ai_t = a.ai_t - dt
          if a.ai_t <= 0 then
            a.ai_t = 2.4 + rand01() * 3.5
            a.tx = a.home_x + (rand01() - 0.5) * 4.5
            a.tz = a.home_z + (rand01() - 0.5) * 4.5
          end
          gbx.actor.move_toward(a.id, a.tx, a.tz, sp.spd * 0.55, dt)
        end
      end
    end
  end
end

local function draw_title_screen(p)
  local sw, sh = gbx.ui.screen_size()
  -- Full-bleed custom Title Cover Illustration (P0 custom 2D image!)
  gbx.ui.draw_image("assets/ui/title_cover.jpg", 0, 0, sw, sh, 1.0)

  -- Top translucent header card with crisp title typography
  local tw = math.min(sw - 32, 468)
  local tx = (sw - tw) * 0.5
  gbx.ui.draw_panel(tx, 20, tw, 76, { 0.04, 0.14, 0.16, 0.80 }, { 0.98, 0.86, 0.46, 0.92 }, 2.0)
  gbx.ui.draw_text(sw * 0.5, 32, 24, "小猎人 · 荒岛牧场", 1.0, 0.96, 0.78, 1.0, true)
  gbx.ui.draw_text(sw * 0.5, 66, 13, "驯服野生动物 · 建造木栅营地 · 手动心算交易", 0.84, 0.95, 0.88, 0.98, true)

  -- Bottom call-to-action pill
  local pulse = 0.82 + 0.18 * math.sin(G.sim_t * 4.2)
  local bw = math.min(sw - 60, 330)
  local bx = (sw - bw) * 0.5
  local by = sh - 68
  gbx.ui.draw_panel(bx, by, bw, 42, { 0.06, 0.22, 0.20, 0.88 }, { 0.98 * pulse, 0.86 * pulse, 0.42, 0.95 }, 2.0)
  local has_save = gbx.save.exists("slot1")
  local cta = has_save and "[A] 开始冒险    [X] 继续存档" or "[A] 按确认键 · 踏上避风湾！"
  gbx.ui.draw_text(sw * 0.5, by + 12, 15, cta, 1.0, 0.97, 0.82, 1.0, true)

  -- Clear standard HUD while on title cover
  gbx.ui.set_hud({ title = "", custom_left = "", time_label = "" })

  if p.a_pressed then
    G.screen = "play"
    gbx.audio.play_sfx("ui_ok", 0.85)
    gbx.ui.toast("第 1 天 · 走近动物喂食驯服，砍树搭木栅，去码头找老周算账！", 3.4)
  elseif p.x_pressed and has_save then
    load_progress()
    G.screen = "play"
    gbx.audio.play_sfx("portal", 0.85)
    gbx.ui.toast(string.format("欢迎回到第 %d 天的荒岛牧场！", G.day), 2.8)
  end
end

function on_update(dt)
  G.sim_t = G.sim_t + dt
  local p = gbx.input.player(1)

  if G.screen == "title" then
    draw_title_screen(p)
    return
  end

  if G.swing_cd > 0 then G.swing_cd = math.max(0, G.swing_cd - dt) end
  if G.invuln_t > 0 then G.invuln_t = math.max(0, G.invuln_t - dt) end

  -- Gentle automatic day/dusk/night progression (90s per phase; [Y] cycles manually!)
  G.day_t = G.day_t + dt
  if p.y_pressed then
    G.time_mode = (G.time_mode + 1) % 3
    gbx.world.set_time_mode(G.time_mode)
    gbx.audio.play_sfx("portal", 0.55)
    gbx.ui.toast("时辰切换为「" .. time_label(G.time_mode) .. "」", 1.8)
  elseif G.day_t > 85.0 and G.time_mode < 2 then
    G.day_t = 0.0
    G.time_mode = G.time_mode + 1
    gbx.world.set_time_mode(G.time_mode)
    gbx.ui.toast(G.time_mode == 2 and "夜幕降临！深林野兽变得更活跃，快回帐篷睡觉吧！" or "夕阳西下 · 暮色渐浓", 2.8)
  end

  -- Rotating Merchant visit schedule (arrives & departs periodically!)
  G.merchant_timer = G.merchant_timer - dt
  if G.merchant_timer <= 0 then
    if G.merchant_present then
      G.merchant_present = false
      if G.merchant_id then gbx.actor.despawn(G.merchant_id); G.merchant_id = nil end
      G.merchant_timer = 22.0
      gbx.ui.toast("商船扬帆离开了码头，下一位商人很快会再来！", 2.6)
    else
      spawn_merchant(G.merchant_idx + 1)
      gbx.audio.play_sfx("turn_start", 0.80)
      gbx.ui.toast("商船靠岸！【" .. MERCHANTS[G.merchant_idx].name .. "】抵达码头！", 2.8)
    end
  end

  -- Open Build/Bag Menu on [X], Camera Zoom on [L1]
  if p.x_pressed then open_build_menu(); return end
  if p.l1_pressed then
    G.cam_zoom = (G.cam_zoom + 1) % 3
    gbx.audio.play_sfx("tile_move", 0.60)
  end

  -- Player Movement
  local spd = 5.4
  gbx.actor.move(G.player_id, p.move_x * spd, -p.move_y * spd, dt, true)
  local pa = gbx.actor.get(G.player_id)
  local px, pz, pyaw = pa and pa.x or 1.5, pa and pa.z or 2.6, pa and pa.yaw or 0.0

  -- [B] Swing Axe to fend off fierce Boars & Wolves!
  if p.b_pressed and G.swing_cd <= 0 then
    G.swing_cd = 0.42
    gbx.audio.play_sfx("slash", 0.80)
    gbx.combat.melee_arc({
      attacker = G.player_id, x = px, z = pz, yaw = pyaw,
      radius = 2.4, arc_deg = 150.0, damage = 22 * G.axe_lvl,
      knockback = 4.2, target_team = "enemy", crit_chance = 0.20,
      color = { 1.0, 0.84, 0.32 },
    })
  end

  -- Tick all wild & tamed animals
  step_animals(dt, px, pz)

  -- Find closest interactable target: (1) Visiting Merchant, (2) Wild Animal to Tame, (3) World Prop (Tree/Bush/Barn/Tent/Chest/Campfire)
  local best_kind, best_ref, best_label, best_x, best_z, best_d = nil, nil, "", 0, 0, 2.85

  if G.merchant_present and G.merchant_id then
    local md = math.sqrt((DOCK_X - px)^2 + (DOCK_Z - pz)^2)
    if md < best_d then
      best_d = md; best_kind = "merchant"; best_x = DOCK_X; best_z = DOCK_Z
      best_label = "交易：" .. MERCHANTS[G.merchant_idx].name
    end
  end

  for _, a in ipairs(G.animals) do
    local ac = gbx.actor.get(a.id)
    if ac and ac.alive and not a.tamed then
      local d = math.sqrt((ac.x - px)^2 + (ac.z - pz)^2)
      if d < best_d then
        local sp = SPECIES[a.kind]
        best_d = d; best_kind = "animal"; best_ref = a; best_x = ac.x; best_z = ac.z
        local food_zh = (sp.food == "bait") and (sp.cost .. "诱饵") or (sp.cost .. "浆果")
        best_label = string.format("喂%s驯服%s", food_zh, sp.name)
      end
    end
  end

  local nprop = gbx.world.nearest_prop(px, pz, best_d)
  if nprop then
    best_kind = "prop"; best_ref = nprop; best_x = nprop.x; best_z = nprop.z
    best_label = (nprop.label ~= "" and nprop.label) or nprop.tag
  end

  -- Highlight nearest interactive target with glowing ground ring!
  if best_kind then
    local col = (best_kind == "animal") and { 1.0, 0.56, 0.72 } or { 1.0, 0.88, 0.30 }
    gbx.fx.ring(best_x, best_z, 0.92, col[1], col[2], col[3])
  end

  -- Handle [A] Context Interaction!
  if p.a_pressed and best_kind then
    if best_kind == "merchant" then
      gbx.audio.play_sfx("ui_ok", 0.78)
      open_merchant_dialog()
    elseif best_kind == "animal" then
      local a = best_ref
      local sp = SPECIES[a.kind]
      local can_feed = (sp.food == "bait" and G.bait >= sp.cost) or (sp.food == "berry" and G.berries >= sp.cost)
      if can_feed then
        if sp.food == "bait" then G.bait = G.bait - sp.cost else G.berries = G.berries - sp.cost end
        a.tamed = true
        a.ready_prod = true
        a.home_x, a.home_z = PEN_X, PEN_Z
        -- Respawn as friendly neutral team so axe never hits tamed friends!
        local ac = gbx.actor.get(a.id)
        local ax, az = ac and ac.x or best_x, ac and ac.z or best_z
        gbx.actor.despawn(a.id)
        a.id = gbx.actor.spawn({
          model = sp.model, team = "neutral", tag = a.kind,
          x = ax, z = az, yaw = pyaw + 3.14, scale = sp.scale,
          label = "♥ " .. sp.name, show_hp = false, fast_lod = false,
        })
        gbx.audio.play_sfx("tame", 0.92)
        gbx.world.spawn_particles("gold", ax, 1.0, az, 16)
        gbx.ui.popup(ax, 1.9, az, "♥ 驯服" .. sp.name .. "!", 1.0, 0.72, 0.82)
        gbx.ui.toast(string.format("太棒了！%s 已加入你的牧场（每天产出%s）！", sp.name, sp.prod_zh), 2.8)
      else
        gbx.audio.play_sfx("ui_cancel", 0.75)
        local need = (sp.food == "bait") and "驯兽诱饵（去码头找商人买！）" or "野生浆果（去草丛采摘！）"
        gbx.ui.toast(string.format("驯服%s需要 %d 份%s", sp.name, sp.cost, need), 2.4)
      end
    elseif best_kind == "prop" then
      local pr = best_ref
      if pr.tag == "palm" or pr.tag == "log_pile" then
        gbx.actor.set_anim(G.player_id, 0.0, 0.30, 0.0)
        gbx.audio.play_sfx_3d("chop", pr.x, pr.z, 0.95)
        gbx.world.spawn_particles("gold", pr.x, 0.8, pr.z, 8)
        gbx.world.damage_prop(pr.id, G.axe_lvl)
        local gain = G.axe_lvl
        G.wood = G.wood + gain
        gbx.ui.popup(pr.x, 1.5, pr.z, string.format("+%d 木材", gain), 0.62, 0.98, 0.52)
      elseif pr.tag == "berry_bush" then
        if not G.picked_bushes[pr.id] then
          G.picked_bushes[pr.id] = true
          G.berries = G.berries + 2
          gbx.audio.play_sfx("eat", 0.78)
          gbx.world.spawn_particles("gold", pr.x, 0.7, pr.z, 8)
          gbx.ui.popup(pr.x, 1.4, pr.z, "+2 野生浆果!", 1.0, 0.45, 0.45)
        else
          gbx.ui.toast("这丛浆果今天摘完啦，明早会重新长出！", 1.8)
        end
      elseif pr.tag == "animal_barn" then
        collect_barn_produce(pr.x, pr.z)
      elseif pr.tag == "tent_sleep" then
        start_next_day()
      elseif pr.tag == "chest" then
        if not G.chest_opened then
          G.chest_opened = true
          G.coins = G.coins + 18
          G.bait = G.bait + 2
          gbx.audio.play_sfx("chest", 0.92)
          gbx.world.spawn_particles("gold", pr.x, 0.8, pr.z, 16)
          gbx.ui.popup(pr.x, 1.5, pr.z, "宝箱！+¥18 +2诱饵", 1.0, 0.92, 0.35)
        else
          gbx.ui.toast("补给宝箱已经搜刮过啦", 1.6)
        end
      elseif pr.tag == "campfire" then
        G.hp = G.max_hp
        gbx.actor.set_hp(G.player_id, G.hp, G.max_hp)
        gbx.audio.play_sfx("rep_up", 0.70)
        gbx.world.spawn_particles("fire", pr.x, 0.8, pr.z, 10)
        gbx.ui.popup(px, 1.8, pz, "烤火回满体力!", 1.0, 0.75, 0.35)
      elseif pr.tag == "notice" then
        gbx.ui.show_dialog({
          id = "guide", speaker = "荒岛生存指南", badge = "牌", color = { 0.20, 0.48, 0.42 },
          text = "① 采浆果/砍树收集材料，按 [X] 搭木栅栏、草料棚和帐篷；\n② 靠近小鸡/绵羊/灵狐/小鹿按 [A] 喂浆果驯服，深林野猪/灰狼需用诱饵驯服或按 [B] 挥斧驱赶；\n③ 商船不定时靠岸，手动摆硬币算账赢声誉，回帐篷睡觉迎次日收获！",
          choices = { { id = "ok", label = "明白了！" } },
        })
      end
    end
  end

  -- Camera follow + zoom toggle
  local dists = { 21.5, 16.5, 26.5 }
  gbx.camera.set(px, 0.85, pz, dists[G.cam_zoom + 1], 52.0, 0.56)

  -- Dynamic HUD + compact zone indicator (Safe Cove vs Deep Woods Danger!)
  local danger = px > 12.2 and "深林(有野兽!)" or (px < 1.0 and "阳光海滩" or "避风营地")
  local rep_s = string.rep("★", G.reputation) .. string.rep("☆", G.max_reputation - G.reputation)
  local ready_n = count_ready_produce()
  local merch_hint = G.merchant_present and (MERCHANTS[G.merchant_idx].name .. "在码头") or "商船航行中"

  gbx.ui.set_hud({
    title = "小猎人 · 荒岛牧场",
    scene_label = string.format("第%d天 · %s", G.day, danger),
    time_label = string.format("第%d天 %s", G.day, time_label(G.time_mode)),
    custom_left = string.format("¥%d 木%d 果%d 饵%d 宠%d %s", G.coins, G.wood, G.berries, G.bait, count_tamed(), rep_s),
    hp = G.hp, max_hp = G.max_hp,
    p1_label = string.format("体力 %d/%d", math.floor(G.hp), G.max_hp),
    mp = math.min(100, count_tamed() * 14), max_mp = 100,
    p2_label = ready_n > 0 and string.format("草料棚有%d份收成!", ready_n) or merch_hint,
    prompt_hint = best_kind and ("[A] " .. best_label) or (danger .. " · 探索驯服动物 / 靠近帐篷睡觉 / 码头找商人"),
    skills = {
      { key = "A", label = best_kind and "互动" or "探索", active = best_kind ~= nil, color = { 1.0, 0.84, 0.28 } },
      { key = "B", label = "挥斧", active = false, color = { 1.0, 0.44, 0.24 } },
      { key = "X", label = "建造包", active = false, color = { 0.36, 0.90, 0.56 } },
      { key = "Y", label = time_label(G.time_mode), active = false, color = { 0.34, 0.84, 1.0 } },
    },
  })
end

function on_actor_died(id, team, tag, x, z)
  -- Repelling a wild boar/wolf drops bonus wild meat bait + coins!
  if team == "enemy" then
    G.bait = G.bait + 1
    G.coins = G.coins + 8
    gbx.audio.play_sfx("loot", 0.85)
    gbx.world.spawn_particles("gold", x, 0.8, z, 14)
    gbx.ui.popup(x, 1.7, z, "击退野兽! +1诱饵 +¥8", 1.0, 0.88, 0.30)
    for i, a in ipairs(G.animals) do
      if a.id == id then table.remove(G.animals, i); break end
    end
  end
end
