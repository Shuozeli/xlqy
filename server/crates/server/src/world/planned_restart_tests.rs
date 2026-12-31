use super::super::near_refresh_traffic_tests::production_world;
use super::super::{decision_tick_in, World};
use super::*;
use tokio::sync::mpsc::Receiver;
use xlqy3_shared::models::PlayerState;

const NOON_MS: u64 = 1_800_000_000_000;
const NAME: &str = "甲";

fn world_with_a_player() -> (World, Receiver<S2cMsg>) {
    let mut world = production_world(&[]);
    set_clock(&mut world, 0);
    let player = PlayerState {
        name: NAME.into(),
        ..PlayerState::default()
    };
    world.online.insert(NAME.into(), player);
    let messages = world.mailboxes.messages.open_owned(NAME);
    (world, messages)
}

fn set_clock(world: &mut World, second: u64) {
    let at = NOON_MS + second * 1_000;
    world.set_simulation_clock(engine_clock::controlled_clock_start_paused(Some(at)));
}

/// What came, the short lines apart from the long ones.
fn heard(messages: &mut Receiver<S2cMsg>) -> (Vec<String>, Vec<String>) {
    let (mut pinned, mut system) = (Vec::new(), Vec::new());
    while let Ok(message) = messages.try_recv() {
        match message {
            S2cMsg::Chat { channel, text, .. } if channel == chat_channel::GM => pinned.push(text),
            message => system.extend(chat_channel::system_text_of(&message).map(str::to_owned)),
        }
    }
    (pinned, system)
}

fn seconds(world: &mut World, from: u64, to: u64) {
    for second in from..=to {
        set_clock(world, second);
        decision_tick_in(world);
    }
}

#[test]
fn everybody_is_told_five_minutes_one_minute_and_ten_seconds_before() {
    // Arrange
    let (mut world, mut messages) = world_with_a_player();

    // Act
    let told = world.announce_restart(300_000);
    seconds(&mut world, 1, 330);

    // Assert
    let (pinned, system) = heard(&mut messages);
    assert_eq!(told, 1);
    assert_eq!(
        system,
        [
            "服务器将在 5 分钟后更新，约 10 秒后自动重连，组队、挂机和摆摊会保留。\
             副本、交易和身上的临时状态会中断，副本的门票会退。",
            "服务器将在 1 分钟后更新，约 10 秒后自动重连，组队、挂机和摆摊会保留。\
             副本、交易和身上的临时状态会中断，副本的门票会退。",
            "服务器将在 10 秒后更新，约 10 秒后自动重连，组队、挂机和摆摊会保留。",
        ]
    );
    let time = clock_time(NOON_MS + 300_000);
    assert_eq!(time.len(), 5, "{time}");
    assert_eq!(pinned, vec![format!("{time} 服务器更新，会自动重连"); 3]);
}

#[test]
fn a_short_notice_is_not_said_twice() {
    // Arrange
    let (mut world, mut messages) = world_with_a_player();

    // Act
    world.announce_restart(10_000);
    seconds(&mut world, 1, 20);

    // Assert
    assert_eq!(heard(&mut messages).0.len(), 1);
}

#[test]
fn whoever_enters_meanwhile_is_told_how_much_time_is_left() {
    // Arrange
    let (mut world, _messages) = world_with_a_player();
    let before = world.restart_notice().len();
    world.announce_restart(300_000);

    // Act
    set_clock(&mut world, 175);
    let notice = world.restart_notice();
    set_clock(&mut world, 301);
    let after = world.restart_notice().len();

    // Assert
    let (S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. }) = &notice[1] else {
        panic!("a chat line expected");
    };
    assert!(text.starts_with("服务器将在 2 分钟后更新"), "{text}");
    assert_eq!((before, after), (0, 0));
}

#[test]
fn a_restart_that_is_called_off_is_not_announced_any_more() {
    // Arrange
    let (mut world, mut messages) = world_with_a_player();
    world.announce_restart(300_000);
    heard(&mut messages);

    // Act
    let called_off = world.call_off_restart();
    seconds(&mut world, 1, 330);

    // Assert
    assert!(called_off);
    assert_eq!(heard(&mut messages).0, [format!("{} 的服务器更新取消了", clock_time(NOON_MS + 300_000))]);
    assert!(!world.call_off_restart(), "nobody was told of another one");
}

#[test]
fn a_restart_that_does_not_come_is_forgotten() {
    // Arrange
    let (mut world, _messages) = world_with_a_player();
    world.announce_restart(5_000);

    // Act
    seconds(&mut world, 1, 306);

    // Assert
    assert!(world.planned_restart.is_none());
}

#[test]
fn broadcasts_separate_urgent_announcements_from_player_celebrations_on_the_wire() {
    use xlqy3_shared::encode::{decode_s2c, encode_s2c};
    use xlqy3_shared::models::SystemLineKind;

    // Arrange
    let mut world = production_world(&["杭州城"]);
    set_clock(&mut world, 0);
    world.online.insert(
        NAME.into(),
        PlayerState {
            name: NAME.into(),
            ..PlayerState::default()
        },
    );
    let mut messages = world.mailboxes.messages.open_owned(NAME);
    let mut rx = world.maps["杭州城"].observe();

    // Act 1: Planned restart emits Announcement.
    world.announce_restart(300_000);
    let mut restart_kinds = Vec::new();
    while let Ok(msg) = messages.try_recv() {
        if let S2cMsg::SystemLine { kind, .. } = msg {
            restart_kinds.push(kind);
        }
    }
    assert_eq!(restart_kinds, [SystemLineKind::Announcement]);

    // Act 2: World Boss / 灵气潮汐 / PK exile warning -> Announcement;
    // player SendMsgToWorld (魔魄 / 恭喜 / 宝箱 / 洗练) -> Celebration.
    let v3_lines = world.tick_v3_world();
    assert!(!v3_lines.is_empty());
    let v3_msg = chat_channel::announcement(v3_lines[0].clone());
    assert!(matches!(
        decode_s2c(&encode_s2c(&v3_msg)),
        Ok(S2cMsg::SystemLine {
            kind: SystemLineKind::Announcement,
            ..
        })
    ));

    world.publish_task_world_actions(vec![
        crate::task_ir::TaskWorldAction::announcement("『恶霸』因杀人过多被系统流放4小时"),
        crate::task_ir::TaskWorldAction::celebration("恭喜『甲』使用魔魄兑换获得神兵！"),
        crate::task_ir::TaskWorldAction::celebration("恭喜『乙』开启黄金宝箱洗出极品词条！"),
    ]);

    let mut received = Vec::new();
    while let Ok(msg) = rx.try_recv() {
        if let S2cMsg::SystemLine { kind, text } = decode_s2c(&encode_s2c(&msg)).unwrap() {
            received.push((kind, text));
        }
    }

    // Assert
    assert_eq!(
        received,
        vec![
            (
                SystemLineKind::Announcement,
                "『恶霸』因杀人过多被系统流放4小时".to_string(),
            ),
            (
                SystemLineKind::Celebration,
                "恭喜『甲』使用魔魄兑换获得神兵！".to_string(),
            ),
            (
                SystemLineKind::Celebration,
                "恭喜『乙』开启黄金宝箱洗出极品词条！".to_string(),
            ),
        ]
    );
}
