//! 自动强化 (owner request 2026-11-23): repeat the normal 强化 step until the
//! item in the 生活技能 box reaches the chosen star.
//!
//! Server-authoritative by construction: every step is the same
//! `Craft { action: ENHANCE_ACTION }` the manual 确定 sends, so the server runs
//! every gate and spends exactly what one manual step spends. The client only
//! decides whether to send the next step, from the authoritative results:
//!
//! * the box item's star (`enchant`) reaching the target ends the run;
//! * a result that is neither `enhanced` nor `enhancement-failed` (out of
//!   强化宝石/金钱/元神, the star cap, a busy or locked inventory, …) ends it,
//!   the server's own system line already says why;
//! * the item leaving the box, Stop, or a lost reply (10 s) ends it.
//!
//! A failed step is not terminal: like the original `EnhanceSpcItem`
//! (GameServer GameMain.cpp:20594-20675) a failure only drops stars, it never
//! destroys the item. Each step's own 恭喜你，强化成功！/对不起，强化失败！
//! line comes from the server; the run adds one summary line at the end.

use crate::craft_start::ENHANCE_ACTION;
use crate::event::ServerAction;
use crate::world::{CraftPhase, CraftResult, ItemInstance};

/// `EnhanceSpcItem`: `if (Item->m_Star >= 16)` 装备强化次数已经达到上限.
pub const MAX_STAR: u8 = 16;

/// The highest star the auto run may aim at for `item`.
pub fn target_cap(item: &ItemInstance) -> u8 {
    if crate::equipment_workshop::is_pet(item) {
        crate::equipment_workshop::PET_STAR_CAP
    } else {
        MAX_STAR
    }
}

/// Pause between steps so each result, its line and the effect show.
pub const STEP_PAUSE_MS: u64 = 600;
/// A step whose reply never arrives stops the run instead of hanging.
pub const REPLY_TIMEOUT_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoEnhanceUiEvent {
    /// The 目标 star picker.
    SetTarget(u8),
    Start,
    Stop,
    /// Dismiss the floating 自动强化 panel (also stops an active run).
    Close,
    /// Internal: the frame loop sends the next step.
    Step,
}

impl AutoEnhanceUiEvent {
    /// The server action of this event: only a step talks to the server.
    pub fn request(self) -> Vec<ServerAction> {
        match self {
            Self::Step => vec![ServerAction::Craft {
                action: ENHANCE_ACTION,
                recipe: String::new(),
                quantity: 1,
            }],
            Self::SetTarget(_) | Self::Start | Self::Stop | Self::Close => Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutoEnhanceRun {
    pub item_name: String,
    pub start_star: i64,
    pub star: i64,
    pub attempts: u32,
    pub successes: u32,
    pub gems_used: u32,
    /// A step was sent and its result has not arrived yet.
    pub awaiting_since_ms: Option<u64>,
    /// `WorldSnapshot::craft_result_serial` when the step was sent.
    pub sent_serial: u32,
    pub next_step_at_ms: u64,
}

/// Connection-local auto-enhance state kept beside the typed world snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutoEnhanceState {
    /// The 欧冶子 强化 prompt opened the 生活技能 box in this session, so the
    /// auto panel is offered (like the manual step, it starts at 欧冶子).
    pub available: bool,
    pub target_star: u8,
    pub run: Option<AutoEnhanceRun>,
    /// The last finished run's summary, shown in the panel.
    pub summary: Option<String>,
}

/// What the frame loop does after a tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutoEnhanceTick {
    /// Send the next step now.
    pub step: bool,
    /// System lines for the chat log.
    pub lines: Vec<String>,
}

/// The single equipment in the 生活技能 box, the item a step enhances.
pub fn box_item(craft: &[ItemInstance]) -> Option<&ItemInstance> {
    match craft {
        [item] if item.equippable => Some(item),
        _ => None,
    }
}

/// The server lists the 强化宝石 first in an enhance result's `consumed`
/// (`强化宝石×N`, translated per recipient, e.g. `Enhance Gem xN`); read its
/// trailing count whatever the locale.
fn gems_in(result: &CraftResult) -> u32 {
    result
        .consumed
        .first()
        .and_then(|line| {
            let digits = line.len() - line.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            line[line.len() - digits..].parse::<u32>().ok()
        })
        .unwrap_or(0)
}

/// `CraftResult.action` of a server-task craft result (session.rs sends the
/// `EnhanceItem` result of `\task\活动\装备强化.txt` with no client action).
pub const SCRIPT_RESULT_ACTION: u8 = u8::MAX;

/// A step ends with either a gate refusal for the 强化 OK itself
/// (`ENHANCE_ACTION`) or the enhancement script's own result.
fn is_step_reply(result: &CraftResult) -> bool {
    result.action == ENHANCE_ACTION
        || (result.action == SCRIPT_RESULT_ACTION
            && matches!(result.reason.as_str(), "enhanced" | "enhancement-failed"))
}

impl AutoEnhanceState {
    /// The 欧冶子 prompt arrived: offer the panel, aiming one star up.
    pub fn offer(&mut self, craft: &[ItemInstance]) {
        self.available = true;
        if self.run.is_none() {
            if let Some(item) = box_item(craft) {
                self.target_star = (item.enchant + 1).clamp(0, i64::from(target_cap(item))) as u8;
            }
        }
    }

