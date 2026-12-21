-- 《余烬地牢 · Ember Dungeon》
-- Torchlight / Diablo-style 3D Action RPG running on runtime-gizbox v0.3!
-- Features:
--   - Built-in Cast: 余烬骑士 (knight) & 星辉法师 (mage) — press [R1] to hot-swap class!
--   - Melee 3-hit cleave [A], Whirlwind / Frost Nova [X], Explosive Fireball [Y], Dodge Roll [B]/[L1]
--   - Iconic Diablo/Torchlight Glowing Rarity Loot Pillars (Green potion / Blue blade / Gold Legendary Greatsword!)
--   - 3 Escalating Waves culminating in Obsidian Golem Boss with telegraphed AoE slam & Boss HP bar!

local hero_id = nil
local class_mode = "knight" -- "knight" | "mage"
local wave = 1
local kills = 0
local gold = 0
local atk_bonus = 0
local crit_chance = 0.22
local weapon_title = "精钢长剑"
local mp = 100.0
local max_mp = 100.0
local atk_cd, spin_cd, fire_cd, roll_cd, invuln_t = 0, 0, 0, 0, 0
local roll_vx, roll_vz = 0, 0
local enemies = {}  -- map id -> { kind, atk_cd, slam_cd, tele_t, tele_x, tele_z }
local loots = {}    -- list of { id, kind, x, z, color, label }
local boss_id = nil
local boss_name = "黑曜石巨像 · 熔核领主"
local victory = false
local dead = false
local fire_light_t, fire_lx, fire_lz = 0, 0, 0

local function dist2(ax, az, bx, bz)
    local dx, dz = ax - bx, az - bz
    return math.sqrt(dx * dx + dz * dz)
end

local function spawn_loot(x, z, kind)
    local col, lbl
    if kind == "legendary" then
        col = { 1.0, 0.78, 0.16 }
        lbl = "传说·炽焰巨剑"
    elseif kind == "rare" then
        col = { 0.30, 0.78, 1.0 }
        lbl = "精良·星辉刃 +8攻"
    else
        col = { 0.32, 0.96, 0.48 }
        lbl = "生命药水 +38HP"
    end
    local lid = gbx.actor.spawn({
        model = "loot", team = "loot", tag = kind,
        x = x, z = z, scale = 0.85, hp = 1, max_hp = 1,
        color = col, label = lbl, show_hp = false
    })
    table.insert(loots, { id = lid, kind = kind, x = x, z = z, color = col, label = lbl })
    gbx.audio.play_sfx("loot", 0.85)
end

