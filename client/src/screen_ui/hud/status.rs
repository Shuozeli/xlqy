//! Top-left skill-effect strip (`KmMenu::Draw`, Menu.cpp:150-201).
//!
//! Positioned directly to the right of the permanent XLQY 3.0 top-left Combat
//! Power Emblem (`x = 8..182, y = 22..60`), starting at `(188, 20)` right
//! beneath the HP/体力/内力 bars so buffs and CP never overlap. Up to 11 icons
//! fit on row 0 before the right-side activity bar (`x = 570`), wrapping cleanly
//! to row 1 (`y = 52`) if more than 11 effects are active simultaneously.
use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use super::{assets, HudFrame};
use crate::screen_ui::{skills, source_label};

mod countdown;
#[cfg(test)]
mod tests;

pub(crate) use countdown::StatusCountdown;

pub(crate) const LEFT: f32 = 188.0;
pub(crate) const TOP: f32 = 20.0;
pub(crate) const COLUMN: f32 = 32.0;
pub(crate) const ICON: f32 = 30.0;
pub(crate) const MAX_PER_ROW: usize = 11;

pub(crate) fn cell_origin(index: usize) -> (f32, f32) {
    let col = (index % MAX_PER_ROW) as f32;
    let row = (index / MAX_PER_ROW) as f32;
    (LEFT + col * COLUMN, TOP + row * COLUMN)
}

/// `DrawUseHint` (KmSkill.cpp:391-404): `W = 10 * FONT_WIDTH`; flip to
/// `X + 30 - W` past the canvas edge; the first row starts at `Y + 30`.
#[cfg(test)]
pub(crate) fn hint_origin(icon_x: f32) -> (f32, f32) {
    hint_origin_at(icon_x, TOP)
}

pub(crate) fn hint_origin_at(icon_x: f32, icon_y: f32) -> (f32, f32) {
    let x = if icon_x + skills::hint::WIDTH > 800.0 {
        icon_x + ICON - skills::hint::WIDTH
    } else {
        icon_x
    };
    (x, icon_y + ICON)
}

fn visible_effects(
    ui: &egui::Ui,
    world: &crate::ui::WorldSnapshot,
    now: f64,
) -> Vec<(xlqy_core::StatusEffect, i32)> {
    let id = egui::Id::new("xlqy.hud.status-countdown");
    ui.ctx().data_mut(|data| {
        let countdown = data.get_temp_mut_or_default::<StatusCountdown>(id);
        countdown.observe(&world.status_effects, now);
        countdown.visible(now)
    })
}

pub fn draw(ui: &egui::Ui, frame: &mut HudFrame<'_>, world: &crate::ui::WorldSnapshot, now: f64) {
    let effects = visible_effects(ui, world, now);
    if effects.is_empty() {
        return;
    }
    let cols = effects.len().min(MAX_PER_ROW) as f32;
    let rows = effects.len().div_ceil(MAX_PER_ROW) as f32;
    let width = cols * COLUMN;
    let height = (rows - 1.0) * COLUMN + ICON;
    frame.record(
        "hud.status-effects",
        "ui.screen-tree",
        UiNodeKind::Container,
        (LEFT, TOP, width, height),
        Vec::new(),
        None,
    );
    let mut hovered = None;
    for (index, (effect, remaining)) in effects.iter().enumerate() {
        let (x, y) = cell_origin(index);
        let id = format!("hud.status.{}.{}", effect.kind.source_name(), effect.effect_id);
        let rect = frame.rect(x, y, ICON, ICON);
        let uri = assets::runtime_uri(&effect.effect_id);
        let state = assets::paint(ui, uri.clone(), rect);
        frame.record(
            id.clone(),
            "hud.status-effects",
            UiNodeKind::Image,
            (x, y, ICON, ICON),
            vec![UiPaintTrace::Image {
                asset_id: effect.effect_id.clone(),
                mode: UiImageMode::Exact,
            }],
            None,
        );
        frame.observe_image(&id, uri, state);
        // KmSkill.cpp:247-249: green `m_LastTimer` at X + 30 - n*6, Y + 18.
        let label = remaining.to_string();
        source_label::paint(
            ui,
            frame,
            &format!("{id}.remaining"),
            &id,
            "hud.status.remaining",
            &label,
            source_label::bottom_right(x, y, ICON, ICON, &label),
            source_label::SKILL_NUMBER,
        );
        // `GetSkill(mouse)` hit-tests the 30x30 `m_Rect`; the strip consumes
        // no clicks, so only the pointer position is read here.
        let pointer = ui.input(|input| input.pointer.hover_pos());
        if pointer.is_some_and(|position| rect.contains(position)) {
            hovered = Some((x, y, effect));
        }
    }
    if let Some((x, y, effect)) = hovered {
        if !effect.hint.is_empty() {
            let lines = effect
                .hint
                .iter()
                .map(|line| (line.clone(), egui::Color32::WHITE))
                .collect::<Vec<_>>();
            skills::hint::paint_at(
                ui,
                frame,
                hint_origin_at(x, y),
                &lines,
                "hud.status.hint",
                "hud.status-effects",
            );
        }
    }
}
