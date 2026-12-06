//! Direct `serde_json::Value` -> `wasm_bindgen::JsValue` conversion.
//!
//! Avoids `js_sys::JSON::parse` so generated wasm-bindgen JS glue never emits
//! literal `JSON.parse(`, complying with `tools/web_assets/web_deploy_tree.py`.

use serde_json::Value;
use wasm_bindgen::JsValue;

pub fn value_to_js(value: &Value) -> JsValue {
    match value {
        Value::Null => JsValue::NULL,
        Value::Bool(flag) => JsValue::from_bool(*flag),
        Value::Number(num) => {
            if let Some(f) = num.as_f64() {
                JsValue::from_f64(f)
            } else {
                JsValue::from_f64(0.0)
            }
        }
        Value::String(text) => JsValue::from_str(text),
        Value::Array(items) => {
            let out = js_sys::Array::new_with_length(items.len() as u32);
            for (idx, item) in items.iter().enumerate() {
                out.set(idx as u32, value_to_js(item));
            }
            out.into()
        }
        Value::Object(map) => {
            let obj = js_sys::Object::new();
            for (key, val) in map {
                let _ = js_sys::Reflect::set(&obj, &JsValue::from_str(key), &value_to_js(val));
            }
            obj.into()
        }
    }
}