    pub fn apply_ui(&mut self, event: AutoEnhanceUiEvent, craft: &[ItemInstance], now_ms: u64) {
        match event {
            AutoEnhanceUiEvent::SetTarget(star) => {
                if self.run.is_none() {
                    let cap = box_item(craft).map_or(MAX_STAR, target_cap);
                    self.target_star = star.min(cap);
                }
            }
            AutoEnhanceUiEvent::Start => {
                let Some(item) = box_item(craft) else {
                    return;
                };
                if self.run.is_some() || !self.available {
                    return;
                }
                if item.enchant >= i64::from(self.target_star) {
                    self.summary = Some(crate::tr!("已达到目标星级，无需强化").into());
                    return;
                }
                self.summary = None;
                self.run = Some(AutoEnhanceRun {
                    item_name: item.name.clone(),
                    start_star: item.enchant,
                    star: item.enchant,
                    next_step_at_ms: now_ms,
                    ..AutoEnhanceRun::default()
                });
            }
            AutoEnhanceUiEvent::Stop => {}
            AutoEnhanceUiEvent::Close => {
                self.available = false;
            }
            AutoEnhanceUiEvent::Step => {}
        }
    }

    /// Stop with `reason`: the summary line, also kept for the panel.
    fn finish(&mut self, reason: &str) -> Option<String> {
        let run = self.run.take()?;
        let line = crate::tr!(
            "自动强化结束（{}）：共强化{}次，成功{}次，消耗强化宝石{}颗，{} +{} → +{}",
            reason,
            run.attempts,
            run.successes,
            run.gems_used,
            run.item_name,
            run.start_star,
            run.star
        );
        self.summary = Some(line.clone());
        Some(line)
    }

    pub fn stop(&mut self) -> Option<String> {
        self.finish(crate::tr!("手动停止"))
    }

    /// Dismiss the panel and stop any active run.
    pub fn close(&mut self) -> Option<String> {
        self.available = false;
        self.finish(crate::tr!("手动停止"))
    }

    /// The 生活技能 window closed: dismiss the panel and end any running auto-enhance.
    pub fn window_closed(&mut self) -> Option<String> {
        self.available = false;
        self.finish(crate::tr!("生活技能窗口已关闭"))
    }

    /// Close the floating panel whenever `生活技能` is closed, pushing any stop line.
    pub(crate) fn close_with_life_skill(life_skill_open: bool, world: &mut crate::WorldSnapshot) {
        if !life_skill_open && world.auto_enhance.available {
            if let Some(line) = world.auto_enhance.window_closed() {
                crate::action_feedback::push_system_line(world, line);
            }
        }
    }

