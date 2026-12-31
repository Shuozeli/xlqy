//! 问题反馈 over a real socket: the answer comes once a worker has written
//! the text, and the player plays on meanwhile.

use std::time::Duration;

use xlqy3_shared::feedback::FeedbackResult;
use xlqy3_shared::models::{C2sMsg, EntityState};
use xlqy3_shared::proto::wrapper::xlqy3::proto::S2cWrapper;

use super::loop_hooks_ws_tests::{next_frame, player, send, world, DesktopServer, Ws};
use crate::feedback::{tests::NewFolder, FeedbackDesk};

const NAME: &str = "反馈甲";

fn write(text: &str) -> C2sMsg {
    C2sMsg::Feedback {
        text: text.into(),
        details: "native 3.0.2".into(),
    }
}

async fn answer(ws: &mut Ws) -> u8 {
    loop {
        let packet = tokio::time::timeout(Duration::from_secs(5), next_frame(ws))
            .await
            .expect("an answer")
            .expect("a packet");
        let mut rest = packet.as_slice();
        while let Some(prefix) = rest.first_chunk::<4>() {
            let (message, after) = rest.split_at(4 + u32::from_le_bytes(*prefix) as usize);
            let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(message).unwrap();
            if let Some(answer) = wrapper.msg_as_s2c_feedback_result() {
                return answer.result().0;
            }
            rest = after;
        }
    }
}

/// A server whose feedback goes to a new folder.
async fn online(folder: &std::path::Path) -> DesktopServer {
    let server = DesktopServer::start(world()).await.unwrap();
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let save = format!("sqlite:{}/save.sqlite3", folder.display());
    server.world.open().feedback = FeedbackDesk::beside_the_save(&data, &save).unwrap();
    server
}

#[tokio::test]
async fn a_player_acts_while_the_text_is_written_and_hears_when_it_is_kept() {
    // Arrange: every worker is busy.
    let folder = NewFolder::make();
    let server = online(&folder.0).await;
    server.world.open().hold_workers();
    let mut ws = server
        .login_as("feedback", &player(NAME), Default::default())
        .await
        .unwrap();

    // Act
    send(&mut ws, write("背包打不开")).await.unwrap();
    send(&mut ws, C2sMsg::Sit).await.unwrap();
    let sits = tokio::time::timeout(Duration::from_secs(1), async {
        while server.world.open().online[NAME].entity_state != EntityState::Sit {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    let waiting = server.world.open().held_jobs();
    server.world.open().finish_held_jobs(None);
    let result = answer(&mut ws).await;

    // Assert
    assert!(sits.is_ok(), "sitting down waited for the text");
    assert_eq!((waiting, result), (1, FeedbackResult::Stored as u8));
    assert!(folder.0.join("feedback.sqlite3").is_file());
    drop(ws);
    server.stop().await.unwrap();
}

#[tokio::test]
async fn a_second_text_right_after_the_first_is_told_to_wait() {
    // Arrange
    let folder = NewFolder::make();
    let server = online(&folder.0).await;
    let mut ws = server
        .login_as("feedback", &player(NAME), Default::default())
        .await
        .unwrap();
    send(&mut ws, write("第一条")).await.unwrap();
    let first = answer(&mut ws).await;

    // Act
    send(&mut ws, write("第二条")).await.unwrap();
    let second = answer(&mut ws).await;

    // Assert
    let expected = [FeedbackResult::Stored, FeedbackResult::TooSoon].map(|result| result as u8);
    assert_eq!([first, second], expected);
    drop(ws);
    server.stop().await.unwrap();
}

#[tokio::test]
async fn the_single_player_game_says_that_nobody_reads_it() {
    // Arrange
    let server = DesktopServer::start(world()).await.unwrap();
    let mut ws = server
        .login_as("feedback", &player(NAME), Default::default())
        .await
        .unwrap();

    // Act
    send(&mut ws, write("有人吗")).await.unwrap();
    let result = answer(&mut ws).await;

    // Assert
    assert_eq!(result, FeedbackResult::SinglePlayer as u8);
    drop(ws);
    server.stop().await.unwrap();
}
