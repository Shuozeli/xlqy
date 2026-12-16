//! 自动强化 panel beside the 生活技能 window (owner request 2026-11-23).
//!
//! Shown once the 欧冶子 强化 prompt opened the window and exactly one
//! equipment sits in the box. Its buttons only emit typed UI events; the
//! steps themselves are the normal server 强化 requests
//! (`xlqy_core::auto_enhance`).

use bevy_egui::egui::{self, Align2};
use xlqy_core::auto_enhance::{box_item, target_cap, AutoEnhanceState, AutoEnhanceUiEvent};
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, Capsule, Place};
use crate::screen_ui::root::SourcePlane;
use crate::ui::UiEvent;

const ID: &str = "auto-enhance";

/// Source-plane rectangle right of the 生活技能 window (0, 18, 309, 376).
pub(crate) const PANEL: (f32, f32, f32, f32) = (312.0, 18.0, 186.0, 150.0);

/// The panel in the 活动中心 glass style (`screen_ui::glass`); it has its own
/// header × close button and also closes automatically when 生活技能 closes.
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    state: &AutoEnhanceState,
    craft: &[crate::ui::ItemInstance],
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    if !state.available {
        return;
    }
    let Some(item) = box_item(craft) else {
        return;
    };
    let plane = plane.place_window(PANEL);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let rect = frame.rect(PANEL.0, PANEL.1, PANEL.2, PANEL.3);
    egui::Area::new("xlqy.screen.auto-enhance".into())
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(context, |ui| {
            ui.set_min_size(rect.size());
            frame.claim_surface(ui, ID, rect);
            frame.record(ID, "window.LifeSkill", UiNodeKind::Panel, PANEL, Vec::new(), None);
            glass::paint_sheet(ui, &frame, PANEL);
            draw_inside(ui, &mut frame, state, item);
        });
}

