use super::*;

fn wants() -> FrameWants {
    let mut wants = FrameWants::default();
    wants.look_at(Vec2::new(1000.0, 1000.0), Vec2::new(400.0, 300.0));
    wants
}

fn clip(frames: &[&str]) -> Vec<String> {
    frames.iter().map(|frame| (*frame).to_owned()).collect()
}

fn want(wants: &FrameWants, url: &str) -> Option<Want> {
    wants.urls.get(url).copied()
}

#[test]
fn actors_are_ranked_by_the_world_view_and_its_margin() {
    // Arrange
    let wants = wants();

    // Act
    let seen = [(1000.0, 1000.0), (1590.0, 1000.0), (1610.0, 1000.0)]
        .map(|(x, y)| wants.viewed("npc", Vec2::new(x, y)));

    // Assert
    assert_eq!(seen, [Viewed::OnScreen, Viewed::OnScreen, Viewed::OffScreen]);
    assert_eq!(wants.viewed("player.local", Vec2::ZERO), Viewed::LocalPlayer);
}

#[test]
fn a_blank_actor_waits_for_one_frame_while_its_clip_plays_on() {
    // Arrange
    let mut wants = wants();
    let first = wants.missing("npc", "f0", false, &clip(&["f2", "f1", "f0"]), Viewed::OnScreen);

    // Act: the next animation step asks for f1.
    wants.urls.clear();
    let second = wants.missing("npc", "f1", false, &clip(&["f0", "f2", "f1"]), Viewed::OnScreen);

    // Assert
    assert_eq!((first.as_deref(), second.as_deref()), (Some("f0"), Some("f0")));
    assert_eq!(want(&wants, "f0"), Some(Want::Now));
    assert_eq!((want(&wants, "f1"), want(&wants, "f2")), (Some(Want::Clip), Some(Want::Clip)));
}

#[test]
fn a_blank_monster_waits_for_a_frame_of_its_clip_not_for_its_whole_sheet() {
    // Arrange
    let mut wants = wants();

    // Act
    let first = wants.missing("enemy", "sheet", false, &clip(&["f1", "f0"]), Viewed::OnScreen);

    // Assert
    assert_eq!(first.as_deref(), Some("f0"));
    assert_eq!((want(&wants, "f0"), want(&wants, "sheet")), (Some(Want::Now), Some(Want::Sheet)));
}

#[test]
fn a_turned_blank_actor_waits_for_a_frame_of_its_new_clip() {
    // Arrange
    let mut wants = wants();
    wants.missing("npc", "east-0", false, &clip(&["east-1", "east-0"]), Viewed::OnScreen);

    // Act
    let frame = wants.missing("npc", "west-0", false, &clip(&["west-1", "west-0"]), Viewed::OnScreen);

    // Assert
    assert_eq!(frame.as_deref(), Some("west-0"));
}

#[test]
fn an_actor_drawn_with_an_earlier_frame_yields_to_blank_ones() {
    // Arrange
    let mut wants = wants();

    // Act
    let frame = wants.missing("npc", "f1", true, &clip(&["f0", "f1"]), Viewed::OnScreen);

    // Assert
    assert_eq!(frame, None);
    assert_eq!(want(&wants, "f1"), Some(Want::Clip));
}

#[test]
fn the_local_players_missing_frames_are_always_needed_now() {
    // Arrange
    let mut wants = wants();

    // Act
    wants.missing("player", "run-1", true, &clip(&["run-0", "run-1"]), Viewed::LocalPlayer);

    // Assert
    assert_eq!((want(&wants, "run-0"), want(&wants, "run-1")), (Some(Want::Now), Some(Want::Now)));
}

#[test]
fn an_actor_out_of_view_asks_for_one_frame_after_those_on_screen() {
    // Arrange
    let mut wants = wants();

    // Act
    let frame = wants.missing("far", "sheet", false, &clip(&["f1", "f0"]), Viewed::OffScreen);

    // Assert
    assert_eq!(frame.as_deref(), Some("f0"));
    assert_eq!((want(&wants, "f0"), want(&wants, "f1")), (Some(Want::Nearby), None));
    assert_eq!(want(&wants, "sheet"), None);
}
