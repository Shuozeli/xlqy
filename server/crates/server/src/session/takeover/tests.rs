use std::{collections::HashMap, time::Duration};

use super::*;
use crate::world::recent_takeovers::LEGACY_RECONNECT_GUARD;
use crate::{
    passability::PassabilityMap,
    world::{ActiveCharacterSession, World},
};

fn shared_world() -> SharedWorld {
    crate::world::share(World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    ))
}

async fn claim(world: &SharedWorld, account: &str, character: &str) -> SessionTakeover {
    let takeover = SessionTakeover::default();
    world.lease().await.owners.linked.insert(
        character.into(),
        engine_session::online::Linked {
            account: account.into(),
            token: format!("{character}-token"),
            link: ActiveCharacterSession {
                screen_fade: crate::task_ir::SourceScreenFadeState::default(),
                dialogue_selection: 0,
                takeover: takeover.clone(),
                checkpoint: Default::default(),
                locale: Default::default(),
            },
        },
    );
    takeover
}

#[tokio::test]
async fn takeover_signals_only_the_sessions_of_the_same_account() {
    // Arrange
    let world = shared_world();
    let own = claim(&world, "owner", "旧角色").await;
    let other = claim(&world, "someone-else", "路人").await;

    // Act
    let signalled = request_account_takeover(&world, "owner").await;

    // Assert
    assert_eq!(signalled, 1);
    tokio::time::timeout(Duration::from_millis(100), own.requested())
        .await
        .expect("the owner's session sees the takeover");
    assert!(
        tokio::time::timeout(Duration::from_millis(50), other.requested())
            .await
            .is_err(),
        "another account's session is untouched"
    );
}

#[tokio::test]
async fn takeover_of_an_offline_account_signals_nothing() {
    // Arrange
    let world = shared_world();

    // Act
    let signalled = request_account_takeover(&world, "nobody").await;

    // Assert
    assert_eq!(signalled, 0);
}

struct TestStorage {
    directory: std::path::PathBuf,
    url: String,
}

