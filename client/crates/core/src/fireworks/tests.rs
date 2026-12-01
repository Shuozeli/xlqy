use super::scene::{burst, fly, rocket};
use super::*;
use crate::stage_clear::{StageCleared, BEAST_VALLEY, FINALE_MS, STAGE_MS, TOWER, WIND_TERRACE};

const STAGE_SECONDS: f32 = STAGE_MS as f32 / 1_000.0;
const FINALE_SECONDS: f32 = FINALE_MS as f32 / 1_000.0;

fn checkpoint(stage: u16) -> StageCleared {
    StageCleared {
        activity: WIND_TERRACE,
        stage,
        stages: 4,
        finished: false,
        title: format!("通过第{stage}个检查点（{stage}/4）"),
    }
}

fn finale() -> StageCleared {
    StageCleared { stage: 4, finished: true, title: "御风台通关！评分S".into(), ..checkpoint(4) }
}

/// Every clear the tests sweep: each activity, stages 1–12, stage and finale.
fn sweep() -> Vec<StageCleared> {
    let mut clears = Vec::new();
    for activity in [TOWER, BEAST_VALLEY, WIND_TERRACE] {
        for stage in 1..=12 {
            for finished in [false, true] {
                clears.push(StageCleared { activity, stage, finished, ..StageCleared::default() });
            }
        }
    }
    clears
}

/// Moments every 20 ms across the whole show.
fn moments(cleared: &StageCleared) -> Vec<f32> {
    (0..cleared.duration_ms() / 20).map(|step| step as f32 * 0.02).collect()
}

#[test]
fn a_stage_clear_starts_the_show_on_the_hud_clock() {
    // Arrange
    let mut player = FireworksPlayer::default();

    // Act
    player.receive([FireworksEvent::Cleared(checkpoint(2))], 10.0);

    // Assert
    assert_eq!(player.last(), Some((&checkpoint(2), 10.0)));
    let show = player.show(10.5).expect("playing");
    assert_eq!((show.cleared, show.elapsed), (&checkpoint(2), 0.5));
}

#[test]
fn a_new_clear_while_one_plays_restarts_the_show_with_its_title() {
    // Arrange
    let mut player = FireworksPlayer::default();
    player.receive([FireworksEvent::Cleared(checkpoint(3))], 10.0);

    // Act
    player.receive([FireworksEvent::Cleared(finale())], 11.0);

    // Assert
    let show = player.show(11.25).expect("restarted");
    assert_eq!((show.cleared.title.as_str(), show.elapsed), ("御风台通关！评分S", 0.25));
    assert!(player.show(11.0 + f64::from(FINALE_SECONDS) - 0.05).is_some(), "the finale plays its full length");
}

#[test]
fn the_last_of_several_queued_clears_wins() {
    // Arrange
    let mut player = FireworksPlayer::default();
    let events = [FireworksEvent::Cleared(checkpoint(1)), FireworksEvent::Cleared(checkpoint(2))];

    // Act
    player.receive(events, 3.0);

    // Assert
    assert_eq!(player.last(), Some((&checkpoint(2), 3.0)));
}

#[test]
fn a_session_reset_stops_the_show() {
    // Arrange
    let mut player = FireworksPlayer::default();
    player.receive([FireworksEvent::Cleared(checkpoint(1))], 5.0);

    // Act
    player.receive([FireworksEvent::Reset], 5.5);

    // Assert
    assert_eq!(player.last(), None);
    assert!(player.show(5.6).is_none());
}

#[test]
fn nothing_shows_before_the_start_or_once_the_duration_passed() {
    // Arrange
    let mut player = FireworksPlayer::default();
    player.receive([FireworksEvent::Cleared(checkpoint(1))], 20.0);
    let moments = [19.99, 20.0 + f64::from(STAGE_MS) / 1_000.0, 99.0];

    // Act
    let shows: Vec<bool> = moments.iter().map(|now| player.show(*now).is_some()).collect();

    // Assert
    assert_eq!(shows, [false, false, false]);
    assert!(FireworksPlayer::default().show(0.0).is_none());
}

#[test]
fn the_scene_is_empty_outside_the_show() {
    // Arrange
    let cleared = checkpoint(2);
    let moments = [-0.01, STAGE_SECONDS, STAGE_SECONDS + 1.0, f32::NAN];

    // Act
    let scenes: Vec<Scene> = moments.iter().map(|elapsed| scene(&cleared, *elapsed)).collect();

    // Assert
    assert!(scenes.iter().all(|scene| *scene == Scene::default()));
}

#[test]
fn a_stage_fires_four_or_five_rockets() {
    // Arrange
    let stages: Vec<StageCleared> = sweep().into_iter().filter(|cleared| !cleared.finished).collect();

    // Act
    let rockets: Vec<usize> = stages.iter().map(|cleared| layout(cleared).len()).collect();

    // Assert
    assert!(rockets.iter().all(|count| (4..=5).contains(count)), "{rockets:?}");
    assert!(rockets.contains(&4) && rockets.contains(&5), "both sizes occur: {rockets:?}");
}

