//! `face/间隔进度.Img` over a skill-window icon (KmSkill::Draw,
//! blade2/src/KmSkill.cpp:174-195).
//!
//! The window draws the same strip as the quick bar, at the icon's own
//! position (`m_X + X, m_Y + Y`, no +3 inset). While cooling it shows the
//! sweep frames 0..=31. Whenever the server resends the skill
//! (`NM_EQUIP_SKILL`, sent by `AddFightPoint`/`AddLivePoint` after every
//! 技能加点/生活加点, GameServer GameMain.cpp:13779-13788), the client handler
//! (GameClient GameMain.cpp:1814-1817) runs `KmSkillList::New` ->
//! `KmSkill::GetNetMsg` (`m_Timer = p->Timer`, 0 when ready) and
//! `KmSkill::LoadFile` (`m_CoolTime = 31`, KmSkill.cpp:76), so the next
//! draws play frames 31..55 once, one per 40 ms draw: the spinning flash on
//! the upgraded icon. The window keeps its own skill objects, separate from
//! the quick bar's, so it has its own clocks.
use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use crate::screen_ui::{frame::ScreenFrame, hud::assets, hud::cooldown_clock::CooldownClock};

/// Strip frame to draw over `skill`'s icon at local time `now`, if any.
pub(super) fn frame_for(ctx: &egui::Context, skill: &xlqy_core::SkillView, now: f64) -> Option<usize> {
    // Only `m_Active` (learned) skills reach the cool branch.
    if !skill.learned {
        return None;
    }
    let remaining = skill.cooldown.max(0);
    let total = skill
        .current_level
        .as_ref()
        .map_or(0, |level| i64::from(level.cooldown))
        .max(remaining);
    let id = egui::Id::new(("skills.window.cooldown", &skill.skill_id));
    ctx.data_mut(|data| {
        let clock = data.get_temp_mut_or_default::<CooldownClock>(id);
        // A new level (技能加点) or 熟练度 is a fresh NM_EQUIP_SKILL; the
        // first draw after login also plays the login-time one.
        clock.observe_fresh_progress((skill.level, skill.proficiency), now);
        clock.frame(remaining, total, now, assets::COOLDOWN_FRAMES)
    })
}

/// Paint the strip frame over `icon` and record it as
/// `skills.cooldown.<skill_id>`.
pub(super) fn paint(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    parent: &str,
    icon: (f32, f32, f32, f32),
    skill: &xlqy_core::SkillView,
    now: f64,
) {
    let Some(strip_frame) = frame_for(ui.ctx(), skill, now) else {
        return;
    };
    let id = format!("skills.cooldown.{}", skill.skill_id);
    let uri = assets::cooldown_uri(strip_frame);
    let state = assets::paint_over(ui, uri.clone(), frame.rect(icon.0, icon.1, 30.0, 30.0));
    frame.record(
        &id,
        parent,
        UiNodeKind::Image,
        (icon.0, icon.1, 30.0, 30.0),
        vec![UiPaintTrace::Image {
            asset_id: uri.clone(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image(&id, uri, state);
}
