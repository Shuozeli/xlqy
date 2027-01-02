//! 注册账号: what the page posts to the account service of the game server and
//! how its answer reads. The form and the rules are shared with the other
//! clients (`xlqy_app::register_request`); the page only sends the bytes.

use wasm_bindgen::prelude::wasm_bindgen;

/// The path of the account service below the address of the game server.
#[wasm_bindgen]
pub fn register_path() -> String {
    xlqy_app::REGISTER_PATH.to_owned()
}

/// The `application/x-www-form-urlencoded` body of a registration.
#[wasm_bindgen]
pub fn register_request(account: &str, qq: &str, password: &str) -> String {
    xlqy_app::register_request(account, qq, password)
}

#[wasm_bindgen(getter_with_clone)]
pub struct RegisterAnswerView {
    pub ok: bool,
    pub message: String,
}

/// Read the answer; `status` 0 means the request failed with `body` as error.
#[wasm_bindgen]
pub fn register_answer(status: u16, body: String) -> RegisterAnswerView {
    let outcome = if status == 0 {
        Err(body)
    } else {
        Ok((status, body))
    };
    let answer = xlqy_app::register_answer(outcome);
    RegisterAnswerView {
        ok: answer.is_ok(),
        message: answer.unwrap_or_else(|refusal| refusal),
    }
}
