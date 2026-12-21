//! Standalone official-website account portal (`/account`, `/api/auth/register`,
//! `/api/auth/login`).
//!
//! Players must register on the official website with a valid QQ number (5–12
//! digits, non-zero leading digit). In-game registration and first-login
//! auto-registration are disabled in production.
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
use crate::db;

const PORTAL_HTML: &str = include_str!("portal_account.html");
const PORTAL_MIN_PASSWORD_CHARS: usize = 6;

#[derive(Deserialize)]
pub(super) struct RegisterForm {
    account: String,
    password: String,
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
    let qq_for_db = qq.clone();
    let result = crate::runtime::auth_blocking(move || {
        db::register_account_with_qq(&storage_url, &acc_for_db, &password, &qq_for_db)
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
                    ("qq", &qq),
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

    match result {
        Ok((db::VerifyExistingOutcome::Authenticated { qq }, chars)) => {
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
                    ("qq", &qq),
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
mod tests {
    use super::*;

    fn temp_db_url(tag: &str) -> String {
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