#[test]
fn the_finale_bursts_more_rockets_than_a_stage() {
    // Arrange
    let (stage, finale) = (checkpoint(4), finale());

    // Act
    let bursts = (scene(&stage, STAGE_SECONDS - 0.01).bursts, scene(&finale, FINALE_SECONDS - 0.01).bursts);

    // Assert
    assert!(bursts.0 <= 5 && bursts.1 >= 10 && bursts.1 > bursts.0, "{bursts:?}");
}

#[test]
fn the_finale_fires_two_waves_of_bigger_rockets() {
    // Arrange
    let (stage, finale) = (layout(&checkpoint(4)), layout(&finale()));

    // Act
    let (first, second) = finale.split_at(5);

    // Assert
    assert_eq!(finale.len(), 10);
    let last_of_first = first.iter().map(|shell| shell.launch).fold(0.0, f32::max);
    assert!(second.iter().all(|shell| shell.launch > last_of_first + 0.5), "a pause between the waves");
    let biggest_stage = stage.iter().map(|shell| shell.speed).fold(0.0, f32::max);
    assert!(finale.iter().all(|shell| shell.speed > biggest_stage && shell.size > stage[0].size));
}

#[test]
fn every_burst_sprays_forty_to_eighty_sparks_in_festive_colours() {
    // Arrange
    let clears = sweep();

    // Act
    let shells: Vec<Shell> = clears.iter().flat_map(layout).collect();

    // Assert
    assert!(shells.iter().all(|shell| (40..=80).contains(&shell.sparks)));
    assert!(shells.iter().all(|shell| shell.colors[0] != shell.colors[1]));
    assert!(shells.iter().all(|shell| shell.colors.iter().all(|color| usize::from(*color) < PALETTE.len())));
}

#[test]
fn rockets_rise_from_the_lower_screen_and_burst_on_it() {
    // Arrange
    let clears = sweep();

    // Act
    let shells: Vec<Shell> = clears.iter().flat_map(layout).collect();

    // Assert
    for shell in shells {
        assert!(shell.from.1 > HEIGHT * 0.8 && shell.burst.1 < HEIGHT * 0.5, "{shell:?}");
        assert!((0.0..WIDTH).contains(&shell.burst.0) && (0.0..WIDTH).contains(&shell.from.0), "{shell:?}");
    }
}

#[test]
fn the_same_clear_and_moment_give_the_same_frame() {
    // Arrange
    let (first, second) = (finale(), finale());

    // Act
    let frames = (scene(&first, 1.234), scene(&second, 1.234));

    // Assert
    assert!(!frames.0.sparks.is_empty());
    assert_eq!(frames.0, frames.1);
}

#[test]
fn different_stages_lay_out_different_shows() {
    // Arrange
    let stages = [checkpoint(1), checkpoint(2), StageCleared { activity: TOWER, ..checkpoint(1) }];

    // Act
    let layouts: Vec<Vec<Shell>> = stages.iter().map(layout).collect();

    // Assert
    assert_ne!(layouts[0], layouts[1]);
    assert_ne!(layouts[0], layouts[2]);
}

#[test]
fn the_title_does_not_change_the_layout() {
    // Arrange
    let renamed = StageCleared { title: "another banner".into(), ..checkpoint(2) };

    // Act
    let layouts = (layout(&checkpoint(2)), layout(&renamed));

    // Assert
    assert_eq!(layouts.0, layouts.1);
}

#[test]
fn a_rocket_climbs_with_a_fading_trail_before_it_bursts() {
    // Arrange
    let shell = layout(&checkpoint(1))[0];
    let mut sparks = Vec::new();

    // Act
    rocket(&shell, shell.launch + shell.rise * 0.5, &mut sparks);

    // Assert
    let (head, trail) = sparks.split_last().expect("rocket head");
    assert!(head.at.1 < shell.from.1 && head.at.1 > shell.burst.1, "{head:?}");
    assert!(head.tail.1 > head.at.1, "the streak trails below a climbing head");
    assert_eq!(trail.len(), 5);
    assert!(trail.iter().all(|dot| dot.at.1 > head.at.1 && dot.alpha < head.alpha));
    assert!(trail.windows(2).all(|pair| pair[0].alpha < pair[1].alpha), "older dots are fainter");
}

/// Mean distance from the burst point, mean opacity, and whether any spark
/// is still white-hot, for one burst `age` seconds old.
fn burst_at(shell: &Shell, age: f32) -> (Scene, f32, f32, bool) {
    let mut frame = Scene::default();
    burst(shell, age, &mut frame);
    let count = frame.sparks.len() as f32;
    let reach = frame.sparks.iter().map(|spark| (spark.at.0 - shell.burst.0).hypot(spark.at.1 - shell.burst.1)).sum::<f32>();
    let alpha = frame.sparks.iter().map(|spark| spark.alpha).sum::<f32>();
    let hot = frame.sparks.iter().any(|spark| spark.heat > 0.0);
    (frame, reach / count, alpha / count, hot)
}

