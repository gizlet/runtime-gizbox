-- 《霓虹突围 · Neon Breach》
-- Real-Time 3D Top-Down Twin-Stick Cover Shooter running on runtime-gizbox v0.3!
-- Features:
--   - Left Stick move + Right Stick 360° aim (with smart handheld soft auto-aim & glowing laser sightline!)
--   - 3 Swappable 3D Weapons [X]: Pulse Rifle (blaster), Scatter Shotgun (shotgun), Piercing Rail Laser (laser)
--   - Tactical Cover blocks BOTH player & enemy fire; [L1]/[B] Boost Dash; [Y] EMP Shockwave
--   - 3 Escalating Combat Waves + Armored Assault Mech Boss!

local hero_id = nil
local weapon_idx = 1
local WEAPONS = {
    { id = "blaster", name = "脉冲步枪", cd = 0.14, dmg = 16, speed = 22.0, sfx = "gun",     color = { 0.22, 0.96, 1.0 } },
    { id = "shotgun", name = "双管霰弹", cd = 0.50, dmg = 14, speed = 19.0, sfx = "shotgun", color = { 1.0, 0.68, 0.20 } },
    { id = "laser",   name = "穿透激光", cd = 0.42, dmg = 34, speed = 34.0, sfx = "laser",   color = { 1.0, 0.30, 0.88 } },
}
local wave = 1
local score = 0
local kills = 0
local energy = 100.0
local fire_cd, dash_cd, emp_cd, invuln_t = 0, 0, 0, 0
local dash_vx, dash_vz = 0, 0
local muzzle_t, muzzle_x, muzzle_z, muzzle_r, muzzle_g, muzzle_b = 0, 0, 0, 0.2, 0.9, 1.0
local laser_vis_t, lx0, lz0, lx1, lz1 = 0, 0, 0, 0, 0
local enemies = {}
local pickups = {}
local boss_id = nil
local victory, dead = false, false

local function dist2(ax, az, bx, bz)
    local dx, dz = ax - bx, az - bz
    return math.sqrt(dx * dx + dz * dz)
end

local function spawn_pickup(x, z, kind)
    local col = (kind == "med") and { 0.26, 0.98, 0.56 } or { 1.0, 0.86, 0.24 }
    local lbl = (kind == "med") and "医疗包 +35HP" or "超载电池 +50能量"
    local pid = gbx.actor.spawn({
        model = "loot", team = "loot", tag = kind,
        x = x, z = z, scale = 0.72, hp = 1, max_hp = 1,
        color = col, label = lbl, show_hp = false
    })
    table.insert(pickups, { id = pid, kind = kind, x = x, z = z, color = col })
end

