//! E2E tests — Authentication (5 tests).
use xlqy3_e2e::*;
use xlqy3_shared::models::C2sMsg;

/// 01 — First login auto-registers and returns LoginOk.
#[tokio::test]
async fn auth_login_creates_account() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("alice", "pw").await;
    let chars = c.expect_login_ok().await;
    assert!(chars.is_empty(), "no chars on first login");
    c.quit().await;
    srv.shutdown().await;
}

/// 02 — Same credentials work a second time.
#[tokio::test]
async fn auth_login_second_time() {
    let srv = TestServer::spawn().await;
    // Session 1 — create account.
    {
        let mut c = TestClient::connect(srv.port).await;
        c.login("bob", "pass").await;
        c.expect_login_ok().await;
        c.quit().await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    // Session 2 — same credentials succeed.
    {
        let mut c = TestClient::connect(srv.port).await;
        c.login("bob", "pass").await;
        c.expect_login_ok().await;
        c.quit().await;
    }
    srv.shutdown().await;
}

/// 03 — Dev mode: any password is accepted (auto-register overrides).
#[tokio::test]
async fn auth_wrong_password_accepted_in_dev_mode() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("carol", "WRONG").await;
    let chars = c.expect_login_ok().await;
    assert!(chars.is_empty());
    c.quit().await;
    srv.shutdown().await;
}

/// 04 — Two clients login simultaneously.
#[tokio::test]
async fn auth_multiple_concurrent_sessions() {
    let srv = TestServer::spawn().await;
    let (mut c1, mut c2) =
        tokio::join!(TestClient::connect(srv.port), TestClient::connect(srv.port));
    // Both send Login concurrently.
    let (_, _) = tokio::join!(
        async {
            c1.login("u1", "pw").await;
            c1.expect_login_ok().await
        },
        async {
            c2.login("u2", "pw").await;
            c2.expect_login_ok().await
        },
    );
    c1.quit().await;
    c2.quit().await;
    srv.shutdown().await;
}

/// 05 — Char list is empty on very first login.
#[tokio::test]
async fn auth_char_list_empty_on_first_login() {
    let srv = TestServer::spawn().await;
    let mut c = TestClient::connect(srv.port).await;
    c.login("new_user", "x").await;
    let chars = c.expect_login_ok().await;
    assert_eq!(chars.len(), 0);
    c.quit().await;
    srv.shutdown().await;
}
