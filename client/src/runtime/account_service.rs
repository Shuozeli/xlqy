//! Registration with the game server.
//!
//! An account belongs to the server the game connects to, so the address is
//! taken from the settings of that connection; the program holds none.

use crate::net;
use crate::runtime_config::asset_urls::server_http_base;

/// Ask the server for a new account. The answer comes into the session inbox
/// as [`xlqy_app::SessionEvent::RegisterAnswered`].
pub(crate) fn register(account: &str, qq: &str, password: &str) {
    let base = server_http_base();
    if base.is_empty() {
        answer(Err(xlqy_core::tr!("没有设置游戏服务器地址").to_owned()));
        return;
    }
    let form = xlqy_app::register_request(account, qq, password);
    net::form_post::send(format!("{base}{}", xlqy_app::REGISTER_PATH), form, |outcome| {
        answer(xlqy_app::register_answer(outcome))
    });
}

fn answer(answer: Result<String, String>) {
    super::inbox::SESSION_INBOX
        .lock()
        .unwrap()
        .push(xlqy_app::SessionEvent::RegisterAnswered(answer));
}
