fn feedback(message: impl Into<String>) {
    crate::ASSISTANT_SERVER_VIEW
        .lock()
        .unwrap()
        .config_editor
        .feedback = message.into();
}

#[cfg_attr(feature = "godot_host", allow(dead_code))]
const FILE_NAME: &str = crate::assistant::config_file::SOURCE_FILE_NAME;
#[cfg_attr(feature = "godot_host", allow(dead_code))]
const SAVED: &str = "已保存 config.cfg（导出最后一次应用的设置）";
#[cfg_attr(feature = "godot_host", allow(dead_code))]
const NOT_TEXT: &str = "设置文件既不是 UTF-8 也不是 GB18030 文本";

#[cfg_attr(feature = "godot_host", allow(dead_code))]
fn load_failed(error: impl std::fmt::Display) {
    feedback(format!("读取设置失败：{error}"));
}

#[cfg_attr(feature = "godot_host", allow(dead_code))]
fn save_failed(error: impl std::fmt::Display) {
    feedback(format!("保存设置失败：{error}"));
}

/// The phone host brings its own pickers and calls `file_text` itself.
#[cfg(feature = "godot_host")]
pub(super) fn import() {
    feedback("读取设置仅在 Web 游戏中可用");
}

#[cfg(feature = "godot_host")]
pub(super) fn export() {
    feedback("保存设置仅在 Web 游戏中可用");
}

#[cfg(not(any(target_arch = "wasm32", feature = "godot_host")))]
pub(super) fn import() {
    crate::net::file_dialogs::open("cfg", |bytes| {
        let result = decode_text(&bytes).and_then(|source| super::file_text::load(&source));
        if let Err(error) = result {
            load_failed(error);
        }
    });
}

/// The browser build's rule: UTF-8, else GB18030.
#[cfg(not(any(target_arch = "wasm32", feature = "godot_host")))]
fn decode_text(bytes: &[u8]) -> Result<String, String> {
    let utf8 = encoding_rs::UTF_8.decode_without_bom_handling_and_without_replacement(bytes);
    utf8.or_else(|| {
        encoding_rs::GB18030.decode_without_bom_handling_and_without_replacement(bytes)
    })
    .map(|text| text.trim_start_matches('\u{feff}').to_owned())
    .ok_or_else(|| NOT_TEXT.into())
}

#[cfg(not(any(target_arch = "wasm32", feature = "godot_host")))]
pub(super) fn export() {
    let bytes = match super::file_text::saved_bytes() {
        Ok(bytes) => bytes,
        Err(error) => return save_failed(error),
    };
    crate::net::file_dialogs::save(FILE_NAME, bytes, |written| match written {
        Ok(()) => feedback(SAVED),
        Err(error) => save_failed(error),
    });
}

#[cfg(target_arch = "wasm32")]
pub(super) fn import() {
    if let Err(error) = open_import_picker() {
        load_failed(error);
    }
}

#[cfg(target_arch = "wasm32")]
fn open_import_picker() -> Result<(), String> {
    use wasm_bindgen::{closure::Closure, JsCast};
    use web_sys::{Event, FileReader, HtmlInputElement};

    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or("浏览器文档不可用")?;
    let input: HtmlInputElement = document
        .create_element("input")
        .map_err(js_error)?
        .dyn_into()
        .map_err(|_| "无法创建文件选择器")?;
    input.set_type("file");
    input.set_accept(crate::assistant::config_file::SOURCE_FILE_ACCEPT);
    input
        .set_attribute("data-xlqy-assistant-config", "import")
        .map_err(js_error)?;
    document
        .body()
        .ok_or("浏览器页面未就绪")?
        .append_child(&input)
        .map_err(js_error)?;

    let picker = input.clone();
    let on_change = Closure::once_into_js(move |_: Event| {
        let result = picker
            .files()
            .and_then(|files| files.get(0))
            .ok_or_else(|| "未选择设置文件".to_string())
            .and_then(|file| {
                let reader = FileReader::new().map_err(js_error)?;
                let completed_reader = reader.clone();
                let on_load = Closure::once_into_js(move |_: Event| {
                    let result = completed_reader
                        .result()
                        .map_err(js_error)
                        .and_then(decode_text)
                        .and_then(|source| super::file_text::load(&source));
                    if let Err(error) = result {
                        load_failed(error);
                    }
                });
                reader.set_onload(Some(on_load.unchecked_ref()));
                reader.read_as_array_buffer(&file).map_err(js_error)
            });
        if let Err(error) = result {
            load_failed(error);
        }
        picker.remove();
    });
    input.set_onchange(Some(on_change.unchecked_ref()));
    let cancelled_picker = input.clone();
    let on_cancel = Closure::once_into_js(move |_: Event| {
        cancelled_picker.remove();
    });
    input.set_oncancel(Some(on_cancel.unchecked_ref()));
    input.click();
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn decode_text(value: wasm_bindgen::JsValue) -> Result<String, String> {
    use web_sys::{TextDecoder, TextDecoderOptions};

    let bytes = js_sys::Uint8Array::new(&value);
    let strict = TextDecoderOptions::new();
    strict.set_fatal(true);
    let utf8 = TextDecoder::new_with_label_and_options("utf-8", &strict).map_err(js_error)?;
    if let Ok(source) = utf8.decode_with_js_u8_array(&bytes) {
        return Ok(source);
    }
    TextDecoder::new_with_label("gb18030")
        .map_err(js_error)?
        .decode_with_js_u8_array(&bytes)
        .map_err(|_| NOT_TEXT.into())
}

#[cfg(target_arch = "wasm32")]
pub(super) fn export() {
    if let Err(error) = download() {
        save_failed(error);
    }
}

#[cfg(target_arch = "wasm32")]
fn download() -> Result<(), String> {
    use wasm_bindgen::{closure::Closure, JsCast};
    use web_sys::{Blob, HtmlAnchorElement, Url};

    let bytes = super::file_text::saved_bytes()?;
    let parts = js_sys::Array::new();
    parts.push(&js_sys::Uint8Array::from(bytes.as_slice()));
    let blob = Blob::new_with_u8_array_sequence(&parts).map_err(js_error)?;
    let url = Url::create_object_url_with_blob(&blob).map_err(js_error)?;
    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or("浏览器文档不可用")?;
    let anchor: HtmlAnchorElement = document
        .create_element("a")
        .map_err(js_error)?
        .dyn_into()
        .map_err(|_| "无法创建下载链接")?;
    anchor.set_href(&url);
    anchor.set_download(FILE_NAME);
    anchor
        .set_attribute("data-xlqy-assistant-config", "export")
        .map_err(js_error)?;
    document
        .body()
        .ok_or("浏览器页面未就绪")?
        .append_child(&anchor)
        .map_err(js_error)?;
    anchor.click();
    anchor.remove();
    let cleanup_url = url.clone();
    let cleanup = Closure::once_into_js(move || {
        let _ = Url::revoke_object_url(&cleanup_url);
    });
    web_sys::window()
        .ok_or("浏览器窗口不可用")?
        .set_timeout_with_callback_and_timeout_and_arguments_0(cleanup.unchecked_ref(), 1000)
        .map_err(js_error)?;
    feedback(SAVED);
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn js_error(value: wasm_bindgen::JsValue) -> String {
    value
        .as_string()
        .unwrap_or_else(|| "浏览器接口调用失败".into())
}
