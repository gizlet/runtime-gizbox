-- 《双星奇旅 · Twin Sparks》
-- Co-op Puzzle Adventure running on runtime-gizbox v0.3!
-- Supports BOTH:
--   1. Two physical gamepads (Controller 1 = 焰红 Blaze, Controller 2 = 蔚蓝 Volt)
--   2. Single-handheld Dual-Stick Co-op (Left Stick + L1 = 焰红, Right Stick + R1/A = 蔚蓝; Select toggles swap mode)

local p1_id, p2_id, fox_id = nil, nil, nil
local stage = 1          -- 1: Dual Plates -> Canal Bridge, 2: Tether Charge Crystal -> North Bridge, 3: Purify Slimes & Twin Portal
local canal_open = false
local north_open = false
local crystal_charge = 0.0
local victory = false
local active_solo_idx = 1
local slimes = {}
local pulse_cd1, pulse_cd2 = 0.0, 0.0
local plate_sfx_played = false

local PLATE_A = { x = -6.5, z = 1.6 }
local PLATE_B = { x =  6.5, z = 1.6 }
local CRYSTAL = { x =  0.0, z = -1.4 }
local PORTAL  = { x =  0.0, z = -11.4 }

local function dist2(ax, az, bx, bz)
    local dx, dz = ax - bx, az - bz
    return math.sqrt(dx * dx + dz * dz)
end

-- Shortest distance from point (px, pz) to line segment (ax, az)-(bx, bz)
local function dist_point_to_seg(px, pz, ax, az, bx, bz)
    local vx, vz = bx - ax, bz - az
    local wx, wz = px - ax, pz - az
    local c2 = vx * vx + vz * vz
    if c2 < 1e-4 then return dist2(px, pz, ax, az) end
    local t = (vx * wx + vz * wz) / c2
    if t < 0.0 then t = 0.0 elseif t > 1.0 then t = 1.0 end
    return dist2(px, pz, ax + vx * t, az + vz * t)
end

local function reset_level()
    gbx.actor.clear()
    gbx.world.remove_props_by_tag("canal_bridge")
    gbx.world.remove_props_by_tag("north_bridge")
    stage = 1
    canal_open = false
    north_open = false
    crystal_charge = 0.0
    victory = false
    plate_sfx_played = false
    slimes = {}

    p1_id = gbx.actor.spawn({
        model = "spark_red", team = "player", tag = "p1",
        x = -7.0, z = 6.2, yaw = 3.14, hp = 100, max_hp = 100,
        weapon = "wrench", label = "焰红 P1"
    })
    p2_id = gbx.actor.spawn({
        model = "spark_cyan", team = "player", tag = "p2",
        x = 7.0, z = 6.2, yaw = 3.14, hp = 100, max_hp = 100,
        weapon = "wrench", label = "蔚蓝 P2"
    })
    fox_id = gbx.actor.spawn({
        model = "fox", team = "neutral", tag = "guide_fox",
        x = 0.0, z = -10.2, yaw = 0.0, hp = 100, max_hp = 100,
        label = "灵狐向导"
    })
    gbx.ui.toast("第 1 关：焰红与蔚蓝同时踩住左右机关，激活海峡能量桥！", 3.6)
end

function on_init()
    gbx.audio.start_bgm(0.50, "coop")
    reset_level()
end

function on_actor_died(id, team, tag, x, z)
    if tag == "guardian_slime" then
        gbx.world.spawn_particles("cyan", x, 0.9, z, 14)
        gbx.audio.play_sfx("loot", 0.85)
        gbx.ui.popup(x, 1.8, z, "净化完成！", 0.35, 1.0, 0.78)
    end
end

