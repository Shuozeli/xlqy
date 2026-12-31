//! `KmMenu::Update` (Menu.cpp:326-335) writes `眩晕/定身/变速 N秒` into the
//! 人物状态 label `m_Exp.Init(119, 3, 55, 12)` (centred), keeping the colour
//! of the base status text, which is white while `m_OnlineTime == 0`.
use super::*;
use xlqy_testkit::{UiPaintTrace, UiRenderNode};

fn render_state(control: &xlqy_core::ControlClock) -> UiRenderNode {
    let context = egui::Context::default();
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let mut world = crate::ui::WorldSnapshot::default();
    world.char.name = "hero".into();
    let location = location::project(&world, &Default::default(), 0);
    let mut trace = UiRenderTree::default();
    let _ = context.run_ui(Default::default(), |ui| {
        draw(
            ui.ctx(),
            plane,
            &world,
            &Default::default(),
            &Default::default(),
            0.0,
            &Default::default(),
            &location,
            control,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut trace,
        );
    });
    trace
        .nodes
        .into_iter()
        .find(|node| node.id == "hud.top.state")
        .expect("status label")
}

fn text_of(node: &UiRenderNode) -> (String, String) {
    node.paint
        .iter()
        .find_map(|paint| match paint {
            UiPaintTrace::Text { value, color, .. } => Some((value.clone(), color.clone())),
            _ => None,
        })
        .expect("text paint")
}

fn clock(timers: xlqy_core::ControlTimers, elapsed: f64) -> xlqy_core::ControlClock {
    let mut clock = xlqy_core::ControlClock::default();
    clock.observe(timers, 100.0);
    clock.observe(timers, 100.0 + elapsed);
    clock
}

#[test]
fn root_replaces_the_status_label_with_its_countdown() {
    // Arrange
    let control = clock(
        xlqy_core::ControlTimers {
            fixup_seconds: 3,
            ..Default::default()
        },
        0.0,
    );

    // Act
    let node = render_state(&control);

    // Assert
    let rect = node.rect.expect("label rect");
    assert_eq!((rect.x, rect.y, rect.width, rect.height), (11_900, 300, 5_500, 1_200));
    assert_eq!(text_of(&node), ("定身 3秒".into(), "ui.text".into()));
}

#[test]
fn stun_takes_priority_over_root_and_speed() {
    // Arrange
    let control = clock(
        xlqy_core::ControlTimers {
            speed_seconds: 6,
            fixup_seconds: 4,
            faint_seconds: 2,
            ..Default::default()
        },
        0.5,
    );

    // Act
    let node = render_state(&control);

    // Assert
    assert_eq!(text_of(&node).0, "眩晕 1秒");
}

#[test]
fn expired_root_restores_the_base_status_text() {
    // Arrange
    let control = clock(
        xlqy_core::ControlTimers {
            fixup_seconds: 2,
            ..Default::default()
        },
        2.0,
    );

    // Act
    let node = render_state(&control);

    // Assert
    assert_eq!(text_of(&node).0, "正常");
}

#[test]
fn the_label_says_slowed_or_sped_up() {
    for (speed_change, expected) in [(-1, "减速 3秒"), (1, "加速 3秒")] {
        // Arrange
        let timers = xlqy_core::ControlTimers {
            speed_seconds: 3,
            speed_change,
            ..Default::default()
        };

        // Act
        let node = render_state(&clock(timers, 0.0));

        // Assert
        assert_eq!(text_of(&node), (expected.into(), "ui.text".into()));
    }
}
