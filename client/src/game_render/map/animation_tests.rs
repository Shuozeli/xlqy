use super::*;

fn object(x: i32, y: i32, frame_count: u16, frame_interval: i32) -> MapSceneObject {
    MapSceneObject {
        sprite: "/png/source/image/动画/光线/001_f000.png".into(),
        x,
        y,
        x1: x - 100,
        y1: y - 100,
        x2: x + 100,
        y2: y + 100,
        frame_count,
        frame_interval,
        ..Default::default()
    }
}

fn primed() -> ObjectClock {
    ObjectClock {
        primed: true,
        ..Default::default()
    }
}

fn window_at(x: i32, y: i32) -> Window {
    Window::new(IVec2::new(x, y), Vec2::new(12_800.0, 9_600.0))
}

#[test]
fn next_frame_advances_once_every_interval_plus_two_ticks() {
    // Arrange: `m_Timer++ > m_Interval` with the source default 间隔=1.
    let mut clock = ObjectClock::default();

    // Act
    let frames = (0..7)
        .map(|_| {
            next_frame(&mut clock, 3, 1);
            clock.frame
        })
        .collect::<Vec<_>>();

    // Assert
    assert_eq!(frames, vec![0, 0, 1, 1, 1, 2, 2]);
}

#[test]
fn next_frame_wraps_after_the_last_frame() {
    // Arrange
    let mut clock = ObjectClock {
        timer: 2,
        frame: 2,
        primed: true,
    };

    // Act
    next_frame(&mut clock, 3, 1);

    // Assert
    assert_eq!((clock.frame, clock.timer), (0, 0));
}

#[test]
fn objects_never_drawn_on_canvas_do_not_animate() {
    // Arrange: `m_DirFrm` is still 1 until the first `SetRect`.
    let objects = [object(400, 300, 20, 0)];
    let mut clocks = [ObjectClock::default()];

    // Act
    for _ in 0..10 {
        activate(&objects, &mut clocks, window_at(0, 0));
    }

    // Assert
    assert_eq!(clocks[0].frame, 0);
}

#[test]
fn objects_outside_the_activation_window_keep_their_frame() {
    // Arrange: anchor tile 20 columns right of a canvas at the map origin;
    // `KmObjList::Activate` covers columns -5..11.
    let objects = [object(20 * 128, 300, 20, 0)];
    let mut clocks = [primed()];

    // Act
    for _ in 0..10 {
        activate(&objects, &mut clocks, window_at(0, 0));
    }

    // Assert
    assert_eq!(clocks[0].frame, 0);
}

#[test]
fn activation_window_reaches_fifteen_rows_below_the_canvas() {
    // Arrange: canvas rows 0..9, window rows -6..24 (exclusive).
    let inside = [object(400, 23 * 64, 20, 0)];
    let outside = [object(400, 24 * 64, 20, 0)];
    let (mut inside_clock, mut outside_clock) = ([primed()], [primed()]);

    // Act
    for _ in 0..2 {
        activate(&inside, &mut inside_clock, window_at(0, 0));
        activate(&outside, &mut outside_clock, window_at(0, 0));
    }

    // Assert
    assert_eq!((inside_clock[0].frame, outside_clock[0].frame), (1, 0));
}

#[test]
fn static_objects_never_change_frame() {
    // Arrange
    let objects = [object(400, 300, 1, 0)];
    let mut clocks = [primed()];

    // Act
    for _ in 0..10 {
        activate(&objects, &mut clocks, window_at(0, 0));
    }

    // Assert
    assert_eq!(clocks[0].frame, 0);
}

#[test]
fn prime_marks_only_objects_whose_rectangle_meets_the_canvas() {
    // Arrange
    let objects = [object(400, 300, 20, 1), object(2_000, 300, 20, 1)];
    let mut clocks = [ObjectClock::default(); 2];

    // Act
    prime(&objects, &mut clocks, window_at(0, 0));

    // Assert
    assert_eq!((clocks[0].primed, clocks[1].primed), (true, false));
}

#[test]
fn advance_runs_one_activation_per_forty_millisecond_tick() {
    // Arrange
    let grid = crate::MapGrid {
        loaded_for: "试炼幻境".into(),
        obj_scene: vec![object(400, 300, 20, 0)],
        ..Default::default()
    };
    let mut animation = MapObjectAnimation::default();
    animation.advance(&grid, window_at(0, 0), 0.0);

    // Act: 0 > 0 is false on the first tick, true on the second.
    animation.advance(&grid, window_at(0, 0), 0.081);

    // Assert
    assert_eq!(animation.frame(false, 0), 1);
}

#[test]
fn a_new_map_resets_every_object_clock() {
    // Arrange
    let mut grid = crate::MapGrid {
        loaded_for: "试炼幻境".into(),
        obj_scene: vec![object(400, 300, 20, 0)],
        ..Default::default()
    };
    let mut animation = MapObjectAnimation::default();
    animation.advance(&grid, window_at(0, 0), 0.0);
    animation.advance(&grid, window_at(0, 0), 0.2);
    grid.loaded_for = "七星洞二层".into();

    // Act
    animation.advance(&grid, window_at(0, 0), 0.0);

    // Assert
    assert_eq!(animation.frame(false, 0), 0);
}

#[test]
fn frame_sprite_requires_the_exported_first_frame_suffix() {
    // Arrange
    let sprite = "/png/source/magic/儒家/火系/炼火连绵_f000.png";

    // Act
    let frame = frame_sprite(sprite, 13);

    // Assert
    assert_eq!(
        frame.as_deref(),
        Some("/png/source/magic/儒家/火系/炼火连绵_f013.png")
    );
    assert_eq!(frame_sprite("/png/source/image/tree.png", 1), None);
}
