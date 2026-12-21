//! The 生活技能 window frame group: the Combined window with its one-shot
//! `m_Image` effect clock, and the 自动强化 panel beside it.

use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::{assets::ScreenAssets, root::SourcePlane};

/// The started operation's effect (`LifeSkillView::effect_start`) and when it
/// started, kept across frames so the animation plays through once.
#[derive(Default)]
pub struct CraftEffectClock {
    serial: Option<u32>,
    started_seconds: f64,
    name: Option<&'static str>,
}

#[allow(clippy::too_many_arguments)]
#[cfg(test)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    world: &crate::ui::WorldSnapshot,
    life_skill: &crate::ui::LifeSkillView,
    clock: &mut CraftEffectClock,
    now_seconds: f64,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    draw_with_v3(
        context,
        plane,
        assets,
        world,
        life_skill,
        clock,
        now_seconds,
        None,
        interactive_rects,
        events,
        trace,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_with_v3(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    world: &crate::ui::WorldSnapshot,
    life_skill: &crate::ui::LifeSkillView,
    clock: &mut CraftEffectClock,
    now_seconds: f64,
    v3_hud: Option<&mut crate::screen_ui::v3_panels::V3HudState>,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    if let Some((serial, started)) = &life_skill.effect_start {
        if clock.serial != Some(*serial) {
            clock.serial = Some(*serial);
            clock.name = Some(super::effect_key(
                life_skill.selected_operation,
                Some(started),
            ));
            clock.started_seconds = now_seconds;
        }
    }
    // A finished operation keeps its started one-shot effect; the view hides
    // it after the last frame.
    let effect = clock.name.map(|name| {
        let elapsed = now_seconds - clock.started_seconds;
        (name, elapsed.max(0.0))
    });
    super::draw_with_v3(
        context,
        plane,
        assets,
        world,
        life_skill,
        effect,
        v3_hud,
        interactive_rects,
        events,
        trace,
    );
    if !world.equipment_upgrade.open {
        super::auto_enhance_panel::draw(
            context,
            plane,
            &world.auto_enhance,
            &world.craft,
            interactive_rects,
            events,
            trace,
        );
    }
}
