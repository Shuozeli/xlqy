//! The admin tool on its real socket, beside real clients.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::Result;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use xlqy3_shared::models::{ItemSlot, PlayerState, S2cMsg};

use super::loop_hooks_ws_tests::{player, receive_until, world, DesktopServer, Ws};
use crate::admin::{ask, AdminSocket};
use crate::game_thread::GameHandle;

const NAME: &str = "管理测试";
const ACCOUNT: &str = "admin-test";
const ITEM: &str = "馒头";

struct Tool {
    server: DesktopServer,
    socket: PathBuf,
    task: tokio::task::JoinHandle<()>,
}

impl Tool {
    async fn start() -> Self {
        let server = DesktopServer::start(world()).await.unwrap();
        server.world.save_to(&server.storage_url);
        let save = server.storage_url.strip_prefix("sqlite://").unwrap();
        let socket = Path::new(save).with_file_name("admin.sock");
        let open = AdminSocket::open(&socket, &server.storage_url).unwrap();
        let task = tokio::spawn(open.serve(
            server.world.clone(),
            GameHandle::current(),
            server.storage_url.clone(),
        ));
        Self {
            server,
            socket,
            task,
        }
    }

    async fn ask(&self, words: &[&str]) -> Result<crate::admin::Answer> {
        ask(&self.socket, words.iter().map(|w| w.to_string()).collect()).await
    }

    async fn apply(&self, words: &[&str]) -> String {
        let words = [words, &["--apply", "--reason", "test"]].concat();
        let answer = self.ask(&words).await.unwrap();
        assert!(answer.worked, "{}", answer.text);
        answer.text
    }

    fn stored(&self) -> PlayerState {
        let stored = crate::db::load_player(&self.server.storage_url, ACCOUNT, NAME);
        stored.unwrap().unwrap()
    }
}

fn holder(units: u16) -> PlayerState {
    let mut player = player(NAME);
    player.inventory.bag[2] = Some(ItemSlot {
        name: ITEM.into(),
        quantity: units,
        source_instance_id: 41,
        kind: 11,
        ..Default::default()
    });
    player
}

fn units(player: &PlayerState) -> u16 {
    let items = player.inventory.bag.iter().flatten();
    items.filter(|i| i.name == ITEM).map(|i| i.quantity).sum()
}

/// The next bag the client is shown.
async fn next_bag(ws: &mut Ws) -> Vec<Option<ItemSlot>> {
    let shown = receive_until(ws, |message| matches!(message, S2cMsg::Inventory { .. })).await;
    let S2cMsg::Inventory { inv, .. } = shown.unwrap() else {
        unreachable!()
    };
    inv.bag.to_vec()
}

#[tokio::test]
async fn a_client_sees_items_go_and_come_back_without_doing_anything() {
    // Arrange
    let tool = Tool::start().await;
    let stored = holder(9);
    let login = tool.server.login_as(ACCOUNT, &stored, Default::default());
    let mut ws = login.await.unwrap();

    // Act
    tool.apply(&["remove", ITEM, "--character", NAME, "--count", "4"])
        .await;
    let fewer = next_bag(&mut ws).await;
    tool.apply(&["undo", "1"]).await;
    let back = next_bag(&mut ws).await;
    drop(ws);
    tool.server.wait_offline(NAME).await.unwrap();

    // Assert: also the save the session writes when it ends.
    assert_eq!(fewer[2].as_ref().unwrap().quantity, 5);
    assert_eq!(back[2].as_ref().unwrap().quantity, 9);
    assert_eq!(units(&tool.stored()), 9);
}

