use std::collections::BTreeMap;

pub(super) struct Manifest {
    pub mounts: Vec<MountVisual>,
    pub riders: Vec<RiderVisual>,
}

pub(super) struct MountVisual {
    pub key: String,
    pub stand: Layer,
    pub run: Layer,
}

pub(super) struct RiderVisual {
    pub key: String,
    pub stand: RiderAction,
    pub run: RiderAction,
}

pub(super) struct RiderAction {
    pub clothes: Layer,
    pub weapon: Layer,
    pub equipment_clothes: BTreeMap<u32, Layer>,
    pub equipment_weapons: BTreeMap<u32, Layer>,
    pub weapon_effects: BTreeMap<u32, GlowLayer>,
    pub orders: Vec<String>,
}

/// Packed-cell weapon glow (`[width, height, left, top]` per frame).
pub(super) struct GlowLayer {
    pub sheet: String,
    pub cell_width: u32,
    pub cell_height: u32,
    pub center_x: i64,
    pub center_y: i64,
    pub frames: Vec<[i64; 4]>,
}

pub(super) struct Layer {
    pub sheet: String,
    pub frame_width: u32,
    pub frame_height: u32,
    pub center_x: i64,
    pub center_y: i64,
}
