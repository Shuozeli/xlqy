use crate::WebClient;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;
use xlqy_core::v3_ui::{best_map, format_money_zh};

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct GuideMapView {
    pub name: String,
    pub label: String,
    pub track: u8,
    pub range: String,
    pub status: u8,
    pub selectable: bool,
}

pub(super) fn rows(client: &WebClient) -> Vec<GuideMapView> {
    let Some(state) = &client.game().v3 else {
        return Vec::new();
    };
    let best = best_map(&state.map_recommendations);
    let mut maps: Vec<_> = state
        .map_recommendations
        .iter()
        .filter(|row| !row.map_name.trim().is_empty())
        .collect();
    maps.sort_by_key(|row| Some(*row) != best);
    maps.into_iter()
        .map(|row| GuideMapView {
            name: row.map_name.clone(),
            label: client.display_names().display(&row.map_name).to_owned(),
            track: row.track_code,
            range: format!(
                "{}–{}",
                format_money_zh(row.recommended_cp_min),
                format_money_zh(row.recommended_cp_optimal)
            ),
            status: row.status_code,
            selectable: row.land_scroll_selectable,
        })
        .collect()
}