local function spawn_wave(w)
    wave = w
    enemies = {}
    boss_id = nil
    if w == 1 then
        local pts = {
            { "drone", -9.5, -7.5, 48, "安保机兵" },
            { "drone",  9.5, -7.5, 48, "安保机兵" },
            { "drone",  0.0, -8.5, 55, "巡逻机兵" },
            { "skeleton", -10.5, 4.5, 45, "突击仿生人" },
            { "skeleton",  10.5, 4.5, 45, "突击仿生人" },
        }
        for _, p in ipairs(pts) do
            local eid = gbx.actor.spawn({
                model = p[1], team = "enemy", tag = p[1],
                x = p[2], z = p[3], hp = p[4], max_hp = p[4],
                label = p[5], show_hp = true
            })
            enemies[eid] = { kind = p[1], fire_cd = 1.1 + (eid % 5) * 0.22 }
        end
        gbx.ui.toast("第 1 波：安保机兵突入！[R1/A] 扫射  [X] 切步枪/霰弹/激光  [B/L1] 战术滑步", 3.6)
    elseif w == 2 then
        local pts = {
            { "drone", -11.5, -8.0, 62, "重装机兵" },
            { "drone",  11.5, -8.0, 62, "重装机兵" },
            { "drone",  -4.0, -9.2, 58, "狙击机兵" },
            { "drone",   4.0, -9.2, 58, "狙击机兵" },
            { "skeleton", -11.5, 6.0, 60, "突击仿生人" },
            { "skeleton",  11.5, 6.0, 60, "突击仿生人" },
        }
        for _, p in ipairs(pts) do
            local eid = gbx.actor.spawn({
                model = p[1], team = "enemy", tag = p[1],
                x = p[2], z = p[3], hp = p[4], max_hp = p[4],
                label = p[5], show_hp = true
            })
            enemies[eid] = { kind = p[1], fire_cd = 0.85 + (eid % 4) * 0.20 }
        end
        spawn_pickup(0.0, 2.0, "med")
        gbx.ui.toast("第 2 波：火力压制！善用掩体格挡敌方激光，切 [X] 激光炮穿透一排机兵！", 3.5)
    else
        boss_id = gbx.actor.spawn({
            model = "boss_golem", team = "enemy", tag = "mech_boss",
            x = 0.0, z = -8.6, scale = 1.42, hp = 420, max_hp = 420,
            radius = 0.82, weapon = "laser", label = "零号机甲", show_hp = true, fast_lod = false
        })
        enemies[boss_id] = { kind = "boss", fire_cd = 0.9, burst_cd = 2.6 }
        for _, ox in ipairs({ -7.5, 7.5 }) do
            local eid = gbx.actor.spawn({
                model = "drone", team = "enemy", tag = "drone",
                x = ox, z = -7.5, hp = 56, max_hp = 56, label = "护航机兵", show_hp = true
            })
            enemies[eid] = { kind = "drone", fire_cd = 1.0 }
        end
        spawn_pickup(0.0, 3.6, "med")
        gbx.fx.shake(0.55, 0.35)
        gbx.audio.play_sfx("shotgun", 0.95)
        gbx.ui.toast("最终 Boss：重装机甲「零号守卫」空降甲板！", 3.8)
    end
end

local function reset_run()
    gbx.actor.clear()
    enemies = {}
    pickups = {}
    boss_id = nil
    weapon_idx = 1
    score = 0
    kills = 0
    energy = 100.0
    victory, dead = false, false
    fire_cd, dash_cd, emp_cd, invuln_t = 0, 0, 0, 0
    hero_id = gbx.actor.spawn({
        model = "gunner", team = "player", tag = "hero",
        x = 0.0, z = 5.6, yaw = 3.14, hp = 120, max_hp = 120,
        weapon = "blaster", show_hp = false
    })
    spawn_wave(1)
end

function on_init()
    gbx.audio.start_bgm(0.50, "neon")
    reset_run()
end

function on_actor_died(id, team, tag, x, z)
    if team == "enemy" then
        enemies[id] = nil
        kills = kills + 1
        score = score + (tag == "mech_boss" and 1000 or 150)
        gbx.world.spawn_particles("explosion", x, 0.9, z, 14)
        gbx.fx.shake(0.28, 0.14)
        if tag == "mech_boss" then
            boss_id = nil
            victory = true
            gbx.audio.play_sfx("victory", 1.0)
            gbx.ui.toast("甲板肃清！最终得分 " .. tostring(score) .. "！按 [A] 重新突围", 5.0)
        elseif kills % 3 == 0 then
            spawn_pickup(x, z, (kills % 6 == 0) and "med" or "cell")
        end
    elseif id == hero_id then
        dead = true
        gbx.audio.play_sfx("gameover", 0.95)
        gbx.ui.toast("护盾击穿！最终得分 " .. tostring(score) .. "，按 [A] 再次突围", 5.0)
    end
end

