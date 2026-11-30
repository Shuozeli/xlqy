//! KmSkill::Draw level number and KmSkill::DrawHint anchor.
use bevy_egui::egui;
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};

pub(super) fn skill(level: i64, learned: bool, req_skill_met: bool) -> xlqy_core::SkillView {
    xlqy_core::SkillView {
        skill_id: "儒家/冰系/001".into(),
        name: "明心一念".into(),
        level,
        max_level: 20,
        learned,
        state: xlqy_core::SkillState::Usable,
        is_life: false,
        proficiency: 0,
        required_proficiency: None,
        cooldown: 0,
        next_req_level: 0,
        next_req_numen: 0,
        next_cost: 0,
        can_advance: false,
        cast_mana: 0,
        cast_thew: 0,
        description: String::new(),
        function: String::new(),
        req_profession: String::new(),
        wu_xing: String::new(),
        current_level: None,
        next_level: None,
        player_level: 1,
        player_numen: 0,
        player_profession: String::new(),
        school_points: 0,
        current_req_skill_met: req_skill_met,
        next_req_skill_met: true,
    }
}

/// Paint one skill-window level for the layout cell (40, 90) on page 0.
fn render(skill: &xlqy_core::SkillView) -> UiRenderTree {
    let context = egui::Context::default();
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let mut trace = UiRenderTree::default();
    let (mut rects, mut events) = (Vec::new(), Vec::new());
    let _ = context.run_ui(Default::default(), |ui| {
        let mut frame = ScreenFrame::new(plane, &mut rects, &mut events, &mut trace);
        frame.record(
            "window.Skill",
            "ui.screen-tree",
            xlqy_testkit::UiNodeKind::Window,
            super::view::WINDOW,
            Vec::new(),
            None,
        );
        let icon = super::level::icon_rect((490.0, 18.0), (40.0, 90.0));
        super::level::paint(ui, &mut frame, "window.Skill", icon, skill);
    });
    trace
}

fn level_node(trace: &UiRenderTree) -> Option<((i32, i32, i32, i32), String)> {
    trace
        .nodes
        .iter()
        .find(|node| node.id.starts_with("skills.level."))
        .map(|node| {
            let rect = node.rect.unwrap();
            let color = node
                .paint
                .iter()
                .find_map(|paint| match paint {
                    UiPaintTrace::Text { color, .. } => Some(color.clone()),
                    _ => None,
                })
                .unwrap();
            // LogicalRect stores centi-pixels.
            let px = |value: i32| value / 100;
            (
                (px(rect.x), px(rect.y), px(rect.width), px(rect.height)),
                color,
            )
        })
}

#[test]
fn icon_is_the_source_30px_cell() {
    // Arrange
    let (window, cell) = ((490.0, 18.0), (90.0, 128.0));
    // Act
    let icon = super::level::icon_rect(window, cell);
    // Assert: PtInSkill / Draw use the raw 30x30 icon at window + cell.
    assert_eq!(icon, (580.0, 146.0, 30.0, 30.0));
}

#[test]
fn single_digit_level_pens_at_icon_plus_24_18() {
    // Arrange
    let skill = skill(7, true, true);
    // Act
    let trace = render(&skill);
    // Assert: `DrawText(m_X + X + 30 - 1 * 6, m_Y + Y + 30 - 12, .., green)`.
    assert_eq!(
        level_node(&trace),
        Some(((530 + 24, 108 + 18, 6, 12), "#00ff00".into()))
    );
}

#[test]
fn double_digit_level_shifts_left_by_one_glyph() {
    // Arrange
    let skill = skill(12, true, true);
    // Act
    let trace = render(&skill);
    // Assert
    assert_eq!(
        level_node(&trace),
        Some(((530 + 18, 108 + 18, 12, 12), "#00ff00".into()))
    );
}

#[test]
fn unmet_prerequisite_turns_the_level_white() {
    // Arrange
    let skill = skill(3, true, false);
    // Act
    let trace = render(&skill);
    // Assert: KmSkill.cpp:169-172.
    assert_eq!(
        level_node(&trace).map(|(_, color)| color),
        Some("#ffffff".into())
    );
}

#[test]
fn unlearned_skill_prints_no_level() {
    // Arrange
    let skill = skill(0, false, true);
    // Act
    let trace = render(&skill);
    // Assert: only `m_Active` skills reach the DrawText call.
    assert_eq!(level_node(&trace), None);
}

#[test]
fn hint_opens_30px_right_of_the_icon_and_flips_left_at_the_edge() {
    // Arrange
    let (left_icon, right_icon, width) = (530.0, 740.0, 120.0);
    // Act
    let (opened, flipped) = (
        super::hint::hint_x(left_icon, width),
        super::hint::hint_x(right_icon, width),
    );
    // Assert: KmSkill::DrawHint `X += m_X + 30`, else `X - 30 - W`.
    assert_eq!(opened, 560.0);
    assert_eq!(flipped, 620.0);
}
