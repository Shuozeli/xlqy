use std::sync::Arc;

use super::super::tests::{state, temp_db_url};
use super::*;
use crate::gift_codes::Claims;

/// A server that knows the players of 2.0 in `lines`.
fn server(tag: &str, lines: &str) -> AppState {
    let file = std::env::temp_dir().join(format!("xlqy-claims-{tag}-{}", std::process::id()));
    std::fs::write(&file, format!("xlqy-old-player-claims 1\n{lines}")).unwrap();
    let claims = Claims::load(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    AppState {
        old_players: Some(Arc::new(claims)),
        ..state(temp_db_url(tag))
    }
}

async fn ask(state: &AppState, account: &str, password: &str) -> (StatusCode, String) {
    let mut headers = HeaderMap::new();
    headers.insert("x-forwarded-for", "192.0.2.7".parse().unwrap());
    let form = LoginForm {
        account: account.into(),
        password: password.into(),
    };
    let response = claim(State(state.clone()), headers, Form(form)).await;
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

fn line(account: &str, password: &str, code: &str) -> String {
    let hash = engine_persist::password::hash(password).unwrap();
    format!("{account}\t{hash}\t{code}\t天兽令×3\n")
}

#[tokio::test]
async fn the_website_shows_the_code_for_the_old_password_again_and_again() {
    // Arrange
    let state = server("shows", &line("old-a", "secret", "0123-4567-89AB-CDEF"));

    // Act
    let first = ask(&state, " OLD-A ", "secret").await;
    let second = ask(&state, "old-a", "secret").await;

    // Assert
    assert_eq!(first.0, StatusCode::OK);
    assert!(
        first
            .1
            .starts_with("ok=1&code=0123-4567-89AB-CDEF&gift=%E5"),
        "{}",
        first.1
    );
    assert_eq!(first, second);
}

#[tokio::test]
async fn an_unknown_account_and_a_wrong_password_look_the_same() {
    // Arrange
    let state = server("same", &line("old-a", "secret", "0123-4567-89AB-CDEF"));

    // Act
    let wrong = ask(&state, "old-a", "guess").await;
    let unknown = ask(&state, "nobody", "guess").await;

    // Assert
    assert_eq!(wrong.0, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong, unknown);
}

#[tokio::test]
async fn guessing_an_old_password_is_stopped_and_does_not_lock_the_new_account() {
    // Arrange
    let state = server(
        "guess",
        &line("portal_hero", "secret", "0123-4567-89AB-CDEF"),
    );

    // Act
    let mut last = StatusCode::OK;
    for guess in 0..6 {
        last = ask(&state, "portal_hero", &format!("guess{guess}")).await.0;
    }
    let new_account = begin_attempt(&state, &HeaderMap::new(), "portal_hero");

    // Assert
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    assert!(new_account.is_ok());
}

#[tokio::test]
async fn a_server_without_the_list_says_that_it_is_not_open() {
    // Arrange
    let state = state(temp_db_url("closed"));

    // Act
    let (status, body) = ask(&state, "old-a", "secret").await;

    // Assert
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body.starts_with("ok=0&error=closed"), "{body}");
}