local function spawn_wave(w)
    wave = w
    enemies = {}
    boss_id = nil
    if w == 1 then
        local spots = {
            { "skeleton", -5.0,  1.2, 55, { 1, 1, 1 }, "骸骨战士" },
            { "skeleton",  5.0,  1.2, 55, { 1, 1, 1 }, "骸骨战士" },
            { "slime",    -2.6, -2.5, 42, { 0.30, 0.92, 0.45 }, "毒液史莱姆" },
            { "slime",     2.6, -2.5, 42, { 1.0, 0.45, 0.18 }, "熔岩史莱姆" },
        }
        for _, sp in ipairs(spots) do
            local eid = gbx.actor.spawn({
                model = sp[1], team = "enemy", tag = sp[1],
                x = sp[2], z = sp[3], hp = sp[4], max_hp = sp[4],
                color = sp[5], label = sp[6], show_hp = true
            })
            enemies[eid] = { kind = sp[1], atk_cd = 0.8, slam_cd = 0, tele_t = 0, tele_x = 0, tele_z = 0 }
        end
        gbx.ui.toast("第 1 波：地牢先锋来袭！[A]挥砍  [X]旋风斩  [Y]火球术  [R1]切骑士/法师", 3.6)
    elseif w == 2 then
        local spots = {
            { "skeleton", -8.0, -1.0, 72, { 1, 0.92, 0.85 }, "精英骸骨" },
            { "skeleton",  8.0, -1.0, 72, { 1, 0.92, 0.85 }, "精英骸骨" },
            { "skeleton",  0.0, -6.0, 82, { 1, 0.84, 0.72 }, "骸骨队长" },
            { "slime",    -5.0, -6.5, 56, { 1.0, 0.42, 0.16 }, "烈焰史莱姆" },
            { "slime",     5.0, -6.5, 56, { 0.65, 0.38, 1.0 }, "奥术史莱姆" },
        }
        for _, sp in ipairs(spots) do
            local eid = gbx.actor.spawn({
                model = sp[1], team = "enemy", tag = sp[1],
                x = sp[2], z = sp[3], hp = sp[4], max_hp = sp[4],
                color = sp[5], label = sp[6], show_hp = true
            })
            enemies[eid] = { kind = sp[1], atk_cd = 0.7, slam_cd = 0, tele_t = 0, tele_x = 0, tele_z = 0 }
        end
        -- Drop a guaranteed Blue Rare upgrade right after Wave 1!
        spawn_loot(0.0, 1.8, "rare")
        gbx.ui.toast("第 2 波：精英骸骨小队登场！捡起蓝色光柱升级武器！", 3.4)
    else
        -- Wave 3: BOSS FIGHT!
        boss_id = gbx.actor.spawn({
            model = "boss_golem", team = "enemy", tag = "boss",
            x = 0.0, z = -8.5, scale = 1.48, hp = 360, max_hp = 360,
            radius = 0.82, weapon = "greatsword", label = "熔核领主", show_hp = true, fast_lod = false
        })
        enemies[boss_id] = { kind = "boss", atk_cd = 1.0, slam_cd = 2.8, tele_t = 0, tele_x = 0, tele_z = 0 }
        for _, ox in ipairs({ -4.5, 4.5 }) do
            local eid = gbx.actor.spawn({
                model = "slime", team = "enemy", tag = "slime",
                x = ox, z = -6.8, hp = 55, max_hp = 55,
                color = { 1.0, 0.44, 0.14 }, label = "余烬史莱姆", show_hp = true
            })
            enemies[eid] = { kind = "slime", atk_cd = 0.9, slam_cd = 0, tele_t = 0, tele_x = 0, tele_z = 0 }
        end
        -- Drop a Legendary Golden Greatsword right before the Boss!
        spawn_loot(0.0, 0.0, "legendary")
        gbx.fx.shake(0.55, 0.40)
        gbx.audio.play_sfx("fireball", 0.95)
        gbx.ui.toast("最终 Boss：黑曜石巨像苏醒！快捡起金色传说「炽焰巨剑」！", 4.0)
    end
end

local function reset_run()
    gbx.actor.clear()
    loots = {}
    enemies = {}
    boss_id = nil
    class_mode = "knight"
    kills = 0
    gold = 0
    atk_bonus = 0
    crit_chance = 0.22
    weapon_title = "精钢长剑"
    mp = 100.0
    victory = false
    dead = false
    atk_cd, spin_cd, fire_cd, roll_cd, invuln_t = 0, 0, 0, 0, 0

    hero_id = gbx.actor.spawn({
        model = "knight", team = "player", tag = "hero",
        x = 0.0, z = 8.6, yaw = 3.14, hp = 140, max_hp = 140,
        weapon = "sword", show_hp = false
    })
    spawn_wave(1)
end

function on_init()
    gbx.audio.start_bgm(0.52, "dungeon")
    reset_run()
end

function on_actor_died(id, team, tag, x, z)
    if team == "enemy" then
        enemies[id] = nil
        kills = kills + 1
        gold = gold + (tag == "boss" and 120 or 18)
        gbx.world.spawn_particles("fire", x, 0.8, z, 14)
        if tag == "boss" then
            boss_id = nil
            victory = true
            spawn_loot(x, z, "legendary")
            gbx.audio.play_sfx("victory", 1.0)
            gbx.fx.shake(0.65, 0.45)
            gbx.ui.toast("地牢征服！熔核领主已倒下！按 [A] 重新开局刷宝", 5.0)
        elseif kills % 3 == 0 then
            spawn_loot(x, z, "potion")
        end
    elseif id == hero_id then
        dead = true
        gbx.audio.play_sfx("gameover", 0.95)
        gbx.ui.toast("你倒在了余烬地牢中！按 [A] 原地复活重来", 5.0)
    end
end

