//! Standalone official-website account portal (`/account`, `/api/auth/register`,
//! `/api/auth/login`).
//!
//! Players must register on the official website with a valid QQ number (5–12
//! digits, non-zero leading digit), or with the client's form, which posts
//! here too. The game on a player's own computer (`--desktop-local`) asks for
//! no QQ number. A login never creates an account.
//!
//! Uses `axum::extract::Form` and manual JSON escaping so no `serde_json`
//! reader is introduced in the serving boundary (`runtime_json_ratchet`).

use axum::{
    extract::{Form, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
};
use serde::Deserialize;

use super::AppState;

pub(super) mod old_player;

use crate::db;

const PORTAL_HTML: &str = include_str!("portal_account.html");
const PORTAL_MIN_PASSWORD_CHARS: usize = 6;

#[derive(Deserialize)]
pub(super) struct RegisterForm {
    account: String,
    password: String,
    #[serde(default)]
    qq: String,
}

#[derive(Deserialize)]
pub(super) struct LoginForm {
    account: String,
    password: String,
}

pub(super) async fn portal_page() -> impl IntoResponse {
    (
        [(header::CACHE_CONTROL, "no-store")],
        Html(PORTAL_HTML),
    )
}

pub(super) async fn cors_preflight(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let mut resp = StatusCode::NO_CONTENT.into_response();
    attach_cors_headers(&state, &headers, resp.headers_mut());
    resp
}

pub(super) async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<RegisterForm>,
) -> Response {
    let account = db::normalize_account(form.account.trim());
    let password = form.password;
    let qq = form.qq.trim().to_string();
    let without_qq = qq.is_empty() && state.runs_on_the_players_computer();

    if password.chars().count() < PORTAL_MIN_PASSWORD_CHARS {
        return form_response(
            &state,
            &headers,
            StatusCode::BAD_REQUEST,
            &[
                ("ok", "0"),
                ("error", "weak_password"),
                ("message", xlqy3_shared::tr!("官网注册密码长度需至少 6 位")),
            ],
        );
    }

    let storage_url = state.storage_url.clone();
    let acc_for_db = account.clone();
    // Every registration counts for its address, also a successful one: it
    // costs a password hash, and a refused one tells whether a name exists.
    let _counted = match begin_attempt(&state, &headers, &account) {
        Ok(attempt) => attempt,
        Err(refusal) => return refusal,
    };
    let result = crate::runtime::auth_blocking(move || {
        if without_qq {
            db::register_account(&storage_url, &acc_for_db, &password)
        } else {
            db::register_account_with_qq(&storage_url, &acc_for_db, &password, &qq)
        }
    })
    .await;

    match result {
        Ok(Ok(())) => {
            tracing::info!(account = %account, "portal account registered with QQ");
            form_response(
                &state,
                &headers,
                StatusCode::OK,
                &[
                    ("ok", "1"),
                    ("account", &account),
                    ("characters", ""),
                    (
                        "message",
                        xlqy3_shared::tr!("注册成功！现在可使用该账号登录游戏"),
                    ),
                ],
            )
        }
        Ok(Err(refusal)) => form_response(
            &state,
            &headers,
            StatusCode::BAD_REQUEST,
            &[
                ("ok", "0"),
                ("error", "refused"),
                ("message", refusal.message()),
            ],
        ),
        Err(err) => {
            tracing::error!(error = %err, "portal registration storage error");
            form_response(
                &state,
                &headers,
                StatusCode::INTERNAL_SERVER_ERROR,
                &[
                    ("ok", "0"),
                    ("error", "internal"),
                    ("message", xlqy3_shared::tr!("账号服务暂时不可用，请稍后重试")),
                ],
            )
        }
    }
}

