//! One form sent to the game server beside the game connection.

use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

/// Send `form` and give `done` the status and text of the answer.
pub fn send(
    url: String,
    form: String,
    done: impl FnOnce(Result<(u16, String), String>) + 'static,
) {
    wasm_bindgen_futures::spawn_local(async move {
        done(post(&url, &form).await.map_err(|error| reason(&error)));
    });
}

async fn post(url: &str, form: &str) -> Result<(u16, String), JsValue> {
    let window = web_sys::window().ok_or("no window")?;
    let headers = js_sys::Object::new();
    js_sys::Reflect::set(
        &headers,
        &"Content-Type".into(),
        &"application/x-www-form-urlencoded;charset=UTF-8".into(),
    )?;
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_headers(&headers.into());
    init.set_body(&JsValue::from_str(form));
    let response: web_sys::Response = JsFuture::from(window.fetch_with_str_and_init(url, &init))
        .await?
        .dyn_into()?;
    let text = JsFuture::from(response.text()?).await?;
    Ok((response.status(), text.as_string().unwrap_or_default()))
}

fn reason(error: &JsValue) -> String {
    error
        .dyn_ref::<js_sys::Error>()
        .map(|error| String::from(error.message()))
        .or_else(|| error.as_string())
        .unwrap_or_default()
}
