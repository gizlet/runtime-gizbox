//! Gamepad-first + mouse declarative UI system for `runtime-gizbox`:
//! - Portrait + typewriter RPG Dialog Box with branching choices
//! - Focus-navigable Inventory / Crafting / Build Grid
//! - Manual Arithmetic Coin-Counting Merchant Counter (signature 《小猎人》 trading widget)
//! - Pause & Multi-Slot Save Menu
//! - World-to-screen floating interaction badges, NPC HP bars, and rising loot/damage popups
//! - Coastal-glass HUD bar, corner radar minimap, and toast banner

use gizbox_core::{project_world_to_screen, Mat4, Vec3};
use gizbox_render::HudCanvas;
use serde::{Deserialize, Serialize};

/// Discrete UI navigation input abstracted from gamepad D-pad/stick, keyboard, or mouse.
#[derive(Clone, Copy, Debug, Default)]
pub struct UiInput {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub confirm: bool,
    pub cancel: bool,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub mouse_clicked: bool,
}

/// Events emitted back to the game / Lua script when the player confirms a UI action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiEvent {
    DialogChoice { dialog_id: String, choice_index: usize, choice_id: String },
    DialogClosed { dialog_id: String },
    MenuAction { panel_id: String, item_id: String },
    TradeSubmit { trade_id: String, paid: i32, expected: i32 },
    TradeCancelled { trade_id: String },
    PauseAction { action_id: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DialogChoice {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DialogSpec {
    pub id: String,
    pub speaker: String,
    #[serde(default)]
    pub portrait_color: [f32; 3],
    #[serde(default)]
    pub portrait_badge: String,
    pub text: String,
    #[serde(default)]
    pub choices: Vec<DialogChoice>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MenuItemSpec {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub count: Option<i32>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MenuPanelSpec {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    pub items: Vec<MenuItemSpec>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TradeLineItem {
    pub name: String,
    pub qty: i32,
    pub unit_price: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TradeSpec {
    pub id: String,
    pub merchant: String,
    pub items: Vec<TradeLineItem>,
    pub player_coins: i32,
    pub reputation: i32,
    #[serde(default)]
    pub hint: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SkillSlotHud {
    pub key: String,
    pub label: String,
    /// `0.0` = ready, `1.0` = just triggered / cooling down.
    #[serde(default)]
    pub cd_ratio: f32,
    #[serde(default)]
    pub active: bool,
    #[serde(default = "default_skill_color")]
    pub color: [f32; 3],
}

fn default_skill_color() -> [f32; 3] {
    [0.95, 0.78, 0.34]
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HudStats {
    pub title: String,
    pub scene_label: String,
    pub coins: i32,
    pub wood: i32,
    pub berries: i32,
    pub reputation: i32,
    pub max_reputation: i32,
    pub time_label: String,
    pub quest_line: String,
    pub prompt_hint: String,
    /// Optional custom top-left status text (replaces default `¥ 木 果 ★` for ARPG / Shooter / Co-op games).
    #[serde(default)]
    pub custom_left: Option<String>,
    /// Optional primary hero HP bar.
    #[serde(default)]
    pub hp: Option<f32>,
    #[serde(default)]
    pub max_hp: Option<f32>,
    /// Optional secondary bar (MP / Shield / Ammo).
    #[serde(default)]
    pub mp: Option<f32>,
    #[serde(default)]
    pub max_mp: Option<f32>,
    /// Optional Player 1 / Player 2 labels & P2 HP bar for Co-op games.
    #[serde(default)]
    pub p1_label: Option<String>,
    #[serde(default)]
    pub p2_label: Option<String>,
    #[serde(default)]
    pub hp2: Option<f32>,
    #[serde(default)]
    pub max_hp2: Option<f32>,
    /// Optional centered Boss HP bar.
    #[serde(default)]
    pub boss_name: Option<String>,
    #[serde(default)]
    pub boss_hp: Option<f32>,
    #[serde(default)]
    pub boss_max_hp: Option<f32>,
    /// Optional gamepad skill/weapon slots rendered above the bottom prompt bar.
    #[serde(default)]
    pub skills: Vec<SkillSlotHud>,
    /// Optional dramatic centered stage/wave/victory banner.
    #[serde(default)]
    pub banner: Option<String>,
}

#[derive(Clone, Debug)]
pub struct MinimapDot {
    pub x: f32,
    pub z: f32,
    pub color: [f32; 4],
    pub radius: f32,
}

#[derive(Clone, Debug)]
pub struct WorldBadge {
    pub world_pos: Vec3,
    pub text: String,
    pub color: [f32; 4],
    pub hp_ratio: Option<f32>,
    pub highlighted: bool,
}

#[derive(Clone, Debug)]
pub struct FloatingPopup {
    pub world_pos: Vec3,
    pub text: String,
    pub color: [f32; 4],
    pub age: f32,
    pub lifetime: f32,
}

#[derive(Clone, Debug)]
enum ActiveOverlay {
    None,
    Dialog {
        spec: DialogSpec,
        revealed_chars: f32,
        focus: usize,
    },
    Menu {
        spec: MenuPanelSpec,
        focus: usize,
    },
    Trade {
        spec: TradeSpec,
        /// Coin counts currently placed on the tray: `[1-yuan, 5-yuan, 10-yuan]`
        tray_1: i32,
        tray_5: i32,
        tray_10: i32,
        /// Focus index `0..6`: 0=+1, 1=+5, 2=+10, 3=-1, 4=Clear, 5=Submit
        focus: usize,
    },
    Pause {
        items: Vec<(String, String)>,
        focus: usize,
    },
}

/// Complete declarative UI controller owned by `runtime-gizbox`.
pub struct UiSystem {
    overlay: ActiveOverlay,
    pub hud: HudStats,
    pub minimap_dots: Vec<MinimapDot>,
    pub world_badges: Vec<WorldBadge>,
    popups: Vec<FloatingPopup>,
    toast: Option<(String, f32)>,
    pub show_minimap: bool,
    pub show_fps_badge: bool,
    pub last_fps: f32,
    pub last_draws: u32,
    pub last_tris: u32,
}

impl Default for UiSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl UiSystem {
    pub fn new() -> Self {
        Self {
            overlay: ActiveOverlay::None,
            hud: HudStats {
                title: "小猎人 · 避风湾".into(),
                scene_label: "避风湾".into(),
                coins: 36,
                wood: 4,
                berries: 2,
                reputation: 3,
                max_reputation: 5,
                time_label: "晴午".into(),
                quest_line: "探索海湾 · 与商人交易".into(),
                prompt_hint: "[A] 交互  [X] 建造/背包  [Y] 切时辰  [Start] 菜单".into(),
                ..Default::default()
            },
            minimap_dots: Vec::new(),
            world_badges: Vec::new(),
            popups: Vec::new(),
            toast: None,
            show_minimap: true,
            show_fps_badge: true,
            last_fps: 0.0,
            last_draws: 0,
            last_tris: 0,
        }
    }

    pub fn is_modal_open(&self) -> bool {
        !matches!(self.overlay, ActiveOverlay::None)
    }

    pub fn open_dialog(&mut self, spec: DialogSpec) {
        self.overlay = ActiveOverlay::Dialog {
            spec,
            revealed_chars: 0.0,
            focus: 0,
        };
    }

    pub fn open_menu(&mut self, spec: MenuPanelSpec) {
        self.overlay = ActiveOverlay::Menu { spec, focus: 0 };
    }

    pub fn open_trade(&mut self, spec: TradeSpec) {
        self.overlay = ActiveOverlay::Trade {
            spec,
            tray_1: 0,
            tray_5: 0,
            tray_10: 0,
            focus: 1, // Start cursor on +5 coin button
        };
    }

    pub fn open_pause(&mut self, has_save: bool) {
        let mut items = vec![
            ("resume".into(), "继续冒险".into()),
            ("save_1".into(), "保存到 存档位 1".into()),
        ];
        if has_save {
            items.push(("load_1".into(), "读取 存档位 1".into()));
        }
        items.push(("toggle_time".into(), "切换 昼 / 暮 / 夜".into()));
        items.push(("toggle_mute".into(), "静音 / 恢复声音".into()));
        items.push(("quit".into(), "退出游戏".into()));
        self.overlay = ActiveOverlay::Pause { items, focus: 0 };
    }

    pub fn close_overlay(&mut self) {
        self.overlay = ActiveOverlay::None;
    }

    pub fn toast(&mut self, msg: impl Into<String>, secs: f32) {
        self.toast = Some((msg.into(), secs.max(0.5)));
    }

    pub fn push_popup(&mut self, world_pos: Vec3, text: impl Into<String>, color: [f32; 4]) {
        self.popups.push(FloatingPopup {
            world_pos,
            text: text.into(),
            color,
            age: 0.0,
            lifetime: 1.5,
        });
    }

    /// Advances typewriter animation, floating popups, toast timers, and handles modal input.
    pub fn update(&mut self, dt: f32, input: UiInput) -> Vec<UiEvent> {
        let mut events = Vec::new();
        if let Some((_, rem)) = &mut self.toast {
            *rem -= dt;
            if *rem <= 0.0 {
                self.toast = None;
            }
        }
        for p in &mut self.popups {
            p.age += dt;
            p.world_pos.y += dt * 0.85;
        }
        self.popups.retain(|p| p.age < p.lifetime);

        let mut close_now = false;
        match &mut self.overlay {
            ActiveOverlay::None => {}
            ActiveOverlay::Dialog {
                spec,
                revealed_chars,
                focus,
            } => {
                let total_chars = spec.text.chars().count() as f32;
                *revealed_chars = (*revealed_chars + dt * 42.0).min(total_chars);
                let finished = *revealed_chars + 0.5 >= total_chars;
                if !spec.choices.is_empty() {
                    if input.up {
                        *focus = (*focus + spec.choices.len() - 1) % spec.choices.len();
                    }
                    if input.down {
                        *focus = (*focus + 1) % spec.choices.len();
                    }
                }
                if input.confirm {
                    if !finished {
                        *revealed_chars = total_chars;
                    } else if let Some(ch) = spec.choices.get(*focus) {
                        events.push(UiEvent::DialogChoice {
                            dialog_id: spec.id.clone(),
                            choice_index: *focus,
                            choice_id: ch.id.clone(),
                        });
                        close_now = true;
                    } else {
                        events.push(UiEvent::DialogClosed {
                            dialog_id: spec.id.clone(),
                        });
                        close_now = true;
                    }
                } else if input.cancel {
                    events.push(UiEvent::DialogClosed {
                        dialog_id: spec.id.clone(),
                    });
                    close_now = true;
                }
            }
            ActiveOverlay::Menu { spec, focus } => {
                let n = spec.items.len();
                if n > 0 {
                    if input.up {
                        *focus = (*focus + n - 1) % n;
                    }
                    if input.down {
                        *focus = (*focus + 1) % n;
                    }
                    if input.confirm {
                        if let Some(item) = spec.items.get(*focus) {
                            if item.enabled {
                                events.push(UiEvent::MenuAction {
                                    panel_id: spec.id.clone(),
                                    item_id: item.id.clone(),
                                });
                            }
                        }
                    }
                }
                if input.cancel {
                    close_now = true;
                }
            }
            ActiveOverlay::Trade {
                spec,
                tray_1,
                tray_5,
                tray_10,
                focus,
            } => {
                // 6 interactive controls arranged in 2 rows × 3 cols:
                // Row 0: [0: +¥1] [1: +¥5] [2: +¥10]
                // Row 1: [3: -¥1] [4: 清零] [5: 确认付款]
                if input.left {
                    *focus = if *focus % 3 == 0 { *focus + 2 } else { *focus - 1 };
                }
                if input.right {
                    *focus = if *focus % 3 == 2 { *focus - 2 } else { *focus + 1 };
                }
                if input.up || input.down {
                    *focus = (*focus + 3) % 6;
                }
                let paid = *tray_1 + *tray_5 * 5 + *tray_10 * 10;
                if input.confirm {
                    match *focus {
                        0 => {
                            if paid + 1 <= spec.player_coins {
                                *tray_1 += 1;
                            }
                        }
                        1 => {
                            if paid + 5 <= spec.player_coins {
                                *tray_5 += 1;
                            }
                        }
                        2 => {
                            if paid + 10 <= spec.player_coins {
                                *tray_10 += 1;
                            }
                        }
                        3 => {
                            if *tray_1 > 0 {
                                *tray_1 -= 1;
                            } else if *tray_5 > 0 {
                                *tray_5 -= 1;
                                *tray_1 += 4;
                            } else if *tray_10 > 0 {
                                *tray_10 -= 1;
                                *tray_5 += 1;
                                *tray_1 += 4;
                            }
                        }
                        4 => {
                            *tray_1 = 0;
                            *tray_5 = 0;
                            *tray_10 = 0;
                        }
                        5 => {
                            let expected: i32 = spec.items.iter().map(|it| it.qty * it.unit_price).sum();
                            events.push(UiEvent::TradeSubmit {
                                trade_id: spec.id.clone(),
                                paid,
                                expected,
                            });
                            close_now = true;
                        }
                        _ => {}
                    }
                } else if input.cancel {
                    events.push(UiEvent::TradeCancelled {
                        trade_id: spec.id.clone(),
                    });
                    close_now = true;
                }
            }
            ActiveOverlay::Pause { items, focus } => {
                let n = items.len();
                if n > 0 {
                    if input.up {
                        *focus = (*focus + n - 1) % n;
                    }
                    if input.down {
                        *focus = (*focus + 1) % n;
                    }
                    if input.confirm {
                        let action_id = items[*focus].0.clone();
                        events.push(UiEvent::PauseAction { action_id });
                        close_now = true;
                    }
                }
                if input.cancel {
                    close_now = true;
                }
            }
        }
        if close_now {
            self.overlay = ActiveOverlay::None;
        }
        events
    }

    /// Renders HUD, world-space badges/popups, minimap, and any active modal onto `HudCanvas`.
    pub fn draw(
        &self,
        hud: &mut HudCanvas,
        vp: Mat4,
        player_pos: Vec3,
        width: u32,
        height: u32,
    ) {
        let w = width as f32;
        let h = height as f32;
        let compact = width <= 720;
        let font_sm = if compact { 12.0 } else { 14.0 };
        let font_md = if compact { 14.0 } else { 16.0 };
        let font_lg = if compact { 16.0 } else { 20.0 };

        // 1. World-space projected badges & HP bars
        if !self.is_modal_open() {
            for b in &self.world_badges {
                if let Some((sx, sy, _)) = project_world_to_screen(vp, b.world_pos, w, h) {
                    if sx < -60.0 || sx > w + 60.0 || sy < 30.0 || sy > h - 30.0 {
                        continue;
                    }
                    let tw = hud.measure(&b.text, font_sm);
                    let pw = tw + 14.0;
                    let ph = if b.hp_ratio.is_some() { 28.0 } else { 20.0 };
                    let bg = if b.highlighted {
                        [0.09, 0.24, 0.21, 0.90]
                    } else {
                        [0.03, 0.09, 0.11, 0.72]
                    };
                    let border = if b.highlighted {
                        [0.98, 0.86, 0.45, 0.95]
                    } else {
                        [0.80, 0.75, 0.60, 0.45]
                    };
                    hud.bordered_panel(sx - pw * 0.5, sy - ph, pw, ph, bg, border, 1.5);
                    hud.text(sx - tw * 0.5, sy - ph + 3.0, font_sm, &b.text, b.color);
                    if let Some(hp) = b.hp_ratio {
                        hud.progress_bar(
                            sx - pw * 0.5 + 5.0,
                            sy - 8.0,
                            pw - 10.0,
                            5.0,
                            hp,
                            [0.34, 0.85, 0.45, 0.95],
                            [0.12, 0.16, 0.18, 0.9],
                            [0.75, 0.72, 0.58, 0.4],
                        );
                    }
                }
            }
        }

        // 2. Rising floating gain / damage popups
        for p in &self.popups {
            if let Some((sx, sy, _)) = project_world_to_screen(vp, p.world_pos, w, h) {
                let alpha = (1.0 - (p.age / p.lifetime).powi(2)).clamp(0.0, 1.0);
                let mut col = p.color;
                col[3] *= alpha;
                hud.text_centered(sx, sy, font_md, &p.text, col);
            }
        }

        // 3. Top coastal-glass status HUD bar
        let pad = if compact { 8.0 } else { 14.0 };
        let bar_h = if compact { 32.0 } else { 38.0 };
        let has_vitals = self.hud.hp.is_some() || self.hud.hp2.is_some();
        let left_h = if has_vitals {
            if compact { 52.0 } else { 60.0 }
        } else {
            bar_h
        };
        let left_w = if compact { 356.0 } else { 460.0 };
        hud.glass_panel(pad, pad, left_w, left_h);
        if let Some(ref custom) = self.hud.custom_left {
            hud.text(
                pad + 10.0,
                pad + if has_vitals { 5.0 } else { (bar_h - font_md) * 0.5 - 1.0 },
                font_md,
                custom,
                [0.97, 0.95, 0.88, 0.98],
            );
        } else {
            let rep_stars: String = (0..self.hud.max_reputation.max(1))
                .map(|i| if i < self.hud.reputation { '★' } else { '☆' })
                .collect();
            let line = format!(
                "{}  ¥{}  木{}  果{}  {}",
                self.hud.scene_label, self.hud.coins, self.hud.wood, self.hud.berries, rep_stars
            );
            hud.text(pad + 10.0, pad + (bar_h - font_md) * 0.5 - 1.0, font_md, &line, [0.97, 0.95, 0.88, 0.98]);
        }

        // Optional Combat / Co-op HP & Energy bars inside the top-left HUD panel
        if has_vitals {
            let vy = pad + if compact { 28.0 } else { 33.0 };
            let vh = if compact { 15.0 } else { 18.0 };
            if let (Some(hp), Some(mhp)) = (self.hud.hp, self.hud.max_hp) {
                let has_second = self.hud.hp2.is_some() || self.hud.mp.is_some();
                let bw = if has_second { (left_w - 30.0) * 0.5 } else { left_w - 20.0 };
                let ratio = (hp / mhp.max(1.0)).clamp(0.0, 1.0);
                let fill = if self.hud.hp2.is_some() {
                    [0.95, 0.36, 0.22, 0.95] // Co-op P1 warm ember
                } else {
                    [0.88, 0.22, 0.24, 0.95] // Combat crimson HP
                };
                hud.progress_bar(pad + 10.0, vy, bw, vh, ratio, fill, [0.10, 0.12, 0.15, 0.90], [0.92, 0.84, 0.62, 0.50]);
                let lbl = self.hud.p1_label.clone().unwrap_or_else(|| format!("HP {:.0}/{:.0}", hp.max(0.0), mhp));
                hud.text(pad + 16.0, vy + 1.0, font_sm, &lbl, [1.0, 0.98, 0.95, 0.98]);

                if let (Some(hp2), Some(mhp2)) = (self.hud.hp2, self.hud.max_hp2) {
                    let r2 = (hp2 / mhp2.max(1.0)).clamp(0.0, 1.0);
                    let x2 = pad + 20.0 + bw;
                    hud.progress_bar(x2, vy, bw, vh, r2, [0.18, 0.78, 0.96, 0.95], [0.10, 0.12, 0.15, 0.90], [0.92, 0.84, 0.62, 0.50]);
                    let lbl2 = self.hud.p2_label.clone().unwrap_or_else(|| format!("P2 {:.0}/{:.0}", hp2.max(0.0), mhp2));
                    hud.text(x2 + 6.0, vy + 1.0, font_sm, &lbl2, [1.0, 0.98, 0.95, 0.98]);
                } else if let (Some(mp), Some(mmp)) = (self.hud.mp, self.hud.max_mp) {
                    let r2 = (mp / mmp.max(1.0)).clamp(0.0, 1.0);
                    let x2 = pad + 20.0 + bw;
                    hud.progress_bar(x2, vy, bw, vh, r2, [0.22, 0.68, 0.98, 0.95], [0.10, 0.12, 0.15, 0.90], [0.92, 0.84, 0.62, 0.50]);
                    let lbl2 = self.hud.p2_label.clone().unwrap_or_else(|| format!("MP {:.0}/{:.0}", mp.max(0.0), mmp));
                    hud.text(x2 + 6.0, vy + 1.0, font_sm, &lbl2, [1.0, 0.98, 0.95, 0.98]);
                }
            }
        }

        // Top-right time + FPS telemetry badge
        let right_w = if compact { 164.0 } else { 220.0 };
        hud.glass_panel(w - right_w - pad, pad, right_w, bar_h);
        let right_text = if self.show_fps_badge && self.last_fps > 0.5 {
            format!("{} · {:.0} FPS", self.hud.time_label, self.last_fps)
        } else {
            self.hud.time_label.clone()
        };
        hud.text(
            w - right_w - pad + 10.0,
            pad + (bar_h - font_sm) * 0.5,
            font_sm,
            &right_text,
            [0.86, 0.94, 0.90, 0.95],
        );

        // Optional Boss Health Bar (centered below top bar)
        let mut boss_bar_bottom = pad + left_h;
        if !self.is_modal_open() {
            if let (Some(ref bname), Some(bhp), Some(bmhp)) =
                (&self.hud.boss_name, self.hud.boss_hp, self.hud.boss_max_hp)
            {
                if bmhp > 0.0 && bhp > 0.0 {
                    let bw = if compact { 320.0 } else { 420.0 };
                    let bh = if compact { 34.0 } else { 40.0 };
                    let bx = (w - bw) * 0.5;
                    let by = pad + left_h + 6.0;
                    boss_bar_bottom = by + bh;
                    hud.bordered_panel(bx, by, bw, bh, [0.08, 0.03, 0.05, 0.88], [0.96, 0.48, 0.20, 0.85], 1.5);
                    hud.text_centered(w * 0.5, by + 3.0, font_sm, bname, [1.0, 0.88, 0.62, 1.0]);
                    hud.progress_bar(
                        bx + 10.0,
                        by + bh - 12.0,
                        bw - 20.0,
                        8.0,
                        (bhp / bmhp).clamp(0.0, 1.0),
                        [0.98, 0.34, 0.16, 0.98],
                        [0.18, 0.08, 0.08, 0.92],
                        [0.95, 0.76, 0.44, 0.65],
                    );
                }
            }
        }

        // Optional Skill / Weapon Hotbar Slots (bottom-center above prompt bar, dynamically sized to fit text!)
        let bh_prompt = if compact { 26.0 } else { 30.0 };
        if !self.is_modal_open() && !self.hud.skills.is_empty() {
            let slot_h = if compact { 28.0 } else { 34.0 };
            let gap = 6.0;
            let slots: Vec<(String, f32, &SkillSlotHud)> = self
                .hud
                .skills
                .iter()
                .take(4)
                .map(|sk| {
                    let txt = format!("[{}] {}", sk.key, sk.label);
                    let sw = (hud.measure(&txt, font_sm) + 16.0).max(if compact { 78.0 } else { 96.0 });
                    (txt, sw, sk)
                })
                .collect();
            let total_w: f32 =
                slots.iter().map(|(_, sw, _)| *sw).sum::<f32>() + (slots.len().saturating_sub(1)) as f32 * gap;
            let right_limit = if self.show_minimap {
                w - (if compact { 72.0 } else { 98.0 }) - pad * 2.2
            } else {
                w - pad
            };
            let mut sx = ((w - total_w) * 0.5).min(right_limit - total_w).max(pad);
            let sy = h - bh_prompt - slot_h - pad * 1.4;
            for (txt, slot_w, sk) in slots {
                let bg = if sk.active {
                    [0.10, 0.24, 0.26, 0.92]
                } else {
                    [0.035, 0.09, 0.12, 0.84]
                };
                let border = if sk.active {
                    [sk.color[0], sk.color[1], sk.color[2], 0.98]
                } else {
                    [0.78, 0.72, 0.56, 0.48]
                };
                hud.bordered_panel(sx, sy, slot_w, slot_h, bg, border, if sk.active { 2.0 } else { 1.2 });
                if sk.cd_ratio > 0.01 {
                    let cd_w = (slot_w - 4.0) * sk.cd_ratio.clamp(0.0, 1.0);
                    hud.rect(sx + 2.0, sy + slot_h - 5.0, cd_w, 3.0, [sk.color[0], sk.color[1], sk.color[2], 0.92]);
                }
                let tc = if sk.cd_ratio > 0.01 {
                    [0.65, 0.68, 0.72, 0.90]
                } else {
                    [0.98, 0.96, 0.88, 0.98]
                };
                hud.text_centered(sx + slot_w * 0.5, sy + (slot_h - font_sm) * 0.5 - 1.0, font_sm, &txt, tc);
                sx += slot_w + gap;
            }
        }

        // Optional Stage / Victory Banner
        if !self.is_modal_open() {
            if let Some(ref btxt) = self.hud.banner {
                if !btxt.is_empty() {
                    let bw = (hud.measure(btxt, font_lg) + 48.0).clamp(240.0, w - 40.0);
                    let bh = if compact { 44.0 } else { 52.0 };
                    hud.bordered_panel(
                        (w - bw) * 0.5,
                        h * 0.34,
                        bw,
                        bh,
                        [0.04, 0.11, 0.14, 0.92],
                        [0.98, 0.84, 0.42, 0.96],
                        2.0,
                    );
                    hud.text_centered(w * 0.5, h * 0.34 + (bh - font_lg) * 0.5 - 1.0, font_lg, btxt, [1.0, 0.95, 0.74, 1.0]);
                }
            }
        }

        // 4. Corner radar minimap (bottom-right above prompt bar, never colliding with top toast or lagoon!)
        if self.show_minimap && !self.is_modal_open() {
            let map_sz = if compact { 72.0 } else { 98.0 };
            let mx = w - map_sz - pad;
            let my = h - map_sz - bh_prompt - pad * 1.8;
            hud.glass_panel(mx, my, map_sz, map_sz);
            let cx = mx + map_sz * 0.5;
            let cy = my + map_sz * 0.5;
            let range = 28.0f32;
            let scale = (map_sz * 0.44) / range;
            for dot in &self.minimap_dots {
                let dx = (dot.x - player_pos.x) * scale;
                let dz = (dot.z - player_pos.z) * scale;
                if dx.abs() < map_sz * 0.45 && dz.abs() < map_sz * 0.45 {
                    let r = dot.radius;
                    hud.rect(cx + dx - r, cy + dz - r, r * 2.0, r * 2.0, dot.color);
                }
            }
            hud.rect(cx - 3.0, cy - 3.0, 6.0, 6.0, [1.0, 0.96, 0.65, 1.0]);
        }

        // 5. Bottom prompt / quest ribbon (when no modal is open)
        if !self.is_modal_open() && !self.hud.prompt_hint.is_empty() {
            let bw = (hud.measure(&self.hud.prompt_hint, font_sm) + 22.0).min(w - pad * 2.0);
            hud.glass_panel((w - bw) * 0.5, h - bh_prompt - pad, bw, bh_prompt);
            hud.text_centered(
                w * 0.5,
                h - bh_prompt - pad + (bh_prompt - font_sm) * 0.5 - 2.0,
                font_sm,
                &self.hud.prompt_hint,
                [0.95, 0.92, 0.80, 0.95],
            );
        }

        // 6. Transient Toast notification (hidden when a modal overlay is open; clears Boss HP bar!)
        if !self.is_modal_open() {
            if let Some((msg, _)) = &self.toast {
                let tw = (hud.measure(msg, font_sm) + 24.0).min(w - 24.0);
                let th = font_sm + 14.0;
                let tx = (w - tw) * 0.5;
                let ty = boss_bar_bottom + 6.0;
                hud.bordered_panel(
                    tx,
                    ty,
                    tw,
                    th,
                    [0.06, 0.22, 0.20, 0.92],
                    [0.96, 0.84, 0.46, 0.90],
                    1.5,
                );
                hud.text_centered(w * 0.5, ty + 5.0, font_sm, msg, [1.0, 0.97, 0.86, 1.0]);
            }
        }

        // 7. Active Modal Overlay (Dialog / Menu / Arithmetic Trade Counter / Pause)
        match &self.overlay {
            ActiveOverlay::None => {}
            ActiveOverlay::Dialog {
                spec,
                revealed_chars,
                focus,
            } => {
                let dw = (w - pad * 2.0).min(if compact { 608.0 } else { 760.0 });
                let psz = if compact { 52.0 } else { 64.0 };
                let tx_off = psz + 24.0;
                let max_body_w = dw - tx_off - 18.0;
                let shown: String = spec.text.chars().take(*revealed_chars as usize).collect();
                let body_lines = wrap_to_width(&shown, hud, font_sm, max_body_w);
                let shown_lines = body_lines.len().min(3);
                let body_block_h = 40.0 + shown_lines as f32 * (font_sm + 6.0) + 8.0;
                let choices_h = if spec.choices.is_empty() {
                    26.0
                } else {
                    spec.choices.len() as f32 * (font_md + 10.0) + 12.0
                };
                let dh = (body_block_h + choices_h).max(psz + 28.0);
                let dx = (w - dw) * 0.5;
                let dy = h - dh - pad - 4.0;
                hud.bordered_panel(
                    dx,
                    dy,
                    dw,
                    dh,
                    [0.03, 0.10, 0.12, 0.94],
                    [0.94, 0.83, 0.56, 0.88],
                    2.0,
                );
                let pc = spec.portrait_color;
                hud.bordered_panel(
                    dx + 12.0,
                    dy + 12.0,
                    psz,
                    psz,
                    [pc[0].max(0.12), pc[1].max(0.18), pc[2].max(0.16), 0.96],
                    [0.96, 0.88, 0.64, 0.85],
                    2.0,
                );
                let badge = if spec.portrait_badge.is_empty() {
                    spec.speaker.chars().next().map(|c| c.to_string()).unwrap_or_else(|| "?".into())
                } else {
                    spec.portrait_badge.clone()
                };
                hud.text_centered(
                    dx + 12.0 + psz * 0.5,
                    dy + 12.0 + (psz - font_lg) * 0.5 - 2.0,
                    font_lg,
                    &badge,
                    [1.0, 0.98, 0.92, 1.0],
                );

                let tx = dx + tx_off;
                hud.text(tx, dy + 10.0, font_lg, &spec.speaker, [0.98, 0.86, 0.50, 1.0]);
                for (li, line) in body_lines.into_iter().take(3).enumerate() {
                    hud.text(
                        tx,
                        dy + 38.0 + li as f32 * (font_sm + 6.0),
                        font_sm,
                        &line,
                        [0.95, 0.96, 0.93, 0.98],
                    );
                }

                let cy0 = dy + body_block_h;
                if spec.choices.is_empty() {
                    hud.text(
                        dx + dw - 140.0,
                        dy + dh - font_sm - 10.0,
                        font_sm,
                        "[A] 继续  [B] 关闭",
                        [0.85, 0.88, 0.78, 0.88],
                    );
                } else {
                    for (i, ch) in spec.choices.iter().enumerate() {
                        let selected = i == *focus;
                        let ry = cy0 + i as f32 * (font_md + 10.0);
                        let row_bg = if selected {
                            [0.14, 0.36, 0.31, 0.95]
                        } else {
                            [0.05, 0.14, 0.16, 0.75]
                        };
                        let row_bd = if selected {
                            [0.99, 0.87, 0.45, 0.95]
                        } else {
                            [0.55, 0.62, 0.58, 0.35]
                        };
                        hud.bordered_panel(tx, ry, dw - tx_off - 14.0, font_md + 8.0, row_bg, row_bd, 1.5);
                        let prefix = if selected { "▶ " } else { "  " };
                        hud.text(
                            tx + 8.0,
                            ry + 2.0,
                            font_md,
                            &format!("{prefix}{}", ch.label),
                            if selected { [1.0, 0.97, 0.84, 1.0] } else { [0.85, 0.90, 0.87, 0.92] },
                        );
                    }
                }
            }
            ActiveOverlay::Menu { spec, focus } => {
                let pw = (w - 36.0).min(if compact { 520.0 } else { 580.0 });
                let two_line = spec.items.iter().any(|it| {
                    if it.subtitle.is_empty() {
                        return false;
                    }
                    let tw = hud.measure(&it.title, font_md);
                    let sw = hud.measure(&it.subtitle, font_sm);
                    tw + sw + 32.0 > pw - 44.0
                });
                let row_h = if two_line {
                    font_md + font_sm + 22.0
                } else {
                    font_md + 16.0
                };
                let ph = (96.0 + spec.items.len() as f32 * row_h).min(h - 28.0);
                let px = (w - pw) * 0.5;
                let py = (h - ph) * 0.5;
                hud.rect(0.0, 0.0, w, h, [0.01, 0.04, 0.05, 0.56]);
                hud.bordered_panel(px, py, pw, ph, [0.03, 0.10, 0.12, 0.96], [0.94, 0.83, 0.56, 0.92], 2.0);
                hud.text(px + 16.0, py + 10.0, font_lg, &spec.title, [0.99, 0.88, 0.52, 1.0]);
                if !spec.subtitle.is_empty() {
                    hud.text(px + 16.0, py + 38.0, font_sm, &spec.subtitle, [0.78, 0.90, 0.85, 0.94]);
                }
                let y0 = py + 62.0;
                for (i, item) in spec.items.iter().enumerate() {
                    let selected = i == *focus;
                    let ry = y0 + i as f32 * row_h;
                    let bg = if selected {
                        [0.14, 0.36, 0.31, 0.96]
                    } else {
                        [0.05, 0.13, 0.15, 0.72]
                    };
                    let bd = if selected {
                        [0.99, 0.88, 0.45, 0.95]
                    } else {
                        [0.45, 0.55, 0.52, 0.35]
                    };
                    hud.bordered_panel(px + 14.0, ry, pw - 28.0, row_h - 4.0, bg, bd, 1.5);
                    let title = match item.count {
                        Some(c) => format!("{} ×{}", item.title, c),
                        None => item.title.clone(),
                    };
                    let tcol = if !item.enabled {
                        [0.52, 0.56, 0.54, 0.85]
                    } else if selected {
                        [1.0, 0.98, 0.86, 1.0]
                    } else {
                        [0.90, 0.93, 0.90, 0.95]
                    };
                    if two_line {
                        hud.text(px + 22.0, ry + 5.0, font_md, &title, tcol);
                        if !item.subtitle.is_empty() {
                            hud.text(px + 24.0, ry + font_md + 10.0, font_sm, &item.subtitle, [0.76, 0.88, 0.78, 0.92]);
                        }
                    } else {
                        hud.text(px + 22.0, ry + 5.0, font_md, &title, tcol);
                        if !item.subtitle.is_empty() {
                            let sw = hud.measure(&item.subtitle, font_sm);
                            hud.text(px + pw - 22.0 - sw, ry + 7.0, font_sm, &item.subtitle, [0.80, 0.88, 0.76, 0.92]);
                        }
                    }
                }
                hud.text_centered(
                    w * 0.5,
                    py + ph - font_sm - 10.0,
                    font_sm,
                    "[↑↓] 选择   [A] 确认   [B] 返回",
                    [0.85, 0.90, 0.82, 0.90],
                );
            }
            ActiveOverlay::Trade {
                spec,
                tray_1,
                tray_5,
                tray_10,
                focus,
            } => {
                let pw = (w - 32.0).min(if compact { 548.0 } else { 620.0 });
                let ph = if compact { 374.0 } else { 408.0 };
                let px = (w - pw) * 0.5;
                let py = (h - ph) * 0.5;
                hud.rect(0.0, 0.0, w, h, [0.01, 0.04, 0.05, 0.62]);
                hud.bordered_panel(px, py, pw, ph, [0.04, 0.11, 0.13, 0.97], [0.96, 0.82, 0.44, 0.95], 2.0);
                hud.text(
                    px + 16.0,
                    py + 10.0,
                    font_lg,
                    &format!("{} · 手动算账柜台", spec.merchant),
                    [1.0, 0.89, 0.50, 1.0],
                );
                let wallet = format!("随身金币: ¥{}   声誉: {}★", spec.player_coins, spec.reputation);
                hud.text(px + 16.0, py + 38.0, font_sm, &wallet, [0.84, 0.93, 0.86, 0.95]);

                let list_y = py + 62.0;
                let list_h = 30.0 + spec.items.len() as f32 * (font_md + 8.0);
                hud.bordered_panel(
                    px + 14.0,
                    list_y,
                    pw - 28.0,
                    list_h,
                    [0.06, 0.15, 0.17, 0.85],
                    [0.72, 0.78, 0.68, 0.42],
                    1.0,
                );
                hud.text(px + 24.0, list_y + 6.0, font_sm, "本次清单（请自己估算或心算总价！）:", [0.96, 0.88, 0.64, 0.95]);
                for (i, it) in spec.items.iter().enumerate() {
                    let row_y = list_y + 26.0 + i as f32 * (font_md + 8.0);
                    let desc = format!("• {}  ×{}   （单价 ¥{}）", it.name, it.qty, it.unit_price);
                    hud.text(px + 28.0, row_y, font_md, &desc, [0.96, 0.97, 0.94, 0.98]);
                }

                let tray_y = list_y + list_h + 10.0;
                let tray_h = 66.0;
                let paid = *tray_1 + *tray_5 * 5 + *tray_10 * 10;
                hud.bordered_panel(
                    px + 14.0,
                    tray_y,
                    pw - 28.0,
                    tray_h,
                    [0.14, 0.11, 0.07, 0.92],
                    [0.95, 0.80, 0.42, 0.75],
                    1.5,
                );
                hud.text(
                    px + 24.0,
                    tray_y + 8.0,
                    font_md,
                    &format!("托盘已放硬币：¥1×{}   ¥5×{}   ¥10×{}", tray_1, tray_5, tray_10),
                    [1.0, 0.94, 0.76, 1.0],
                );
                hud.text(
                    px + 24.0,
                    tray_y + 36.0,
                    font_lg,
                    &format!("你准备支付：¥{paid}"),
                    [0.52, 0.96, 0.72, 1.0],
                );

                let labels = ["+ ¥1 铜币", "+ ¥5 银币", "+ ¥10 金币", "- ¥1 取回", "清零重摆", "确认付款"];
                let btn_y0 = tray_y + tray_h + 12.0;
                let gap = 10.0;
                let bw = (pw - 28.0 - gap * 2.0) / 3.0;
                let bh = if compact { 36.0 } else { 42.0 };
                for (i, lbl) in labels.iter().enumerate() {
                    let col = (i % 3) as f32;
                    let row = (i / 3) as f32;
                    let bx = px + 14.0 + col * (bw + gap);
                    let by = btn_y0 + row * (bh + gap);
                    let selected = i == *focus;
                    let bg = if i == 5 {
                        if selected { [0.18, 0.52, 0.34, 0.98] } else { [0.10, 0.32, 0.22, 0.90] }
                    } else if selected {
                        [0.18, 0.38, 0.36, 0.98]
                    } else {
                        [0.06, 0.16, 0.18, 0.85]
                    };
                    let bd = if selected { [1.0, 0.90, 0.46, 1.0] } else { [0.60, 0.68, 0.64, 0.45] };
                    hud.bordered_panel(bx, by, bw, bh, bg, bd, if selected { 2.0 } else { 1.0 });
                    hud.text_centered(
                        bx + bw * 0.5,
                        by + (bh - font_md) * 0.5 - 2.0,
                        font_md,
                        lbl,
                        if selected { [1.0, 0.99, 0.90, 1.0] } else { [0.88, 0.93, 0.90, 0.94] },
                    );
                }

                let foot = if spec.hint.is_empty() {
                    "给少了会被嫌弃降声誉 · 给多了会亏钱 · 方向键选硬币 [A] 放上/确认"
                } else {
                    &spec.hint
                };
                hud.text_centered(w * 0.5, py + ph - font_sm - 10.0, font_sm, foot, [0.86, 0.88, 0.76, 0.92]);
            }
            ActiveOverlay::Pause { items, focus } => {
                let pw = if compact { 320.0 } else { 380.0 };
                let row_h = font_md + 14.0;
                let ph = 72.0 + items.len() as f32 * row_h;
                let px = (w - pw) * 0.5;
                let py = (h - ph) * 0.5;
                hud.rect(0.0, 0.0, w, h, [0.01, 0.04, 0.05, 0.56]);
                hud.bordered_panel(px, py, pw, ph, [0.03, 0.10, 0.12, 0.95], [0.94, 0.83, 0.56, 0.92], 2.0);
                hud.text_centered(w * 0.5, py + 12.0, font_lg, "暂停菜单 · Gizbox", [1.0, 0.89, 0.52, 1.0]);
                for (i, (_, label)) in items.iter().enumerate() {
                    let selected = i == *focus;
                    let ry = py + 48.0 + i as f32 * row_h;
                    let bg = if selected { [0.14, 0.36, 0.31, 0.96] } else { [0.05, 0.13, 0.15, 0.72] };
                    let bd = if selected { [0.99, 0.88, 0.45, 0.96] } else { [0.50, 0.58, 0.55, 0.35] };
                    hud.bordered_panel(px + 18.0, ry, pw - 36.0, row_h - 4.0, bg, bd, 1.5);
                    hud.text_centered(w * 0.5, ry + 4.0, font_md, label, [0.96, 0.97, 0.92, 1.0]);
                }
            }
        }
    }
}

fn wrap_to_width(text: &str, hud: &HudCanvas, size_px: f32, max_w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch == '\n' {
            lines.push(std::mem::take(&mut cur));
            continue;
        }
        cur.push(ch);
        if hud.measure(&cur, size_px) > max_w && cur.chars().count() > 1 {
            let last = cur.pop().unwrap();
            lines.push(std::mem::take(&mut cur));
            cur.push(last);
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic_trade_counter_adds_coins_and_submits_exact_and_expected() {
        let mut ui = UiSystem::new();
        ui.open_trade(TradeSpec {
            id: "stall_1".into(),
            merchant: "商队老板".into(),
            items: vec![
                TradeLineItem { name: "浆果".into(), qty: 2, unit_price: 7 },
                TradeLineItem { name: "麻绳".into(), qty: 1, unit_price: 13 },
            ],
            player_coins: 50,
            reputation: 3,
            hint: String::new(),
        });
        // Focus starts on +5 (idx 1). Move right to +10 (idx 2), press twice => 20
        ui.update(0.016, UiInput { right: true, ..Default::default() });
        ui.update(0.016, UiInput { confirm: true, ..Default::default() });
        ui.update(0.016, UiInput { confirm: true, ..Default::default() });
        // Move left to +5 (idx 1), press once => 25
        ui.update(0.016, UiInput { left: true, ..Default::default() });
        ui.update(0.016, UiInput { confirm: true, ..Default::default() });
        // Move left to +1 (idx 0), press twice => 27
        ui.update(0.016, UiInput { left: true, ..Default::default() });
        ui.update(0.016, UiInput { confirm: true, ..Default::default() });
        ui.update(0.016, UiInput { confirm: true, ..Default::default() });
        // Move down to -1 (idx 3), right to Clear (idx 4), right to Submit (idx 5), confirm!
        ui.update(0.016, UiInput { down: true, ..Default::default() });
        ui.update(0.016, UiInput { right: true, ..Default::default() });
        ui.update(0.016, UiInput { right: true, ..Default::default() });
        let ev = ui.update(0.016, UiInput { confirm: true, ..Default::default() });
        assert_eq!(
            ev,
            vec![UiEvent::TradeSubmit {
                trade_id: "stall_1".into(),
                paid: 27,
                expected: 27
            }]
        );
        assert!(!ui.is_modal_open());
    }
}