pub(super) async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<LoginForm>,
) -> Response {
    let account = db::normalize_account(form.account.trim());
    let password = form.password;
    let attempt = match begin_attempt(&state, &headers, &account) {
        Ok(attempt) => attempt,
        Err(refusal) => return refusal,
    };
    let storage_url = state.storage_url.clone();
    let acc_for_db = account.clone();

    let result = crate::runtime::auth_blocking(move || {
        let outcome = db::verify_account_existing_only(&storage_url, &acc_for_db, &password)?;
        let chars = match &outcome {
            db::VerifyExistingOutcome::Authenticated { .. } => {
                db::list_chars(&storage_url, &acc_for_db).unwrap_or_default()
            }
            _ => Vec::new(),
        };
        Ok::<_, anyhow::Error>((outcome, chars))
    })
    .await;

    match &result {
        Ok((db::VerifyExistingOutcome::Authenticated { .. }, _)) => {
            state.login_guard.succeeded(attempt);
        }
        // The attempt already counts as a wrong guess.
        Ok(_) => {}
        Err(_) => state.login_guard.not_checked(attempt),
    }
    match result {
        Ok((db::VerifyExistingOutcome::Authenticated { .. }, chars)) => {
            let char_list = chars
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>()
                .join(",");
            form_response(
                &state,
                &headers,
                StatusCode::OK,
                &[
                    ("ok", "1"),
                    ("account", &account),
                    ("characters", &char_list),
                    ("message", xlqy3_shared::tr!("官网账号登录成功")),
                ],
            )
        }
        Ok((db::VerifyExistingOutcome::AccountNotFound, _)) => form_response(
            &state,
            &headers,
            StatusCode::UNAUTHORIZED,
            &[
                ("ok", "0"),
                ("error", "not_found"),
                (
                    "message",
                    xlqy3_shared::tr!("该账号尚未注册，请先在官网完成注册（需填写 QQ 号）"),
                ),
            ],
        ),
        Ok((db::VerifyExistingOutcome::WrongPassword, _)) => form_response(
            &state,
            &headers,
            StatusCode::UNAUTHORIZED,
            &[
                ("ok", "0"),
                ("error", "wrong_password"),
                ("message", xlqy3_shared::tr!("你要登录的帐号密码有误")),
            ],
        ),
        Err(err) => {
            tracing::error!(error = %err, "portal login storage error");
            form_response(
                &state,
                &headers,
                StatusCode::INTERNAL_SERVER_ERROR,
                &[
                    ("ok", "0"),
                    ("error", "internal"),
                    ("message", xlqy3_shared::tr!("账号服务暂时不可用，请稍后重试")),
                ],
            )
        }
    }
}

/// The limit on password guesses the in-game login has
/// ([`crate::login_guard`]), with the same counters.
#[allow(clippy::result_large_err)]
fn begin_attempt(
    state: &AppState,
    headers: &HeaderMap,
    account: &str,
) -> Result<engine_session::guard::Attempt, Response> {
    let origin = crate::login_guard::origin_from_headers(headers);
    state
        .login_guard
        .begin(origin, account, std::time::Instant::now())
        .map_err(|wait| {
            tracing::info!(account, wait = wait.as_secs(), "portal: too many attempts");
            form_response(
                state,
                headers,
                StatusCode::TOO_MANY_REQUESTS,
                &[
                    ("ok", "0"),
                    ("error", "too_many_attempts"),
                    ("message", &crate::login_guard::wait_message(wait)),
                ],
            )
        })
}

fn form_response(
    state: &AppState,
    req_headers: &HeaderMap,
    status: StatusCode,
    pairs: &[(&str, &str)],
) -> Response {
    let body = encode_form_pairs(pairs);
    let mut resp = (
        status,
        [
            (
                header::CONTENT_TYPE,
                "application/x-www-form-urlencoded; charset=utf-8",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response();
    attach_cors_headers(state, req_headers, resp.headers_mut());
    resp
}

fn encode_form_pairs(pairs: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (idx, (k, v)) in pairs.iter().enumerate() {
        if idx > 0 {
            out.push('&');
        }
        percent_encode_into(k, &mut out);
        out.push('=');
        percent_encode_into(v, &mut out);
    }
    out
}

fn percent_encode_into(input: &str, out: &mut String) {
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{b:02X}");
        }
    }
}

fn attach_cors_headers(
    state: &AppState,
    req_headers: &HeaderMap,
    resp_headers: &mut HeaderMap,
) {
    if state.web_origins.allows(req_headers) {
        if let Some(origin) = req_headers.get(header::ORIGIN).cloned() {
            resp_headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
            resp_headers.insert(header::VARY, HeaderValue::from_static("Origin"));
        }
    }
    resp_headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("POST, OPTIONS"),
    );
    resp_headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Content-Type"),
    );
}



