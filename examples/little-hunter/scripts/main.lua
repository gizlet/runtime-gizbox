-- 《小猎人 · 避风湾》 (Little Hunter)
-- Standalone .gbx game script running on github.com/gizlet/runtime-gizbox (Lua 5.4)!
-- Showcases all 4 engine stages:
--   1. Schema 3 runtime-gizbox .gbx runner + scene transitions (Cove <-> Cabin Interior)
--   2. Chunked dynamic world (live tree chopping, live fence/campfire/crate building, A* NavGrid)
--   3. glTF 2.0 rigged Fox companion + bone socket + HD-2D wisp + ground ring + proximity triggers
--   4. Gamepad-first RPG Dialog, Inventory/Build menu, Manual Arithmetic Coin Counter, 3D Audio & Save slots

local G = {
    coins = 38,
    wood = 5,
    berries = 3,
    reputation = 3,
    max_reputation = 5,
    chest_opened = false,
    cabin_chest_opened = false,
    trade_round = 1,
    scene = "cove",
    time_mode = 0,
    fences_built = 0,
}

local TRADE_ORDERS = {
    {
        id = "order_1",
        items = {
            { name = "野生浆果", qty = 2, unit_price = 7 },
            { name = "结实麻绳", qty = 1, unit_price = 13 },
        },
        reward_berries = 2,
        reward_wood = 1,
    },
    {
        id = "order_2",
        items = {
            { name = "海盐烤鱼", qty = 3, unit_price = 6 },
            { name = "帐篷木钉", qty = 2, unit_price = 4 },
        },
        reward_berries = 3,
        reward_wood = 2,
    },
    {
        id = "order_3",
        items = {
            { name = "热带椰油", qty = 2, unit_price = 9 },
            { name = "铜制提灯", qty = 1, unit_price = 11 },
        },
        reward_berries = 2,
        reward_wood = 3,
    },
}

local function time_label(mode)
    if mode == 1 then return "暮色" end
    if mode == 2 then return "星夜" end
    return "晴午"
end

local function sync_hud()
    local st = gbx.state()
    G.time_mode = st.time_mode or G.time_mode
    local scene_label = (G.scene == "interior") and "避风茅屋" or "避风湾"
    gbx.ui.set_hud({
        title = "小猎人 · 避风湾",
        scene_label = scene_label,
        coins = G.coins,
        wood = G.wood,
        berries = G.berries,
        reputation = G.reputation,
        max_reputation = G.max_reputation,
        time_label = time_label(G.time_mode),
        quest_line = "砍树收集木材 · 建造营地 · 与商人算账交易",
        prompt_hint = "[A] 交互  [X] 建造/背包  [Y] 昼夜  [L1] 缩放  [Start] 存档菜单",
    })
end

function on_init()
    -- Auto-load saved state if player previously saved to slot1
    local saved = gbx.save.read("slot1")
    if saved and type(saved) == "table" then
        G.coins = saved.coins or G.coins
        G.wood = saved.wood or G.wood
        G.berries = saved.berries or G.berries
        G.reputation = saved.reputation or G.reputation
        G.trade_round = saved.trade_round or G.trade_round
        G.chest_opened = saved.chest_opened or false
        G.cabin_chest_opened = saved.cabin_chest_opened or false
    end
    gbx.audio.start_bgm(0.55)
    sync_hud()
    gbx.ui.toast("欢迎来到避风湾！按 [A] 交互，按 [X] 打开建造背包", 3.4)
end

function on_update(dt)
    local st = gbx.state()
    if st.time_mode ~= G.time_mode then
        sync_hud()
    end
end

function on_trigger(trigger_id, entered)
    if not entered then return end
    if trigger_id == "camp_hearth" then
        gbx.ui.toast("篝火旁暖洋洋的（按 [X] 可在此建造营地！）", 2.2)
    elseif trigger_id == "lagoon_dock" then
        gbx.ui.toast("抵达商队码头 · 走近商队老板按 [A] 交易", 2.2)
    elseif trigger_id == "cottage_porch" then
        gbx.ui.toast("避风茅屋门廊 · 靠近屋门按 [A] 进入室内", 2.2)
    end
end

