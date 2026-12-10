use super::*;
use xlqy3_shared::pet_mount::Trial;

fn traveller() -> PlayerState {
    PlayerState {
        name: "试炼者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "杭州城".into(),
            x: 1_300,
            y: 1_400,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 60,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 100,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 100,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

#[tokio::test]
async fn hub_trial_key_enters_the_trial_with_the_picked_difficulty() {
    // Arrange
    let world: SharedWorld = crate::world::share(crate::pet_mount::trials_tests::world());
    let mut player = traveller();

    // Act
    let outcome = open_remote(&mut player, &world, "trial:wind_terrace:1").await;

    // Assert
    assert_eq!(
        outcome.tower,
        Some(TowerAction::Trial(Trial::WindTerrace, 1))
    );
    assert!(outcome.frames.is_empty());
    assert!(world
        .lease()
        .await
        .ambassador_dialogues
        .contains_key("试炼者"));
}

#[tokio::test]
async fn hub_trial_key_with_an_unknown_difficulty_fails_closed() {
    // Arrange
    let world: SharedWorld = crate::world::share(crate::pet_mount::trials_tests::world());
    let mut player = traveller();

    // Act
    let outcome = open_remote(&mut player, &world, "trial:wind_terrace:9").await;

    // Assert
    assert_eq!(outcome.tower, None);
    let status = xlqy3_shared::welfare::codec::decode_status_frame(&outcome.frames[0])
        .expect("status frame");
    assert_eq!(status.result, WelfareResult::UnknownKey);
}

#[test]
fn status_carries_the_trial_rewards_and_the_calendar() {
    // Arrange
    let world = crate::pet_mount::trials_tests::world();
    let player = traveller();

    // Act
    let status = status_for(&player, &world);

    // Assert
    let ids: Vec<_> = status
        .trials
        .iter()
        .map(|trial| trial.id.as_str())
        .collect();
    assert_eq!(ids, ["beast_valley", "wind_terrace"]);
    assert!(status
        .trials
        .iter()
        .all(|trial| !trial.top_grade_contents.is_empty()));
    assert_eq!(status.calendar.len(), super::super::schedule::EVENTS.len());
    assert!((1..=7).contains(&status.calendar_weekday));
}
