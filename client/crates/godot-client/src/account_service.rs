//! Registration: the form of the login page goes to the game server beside the
//! game connection, as on the desktop (`runtime/account_service.rs` there).

use std::time::Duration;

/// `ws(s)://host/ws` -> `http(s)://host`.
fn http_base(ws_url: &str) -> Option<String> {
    let base = ws_url.strip_suffix("/ws").unwrap_or(ws_url).trim_end_matches('/');
    let host = base.strip_prefix("ws").filter(|rest| rest.contains("://"))?;
    Some(format!("http{host}"))
}

/// Ask the server for a new account, on a thread of its own. The answer comes
/// as [`xlqy_app::SessionEvent::RegisterAnswered`].
pub(crate) fn register(account: &str, qq: &str, password: &str) {
    for private in [account, qq, password] {
        crate::client_log::hide(private);
    }
    let Some(base) = http_base(&crate::net::ws_url_string()) else {
        answer(Err(xlqy_core::tr!("没有设置游戏服务器地址").to_owned()));
        return;
    };
    let url = format!("{base}{}", xlqy_app::REGISTER_PATH);
    let form = xlqy_app::register_request(account, qq, password);
    let sent = std::thread::Builder::new()
        .name("xlqy-register".into())
        .spawn(move || {
            let outcome = post(&url, &form).map_err(|error| error.to_string());
            answer(xlqy_app::register_answer(outcome));
        });
    if let Err(error) = sent {
        answer(Err(error.to_string()));
    }
}

fn answer(answer: Result<String, String>) {
    crate::SESSION_INBOX
        .lock()
        .unwrap()
        .push(xlqy_app::SessionEvent::RegisterAnswered(answer));
}

fn post(url: &str, form: &str) -> Result<(u16, String), ureq::Error> {
    let mut response = ureq::post(url)
        .header("Content-Type", "application/x-www-form-urlencoded;charset=UTF-8")
        .config()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .send(form.as_bytes())?;
    let status = response.status().as_u16();
    Ok((status, response.body_mut().read_to_string()?))
}

/// The boxes of the form, in the order of `RegisterCard.gd`.
const FIELDS: [xlqy_app::RegisterField; 4] = [
    xlqy_app::RegisterField::Account,
    xlqy_app::RegisterField::Qq,
    xlqy_app::RegisterField::Password,
    xlqy_app::RegisterField::PasswordAgain,
];

/// The text of box number `field` changed.
pub(crate) fn edited(field: i64, text: String) -> Option<xlqy_app::SessionEvent> {
    let field = *FIELDS.get(usize::try_from(field).ok()?)?;
    Some(xlqy_app::SessionEvent::EditRegister(field, text))
}

/// What the login page shows of the form.
pub(crate) fn view(session: &xlqy_app::SessionState) -> serde_json::Value {
    let form = &session.register;
    serde_json::json!({
        "open": form.open,
        "account": form.account,
        "qq": form.qq,
        "password": form.password,
        "password_again": form.password_again,
        "needsQq": session.registering_needs_qq(),
        "sending": form.sending,
        "note": form.note.as_ref().map(|note| note.text.as_str()).unwrap_or(""),
        "good": form.note.as_ref().is_some_and(|note| note.good),
    })
}

#[cfg(test)]
#[path = "account_service_tests.rs"]
mod tests;
