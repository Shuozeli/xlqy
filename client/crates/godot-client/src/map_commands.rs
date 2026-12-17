//! The minimap's size, the world map and a walk to typed coordinates, all
//! through the shared reducer. Its switches are in `phone_settings::look`.

use serde_json::{json, Value};

use crate::mobile_commands_impl::MobileCmd;
use crate::ui::UiEvent;

/// The events of one map command.
pub(crate) fn events(cmd: &MobileCmd) -> Vec<UiEvent> {
    match cmd.verb.as_str() {
        "minimap_size" => vec![UiEvent::CycleMinimapSize],
        // 查询NPC坐标: `x,y` as the place label shows them. A Chinese keyboard
        // types the wide comma.
        "map_goto" => vec![
            UiEvent::OpenNpcLocatePrompt { npcs: Vec::new() },
            UiEvent::ModalInput(cmd.arg.replace('，', ",")),
        ],
        _ => Vec::new(),
    }
}

/// The position mark on the world map picture, and the picture's size.
pub(crate) fn world_map(map: &str) -> Value {
    let (x, y) = xlqy_core::world_map_position(map);
    let (w, h) = xlqy_core::WORLD_MAP_SIZE;
    json!({ "x": x, "y": y, "w": w, "h": h })
}

#[cfg(test)]
#[path = "map_commands_tests.rs"]
mod tests;