#[tokio::test]
async fn nothing_is_lost_or_doubled_while_the_player_comes_and_goes() {
    // Arrange
    const ROUNDS: u16 = 30;
    let tool = Tool::start().await;
    let stored = holder(100);
    let login = tool.server.login_as(ACCOUNT, &stored, Default::default());
    drop(login.await.unwrap());
    let (mut online, mut offline) = (0, 0);

    // Act: the player logs in and out all the time, the tool takes one unit
    // after the other.
    let playing = async {
        loop {
            let _ = tool.server.wait_offline(NAME).await;
            if let Ok(ws) = tool.server.login_again(ACCOUNT, NAME).await {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                drop(ws);
            }
        }
    };
    let taking = async {
        for _ in 0..ROUNDS {
            let text = tool
                .apply(&["remove", ITEM, "--character", NAME, "--count", "1"])
                .await;
            if text.contains("（在线）") {
                online += 1;
            } else {
                offline += 1;
            }
        }
    };
    tokio::select! {
        () = playing => unreachable!(),
        () = taking => {}
    }
    tool.server.wait_offline(NAME).await.unwrap();

    // Assert
    assert_eq!(units(&tool.stored()), 100 - ROUNDS);
    let answer = tool.ask(&["history", "--limit", "99"]).await.unwrap();
    assert_eq!(answer.text.matches("1 个角色").count(), usize::from(ROUNDS));
    println!("online {online}, offline {offline}");
}

#[tokio::test]
async fn bad_clients_do_not_disturb_the_next_one() {
    // Arrange
    let tool = Tool::start().await;
    crate::db::save_player(&tool.server.storage_url, ACCOUNT, &holder(9)).unwrap();
    let mut first = UnixStream::connect(&tool.socket).await.unwrap();
    first.write_all(b"XLQYADM1\xff\xff\xff\xff").await.unwrap();
    let mut second = UnixStream::connect(&tool.socket).await.unwrap();
    second.write_all(b"GET / HTTP/1.1\r\n\r\n").await.unwrap();
    drop(UnixStream::connect(&tool.socket).await.unwrap());

    // Act
    let mut refusal = Vec::new();
    first.read_to_end(&mut refusal).await.unwrap();
    let nonsense = tool.ask(&["level", NAME, "99"]).await.unwrap();
    let good = tool.ask(&["find", ITEM]).await.unwrap();

    // Assert
    assert_eq!(refusal[0], 0, "{refusal:?}");
    assert!(!nonsense.worked);
    assert!(
        good.worked && good.text.contains("共 9 个"),
        "{}",
        good.text
    );
}

#[tokio::test]
async fn a_refusal_is_shown_even_if_the_server_did_not_read_the_command() {
    // Arrange: a server that answers and hangs up at once.
    let tool = Tool::start().await;
    let path = tool.socket.with_file_name("refuses.sock");
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    const ROUNDS: usize = 50;
    let refusing = std::thread::spawn(move || {
        for _ in 0..ROUNDS {
            let (mut client, _) = listener.accept().unwrap();
            // It did not work, and two bytes of text.
            std::io::Write::write_all(&mut client, b"\0\x02\0\0\0no").unwrap();
        }
    });

    // Act
    let mut answers = Vec::new();
    for _ in 0..ROUNDS {
        answers.push(crate::admin::ask(&path, vec!["find".into(), ITEM.into()]).await);
    }

    // Assert
    refusing.join().unwrap();
    for answer in answers {
        let answer = answer.unwrap();
        assert_eq!((answer.worked, answer.text.as_str()), (false, "no"));
    }
}

#[tokio::test]
async fn only_this_user_can_reach_the_socket_and_it_goes_with_the_server() {
    // Arrange
    let tool = Tool::start().await;
    let mode = std::fs::metadata(&tool.socket)
        .unwrap()
        .permissions()
        .mode();
    let second = AdminSocket::open(&tool.socket, &tool.server.storage_url).is_err();

    // Act
    tool.task.abort();
    let _ = tool.task.await;

    // Assert
    assert_eq!(mode & 0o777, 0o600);
    assert!(second, "two servers on one socket");
    assert!(!tool.socket.exists());
}

#[tokio::test]
async fn the_socket_of_a_server_that_was_killed_is_replaced() {
    // Arrange
    let tool = Tool::start().await;
    let dead = tool.socket.with_file_name("dead.sock");
    drop(std::os::unix::net::UnixListener::bind(&dead).unwrap());
    let file = tool.socket.with_file_name("file.sock");
    std::fs::write(&file, "mine").unwrap();

    // Act
    let replaced = AdminSocket::open(&dead, &tool.server.storage_url);
    let not_a_socket = AdminSocket::open(&file, &tool.server.storage_url);

    // Assert
    assert!(replaced.is_ok());
    assert!(not_a_socket.is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
}
