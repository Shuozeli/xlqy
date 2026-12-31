//! The layout of the screens, for the E2E tests.

use godot::{
    builtin::{Array, GString, VarDictionary},
    prelude::*,
};
use std::collections::HashMap;

use super::XlqyBridge;
use crate::{bridge_queue::HUD_LAYOUT_JSON, e2e_rpc};

#[godot_api(secondary)]
impl XlqyBridge {
    #[func]
    pub fn set_hud_layout(&self, rects_json: GString, texts_dict: VarDictionary) {
        if !e2e_rpc::is_running() {
            return;
        }
        *HUD_LAYOUT_JSON.lock().unwrap() = rects_json.to_string();
        let mut map = HashMap::with_capacity(texts_dict.len());
        for (k, v) in texts_dict.iter_shared() {
            map.insert(k.to_string(), v.to_string());
        }
        e2e_rpc::set_hud_texts(map);
    }

    #[func]
    pub fn remove_hud_keys(&self, keys: PackedStringArray) {
        if !e2e_rpc::is_running() {
            return;
        }
        let vec: Vec<String> = keys.as_slice().iter().map(|s| s.to_string()).collect();
        e2e_rpc::remove_hud_keys(&vec);
    }

    #[func]
    pub fn take_input_fills(&self) -> Array<VarDictionary> {
        let mut out = Array::new();
        for (hud_id, val) in e2e_rpc::take_pending_input_fills() {
            let mut d = VarDictionary::new();
            d.set("hudId", hud_id);
            d.set("value", val);
            out.push(&d);
        }
        out
    }

    #[func]
    pub fn take_hud_scrolls(&self) -> PackedStringArray {
        if !e2e_rpc::is_running() {
            return PackedStringArray::new();
        }
        let mut out = PackedStringArray::new();
        for hud_id in e2e_rpc::take_pending_hud_scrolls() {
            out.push(&GString::from(&hud_id));
        }
        out
    }
}