    /// One frame: consume the latest authoritative result and decide whether
    /// to send the next step.
    pub fn tick(
        &mut self,
        now_ms: u64,
        craft: &[ItemInstance],
        result_serial: u32,
        result: Option<&CraftResult>,
    ) -> AutoEnhanceTick {
        let mut out = AutoEnhanceTick::default();
        let Some(run) = self.run.as_mut() else {
            return out;
        };
        let item = box_item(craft).filter(|item| item.name == run.item_name);
        let Some(item) = item else {
            out.lines.extend(self.finish(crate::tr!("装备已移出生活技能栏")));
            return out;
        };
        if let Some(since) = run.awaiting_since_ms {
            let reply = result.filter(|result| {
                result_serial != run.sent_serial
                    && result.phase == CraftPhase::Completed
                    && is_step_reply(result)
            });
            let Some(result) = reply else {
                if now_ms.saturating_sub(since) >= REPLY_TIMEOUT_MS {
                    out.lines.extend(self.finish(crate::tr!("服务器无响应")));
                }
                return out;
            };
            run.awaiting_since_ms = None;
            run.next_step_at_ms = now_ms + STEP_PAUSE_MS;
            match result.reason.as_str() {
                "enhanced" | "enhancement-failed" => {
                    run.attempts += 1;
                    run.successes += u32::from(result.reason == "enhanced");
                    run.gems_used += gems_in(result);
                }
                // A gate refused the step; the server's line says why.
                _ => {
                    out.lines.extend(self.finish(crate::tr!("无法继续强化")));
                    return out;
                }
            }
            return out;
        }
        run.star = item.enchant;
        if run.star >= i64::from(self.target_star) {
            out.lines.extend(self.finish(crate::tr!("已达到目标")));
            return out;
        }
        if now_ms >= run.next_step_at_ms {
            run.awaiting_since_ms = Some(now_ms);
            run.sent_serial = result_serial;
            out.step = true;
        }
        out
    }
}

#[cfg(test)]
mod close_tests {
    use super::*;
    use crate::{GuildSnap, UiEvent, UiModel, WindowId, WorldSnapshot};

    fn equip_item() -> ItemInstance {
        ItemInstance {
            name: "霜冥刃".into(),
            equippable: true,
            ..Default::default()
        }
    }

    #[test]
    fn close_and_window_closed_both_dismiss_panel_and_stop_running() {
        let craft = [equip_item()];
        let mut state = AutoEnhanceState::default();
        state.offer(&craft);
        state.apply_ui(AutoEnhanceUiEvent::Start, &craft, 0);
        assert!(state.available && state.run.is_some());

        let line = state.close().expect("stop summary");
        assert!(!state.available);
        assert!(state.run.is_none());
        assert!(line.contains("手动停止"));

        state.offer(&craft);
        state.apply_ui(AutoEnhanceUiEvent::Start, &craft, 0);
        let line = state.window_closed().expect("window closed summary");
        assert!(!state.available);
        assert!(state.run.is_none());
        assert!(line.contains("生活技能窗口已关闭"));
    }

    #[test]
    fn esc_closes_auto_enhance_and_inspected_guild_and_closing_life_skill_dismisses_auto_enhance() {
        let mut model = UiModel::default();
        let mut world = WorldSnapshot::default();
        world.craft.push(equip_item());
        world.auto_enhance.offer(&world.craft);
        world.inspected_guild = Some(GuildSnap::default());

        let _ = crate::reduce::dispatch_with_world(
            &mut model,
            UiEvent::Pk(crate::pk_mode::PkUiEvent::ShowExit { standing: true }),
            &mut world,
        );
        assert!(!world.auto_enhance.available);
        assert!(world.inspected_guild.is_none());
        assert!(model.hud_popup.is_none());

        // Re-offer while LifeSkill is open, then close LifeSkill -> auto_enhance dismissed.
        let _ = crate::reduce::dispatch_with_world(
            &mut model,
            UiEvent::ToggleWindow(WindowId::LifeSkill),
            &mut world,
        );
        assert!(model.is_open(WindowId::LifeSkill));
        world.auto_enhance.offer(&world.craft);
        let _ = crate::reduce::dispatch_with_world(
            &mut model,
            UiEvent::CloseWindow(WindowId::LifeSkill),
            &mut world,
        );
        assert!(!world.auto_enhance.available);
    }
}