#[test]
fn a_fresh_burst_flashes_white_hot_at_its_burst_point() {
    // Arrange
    let shell = layout(&checkpoint(1))[0];

    // Act
    let (frame, _, _, hot) = burst_at(&shell, 0.02);

    // Assert
    assert_eq!(frame.flashes.len(), 1);
    assert_eq!(frame.flashes[0].at, shell.burst);
    assert_eq!(frame.sparks.len(), usize::from(shell.sparks));
    assert!(hot);
}

#[test]
fn burst_sparks_spread_out_fade_and_cool_as_they_age() {
    // Arrange
    let shell = layout(&checkpoint(1))[0];
    let (_, fresh_reach, fresh_alpha, _) = burst_at(&shell, 0.02);

    // Act
    let (later, late_reach, late_alpha, late_hot) = burst_at(&shell, shell.life * 0.7);

    // Assert
    assert!(later.flashes.is_empty());
    assert!(late_reach > fresh_reach * 3.0, "{fresh_reach} -> {late_reach}");
    assert!(late_alpha < fresh_alpha * 0.6, "{fresh_alpha} -> {late_alpha}");
    assert!(!late_hot);
}

#[test]
fn late_sparks_twinkle() {
    // Arrange
    let shell = layout(&checkpoint(1))[0];
    let ages = [shell.life * 0.6, shell.life * 0.6 + 0.05];

    // Act
    let alphas: Vec<Vec<f32>> = ages
        .iter()
        .map(|age| burst_at(&shell, *age).0.sparks.iter().map(|spark| spark.alpha).collect())
        .collect();

    // Assert: a plain fade only dims; a twinkle also brightens some sparks.
    let brighter = alphas[0].iter().zip(&alphas[1]).filter(|(before, after)| after > before).count();
    assert!(brighter > 0);
}

#[test]
fn sparks_slow_down_under_drag_and_fall_under_gravity() {
    // Arrange
    let (from, sideways) = ((400.0, 200.0), (150.0, 0.0));

    // Act
    let (early, before, after) = (fly(from, sideways, 0.2), fly(from, sideways, 0.6), fly(from, sideways, 0.8));

    // Assert
    let first_steps = early.0 - from.0;
    let later_steps = after.0 - before.0;
    assert!(later_steps < first_steps * 0.5, "{first_steps} then {later_steps}");
    assert!(after.1 > before.1 && before.1 > from.1, "falls a little");
}

#[test]
fn every_spark_is_gone_before_the_show_ends() {
    // Arrange
    let clears = sweep();

    // Act
    let last_frames: Vec<Scene> =
        clears.iter().map(|cleared| scene(cleared, cleared.duration_ms() as f32 / 1_000.0 - 0.01)).collect();

    // Assert
    assert!(last_frames.iter().all(|frame| frame.sparks.is_empty() && frame.flashes.is_empty()));
}

#[test]
fn a_show_never_holds_more_than_a_few_hundred_particles() {
    // Arrange
    let clears = sweep();

    // Act
    let busiest = clears
        .iter()
        .flat_map(|cleared| moments(cleared).into_iter().map(move |at| scene(cleared, at)))
        .map(|frame| frame.sparks.len() + frame.flashes.len())
        .max();

    // Assert
    assert!(busiest.is_some_and(|count| count <= 400), "{busiest:?}");
}

#[test]
fn the_banner_fades_in_holds_and_fades_out() {
    // Arrange
    let cleared = checkpoint(1);
    let moments = [0.0, 0.1, 1.0, STAGE_SECONDS - 0.1, STAGE_SECONDS];

    // Act
    let alphas: Vec<f32> = moments.iter().map(|at| banner_alpha(&cleared, *at)).collect();

    // Assert
    assert_eq!((alphas[0], alphas[2], alphas[4]), (0.0, 1.0, 0.0));
    assert!(alphas[1] > 0.0 && alphas[1] < 1.0 && alphas[3] > 0.0 && alphas[3] < 1.0, "{alphas:?}");
    assert_eq!(scene(&cleared, 1.0).banner, 1.0);
}

#[test]
fn sparks_stay_in_the_unit_ranges_a_renderer_expects() {
    // Arrange
    let clears = sweep();

    // Act
    let bad = clears
        .iter()
        .flat_map(|cleared| moments(cleared).into_iter().flat_map(move |at| scene(cleared, at).sparks))
        .filter(|spark| {
            let unit = 0.0..=1.0;
            !(unit.contains(&spark.alpha) && unit.contains(&spark.glow) && unit.contains(&spark.heat))
                || spark.radius <= 0.0
                || !(spark.at.0.is_finite() && spark.at.1.is_finite())
        })
        .count();

    // Assert
    assert_eq!(bad, 0);
}
