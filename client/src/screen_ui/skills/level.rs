//! Skill-window icon geometry and level number (KmSkill::Draw).
use bevy_egui::egui;

use crate::screen_ui::{frame::ScreenFrame, source_label};

/// 30x30 icon and hit box (`PtInSkill`, KmSkill.cpp:1495-1497).
pub(super) const ICON: f32 = 30.0;

/// Source rect of a skill icon whose layout cell is `(x, y)` inside the
/// window: KmSkill::Draw blits at `m_X + X, m_Y + Y` (KmSkill.cpp:162).
pub(super) fn icon_rect(window: (f32, f32), cell: (f32, f32)) -> (f32, f32, f32, f32) {
    (window.0 + cell.0, window.1 + cell.1, ICON, ICON)
}

/// Green level, or white while the current level's prerequisite skill is
/// missing (KmSkill.cpp:161-172).
pub(super) fn color(skill: &xlqy_core::SkillView) -> egui::Color32 {
    if skill.current_req_skill_met {
        source_label::SKILL_NUMBER
    } else {
        source_label::SKILL_NUMBER_UNMET
    }
}

/// Only learned (`m_Active`) skills print a level, right-aligned to the
/// icon's bottom-right corner (KmSkill.cpp:164-198).
pub(super) fn paint(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    parent: &str,
    icon: (f32, f32, f32, f32),
    skill: &xlqy_core::SkillView,
) {
    if !skill.learned {
        return;
    }
    let value = skill.level.to_string();
    source_label::paint(
        ui,
        frame,
        &format!("skills.level.{}", skill.skill_id),
        parent,
        "skills.level",
        &value,
        source_label::bottom_right(icon.0, icon.1, ICON, ICON, &value),
        color(skill),
    );
}