local function open_build_menu()
    gbx.ui.open_menu({
        id = "build_bag",
        title = "小猎人 · 背包与营地建造",
        subtitle = string.format("木材:%d  浆果:%d  金币:¥%d  声誉:%d★", G.wood, G.berries, G.coins, G.reputation),
        items = {
            {
                id = "build_fence",
                title = "建造 木栅栏",
                subtitle = "消耗 2 木材（实时重建区块与寻路）",
                enabled = G.wood >= 2,
            },
            {
                id = "build_campfire",
                title = "建造 营地篝火",
                subtitle = "消耗 3 木材",
                enabled = G.wood >= 3,
            },
            {
                id = "build_crate",
                title = "建造 补给木箱",
                subtitle = "消耗 2 木材",
                enabled = G.wood >= 2,
            },
            {
                id = "eat_berry",
                title = "品尝 野生浆果",
                subtitle = "香甜补充元气",
                count = G.berries,
                enabled = G.berries >= 1,
            },
            {
                id = "fox_hop",
                title = "呼唤 灵狐伙伴跳跃",
                subtitle = "播放 glTF 骨骼动画 Hop",
                enabled = true,
            },
        },
    })
end

function on_menu_button()
    open_build_menu()
end

local function open_merchant_dialog()
    gbx.ui.show_dialog({
        id = "merchant_main",
        speaker = "商队老板 · 老周",
        badge = "商",
        color = { 0.62, 0.36, 0.16 },
        text = "小猎人来啦！船刚靠岸，带了新鲜浆果、麻绳和工具。老规矩——我只报清单和单价，你自己摆硬币算账，给准了涨声誉！",
        choices = {
            { id = "open_trade", label = "打开手动算账柜台（买补给）" },
            { id = "sell_wood", label = "卖出 2 份木材（换取 ¥10 金币）" },
            { id = "ask_tips", label = "打听避风湾的秘密" },
        },
    })
end

function on_interact(kind, id, tag, x, z)
    local st = gbx.state()
    if kind == "portal" then
        if tag == "hut_door" then
            G.scene = "interior"
            gbx.world.load_scene("scenes/hut_interior.json", 0.0, 2.0)
            sync_hud()
            gbx.ui.toast("进入避风茅屋（走出门可返回海湾）", 2.4)
        elseif tag == "hut_exit" then
            G.scene = "cove"
            gbx.world.load_scene("scenes/cove.json", 9.3, -1.9)
            sync_hud()
            gbx.ui.toast("回到阳光明媚的避风湾", 2.0)
        end
        return
    end

    if kind == "npc" and tag == "merchant" then
        gbx.audio.play_sfx("ui_ok", 0.75)
        open_merchant_dialog()
        return
    end

    if kind == "companion" and tag == "fox" then
        gbx.entity.play_companion_anim("Hop", false)
        gbx.audio.play_sfx("rep_up", 0.75)
        gbx.world.spawn_particles("gold", x, st.player_y + 0.5, z, 10)
        gbx.ui.popup(x, st.player_y + 1.1, z, "灵狐很开心！♥", 1.0, 0.85, 0.45)
        return
    end

    if kind == "prop" then
        if tag == "palm" or tag == "log_pile" then
            gbx.audio.play_sfx_3d("chop", x, z, 0.95)
            gbx.world.spawn_particles("leaf", x, st.player_y + 0.6, z, 8)
            gbx.world.damage_prop(id, 1)
            G.wood = G.wood + 1
            sync_hud()
            gbx.ui.popup(x, st.player_y + 1.3, z, "+1 木材", 0.65, 0.98, 0.55)
        elseif tag == "chest" then
            if not G.chest_opened then
                G.chest_opened = true
                G.coins = G.coins + 12
                G.berries = G.berries + 2
                sync_hud()
                gbx.audio.play_sfx("chest", 0.9)
                gbx.world.spawn_particles("gold", x, st.player_y + 0.4, z, 14)
                gbx.ui.popup(x, st.player_y + 1.2, z, "获得 ¥12 + 2 浆果！", 1.0, 0.92, 0.40)
            else
                gbx.ui.toast("这个补给箱已经搜刮过啦", 1.8)
            end
        elseif tag == "cabin_chest" then
            if not G.cabin_chest_opened then
                G.cabin_chest_opened = true
                G.coins = G.coins + 15
                G.wood = G.wood + 3
                sync_hud()
                gbx.audio.play_sfx("chest", 0.9)
                gbx.world.spawn_particles("gold", x, st.player_y + 0.4, z, 14)
                gbx.ui.popup(x, st.player_y + 1.2, z, "藏宝箱！¥15 + 3 木材", 1.0, 0.92, 0.40)
            else
                gbx.ui.toast("屋内藏宝箱已经空了", 1.8)
            end
        elseif tag == "campfire" or tag == "hearth" then
            local next_m = (G.time_mode + 1) % 3
            gbx.world.set_time_mode(next_m)
            G.time_mode = next_m
            sync_hud()
            gbx.audio.play_sfx("portal", 0.6)
            gbx.ui.toast("在篝火旁歇息片刻 · 时辰切换为「" .. time_label(next_m) .. "」", 2.2)
        elseif tag == "notice" then
            gbx.ui.show_dialog({
                id = "island_guide",
                speaker = "海岛告示牌",
                badge = "牌",
                color = { 0.20, 0.46, 0.42 },
                text = "欢迎体验 Gizbox 2.5D 引擎！① 走近椰子树按 [A] 实时砍伐；② 按 [X] 打开背包在地面实时建造栅栏/篝火；③ 走上茅屋木梯进屋探索；④ 到码头找老周体验手动摆硬币算账！",
                choices = {},
            })
        elseif tag == "workbench" then
            open_build_menu()
        end
    end
