use bevy::app::AppLabel;
use bevy::ecs::schedule::ScheduleLabel;

use super::render_gate::{install_on, SkipFrame};
use super::*;

#[derive(Resource, Default)]
struct Ran(Vec<&'static str>);

fn settled(hidden: bool) -> WindowIdle {
    let mut idle = WindowIdle {
        hidden: false,
        drawn_updates: WARM_UP_UPDATES,
    };
    idle.begin_update(hidden);
    idle
}

#[test]
fn a_shown_window_draws_and_sounds() {
    // Arrange
    let mut idle = settled(true);

    // Act
    idle.begin_update(false);

    // Assert
    assert_eq!((idle.draws(), idle.silent()), (true, false));
}

#[test]
fn a_hidden_window_neither_draws_nor_sounds() {
    // Arrange
    let mut idle = settled(false);

    // Act
    idle.begin_update(true);

    // Assert
    assert_eq!((idle.draws(), idle.silent()), (false, true));
}

#[test]
fn a_window_that_starts_minimised_is_silent_and_warms_up_first() {
    // Arrange
    let mut idle = WindowIdle::default();
    let mut drawn = 0;

    // Act
    for _ in 0..WARM_UP_UPDATES * 2 {
        idle.begin_update(true);
        assert!(idle.silent());
        drawn += u32::from(idle.draws());
    }

    // Assert
    assert!(
        drawn >= WARM_UP_UPDATES - 1 && drawn <= WARM_UP_UPDATES,
        "{drawn}"
    );
    assert!(!idle.draws());
}

#[test]
fn systems_pick_the_drawn_or_the_undrawn_side() {
    // Arrange
    let mut app = App::new();
    app.init_resource::<Ran>().add_systems(
        Update,
        (
            (|mut ran: ResMut<Ran>| ran.0.push("picture")).run_if(drawn),
            (|mut ran: ResMut<Ran>| ran.0.push("logic")),
            (|mut ran: ResMut<Ran>| ran.0.push("unseen")).run_if(undrawn),
        )
            .chain(),
    );

    // Act
    app.insert_resource(settled(false)).update();
    app.insert_resource(settled(true)).update();

    // Assert
    assert_eq!(
        app.world().resource::<Ran>().0,
        ["picture", "logic", "logic", "unseen"]
    );
}

#[derive(AppLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct Picture;

#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct Submit;

/// A main app with a stand-in render sub-app that counts its two halves.
fn app_with_renderer() -> App {
    #[derive(Resource)]
    struct Extracted;
    let mut render = SubApp::new();
    render
        .init_resource::<Ran>()
        .add_systems(Submit, |mut ran: ResMut<Ran>| ran.0.push("submit"))
        .set_extract(|main, render| {
            main.insert_resource(Extracted);
            render.resource_mut::<Ran>().0.push("extract");
        });
    render.update_schedule = Some(Submit.intern());
    let mut app = App::new();
    app.insert_sub_app(Picture, render);
    install_on(&mut app, Picture);
    app
}

#[test]
fn a_drawn_update_extracts_and_submits() {
    // Arrange
    let mut app = app_with_renderer();
    app.insert_resource(settled(false));

    // Act
    app.update();

    // Assert
    let render = app.sub_app(Picture).world();
    assert_eq!(render.resource::<Ran>().0, ["extract", "submit"]);
    assert!(!render.resource::<SkipFrame>().0);
}

#[test]
fn a_hidden_update_submits_nothing_and_still_sends_the_clock() {
    // Arrange
    let mut app = app_with_renderer();
    let (sender, receiver) = bevy::time::create_time_channels();
    app.sub_app_mut(Picture).insert_resource(sender);
    app.insert_resource(settled(true));

    // Act
    app.update();

    // Assert
    assert!(app.sub_app(Picture).world().resource::<Ran>().0.is_empty());
    assert!(receiver.0.try_recv().is_ok());
}

#[test]
fn a_restored_window_draws_its_first_update() {
    // Arrange
    let mut app = app_with_renderer();
    app.insert_resource(settled(true));
    app.update();

    // Act
    app.insert_resource(settled(false)).update();

    // Assert
    let render = app.sub_app(Picture).world();
    assert_eq!(render.resource::<Ran>().0, ["extract", "submit"]);
}

#[test]
fn images_that_load_meanwhile_are_announced_once_the_window_is_back() {
    // Arrange
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Image>();
    gate_engine_sets(&mut app);
    app.insert_resource(settled(true));
    let image = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::default());
    let mut events = bevy::ecs::message::MessageCursor::<AssetEvent<Image>>::default();
    for _ in 0..5 {
        app.update();
    }
    let hidden = events
        .read(app.world().resource::<Messages<AssetEvent<Image>>>())
        .count();

    // Act
    app.insert_resource(settled(false)).update();

    // Assert
    let added = events
        .read(app.world().resource::<Messages<AssetEvent<Image>>>())
        .filter(|event| event.is_added(&image))
        .count();
    assert_eq!((hidden, added), (0, 1));
}