impl TestStorage {
    fn with_account(account: &str, password: &str) -> Self {
        let directory =
            std::env::temp_dir().join(format!("xlqy3-takeover-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).expect("temp dir");
        let url = format!("sqlite://{}", directory.join("save.sqlite3").display());
        crate::db::init_schema(&url).expect("schema");
        crate::db::register_account(&url, account, password)
            .expect("storage")
            .expect("new account");
        Self { directory, url }
    }
}

impl Drop for TestStorage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn login(
    account: &str,
    password: &str,
    client_kind: xlqy3_shared::models::ClientKind,
) -> xlqy3_shared::models::C2sMsg {
    xlqy3_shared::models::C2sMsg::Login {
        account: account.into(),
        password: password.into(),
        version: xlqy3_shared::LOGIN_VERSION,
        client_kind,
        locale: Default::default(),
    }
}

/// Simulate the replaced session's exit path: on takeover it saves and
/// leaves `owners.linked`.
fn release_on_takeover(world: &SharedWorld, character: &str, takeover: SessionTakeover) {
    let (world, character) = (world.clone(), character.to_owned());
    tokio::spawn(async move {
        takeover.requested().await;
        world.lease().await.owners.linked.remove(&character);
    });
}

#[tokio::test]
async fn web_login_with_the_right_password_takes_over_the_desktop_session() {
    // Arrange
    let storage = TestStorage::with_account("takeover", "secret1");
    let world = shared_world();
    let desktop = claim(&world, "takeover", "桌面角色").await;
    release_on_takeover(&world, "桌面角色", desktop);
    let web = login("takeover", "secret1", xlqy3_shared::models::ClientKind::Web);

    // Act
    let step = crate::session::login_step(web, &world, &storage.url)
        .await
        .expect("login step");

    // Assert
    assert!(matches!(
        step,
        crate::session::LoginStep::Authenticated {
            ref account,
            client_kind: xlqy3_shared::models::ClientKind::Web,
            ..
        } if account == "takeover"
    ));
    assert!(world.lease().await.owners.linked.is_empty());
}

#[tokio::test]
async fn takeover_with_a_wrong_password_is_refused_and_leaves_the_session_alone() {
    // Arrange
    let storage = TestStorage::with_account("takeover", "secret1");
    let world = shared_world();
    let desktop = claim(&world, "takeover", "桌面角色").await;
    let web = login(
        "takeover",
        "wrong-password",
        xlqy3_shared::models::ClientKind::Web,
    );

    // Act
    let step = crate::session::login_step(web, &world, &storage.url)
        .await
        .expect("login step");

    // Assert
    assert!(matches!(
        step,
        crate::session::LoginStep::WrongPassword(xlqy3_shared::models::S2cMsg::LoginFail { ref reason })
            if reason == "你要登录的帐号密码有误"
    ));
    assert!(
        tokio::time::timeout(Duration::from_millis(50), desktop.requested())
            .await
            .is_err(),
        "a failed login never signals the live session"
    );
}

#[tokio::test]
async fn takeover_forces_a_session_that_does_not_answer_the_request() {
    // Arrange: the session only reacts to the forced release, like a
    // session whose handler is stuck in an await.
    let world = shared_world();
    let stuck = claim(&world, "owner", "卡住的角色").await;
    {
        let (world, stuck) = (world.clone(), stuck.clone());
        tokio::spawn(async move {
            stuck.forced().await;
            world.lease().await.owners.linked.remove("卡住的角色");
        });
    }
    let started = tokio::time::Instant::now();

    // Act
    let free = take_over_account(&world, "owner", Duration::from_millis(120)).await;

    // Assert
    assert!(free);
    assert!(world.lease().await.owners.linked.is_empty());
    assert!(
        started.elapsed() < Duration::from_millis(120) + TAKEOVER_FORCE_GRACE,
        "the forced release is not waited out"
    );
}

#[tokio::test]
async fn takeover_aborts_and_releases_a_session_that_ignores_every_signal() {
    // Arrange: a task that never answers anything owns the session.
    let world = shared_world();
    let stuck = claim(&world, "owner", "卡死的角色").await;
    let task = tokio::spawn(std::future::pending::<()>());
    stuck.attach_task(task.abort_handle());

    // Act
    let free = take_over_account(&world, "owner", Duration::from_millis(50)).await;

    // Assert
    assert!(free, "a newer login always gets the account");
    assert!(world.lease().await.owners.linked.is_empty());
    assert!(
        task.await.unwrap_err().is_cancelled(),
        "the stuck task is aborted"
    );
}

#[tokio::test]
async fn legacy_client_login_takes_over_a_live_session() {
    // Arrange
    let storage = TestStorage::with_account("takeover", "secret1");
    let world = shared_world();
    let desktop = claim(&world, "takeover", "桌面角色").await;
    let release = {
        let world = world.clone();
        async move {
            desktop.requested().await;
            world.lease().await.owners.linked.remove("桌面角色");
        }
    };
    let legacy = login(
        "takeover",
        "secret1",
        xlqy3_shared::models::ClientKind::Unspecified,
    );

    // Act
    let (step, ()) = tokio::join!(
        crate::session::login_step(legacy, &world, &storage.url),
        release
    );

    // Assert
    assert!(
        !matches!(step.expect("login step"), crate::session::LoginStep::Refused(_)),
        "a 0.3.0-style login replaces the live session"
    );
}

#[tokio::test]
async fn legacy_login_inside_the_reconnect_guard_is_refused() {
    // Arrange: the account was just taken over and is online again.
    let storage = TestStorage::with_account("takeover", "secret1");
    let world = shared_world();
    world
        .lease()
        .await
        .recent_takeovers
        .record("takeover", tokio::time::Instant::now());
    let newer = claim(&world, "takeover", "新登录").await;
    let kicked_reconnect = login(
        "takeover",
        "secret1",
        xlqy3_shared::models::ClientKind::Unspecified,
    );

    // Act
    let step = crate::session::login_step(kicked_reconnect, &world, &storage.url)
        .await
        .expect("login step");

    // Assert
    assert!(matches!(
        step,
        crate::session::LoginStep::Refused(xlqy3_shared::models::S2cMsg::LoginFail { ref reason })
            if reason == "您要登录的帐号已经在线"
    ));
    assert!(
        tokio::time::timeout(Duration::from_millis(50), newer.requested())
            .await
            .is_err(),
        "the newer session is not kicked back"
    );
}

#[tokio::test]
async fn reconnect_guard_does_not_hold_back_clients_that_send_a_kind() {
    // Arrange
    let world = shared_world();
    world
        .lease()
        .await
        .recent_takeovers
        .record("takeover", tokio::time::Instant::now());

    // Act
    let web =
        legacy_reconnect_guarded(&world, "takeover", xlqy3_shared::models::ClientKind::Web).await;
    let legacy = legacy_reconnect_guarded(
        &world,
        "takeover",
        xlqy3_shared::models::ClientKind::Unspecified,
    )
    .await;

    // Assert
    assert!(!web);
    assert!(legacy);
}

#[tokio::test]
async fn reconnect_guard_expires_after_the_legacy_retry_sequence() {
    // Arrange: the last takeover is exactly one guard length ago.
    let world = shared_world();
    let long_ago = tokio::time::Instant::now()
        .checked_sub(LEGACY_RECONNECT_GUARD)
        .expect("monotonic clock is past the guard");
    world
        .lease()
        .await
        .recent_takeovers
        .record("takeover", long_ago);

    // Act
    let guarded = legacy_reconnect_guarded(
        &world,
        "takeover",
        xlqy3_shared::models::ClientKind::Unspecified,
    )
    .await;

    // Assert
    assert!(!guarded, "a deliberate later login works again");
}

#[tokio::test]
async fn forced_release_leaves_a_character_whose_disconnect_save_is_being_written() {
    // Arrange: the session already started its disconnect write.
    let world = shared_world();
    let _takeover = claim(&world, "owner", "存档中").await;
    world
        .lease()
        .await
        .disconnect_saves_in_flight
        .insert("存档中".into());

    // Act
    release_without_save(&world, "owner").await;

    // Assert: its own release task unregisters it once the write ends.
    let world = world.lease().await;
    assert_eq!(world.owners.linked["存档中"].token, "存档中-token");
}