function on_update(dt)
    local st = gbx.state()
    local p1 = gbx.input.player(1)

    if atk_cd > 0 then atk_cd = math.max(0, atk_cd - dt) end
    if spin_cd > 0 then spin_cd = math.max(0, spin_cd - dt) end
    if fire_cd > 0 then fire_cd = math.max(0, fire_cd - dt) end
    if roll_cd > 0 then roll_cd = math.max(0, roll_cd - dt) end
    if invuln_t > 0 then invuln_t = math.max(0, invuln_t - dt) end
    if fire_light_t > 0 then
        fire_light_t = math.max(0, fire_light_t - dt)
        gbx.fx.light(1, fire_lx, 1.5, fire_lz, 13.0, 1.0, 0.56, 0.16, 3.8 * (fire_light_t / 0.55))
    end
    mp = math.min(max_mp, mp + dt * 11.0)

    if victory or dead then
        if p1.a_pressed then reset_run() end
        return
    end

    local h = gbx.actor.get(hero_id)
    if not h then return end

    -- Hot-swap Knight / Mage with [R1]!
    if p1.r1_pressed then
        if class_mode == "knight" then
            class_mode = "mage"
            gbx.actor.set_model(hero_id, "mage")
            gbx.actor.set_weapon(hero_id, "staff")
            weapon_title = "星辉法杖"
            gbx.ui.toast("切换职业：星辉法师 · 莉娜（远程奥术弹 + 爆裂火球）", 2.2)
        else
            class_mode = "knight"
            gbx.actor.set_model(hero_id, "knight")
            gbx.actor.set_weapon(hero_id, atk_bonus >= 15 and "greatsword" or "sword")
            weapon_title = (atk_bonus >= 15) and "炽焰巨剑" or "精钢长剑"
            gbx.ui.toast("切换职业：余烬骑士 · 艾伦（近战顺劈 + 旋风斩）", 2.2)
        end
        gbx.audio.play_sfx("portal", 0.75)
        gbx.world.spawn_particles("purple", h.x, 1.0, h.z, 12)
    end

    -- Dodge Roll ([B] or [L1]) with i-frames
    if (p1.b_pressed or p1.l1_pressed) and roll_cd <= 0 then
        roll_cd = 1.05
        invuln_t = 0.34
        local rx, rz = p1.move_x, -p1.move_y
        local rlen = math.sqrt(rx * rx + rz * rz)
        if rlen > 0.15 then
            roll_vx, roll_vz = (rx / rlen) * 14.5, (rz / rlen) * 14.5
        else
            roll_vx, roll_vz = math.sin(h.yaw) * 14.5, math.cos(h.yaw) * 14.5
        end
        gbx.audio.play_sfx("dash", 0.85)
        gbx.world.spawn_particles("cyan", h.x, 0.5, h.z, 8)
    end

    -- Movement
    if invuln_t > 0.08 then
        gbx.actor.move(hero_id, roll_vx, roll_vz, dt, true)
    else
        local spd = (class_mode == "mage") and 5.6 or 5.3
        gbx.actor.move(hero_id, p1.move_x * spd, -p1.move_y * spd, dt, true)
    end

    h = gbx.actor.get(hero_id)
    local nearest = gbx.combat.find_nearest(h.x, h.z, "enemy", 14.0)
    local aim_yaw = h.yaw
    if nearest then
        aim_yaw = math.atan(nearest.x - h.x, nearest.z - h.z)
    end

    -- Primary Attack [A]
    if p1.a and atk_cd <= 0 then
        if class_mode == "knight" then
            atk_cd = 0.34
            gbx.actor.set_pos(hero_id, h.x, h.z, aim_yaw)
            gbx.audio.play_sfx("slash", 0.85)
            gbx.combat.melee_arc({
                attacker = hero_id, x = h.x, z = h.z, yaw = aim_yaw,
                radius = 2.85, arc_deg = 155, damage = 24 + atk_bonus,
                knockback = 4.2, target_team = "enemy", crit_chance = crit_chance,
                color = (atk_bonus >= 15) and { 1.0, 0.58, 0.16 } or { 0.85, 0.92, 1.0 }
            })
        else
            atk_cd = 0.30
            gbx.actor.set_pos(hero_id, h.x, h.z, aim_yaw)
            gbx.audio.play_sfx("laser", 0.62)
            gbx.combat.spawn_projectile({
                owner = hero_id, team = "player", tag = "arcane",
                x = h.x + math.sin(aim_yaw) * 0.7, y = 1.0, z = h.z + math.cos(aim_yaw) * 0.7,
                vx = math.sin(aim_yaw) * 16.5, vz = math.cos(aim_yaw) * 16.5,
                radius = 0.42, damage = 22 + atk_bonus, life = 1.3,
                color = { 0.40, 0.86, 1.0 }, scale = 0.24
            })
        end
    end

    -- Skill 1 [X]: 360° Whirlwind / Frost Nova
    if p1.x_pressed and spin_cd <= 0 and mp >= 22 then
        spin_cd = 2.6
        mp = mp - 22
        gbx.audio.play_sfx("whirlwind", 0.92)
        gbx.combat.melee_arc({
            attacker = hero_id, x = h.x, z = h.z, yaw = h.yaw,
            radius = 3.9, arc_deg = 360, damage = 38 + atk_bonus * 1.2,
            knockback = 6.2, target_team = "enemy", crit_chance = crit_chance + 0.12,
            color = (class_mode == "mage") and { 0.35, 0.88, 1.0 } or { 1.0, 0.76, 0.24 }
        })
        gbx.world.spawn_particles(class_mode == "mage" and "cyan" or "gold", h.x, 0.8, h.z, 18)
        gbx.fx.shake(0.38, 0.20)
    end

    -- Skill 2 [Y]: Explosive Fireball with live dynamic firelight!
    if p1.y_pressed and fire_cd <= 0 and mp >= 28 then
        fire_cd = 3.2
        mp = mp - 28
        gbx.audio.play_sfx("fireball", 0.95)
        gbx.combat.spawn_projectile({
            owner = hero_id, team = "player", tag = "fireball",
            x = h.x + math.sin(aim_yaw) * 0.8, y = 1.05, z = h.z + math.cos(aim_yaw) * 0.8,
            vx = math.sin(aim_yaw) * 13.5, vz = math.cos(aim_yaw) * 13.5,
            radius = 0.55, damage = 48 + atk_bonus * 1.4, life = 1.6,
            color = { 1.0, 0.52, 0.12 }, scale = 0.38, explosive_radius = 3.4
        })
        fire_light_t = 0.55
        fire_lx, fire_lz = h.x + math.sin(aim_yaw) * 2.4, h.z + math.cos(aim_yaw) * 2.4
    end

    -- Render Glowing Loot Pillars & Auto-Pickup on walk-over
    local remaining_loots = {}
    for _, lt in ipairs(loots) do
        local la = gbx.actor.get(lt.id)
        if la and la.alive then
            gbx.fx.loot_beam(lt.x, lt.z, lt.color[1], lt.color[2], lt.color[3], lt.kind == "legendary" and 4.6 or 3.1)
            gbx.fx.ring(lt.x, lt.z, 0.85, lt.color[1], lt.color[2], lt.color[3])
            if dist2(h.x, h.z, lt.x, lt.z) < 1.35 then
                gbx.actor.despawn(lt.id)
                gbx.audio.play_sfx("rep_up", 0.95)
                gbx.world.spawn_particles("gold", lt.x, 1.0, lt.z, 16)
                if lt.kind == "legendary" then
                    atk_bonus = atk_bonus + 18
                    crit_chance = 0.38
                    if class_mode == "knight" then
                        gbx.actor.set_weapon(hero_id, "greatsword")
                        weapon_title = "传说·炽焰巨剑"
                    else
                        weapon_title = "传说·炽焰法杖"
                    end
                    gbx.ui.popup(h.x, 2.0, h.z, "装备 炽焰巨剑！ATK+18", 1.0, 0.84, 0.22)
                    gbx.ui.toast("获得金色传说神装【炽焰巨剑】！攻击力与暴击率暴涨！", 3.2)
                elseif lt.kind == "rare" then
                    atk_bonus = atk_bonus + 8
                    gbx.ui.popup(h.x, 2.0, h.z, "武器强化 ATK+8", 0.35, 0.86, 1.0)
                else
                    local nhp = math.min(h.max_hp, h.hp + 38)
                    gbx.actor.set_hp(hero_id, nhp, h.max_hp)
                    gbx.ui.popup(h.x, 2.0, h.z, "+38 HP", 0.36, 1.0, 0.52)
                end
            else
                table.insert(remaining_loots, lt)
            end
        end
    end
    loots = remaining_loots

    -- Enemy & Boss AI
    local alive_enemies = 0
    for eid, ai in pairs(enemies) do
        local e = gbx.actor.get(eid)
        if e and e.alive then
            alive_enemies = alive_enemies + 1
            local d = dist2(e.x, e.z, h.x, h.z)
            if ai.atk_cd > 0 then ai.atk_cd = ai.atk_cd - dt end
            if ai.kind == "boss" then
                ai.slam_cd = ai.slam_cd - dt
                if ai.tele_t > 0 then
                    ai.tele_t = ai.tele_t - dt
                    gbx.fx.ring(ai.tele_x, ai.tele_z, 3.8, 1.0, 0.28, 0.14)
                    if ai.tele_t <= 0 then
                        gbx.audio.play_sfx("fireball", 1.0)
                        gbx.fx.shake(0.55, 0.32)
                        gbx.world.spawn_particles("explosion", ai.tele_x, 0.8, ai.tele_z, 22)
                        if invuln_t <= 0 and dist2(h.x, h.z, ai.tele_x, ai.tele_z) <= 3.8 then
                            gbx.actor.damage(hero_id, 24, 0, 0, false)
                            gbx.audio.play_sfx("hurt", 0.9)
                        end
                        -- Radial ember orbs!
                        for k = 0, 5 do
                            local a = (k / 6.0) * math.pi * 2.0
                            gbx.combat.spawn_projectile({
                                owner = eid, team = "enemy", tag = "boss_orb",
                                x = e.x, y = 1.0, z = e.z,
                                vx = math.sin(a) * 8.2, vz = math.cos(a) * 8.2,
                                radius = 0.42, damage = 14, life = 1.8,
                                color = { 1.0, 0.36, 0.14 }, scale = 0.30
                            })
                        end
                    end
                elseif ai.slam_cd <= 0 then
                    ai.slam_cd = 4.4
                    ai.tele_t = 0.95
                    ai.tele_x, ai.tele_z = h.x, h.z
                    gbx.ui.popup(e.x, 2.6, e.z, "熔核重击！快翻滚！", 1.0, 0.48, 0.18)
                else
                    if d > 2.2 then gbx.actor.move_toward(eid, h.x, h.z, 2.35, dt) end
                    if d < 2.5 and ai.atk_cd <= 0 then
                        ai.atk_cd = 1.35
                        if invuln_t <= 0 then
                            gbx.actor.damage(hero_id, 16, (h.x - e.x) * 2.0, (h.z - e.z) * 2.0, false)
                            gbx.audio.play_sfx("hurt", 0.85)
                        end
                    end
                end
            else
                local mspd = (ai.kind == "slime") and 2.55 or 3.10
                if d > 1.35 then
                    gbx.actor.move_toward(eid, h.x, h.z, mspd, dt)
                elseif ai.atk_cd <= 0 then
                    ai.atk_cd = 1.15
                    if invuln_t <= 0 then
                        gbx.actor.damage(hero_id, 10, (h.x - e.x) * 2.2, (h.z - e.z) * 2.2, false)
                        gbx.audio.play_sfx("hurt", 0.80)
                    end
                end
            end
        else
            enemies[eid] = nil
        end
    end

    -- Wave progression!
    if alive_enemies == 0 and wave < 3 then
        spawn_wave(wave + 1)
    end

    -- Camera smoothly follows hero with warm hero torch glow
    gbx.camera.set(h.x, 0.7, h.z - 0.6, 23.5, 56.0, 0.0)
    gbx.fx.light(0, h.x, 2.2, h.z, 13.5, 1.0, 0.62, 0.24, 2.6)

    local boss_a = boss_id and gbx.actor.get(boss_id) or nil
    local cls_zh = (class_mode == "knight") and "骑士" or "法师"
    gbx.ui.set_hud({
        custom_left = string.format("余烬地牢 %d/3 · %s · %s · ¥%d", wave, cls_zh, weapon_title, gold),
        hp = h.hp, max_hp = h.max_hp,
        mp = mp, max_mp = max_mp,
        time_label = string.format("击杀 %d", kills),
        boss_name = boss_a and boss_name or nil,
        boss_hp = boss_a and boss_a.hp or nil,
        boss_max_hp = boss_a and boss_a.max_hp or nil,
        banner = victory and "地牢征服 · 熔核领主已陨落！" or (dead and "英雄阵亡 · 按 [A] 重新挑战" or nil),
        skills = {
            { key = "A", label = (class_mode == "knight") and "挥砍" or "奥术", cd_ratio = atk_cd / 0.34, active = true, color = { 1.0, 0.84, 0.34 } },
            { key = "X", label = (class_mode == "knight") and "旋风斩" or "冰霜", cd_ratio = spin_cd / 2.6, active = false, color = { 0.34, 0.88, 1.0 } },
            { key = "Y", label = "火球术", cd_ratio = fire_cd / 3.2, active = false, color = { 1.0, 0.48, 0.16 } },
            { key = "B", label = "翻滚", cd_ratio = roll_cd / 1.05, active = false, color = { 0.72, 0.94, 0.56 } },
        },
        prompt_hint = "[左摇杆] 移动  [A] 攻击  [X] 旋风  [Y] 火球  [B] 翻滚  [R1] 切骑士/法师",
    })
end
