use super::*;

fn status_frame(points: u16) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(256);
    let contents = b.create_string("强化宝石×1");
    let chest = p::WelfareChest::create(
        &mut b,
        &p::WelfareChestArgs {
            tier: 1,
            points_required: 40,
            claimed: false,
            claimable: true,
            contents: Some(contents),
        },
    );
    let chests = b.create_vector(&[chest]);
    let body = p::S2cWelfareStatus::create(
        &mut b,
        &p::S2cWelfareStatusArgs {
            points,
            points_cap: 100,
            chests: Some(chests),
            sign_month: 202_611,
            sign_today: 19,
            week_item_gold_cap: 500,
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cWelfareStatus,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

#[test]
fn welfare_status_frame_decodes_into_the_core_model() {
    // Arrange
    let frame = status_frame(45);

    // Act
    let status = decode_welfare_frame(&frame).expect("status");

    // Assert
    assert_eq!(status.points, 45);
    assert_eq!(status.chests.len(), 1);
    assert!(status.chests[0].claimable);
    assert_eq!(status.chests[0].contents, "强化宝石×1");
    assert_eq!(status.week_item_gold_cap, 500);
}

#[test]
fn welfare_status_is_an_other_kind_for_s2c_consumers() {
    // Arrange
    let frame = status_frame(0);

    // Act
    let kind = crate::decode_s2c(&frame);

    // Assert
    assert!(matches!(kind, crate::S2cKind::Other(value) if is_welfare_kind(value)));
}

#[test]
fn claim_request_carries_the_action_and_tier() {
    // Arrange
    let action = WelfareAction::ClaimChest(3);

    // Act
    let frame = encode_welfare_request(&action);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
    let request = wrapper
        .msg_as_c2s_welfare_request()
        .expect("welfare request");
    assert_eq!((request.action().0, request.tier()), (1, 3));
    assert_eq!(request.key(), None);
}

#[test]
fn achievement_claim_carries_the_key() {
    // Arrange
    let action = WelfareAction::ClaimAchievement("level_30".to_owned());

    // Act
    let frame = encode_welfare_request(&action);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
    let request = wrapper
        .msg_as_c2s_welfare_request()
        .expect("welfare request");
    assert_eq!(request.action().0, 5);
    assert_eq!(request.key(), Some("level_30"));
}

#[test]
fn season_claim_all_sends_level_zero() {
    // Arrange
    let action = WelfareAction::ClaimSeason(0);

    // Act
    let frame = encode_welfare_request(&action);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
    let request = wrapper
        .msg_as_c2s_welfare_request()
        .expect("welfare request");
    assert_eq!((request.action().0, request.tier()), (4, 0));
}

fn batch4_frame() -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(512);
    let weekly_contents = b.create_string("元宝×20");
    let weekly = p::WelfareWeeklyChest::create(
        &mut b,
        &p::WelfareWeeklyChestArgs {
            tier: 0,
            points_required: 300,
            claimed: false,
            claimable: true,
            contents: Some(weekly_contents),
        },
    );
    let weekly_chests = b.create_vector(&[weekly]);
    let level_contents = b.create_string("赛季武器");
    let level = p::WelfareSeasonLevel::create(
        &mut b,
        &p::WelfareSeasonLevelArgs {
            level: 10,
            points_required: 1000,
            claimed: false,
            claimable: true,
            major: true,
            contents: Some(level_contents),
        },
    );
    let season_levels = b.create_vector(&[level]);
    let season_name = b.create_string("第一赛季");
    let id = b.create_string("level_30");
    let name = b.create_string("初窥门径");
    let category = b.create_string("成长");
    let description = b.create_string("等级达到30");
    let achievement_contents = b.create_string("经验丹×1");
    let achievement = p::WelfareAchievement::create(
        &mut b,
        &p::WelfareAchievementArgs {
            id: Some(id),
            name: Some(name),
            category: Some(category),
            description: Some(description),
            progress: 12,
            target: 30,
            achieved: false,
            claimed: false,
            contents: Some(achievement_contents),
        },
    );
    let achievements = b.create_vector(&[achievement]);
    let body = p::S2cWelfareStatus::create(
        &mut b,
        &p::S2cWelfareStatusArgs {
            week_points: 320,
            weekly_chests: Some(weekly_chests),
            season_active: true,
            season_id: 1,
            season_name: Some(season_name),
            season_start_day: 20_773,
            season_end_day: 20_800,
            season_points: 1_050,
            season_level: 10,
            season_level_max: 50,
            season_points_per_level: 100,
            season_levels: Some(season_levels),
            achievements: Some(achievements),
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cWelfareStatus,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

#[test]
fn batch4_fields_decode_into_the_core_model() {
    // Arrange
    let frame = batch4_frame();

    // Act
    let status = decode_welfare_frame(&frame).expect("status");

    // Assert
    assert_eq!(status.week_points, 320);
    assert_eq!(status.weekly_chests.len(), 1);
    assert!(status.weekly_chests[0].claimable);
    assert!(status.season_active);
    assert_eq!(status.season_name, "第一赛季");
    assert_eq!(
        (status.season_start_day, status.season_end_day),
        (20_773, 20_800)
    );
    assert_eq!((status.season_level, status.season_level_max), (10, 50));
    assert_eq!(status.season_points_per_level, 100);
    assert!(status.season_levels[0].major);
    assert_eq!(status.achievements[0].id, "level_30");
    assert_eq!(
        (
            status.achievements[0].progress,
            status.achievements[0].target
        ),
        (12, 30)
    );
}

fn activity_frame() -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let trial_id = b.create_string("wind_terrace");
    let trial_name = b.create_string("御风台");
    let trial_contents = b.create_string("坐骑灵羽×4、无瑕升级宝石×1、仙币×50000");
    let trial_floors = b.create_vector(&[12u16, 9, 2]);
    let trial = p::WelfareTrialInfo::create(
        &mut b,
        &p::WelfareTrialInfoArgs {
            id: Some(trial_id),
            name: Some(trial_name),
            top_grade_contents: Some(trial_contents),
            floor_choices: Some(trial_floors),
            best_floor: 13,
        },
    );
    let trials = b.create_vector(&[trial]);
    let event_name = b.create_string("七星洞二层");
    let event_place = b.create_string("七星洞二层");
    let event = p::WelfareCalendarEvent::create(
        &mut b,
        &p::WelfareCalendarEventArgs {
            name: Some(event_name),
            place: Some(event_place),
            weekday: 0,
            start_minute: 0,
            end_minute: 1440,
            all_day: true,
        },
    );
    let calendar = b.create_vector(&[event]);
    let body = p::S2cWelfareStatus::create(
        &mut b,
        &p::S2cWelfareStatusArgs {
            tower_top_floor: 30,
            trials: Some(trials),
            calendar: Some(calendar),
            calendar_weekday: 7,
            calendar_minute: 1_155,
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cWelfareStatus,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

#[test]
fn activity_facts_decode_into_the_core_model() {
    // Arrange
    let frame = activity_frame();

    // Act
    let status = decode_welfare_frame(&frame).expect("status");

    // Assert
    assert_eq!(status.tower_top_floor, 30);
    assert_eq!(status.trials[0].id, "wind_terrace");
    assert!(status.trials[0].top_grade_contents.starts_with("坐骑灵羽×4"));
    assert_eq!(status.trials[0].floor_choices, [12, 9, 2]);
    assert_eq!(status.trials[0].best_floor, 13);
    assert!(status.calendar[0].all_day);
    assert_eq!((status.calendar_weekday, status.calendar_minute), (7, 1_155));
}