fn draw_inside(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, state: &AutoEnhanceState, item: &crate::ui::ItemInstance) {
    let (x, y, w, h) = PANEL;
    let (left, inner) = (x + 12.0, w - 24.0);
    let event = UiEvent::AutoEnhance;
    glass::label(ui, frame, (left, y + 8.0, inner - 24.0, 18.0), xlqy_core::tr!("自动强化"), 12.0, theme::LABEL);
    let close_place = Place { parent: ID, id: "auto-enhance.close", src: (x + w - 28.0, y + 6.0, 20.0, 20.0) };
    glass::close_button(ui, frame, close_place, event(AutoEnhanceUiEvent::Close));
    let current = xlqy_core::tr!("{} 当前 +{}", item.name, item.enchant);
    glass::label(ui, frame, (left, y + 26.0, inner, 14.0), &current, 9.5, theme::LABEL_2);

    let running = state.run.is_some();
    let target = state.target_star;
    glass::label(ui, frame, (left, y + 46.0, 40.0, 24.0), xlqy_core::tr!("目标"), 10.0, theme::LABEL);
    let star = format!("+{target}");
    glass::text(ui, frame, (left + 82.0, y + 46.0, 36.0, 24.0), (&star, 11.0, theme::IOS_ORANGE), Align2::CENTER_CENTER);
    let steps = [
        ("auto-enhance.target.minus", "-", !running && target > 0, target.saturating_sub(1), left + 46.0),
        ("auto-enhance.target.plus", "+", !running && target < target_cap(item), target.saturating_add(1), left + 118.0),
    ];
    for (id, glyph, enabled, next, at) in steps {
        let place = Place { parent: ID, id, src: (at, y + 46.0, 36.0, 24.0) };
        let set = event(AutoEnhanceUiEvent::SetTarget(next));
        glass::capsule_button(ui, frame, place, (glyph, "auto-enhance.target", Capsule::Neutral), enabled, set);
    }

    let status = (left, y + 76.0, inner, 28.0);
    let button = Place { parent: ID, id: "auto-enhance.start", src: (left, y + h - 36.0, inner, 26.0) };
    if let Some(run) = &state.run {
        let progress = xlqy_core::tr!(
            "进行中：第{}次  成功{}次  宝石{}颗",
            run.attempts + u32::from(run.awaiting_since_ms.is_some()),
            run.successes,
            run.gems_used
        );
        glass::paragraph(ui, frame, status, (&progress, 9.0, theme::IOS_GREEN));
        let stop = Place { id: "auto-enhance.stop", ..button };
        let label = (xlqy_core::tr!("停止"), "auto-enhance.action", Capsule::Neutral);
        glass::capsule_button(ui, frame, stop, label, true, event(AutoEnhanceUiEvent::Stop));
    } else {
        if let Some(summary) = &state.summary {
            glass::paragraph(ui, frame, status, (summary, 9.0, theme::LABEL_2));
        }
        let can_start = item.enchant < i64::from(target);
        let label = (xlqy_core::tr!("开始自动强化"), "auto-enhance.action", Capsule::Primary);
        glass::capsule_button(ui, frame, button, label, can_start, event(AutoEnhanceUiEvent::Start));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(state: &AutoEnhanceState, craft: &[crate::ui::ItemInstance], click: bool) -> (Vec<egui::Rect>, Vec<UiEvent>) {
        let context = egui::Context::default();
        context.set_fonts(crate::screen_ui::fonts::definitions());
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let plane = SourcePlane::from_viewport(bounds);
        let mut rects = Vec::new();
        let mut events = Vec::new();
        let frame = |pointer: Vec<egui::Event>, rects: &mut Vec<egui::Rect>, events: &mut Vec<UiEvent>| {
            rects.clear();
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events: pointer,
                    ..Default::default()
                },
                |ui| draw(ui.ctx(), plane, state, craft, rects, events, &mut UiRenderTree::default()),
            );
            output
        };
        frame(Vec::new(), &mut rects, &mut events);
        frame(Vec::new(), &mut rects, &mut events);
        if click {
            // The start button is the last widget: find it by its label.
            let button = context
                .memory(|memory| memory.area_rect(egui::Id::new("xlqy.screen.auto-enhance")))
                .expect("panel area");
            let pos = egui::pos2(button.left() + 40.0, button.bottom() - 20.0);
            for pressed in [true, false] {
                frame(
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ],
                    &mut rects,
                    &mut events,
                );
            }
        }
        (rects, events)
    }

    fn armor(star: i64) -> Vec<crate::ui::ItemInstance> {
        vec![crate::ui::ItemInstance {
            name: "暗龙冠".into(),
            enchant: star,
            equippable: true,
            ..Default::default()
        }]
    }

    #[test]
    fn the_panel_waits_for_the_ouyezi_prompt() {
        // Arrange
        let state = AutoEnhanceState::default();

        // Act
        let (rects, events) = run(&state, &armor(0), false);

        // Assert
        assert!(rects.is_empty());
        assert!(events.is_empty());
    }

    #[test]
    fn the_offered_panel_claims_its_rect_and_start_emits_the_typed_event() {
        // Arrange
        let mut state = AutoEnhanceState::default();
        state.offer(&armor(2));

        // Act
        let (rects, events) = run(&state, &armor(2), true);

        // Assert
        assert_eq!(state.target_star, 3);
        assert_eq!(rects.first(), Some(&egui::Rect::from_min_size(egui::pos2(312.0, 18.0), egui::vec2(186.0, 150.0))));
        assert!(matches!(
            events.as_slice(),
            [UiEvent::AutoEnhance(AutoEnhanceUiEvent::Start)]
        ));
    }

    #[test]
    fn the_trace_names_only_the_controls_drawn_where_the_pointer_presses_them() {
        // Arrange
        let mut state = AutoEnhanceState::default();
        state.offer(&armor(0));
        let context = egui::Context::default();
        context.set_fonts(crate::screen_ui::fonts::definitions());
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let plane = SourcePlane::from_viewport(bounds);
        let mut tree = UiRenderTree::default();

        // Act
        for _ in 0..2 {
            tree = UiRenderTree::default();
            let _ = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ui| draw(ui.ctx(), plane, &state, &armor(0), &mut Vec::new(), &mut Vec::new(), &mut tree),
            );
        }

        // Assert
        let ids: Vec<&str> = tree.nodes.iter().map(|node| node.id.as_str()).collect();
        assert!(ids.contains(&"auto-enhance"), "{ids:?}");
        assert!(ids.contains(&"auto-enhance.start"), "{ids:?}");
        assert!(!ids.contains(&"auto-enhance.stop"), "{ids:?}");
        let start = tree
            .nodes
            .iter()
            .find(|node| node.id == "auto-enhance.start")
            .and_then(|node| node.rect)
            .expect("start rect");
        let panel = PANEL;
        let centre_x = (start.x + start.width / 2) as f32 / 100.0;
        let centre_y = (start.y + start.height / 2) as f32 / 100.0;
        assert!(centre_x > panel.0 && centre_x < panel.0 + panel.2, "{start:?}");
        assert!(centre_y > panel.1 && centre_y < panel.1 + panel.3, "{start:?}");
    }

    #[test]
    fn the_trace_is_empty_before_the_ouyezi_prompt() {
        // Arrange
        let context = egui::Context::default();
        let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        ));
        let mut tree = UiRenderTree::default();

        // Act
        let _ = context.run_ui(egui::RawInput::default(), |ui| {
            draw(ui.ctx(), plane, &AutoEnhanceState::default(), &armor(0), &mut Vec::new(), &mut Vec::new(), &mut tree);
        });

        // Assert
        assert!(tree.nodes.is_empty());
    }

    #[test]
    fn close_button_is_traced_and_emits_close_event() {
        // Arrange
        let mut state = AutoEnhanceState::default();
        state.offer(&armor(0));
        let context = egui::Context::default();
        context.set_fonts(crate::screen_ui::fonts::definitions());
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let plane = SourcePlane::from_viewport(bounds);
        let mut tree = UiRenderTree::default();
        let mut events = Vec::new();
        for _ in 0..2 {
            tree = UiRenderTree::default();
            let _ = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ui| draw(ui.ctx(), plane, &state, &armor(0), &mut Vec::new(), &mut events, &mut tree),
            );
        }
        let close = tree
            .nodes
            .iter()
            .find(|node| node.id == "auto-enhance.close")
            .and_then(|node| node.rect)
            .expect("close button rect");
        let at = egui::pos2(
            (close.x + close.width / 2) as f32 / 100.0,
            (close.y + close.height / 2) as f32 / 100.0,
        );
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };

        // Act
        for pointer in [vec![egui::Event::PointerMoved(at)], vec![press(true)], vec![press(false)]] {
            events.clear();
            let _ = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    events: pointer,
                    ..Default::default()
                },
                |ui| draw(ui.ctx(), plane, &state, &armor(0), &mut Vec::new(), &mut events, &mut UiRenderTree::default()),
            );
        }

        // Assert
        assert!(matches!(
            events.as_slice(),
            [UiEvent::AutoEnhance(AutoEnhanceUiEvent::Close)]
        ));
    }
}