#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(super) fn temp_db_url(tag: &str) -> String {
        let dir = std::env::temp_dir().join(format!(
            "xlqy_portal_auth_{}_{}",
            tag,
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("save.sqlite3");
        let _ = std::fs::remove_file(&file);
        format!("sqlite:{}", file.display())
    }

    pub(super) fn state(storage_url: String) -> AppState {
        let world = crate::world::World::new(
            Default::default(),
            Default::default(),
            crate::passability::PassabilityMap::new(),
            Default::default(),
        );
        AppState {
            world: crate::world::share(world),
            storage_url,
            game: crate::game_thread::GameHandle::current(),
            web_origins: super::super::web_origin_policy().unwrap(),
            desktop_drain: None,
            login_guard: Default::default(),
            old_players: None,
        }
    }

    /// The status and the answer's text of one web login from `address`.
    async fn login_from(state: &AppState, address: &str, password: &str) -> (StatusCode, String) {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", address.parse().unwrap());
        let form = LoginForm {
            account: "portal_hero".into(),
            password: password.into(),
        };
        let response = login(State(state.clone()), headers, Form(form)).await;
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn guessing_a_password_on_the_website_is_stopped() {
        // Arrange
        let url = temp_db_url("guessing");
        db::register_account_with_qq(&url, "portal_hero", "secret123", "1008611")
            .unwrap()
            .unwrap();
        let state = state(url);

        // Act
        let mut guesses = Vec::new();
        for guess in 0..6 {
            guesses.push(login_from(&state, "192.0.2.7", &format!("guess{guess}")).await.0);
        }
        let right_password = login_from(&state, "192.0.2.7", "secret123").await.0;
        let owner_elsewhere = login_from(&state, "198.51.100.9", "secret123").await.0;

        // Assert: five guesses, then even the right password has to wait.
        assert_eq!(guesses[..5], [StatusCode::UNAUTHORIZED; 5]);
        assert_eq!(guesses[5], StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(right_password, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(owner_elsewhere, StatusCode::OK);
    }

    #[tokio::test]
    async fn one_address_cannot_register_without_end() {
        // Arrange
        let state = state(temp_db_url("register_flood"));
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", "192.0.2.8".parse().unwrap());

        // Act: an invalid QQ number is refused before the costly hash.
        let mut last = StatusCode::OK;
        for number in 0..41 {
            let form = RegisterForm {
                account: format!("flood{number}"),
                password: "secret123".into(),
                qq: String::new(),
            };
            last = register(State(state.clone()), headers.clone(), Form(form))
                .await
                .status();
        }

        // Assert
        assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn a_web_login_does_not_send_the_qq_number() {
        // Arrange
        let url = temp_db_url("no_qq");
        db::register_account_with_qq(&url, "portal_hero", "secret123", "1008611")
            .unwrap()
            .unwrap();

        // Act
        let (status, body) = login_from(&state(url), "192.0.2.7", "secret123").await;

        // Assert
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("ok=1"));
        assert!(!body.contains("1008611") && !body.contains("qq="), "{body}");
    }

    #[tokio::test]
    async fn only_the_game_on_the_players_computer_registers_without_a_qq_number() {
        for (own_computer, expected) in [(true, StatusCode::OK), (false, StatusCode::BAD_REQUEST)] {
            // Arrange
            let url = temp_db_url(if own_computer { "own" } else { "shared" });
            let mut state = state(url.clone());
            state.desktop_drain = own_computer.then(Default::default);
            let form = RegisterForm {
                account: "portal_hero".into(),
                password: "secret123".into(),
                qq: String::new(),
            };

            // Act
            let status = register(State(state), HeaderMap::new(), Form(form))
                .await
                .status();
            let login = db::verify_account_existing_only(&url, "portal_hero", "secret123").unwrap();

            // Assert
            assert_eq!(status, expected);
            assert_eq!(
                matches!(login, db::VerifyExistingOutcome::Authenticated { .. }),
                own_computer
            );
        }
    }

    #[test]
    fn qq_validation_enforces_5_to_12_digits_no_leading_zero() {
        assert_eq!(db::validate_qq("12345"), Ok("12345".into()));
        assert_eq!(db::validate_qq(" 9876543210 "), Ok("9876543210".into()));
        assert_eq!(db::validate_qq(""), Err(db::RegisterError::InvalidQq));
        assert_eq!(db::validate_qq("1234"), Err(db::RegisterError::InvalidQq));
        assert_eq!(db::validate_qq("012345"), Err(db::RegisterError::InvalidQq));
        assert_eq!(db::validate_qq("12345abc"), Err(db::RegisterError::InvalidQq));
        assert_eq!(
            db::validate_qq("1234567890123"),
            Err(db::RegisterError::InvalidQq)
        );
    }

    #[test]
    fn portal_register_requires_qq_and_strict_login_never_auto_creates() {
        let url = temp_db_url("strict_login");
        // Unregistered account must NOT be auto-created on login.
        assert_eq!(
            db::verify_account_existing_only(&url, "ghost_user", "secret123").unwrap(),
            db::VerifyExistingOutcome::AccountNotFound
        );
        // Registration without valid QQ is refused.
        assert_eq!(
            db::register_account_with_qq(&url, "portal_hero", "secret123", "").unwrap(),
            Err(db::RegisterError::InvalidQq)
        );
        // Registration with valid QQ succeeds.
        assert_eq!(
            db::register_account_with_qq(&url, "portal_hero", "secret123", "1008611").unwrap(),
            Ok(())
        );
        // Duplicate registration is refused.
        assert_eq!(
            db::register_account_with_qq(&url, "portal_hero", "otherpass", "1008611").unwrap(),
            Err(db::RegisterError::AccountExists)
        );
        // Wrong password refused.
        assert_eq!(
            db::verify_account_existing_only(&url, "portal_hero", "wrong").unwrap(),
            db::VerifyExistingOutcome::WrongPassword
        );
        // Correct password succeeds and returns bound QQ.
        assert_eq!(
            db::verify_account_existing_only(&url, "portal_hero", "secret123").unwrap(),
            db::VerifyExistingOutcome::Authenticated {
                qq: "1008611".into()
            }
        );
    }
}
