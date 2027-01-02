//! Native equivalent of the server's `/player/{variant}` paper-doll compositor.
//! A build-only generator converts the source v1 manifest to this typed table.

mod cloth_effect;
mod crop;
mod key;
mod render;

pub use cloth_effect::{cloth_effect_frame, ClothEffectFrame, SITTING_DROP};
pub use key::PlayerFrameKey;
pub use render::PlayerFrameError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LayerKind {
    Clothes,
    Weapon,
    Shadow,
}

#[derive(Clone, Copy)]
struct Layer {
    sheet: &'static str,
    cell_width: u32,
    cell_height: u32,
    // [crop width, crop height, canvas x, canvas y] for each direction/frame.
    frames: &'static [[i64; 4]],
}

struct BaseLayer {
    kind: LayerKind,
    layer: Layer,
}

struct EquipmentLayer {
    id: u32,
    layer: Layer,
}

struct Action {
    name: &'static str,
    frames_per_direction: u32,
    layer_orders: &'static [&'static [LayerKind]],
    base_layers: &'static [BaseLayer],
    clothes: &'static [EquipmentLayer],
    weapons: &'static [EquipmentLayer],
    // Source 武器特效 keyed by weapon item class, drawn right after the weapon.
    weapon_effects: &'static [EquipmentLayer],
}

struct ClothEffect {
    class: u32,
    sheet: &'static str,
    frame_width: u32,
    frame_height: u32,
    frame_count: u32,
    center_x: i64,
    center_y: i64,
}

struct Variant {
    name: &'static str,
    actions: &'static [Action],
}

include!(concat!(env!("OUT_DIR"), "/native_player_manifest.rs"));

#[cfg(all(test, not(feature = "godot_host")))]
#[path = "build_declaration.rs"]
mod build_declaration;

#[cfg(all(test, not(feature = "godot_host")))]
mod tests;
#[cfg(all(test, not(feature = "godot_host")))]
mod weapon_effect_tests;