function on_update(dt)
    local st = gbx.state()
    local in1 = gbx.input.player(1)
    local in2 = gbx.input.player(2)
    local pads = gbx.input.pad_count()
    local shared = gbx.input.is_coop_shared()

    if pulse_cd1 > 0 then pulse_cd1 = math.max(0, pulse_cd1 - dt) end
    if pulse_cd2 > 0 then pulse_cd2 = math.max(0, pulse_cd2 - dt) end

    if victory then
        if in1.a_pressed or in2.a_pressed then
            reset_level()
            return
        end
    end

    local a1 = gbx.actor.get(p1_id)
    local a2 = gbx.actor.get(p2_id)
    if not a1 or not a2 then return end

    -- Movement: 2 physical pads OR 1-device dual-stick OR 1-hand switch mode
    local speed = 5.6
    if pads >= 2 or shared then
        local sp1 = (pulse_cd1 > 0.6) and 9.5 or speed
        local sp2 = (pulse_cd2 > 0.6) and 9.5 or speed
        gbx.actor.move(p1_id, in1.move_x * sp1, -in1.move_y * sp1, dt, true)
        gbx.actor.move(p2_id, in2.move_x * sp2, -in2.move_y * sp2, dt, true)
        if in1.a_pressed and pulse_cd1 <= 0 then
            pulse_cd1 = 0.85
            gbx.audio.play_sfx("dash", 0.75)
            gbx.world.spawn_particles("fire", a1.x, 0.8, a1.z, 8)
        end
        if in2.a_pressed and pulse_cd2 <= 0 then
            pulse_cd2 = 0.85
            gbx.audio.play_sfx("dash", 0.75)
            gbx.world.spawn_particles("cyan", a2.x, 0.8, a2.z, 8)
        end
    else
        -- Single-hand toggle mode: L1 swaps active character, partner gently follows
        if in1.l1_pressed or in1.r1_pressed then
            active_solo_idx = (active_solo_idx == 1) and 2 or 1
            gbx.audio.play_sfx("ui_move", 0.7)
        end
        local lead = (active_solo_idx == 1) and p1_id or p2_id
        local follow = (active_solo_idx == 1) and p2_id or p1_id
        local lead_a = (active_solo_idx == 1) and a1 or a2
        gbx.actor.move(lead, in1.move_x * speed, -in1.move_y * speed, dt, true)
        if canal_open and dist2(a1.x, a1.z, a2.x, a2.z) > 3.0 then
            gbx.actor.move_toward(follow, lead_a.x, lead_a.z, 4.4, dt)
        end
    end

    -- Refresh positions after movement
    a1 = gbx.actor.get(p1_id)
    a2 = gbx.actor.get(p2_id)
    local sep = dist2(a1.x, a1.z, a2.x, a2.z)

    -- Dynamic Co-op Camera smoothly frames BOTH heroes!
    gbx.camera.follow_pair(a1.x, a1.z, a2.x, a2.z, 22.0, 36.0)

    -- Live glowing Co-op Energy Tether between Blaze & Volt whenever within 14.5m!
    local tether_active = sep <= 14.8
    if tether_active then
        local r = 0.55 + 0.45 * math.sin(st.sim_time * 5.0)
        local g = 0.84
        local b = 0.98
        gbx.fx.beam(a1.x, a1.y + 0.95, a1.z, a2.x, a2.y + 0.95, a2.z, r, g, b, 0.14)
        gbx.fx.light(0, (a1.x + a2.x) * 0.5, 1.8, (a1.z + a2.z) * 0.5, 10.0, 0.45, 0.90, 1.0, 1.8)
    end

    -- Stage 1: Dual Pressure Plates unlock the Canal Energy Bridge!
    local on_a = dist2(a1.x, a1.z, PLATE_A.x, PLATE_A.z) < 1.55 or dist2(a2.x, a2.z, PLATE_A.x, PLATE_A.z) < 1.55
    local on_b = dist2(a1.x, a1.z, PLATE_B.x, PLATE_B.z) < 1.55 or dist2(a2.x, a2.z, PLATE_B.x, PLATE_B.z) < 1.55
    if not canal_open then
        gbx.fx.ring(PLATE_A.x, PLATE_A.z, 1.25, on_a and 0.35 or 1.0, on_a and 1.0 or 0.48, on_a and 0.45 or 0.18)
        gbx.fx.ring(PLATE_B.x, PLATE_B.z, 1.25, on_b and 0.35 or 0.22, on_b and 1.0 or 0.88, on_b and 0.45 or 1.0)
        if (on_a or on_b) and not plate_sfx_played then
            plate_sfx_played = true
            gbx.audio.play_sfx("plate", 0.75)
        end
        if on_a and on_b then
            canal_open = true
            stage = 2
            gbx.world.place_prop({ prefab = "bridge_tile", x = -1.1, z = 1.6, collider_radius = 0.0, interact_tag = "canal_bridge" })
            gbx.world.place_prop({ prefab = "bridge_tile", x =  1.1, z = 1.6, collider_radius = 0.0, interact_tag = "canal_bridge" })
            gbx.world.spawn_particles("cyan", 0.0, 0.9, 1.6, 18)
            gbx.audio.play_sfx("bridge", 0.95)
            gbx.fx.shake(0.32, 0.28)
            gbx.ui.toast("能量桥已展开！第 2 关：用双人能量连线扫过中央晶柱为其充能！", 4.0)
        end
    end

    -- Stage 2: Sweep the Twin Tether through the Central Energy Crystal to open North Sanctuary Bridge!
    if stage == 2 and not north_open then
        local seg_d = tether_active and dist_point_to_seg(CRYSTAL.x, CRYSTAL.z, a1.x, a1.z, a2.x, a2.z) or 99.0
        local charging = seg_d < 1.85
        gbx.fx.ring(CRYSTAL.x, CRYSTAL.z, 1.5 + crystal_charge * 0.6, charging and 0.35 or 1.0, charging and 1.0 or 0.86, charging and 0.65 or 0.25)
        if charging then
            crystal_charge = math.min(1.0, crystal_charge + dt * 0.55)
            gbx.fx.light(1, CRYSTAL.x, 1.8, CRYSTAL.z, 12.0, 0.32, 1.0, 0.86, 2.8)
            if math.floor(st.sim_time * 8) ~= math.floor((st.sim_time - dt) * 8) then
                gbx.world.spawn_particles("gold", CRYSTAL.x, 1.2, CRYSTAL.z, 4)
                gbx.audio.play_sfx("coin", 0.45)
            end
        end
        if crystal_charge >= 1.0 then
            north_open = true
            stage = 3
            gbx.world.place_prop({ prefab = "bridge_tile", x = 0.0, z = -5.6, yaw = 1.57, collider_radius = 0.0, interact_tag = "north_bridge" })
            gbx.world.place_prop({ prefab = "bridge_tile", x = 0.0, z = -6.8, yaw = 1.57, collider_radius = 0.0, interact_tag = "north_bridge" })
            gbx.world.spawn_particles("gold", 0.0, 1.0, -6.0, 20)
            gbx.audio.play_sfx("bridge", 0.95)
            gbx.fx.shake(0.35, 0.30)
            -- Spawn 2 barrier slimes in North Sanctuary that must be zapped with the Co-op Tether!
            slimes = {
                gbx.actor.spawn({ model = "slime", team = "enemy", tag = "guardian_slime", x = -3.8, z = -9.2, hp = 45, max_hp = 45, color = { 0.98, 0.38, 0.85 }, label = "能量守卫" }),
                gbx.actor.spawn({ model = "slime", team = "enemy", tag = "guardian_slime", x =  3.8, z = -9.2, hp = 45, max_hp = 45, color = { 0.30, 0.92, 0.65 }, label = "能量守卫" }),
            }
            gbx.ui.toast("北桥开启！第 3 关：拉起双人连线扫除两只能量守卫，共同踏入传送门！", 4.2)
        end
    end

    -- Stage 3: Co-op Tether zaps Guardian Slimes & Twin Portal Finish!
    if stage == 3 and not victory then
        local alive_slimes = 0
        for idx, sid in ipairs(slimes) do
            local s = gbx.actor.get(sid)
            if s and s.alive then
                alive_slimes = alive_slimes + 1
                local px = (idx == 1 and -3.5 or 3.5) + math.sin(st.sim_time * 1.6 + idx) * 2.2
                gbx.actor.move_toward(sid, px, -9.2, 1.8, dt)
                if tether_active then
                    local sd = dist_point_to_seg(s.x, s.z, a1.x, a1.z, a2.x, a2.z)
                    if sd < 1.15 then
                        gbx.actor.damage(sid, 38.0 * dt, 0, 0, false)
                    end
                end
            end
        end

        if alive_slimes == 0 then
            gbx.fx.ring(PORTAL.x, PORTAL.z, 2.0 + math.sin(st.sim_time * 4) * 0.15, 0.32, 1.0, 0.85)
            local d1 = dist2(a1.x, a1.z, PORTAL.x, PORTAL.z)
            local d2 = dist2(a2.x, a2.z, PORTAL.x, PORTAL.z)
            if d1 < 2.3 and d2 < 2.3 then
                victory = true
                gbx.audio.play_sfx("victory", 1.0)
                gbx.world.spawn_particles("gold", PORTAL.x, 1.4, PORTAL.z, 26)
                gbx.ui.toast("恭喜双星通关！按 [L1] 或 [A] 重新挑战", 5.0)
            end
        end
    end

    -- Update Co-op Dual-Hero HUD
    local mode_tag = (pads >= 2) and "双手柄合作" or (shared and "单机双摇杆" or "单手切换")
    local stage_txt = (stage == 1) and "1/3 双机关开桥"
        or (stage == 2 and string.format("2/3 连线充能 %d%%", math.floor(crystal_charge * 100)))
        or (victory and "圣殿通关！" or "3/3 净化守卫进门")
    gbx.ui.set_hud({
        custom_left = "双星奇旅 · " .. stage_txt,
        hp = (stage == 2) and (crystal_charge * 100) or 100,
        max_hp = 100,
        p1_label = "焰红 P1 · 活跃",
        hp2 = 100,
        max_hp2 = 100,
        p2_label = "蔚蓝 P2 · 活跃",
        time_label = mode_tag,
        banner = victory and "双星合璧 · 圣殿通关！" or nil,
        skills = {
            { key = "左摇杆", label = "焰红", active = true, color = { 1.0, 0.45, 0.20 } },
            { key = "右摇杆", label = "蔚蓝", active = true, color = { 0.22, 0.90, 1.0 } },
            { key = "L1/R1", label = "冲刺", cd_ratio = math.max(pulse_cd1, pulse_cd2) / 0.85, active = false, color = { 1.0, 0.86, 0.32 } },
            { key = "Sel", label = "切模式", active = false, color = { 0.72, 0.92, 0.78 } },
        },
        prompt_hint = (pads >= 2)
            and "[P1/P2手柄] 双人移动  [A] 冲刺  [Start] 菜单"
            or "[左摇杆+L1] 焰红  [右摇杆+R1] 蔚蓝  [Select] 切换单/双摇杆",
    })
end