end

function on_ui_event(ev_type, a, b, c)
    local st = gbx.state()
    if ev_type == "dialog_choice" and a == "merchant_main" then
        if b == "open_trade" then
            local ord = TRADE_ORDERS[((G.trade_round - 1) % #TRADE_ORDERS) + 1]
            gbx.ui.open_trade({
                id = ord.id,
                merchant = "商队老板 · 老周",
                items = ord.items,
                player_coins = G.coins,
                reputation = G.reputation,
                hint = "心算总价后用方向键摆硬币，选「确认付款」结算！",
            })
        elseif b == "sell_wood" then
            if G.wood >= 2 then
                G.wood = G.wood - 2
                G.coins = G.coins + 10
                sync_hud()
                gbx.audio.play_sfx("coin", 0.95)
                gbx.ui.popup(st.player_x, st.player_y + 1.5, st.player_z, "+¥10 金币", 1.0, 0.92, 0.35)
                gbx.ui.toast("卖出 2 份木材，收入 ¥10！", 2.2)
            else
                gbx.audio.play_sfx("ui_cancel", 0.8)
                gbx.ui.toast("木材不够 2 份，先去砍几棵椰子树吧！", 2.2)
            end
        elseif b == "ask_tips" then
            gbx.ui.show_dialog({
                id = "merchant_lore",
                speaker = "商队老板 · 老周",
                badge = "商",
                color = { 0.62, 0.36, 0.16 },
                text = "听说山坡上那座茅屋里藏着一只宝箱，直接顺着木梯走上去按 [A] 就能进屋！旁边跟着你的橘色小灵狐可机灵了，还会自己绕路寻路呢。",
                choices = {},
            })
        end
        return
    end

    if ev_type == "trade_submit" then
        local paid = tonumber(b) or 0
        local expected = tonumber(c) or 0
        local ord = TRADE_ORDERS[((G.trade_round - 1) % #TRADE_ORDERS) + 1]
        if paid < expected then
            local short = expected - paid
            G.reputation = math.max(1, G.reputation - 1)
            sync_hud()
            gbx.audio.play_sfx("rep_down", 0.9)
            gbx.ui.show_dialog({
                id = "trade_short",
                speaker = "商队老板 · 老周",
                badge = "商",
                color = { 0.72, 0.24, 0.18 },
                text = string.format("哎呀小猎人，你摆了 ¥%d，实际一共要 ¥%d，少了 ¥%d 呢！生意讲诚信，这次声誉降了 1 颗星，重新算算再来吧。", paid, expected, short),
                choices = {},
            })
        elseif paid == expected then
            G.coins = math.max(0, G.coins - paid)
            G.berries = G.berries + ord.reward_berries
            G.wood = G.wood + ord.reward_wood
            G.reputation = math.min(G.max_reputation, G.reputation + 1)
            G.trade_round = G.trade_round + 1
            sync_hud()
            gbx.audio.play_sfx("rep_up", 0.95)
            gbx.world.spawn_particles("gold", st.player_x, st.player_y + 0.8, st.player_z, 16)
            gbx.ui.popup(st.player_x, st.player_y + 1.6, st.player_z, "精准算账！声誉 +1 ★", 0.45, 1.0, 0.68)
            gbx.ui.show_dialog({
                id = "trade_exact",
                speaker = "商队老板 · 老周",
                badge = "商",
                color = { 0.18, 0.56, 0.36 },
                text = string.format("分毫不差！刚好 ¥%d！小猎人算术真棒，收下这批补给（+%d 浆果 +%d 木材），声誉提升 1 颗星！", expected, ord.reward_berries, ord.reward_wood),
                choices = {},
            })
        else
            local extra = paid - expected
            G.coins = math.max(0, G.coins - paid)
            G.berries = G.berries + ord.reward_berries
            G.wood = G.wood + ord.reward_wood
            G.trade_round = G.trade_round + 1
            sync_hud()
            gbx.audio.play_sfx("coin", 0.85)
            gbx.ui.show_dialog({
                id = "trade_over",
                speaker = "商队老板 · 老周",
                badge = "商",
                color = { 0.68, 0.52, 0.20 },
                text = string.format("哈哈，货物一共 ¥%d，你付了 ¥%d，多给了 ¥%d 当小费啦！补给收好，下次算准一点能省不少钱哦。", expected, paid, extra),
                choices = {},
            })
        end
        return
    end

    if ev_type == "menu_action" and a == "build_bag" then
        local fx = st.player_x + math.sin(st.player_yaw) * 1.65
        local fz = st.player_z + math.cos(st.player_yaw) * 1.65
        if b == "build_fence" and G.wood >= 2 then
            G.wood = G.wood - 2
            G.fences_built = G.fences_built + 1
            gbx.world.place_prop({
                prefab = "fence",
                x = fx,
                z = fz,
                yaw = st.player_yaw + 1.57,
                scale = 1.0,
                collider_radius = 0.72,
            })
            gbx.audio.play_sfx("build", 0.9)
            gbx.world.spawn_particles("wood", fx, st.player_y + 0.4, fz, 10)
            gbx.ui.close()
            sync_hud()
            gbx.ui.toast("木栅栏建造完成！（区块与寻路已实时更新）", 2.4)
        elseif b == "build_campfire" and G.wood >= 3 then
            G.wood = G.wood - 3
            gbx.world.place_prop({
                prefab = "campfire",
                x = fx,
                z = fz,
                yaw = 0.0,
                scale = 0.9,
                collider_radius = 0.95,
                interact_tag = "campfire",
                interact_label = "烤火取暖",
            })
            gbx.audio.play_sfx("build", 0.95)
            gbx.world.spawn_particles("fire", fx, st.player_y + 0.4, fz, 12)
            gbx.ui.close()
            sync_hud()
            gbx.ui.toast("营地篝火点燃啦！", 2.2)
        elseif b == "build_crate" and G.wood >= 2 then
            G.wood = G.wood - 2
            gbx.world.place_prop({
                prefab = "crate",
                x = fx,
                z = fz,
                yaw = st.player_yaw,
                scale = 1.0,
                collider_radius = 0.48,
            })
            gbx.audio.play_sfx("build", 0.85)
            gbx.ui.close()
            sync_hud()
            gbx.ui.toast("补给木箱已摆放！", 2.0)
        elseif b == "eat_berry" and G.berries >= 1 then
            G.berries = G.berries - 1
            gbx.audio.play_sfx("rep_up", 0.7)
            gbx.ui.close()
            sync_hud()
            gbx.ui.popup(st.player_x, st.player_y + 1.5, st.player_z, "精神饱满！", 0.55, 1.0, 0.65)
        elseif b == "fox_hop" then
            gbx.entity.play_companion_anim("Hop", false)
            gbx.audio.play_sfx("ui_ok", 0.8)
            gbx.ui.close()
            gbx.ui.toast("小灵狐开心地跳了起来！", 1.8)
        end
        return
    end

    if ev_type == "pause_action" then
        if a == "save_1" then
            gbx.save.write("slot1", {
                coins = G.coins,
                wood = G.wood,
                berries = G.berries,
                reputation = G.reputation,
                trade_round = G.trade_round,
                chest_opened = G.chest_opened,
                cabin_chest_opened = G.cabin_chest_opened,
            })
            gbx.audio.play_sfx("rep_up", 0.8)
            gbx.ui.toast("进度已保存到 存档位 1！", 2.2)
        elseif a == "load_1" then
            local saved = gbx.save.read("slot1")
            if saved then
                G.coins = saved.coins or G.coins
                G.wood = saved.wood or G.wood
                G.berries = saved.berries or G.berries
                G.reputation = saved.reputation or G.reputation
                G.trade_round = saved.trade_round or G.trade_round
                sync_hud()
                gbx.audio.play_sfx("portal", 0.8)
                gbx.ui.toast("已读取 存档位 1！", 2.2)
            end
        end
    end
end
