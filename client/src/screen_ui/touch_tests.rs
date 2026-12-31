use super::*;

/// What the screen UI is told in three frames: a finger down, lifted, and
/// the frame after it.
#[test]
fn the_screen_ui_sees_the_finger_where_it_lifted_for_one_frame() {
    // Arrange
    let at = egui::pos2(300.0, 200.0);
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let touch = |phase| egui::Event::Touch {
        device_id: egui::TouchDeviceId(0),
        id: egui::TouchId(7),
        phase,
        pos: at,
        force: None,
    };
    let moved = egui::Event::PointerMoved(at);
    let gone = egui::Event::PointerGone;
    let down = vec![touch(egui::TouchPhase::Start), moved, button(true)];
    let up = vec![touch(egui::TouchPhase::End), button(false), gone.clone()];
    let mut app = App::new();
    app.add_systems(PreUpdate, finger_stays_for_its_click);
    let context = app.world_mut().spawn(EguiInput::default()).id();
    // Act
    let told = [&down, &up, &Vec::new(), &Vec::new()].map(|events| {
        app.world_mut()
            .get_mut::<EguiInput>(context)
            .unwrap()
            .events = events.clone();
        app.update();
        app.world()
            .get::<EguiInput>(context)
            .unwrap()
            .events
            .clone()
    });
    // Assert
    assert_eq!(told, [down, up[..2].to_vec(), vec![gone], Vec::new()]);
}

#[test]
fn a_mouse_that_leaves_the_page_is_gone_at_once() {
    // Arrange
    let mut app = App::new();
    app.add_systems(PreUpdate, finger_stays_for_its_click);
    let context = app.world_mut().spawn(EguiInput::default()).id();
    let events = vec![egui::Event::PointerGone];
    // Act
    app.world_mut()
        .get_mut::<EguiInput>(context)
        .unwrap()
        .events = events.clone();
    app.update();
    // Assert
    assert_eq!(
        app.world().get::<EguiInput>(context).unwrap().events,
        events
    );
}
