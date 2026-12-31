//! Occlusion check for hover hints across interactive and `.interactable(false)` Areas.

use bevy_egui::egui;

/// Whether a higher visible UI layer covers `pos` above `ui`'s own layer.
///
/// - Interactive layers (such as `MapGuide`, `SkyBoard`, `Tower`, `Inventory`,
///   and `Order::Tooltip` popups) are caught by `Memory::layer_id_at(pos)` when
///   strictly above `ui.layer_id()`, while non-interactive tooltips and debug
///   cursors are automatically ignored.
/// - Non-interactive `Order::Foreground` windows (`.interactable(false)` Areas
///   such as `ActivityHub`, `Gacha`, `Storage`, `Shop`, `Social`, `Guild`) are
///   caught by walking `Memory::layer_ids()` strictly above `ui.layer_id()` and
///   checking visibility and `area_rect`, skipping the full-plane HUD layer
///   `xlqy.screen.hud`.
pub(crate) fn pointer_covered_above(ui: &egui::Ui, pos: egui::Pos2) -> bool {
    let my_layer = ui.layer_id();
    let hud_id = egui::Id::new("xlqy.screen.hud");
    ui.ctx().memory(|mem| {
        let layers: Vec<egui::LayerId> = mem.layer_ids().collect();
        let my_pos = layers.iter().position(|&layer| layer == my_layer);
        let is_above = |other: egui::LayerId| -> bool {
            if other == my_layer {
                return false;
            }
            match other.order.cmp(&my_layer.order) {
                std::cmp::Ordering::Greater => true,
                std::cmp::Ordering::Less => false,
                std::cmp::Ordering::Equal => match (
                    layers.iter().position(|&layer| layer == other),
                    my_pos,
                ) {
                    (Some(other_idx), Some(my_idx)) => other_idx > my_idx,
                    _ => false,
                },
            }
        };

        if mem.layer_id_at(pos).is_some_and(is_above) {
            return true;
        }

        layers.iter().copied().any(|layer| {
            layer.order == egui::Order::Foreground
                && layer.id != hud_id
                && is_above(layer)
                && mem.areas().is_visible(&layer)
                && mem.area_rect(layer.id).is_some_and(|rect| rect.contains(pos))
        })
    })
}