function on_update(dt)
    local st = gbx.state()
    local p1 = gbx.input.player(1)

    if fire_cd > 0 then fire_cd = math.max(0, fire_cd - dt) end
    if dash_cd > 0 then dash_cd = math.max(0, dash_cd - dt) end
    if emp_cd > 0 then emp_cd = math.max(0, emp_cd - dt) end
    if invuln_t > 0 then invuln_t = math.max(0, invuln_t - dt) end
    if muzzle_t > 0 then
        muzzle_t = math.max(0, muzzle_t - dt)
        gbx.fx.light(1, muzzle_x, 1.35, muzzle_z, 10.5, muzzle_r, muzzle_g, muzzle_b, 3.6 * (muzzle_t / 0.12))
    end
    if laser_vis_t > 0 then
        laser_vis_t = math.max(0, laser_vis_t - dt)
        gbx.fx.beam(lx0, 1.05, lz0, lx1, 1.05, lz1, 1.0, 0.30, 0.92, 0.18 * (laser_vis_t / 0.14))
    end
    energy = math.min(100.0, energy + dt * 12.0)

    if victory or dead then
        if p1.a_pressed then reset_run() end
        return
    end

    local h = gbx.actor.get(hero_id)
    if not h then return end

    -- Switch Weapon [X] (updates 3D gun held in hand socket!)
    if p1.x_pressed then
        weapon_idx = (weapon_idx % #WEAPONS) + 1
        local w = WEAPONS[weapon_idx]
        gbx.actor.set_weapon(hero_id, w.id)
        gbx.audio.play_sfx("ui_ok", 0.75)
        gbx.ui.popup(h.x, 2.0, h.z, "切换: " .. w.name, w.color[1], w.color[2], w.color[3])
    end

    -- Tactical Dash [B] or [L1]
    if (p1.b_pressed or p1.l1_pressed) and dash_cd <= 0 then
        dash_cd = 0.95
        invuln_t = 0.28
        local dx, dz = p1.move_x, -p1.move_y
        local len = math.sqrt(dx * dx + dz * dz)
        if len > 0.15 then
            dash_vx, dash_vz = (dx / len) * 16.0, (dz / len) * 16.0
        else
            dash_vx, dash_vz = math.sin(h.yaw) * 16.0, math.cos(h.yaw) * 16.0
        end
        gbx.audio.play_sfx("dash", 0.85)
        gbx.world.spawn_particles("cyan", h.x, 0.6, h.z, 10)
    end

    -- Move (do NOT overwrite aim yaw when twin-stick aiming!)
    local has_aim = (math.abs(p1.aim_x) > 0.20 or math.abs(p1.aim_y) > 0.20)
    if invuln_t > 0.06 then
        gbx.actor.move(hero_id, dash_vx, dash_vz, dt, not has_aim)
    else
        gbx.actor.move(hero_id, p1.move_x * 6.0, -p1.move_y * 6.0, dt, not has_aim)
    end

    h = gbx.actor.get(hero_id)
    local aim_yaw = h.yaw
    local nearest = gbx.combat.find_nearest(h.x, h.z, "enemy", 19.0)
    if has_aim then
        aim_yaw = math.atan(p1.aim_x, -p1.aim_y)
        gbx.actor.set_pos(hero_id, h.x, h.z, aim_yaw)
    elseif nearest then
        -- Handheld soft auto-aim lock onto nearest enemy!
        aim_yaw = math.atan(nearest.x - h.x, nearest.z - h.z)
        gbx.actor.set_pos(hero_id, h.x, h.z, aim_yaw)
    end

    -- Tactical cyan laser sightline
    local w = WEAPONS[weapon_idx]
    local sight_len = nearest and math.min(nearest.dist, 11.5) or 7.5
    gbx.fx.beam(
        h.x + math.sin(aim_yaw) * 0.55, 1.02, h.z + math.cos(aim_yaw) * 0.55,
        h.x + math.sin(aim_yaw) * sight_len, 1.02, h.z + math.cos(aim_yaw) * sight_len,
        w.color[1] * 0.55, w.color[2] * 0.55, w.color[3] * 0.55, 0.035
    )

    -- Continuous Firing: [R1] / [R2] / [A] OR pushing right stick!
    local want_fire = p1.r1 or p1.r2 or p1.a or has_aim
    if want_fire and fire_cd <= 0 then
        fire_cd = w.cd
        gbx.actor.set_anim(hero_id, 0.4, 0.26, nil)
        gbx.audio.play_sfx(w.sfx, 0.78)
        local mx = h.x + math.sin(aim_yaw) * 0.75
        local mz = h.z + math.cos(aim_yaw) * 0.75
        muzzle_t = 0.12
        muzzle_x, muzzle_z = mx, mz
        muzzle_r, muzzle_g, muzzle_b = w.color[1], w.color[2], w.color[3]

        if w.id == "shotgun" then
            gbx.fx.shake(0.32, 0.12)
            for k = -2, 2 do
                local a = aim_yaw + k * 0.14
                gbx.combat.spawn_projectile({
                    owner = hero_id, team = "player", tag = "pellet",
                    x = mx, y = 1.02, z = mz,
                    vx = math.sin(a) * w.speed, vz = math.cos(a) * w.speed,
                    radius = 0.30, damage = w.dmg, life = 0.58,
                    color = w.color, scale = 0.17
                })
            end
        elseif w.id == "laser" then
            gbx.fx.shake(0.24, 0.12)
            laser_vis_t = 0.14
            lx0, lz0 = mx, mz
            lx1, lz1 = mx + math.sin(aim_yaw) * 16.0, mz + math.cos(aim_yaw) * 16.0
            gbx.combat.spawn_projectile({
                owner = hero_id, team = "player", tag = "rail",
                x = mx, y = 1.02, z = mz,
                vx = math.sin(aim_yaw) * w.speed, vz = math.cos(aim_yaw) * w.speed,
                radius = 0.42, damage = w.dmg, life = 0.65,
                color = w.color, scale = 0.22, pierce = true
            })
        else
            gbx.combat.spawn_projectile({
                owner = hero_id, team = "player", tag = "pulse",
                x = mx, y = 1.02, z = mz,
                vx = math.sin(aim_yaw) * w.speed, vz = math.cos(aim_yaw) * w.speed,
                radius = 0.32, damage = w.dmg, life = 1.0,
                color = w.color, scale = 0.18
            })
        end
    end

    -- Tactical EMP Pulse [Y]
    if p1.y_pressed and emp_cd <= 0 and energy >= 35 then
        emp_cd = 4.0
        energy = energy - 35
        gbx.audio.play_sfx("whirlwind", 0.95)
        gbx.fx.shake(0.42, 0.22)
        gbx.combat.melee_arc({
            attacker = hero_id, x = h.x, z = h.z, yaw = h.yaw,
            radius = 5.4, arc_deg = 360, damage = 44, knockback = 7.5,
            target_team = "enemy", crit_chance = 0.35, color = { 0.22, 0.94, 1.0 }
        })
        gbx.world.spawn_particles("cyan", h.x, 0.9, h.z, 22)
    end

    -- Pickups
    local kept = {}
    for _, pk in ipairs(pickups) do
        local pa = gbx.actor.get(pk.id)
        if pa and pa.alive then
            gbx.fx.ring(pk.x, pk.z, 0.72, pk.color[1], pk.color[2], pk.color[3])
            if dist2(h.x, h.z, pk.x, pk.z) < 1.35 then
                gbx.actor.despawn(pk.id)
                gbx.audio.play_sfx("loot", 0.9)
                if pk.kind == "med" then
                    gbx.actor.set_hp(hero_id, math.min(h.max_hp, h.hp + 35), h.max_hp)
                    gbx.ui.popup(h.x, 2.0, h.z, "+35 护盾", 0.28, 1.0, 0.56)
                else
                    energy = 100.0
                    gbx.ui.popup(h.x, 2.0, h.z, "EMP 满能！", 1.0, 0.88, 0.26)
                end
            else
                table.insert(kept, pk)
            end
        end
    end
    pickups = kept

    -- Enemy AI (Ranged Drones + Melee Cyborgs + Mech Boss!)
    local alive_enemies = 0
    for eid, ai in pairs(enemies) do
        local e = gbx.actor.get(eid)
        if e and e.alive then
            alive_enemies = alive_enemies + 1
            local d = dist2(e.x, e.z, h.x, h.z)
            local eyaw = math.atan(h.x - e.x, h.z - e.z)
            ai.fire_cd = ai.fire_cd - dt

            if ai.kind == "boss" then
                ai.burst_cd = ai.burst_cd - dt
                if d > 5.5 then gbx.actor.move_toward(eid, h.x, h.z, 2.3, dt)
                else gbx.actor.set_pos(eid, e.x, e.z, eyaw) end
                if ai.burst_cd <= 0 then
                    ai.burst_cd = 3.2
                    gbx.audio.play_sfx("shotgun", 0.85)
                    for k = -2, 2 do
                        local a = eyaw + k * 0.22
                        gbx.combat.spawn_projectile({
                            owner = eid, team = "enemy", tag = "boss_shot",
                            x = e.x, y = 1.05, z = e.z,
                            vx = math.sin(a) * 10.5, vz = math.cos(a) * 10.5,
                            radius = 0.36, damage = 14, life = 1.8,
                            color = { 1.0, 0.26, 0.22 }, scale = 0.25
                        })
                    end
                elseif ai.fire_cd <= 0 then
                    ai.fire_cd = 0.95
                    gbx.combat.spawn_projectile({
                        owner = eid, team = "enemy", tag = "boss_bolt",
                        x = e.x, y = 1.05, z = e.z,
                        vx = math.sin(eyaw) * 13.0, vz = math.cos(eyaw) * 13.0,
                        radius = 0.34, damage = 12, life = 1.6,
                        color = { 1.0, 0.56, 0.16 }, scale = 0.22
                    })
                end
            elseif ai.kind == "drone" then
                if d > 6.5 then
                    gbx.actor.move_toward(eid, h.x, h.z, 2.8, dt)
                else
                    gbx.actor.set_pos(eid, e.x, e.z, eyaw)
                end
                if ai.fire_cd <= 0 and d < 16.0 then
                    ai.fire_cd = 1.55
                    gbx.combat.spawn_projectile({
                        owner = eid, team = "enemy", tag = "drone_bolt",
                        x = e.x, y = 1.0, z = e.z,
                        vx = math.sin(eyaw) * 10.5, vz = math.cos(eyaw) * 10.5,
                        radius = 0.28, damage = 9, life = 1.6,
                        color = { 1.0, 0.28, 0.22 }, scale = 0.19
                    })
                end
            else
                if d > 1.35 then
                    gbx.actor.move_toward(eid, h.x, h.z, 3.6, dt)
                elseif ai.fire_cd <= 0 then
                    ai.fire_cd = 1.05
                    if invuln_t <= 0 then
                        gbx.actor.damage(hero_id, 11, (h.x - e.x) * 2.0, (h.z - e.z) * 2.0, false)
                        gbx.audio.play_sfx("hurt", 0.80)
                    end
                end
            end
        else
            enemies[eid] = nil
        end
    end

    if alive_enemies == 0 and wave < 3 then
        spawn_wave(wave + 1)
    end

    -- Slight look-ahead camera toward aim direction!
    gbx.camera.set(h.x + math.sin(aim_yaw) * 1.4, 0.7, h.z + math.cos(aim_yaw) * 1.4, 25.5, 58.0, 0.0)
    gbx.fx.light(0, h.x, 2.2, h.z, 13.0, 0.24, 0.88, 1.0, 2.2)

    local boss_a = boss_id and gbx.actor.get(boss_id) or nil
    gbx.ui.set_hud({
        custom_left = string.format("霓虹突围 %d/3 · %s · 得分 %d", wave, w.name, score),
        hp = h.hp, max_hp = h.max_hp,
        mp = energy, max_mp = 100,
        time_label = string.format("击毁 %d", kills),
        boss_name = boss_a and "重装机甲 · 零号守卫" or nil,
        boss_hp = boss_a and boss_a.hp or nil,
        boss_max_hp = boss_a and boss_a.max_hp or nil,
        banner = victory and "甲板肃清 · 突围成功！" or (dead and "护盾击穿 · 按 [A] 重新突围" or nil),
        skills = {
            { key = "A/R1", label = w.name, cd_ratio = fire_cd / w.cd, active = true, color = w.color },
            { key = "X", label = "切枪", active = false, color = { 0.96, 0.84, 0.34 } },
            { key = "Y", label = "EMP", cd_ratio = emp_cd / 4.0, active = false, color = { 0.22, 0.94, 1.0 } },
            { key = "B", label = "滑步", cd_ratio = dash_cd / 0.95, active = false, color = { 0.36, 0.96, 0.62 } },
        },
        prompt_hint = "[左摇杆] 走位  [右摇杆] 瞄准  [R1/A] 射击  [X] 切枪  [Y] EMP  [L1/B] 滑步",
    })
end
