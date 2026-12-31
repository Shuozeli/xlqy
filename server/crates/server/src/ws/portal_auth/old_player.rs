//! `/api/gift/claim`: a player of 2.0 fetches the 礼包码 of his old account
//! with its password (docs/design/old-player-gifts.md). Nothing is changed:
//! he can ask again, and the code still works once.

use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;

use super::{begin_attempt, form_response, LoginForm};
use crate::db;
use crate::gift_codes::Answer;
use crate::ws::AppState;

pub(in crate::ws) async fn claim(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<LoginForm>,
) -> Response {
    let refuse = |status, error: &str, message: &str| {
        form_response(
            &state,
            &headers,
            status,
            &[("ok", "0"), ("error", error), ("message", message)],
        )
    };
    let Some(old_players) = state.old_players.clone() else {
        return refuse(
            StatusCode::NOT_FOUND,
            "closed",
            xlqy3_shared::tr!("老玩家礼包还没有开放领取"),
        );
    };
    let account = db::normalize_account(form.account.trim());
    // An old account and a new one can have the same name and different
    // owners: wrong guesses at one do not lock the other.
    let attempt = match begin_attempt(&state, &headers, &format!("2.0/{account}")) {
        Ok(attempt) => attempt,
        Err(refusal) => return refusal,
    };
    let password = form.password;
    let answer =
        crate::runtime::auth_blocking(move || Ok(old_players.ask(&account, &password))).await;
    match &answer {
        Ok(Answer::WrongLogin) => {}
        Ok(_) => state.login_guard.succeeded(attempt),
        Err(_) => state.login_guard.not_checked(attempt),
    }
    match answer {
        Ok(Answer::Code { code, gift }) => form_response(
            &state,
            &headers,
            StatusCode::OK,
            &[("ok", "1"), ("code", &code), ("gift", &gift)],
        ),
        Ok(Answer::NoGift) => refuse(
            StatusCode::OK,
            "no_gift",
            xlqy3_shared::tr!("这个账号在 2.0 的游戏时间太短，没有老玩家礼包"),
        ),
        Ok(Answer::WrongLogin) => refuse(
            StatusCode::UNAUTHORIZED,
            "wrong_login",
            xlqy3_shared::tr!("2.0 的账号或密码不对"),
        ),
        Err(error) => {
            tracing::error!(%error, "old player code: the password could not be checked");
            refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                xlqy3_shared::tr!("账号服务暂时不可用，请稍后重试"),
            )
        }
    }
}

#[cfg(test)]
#[path = "old_player_tests.rs"]
mod tests;
