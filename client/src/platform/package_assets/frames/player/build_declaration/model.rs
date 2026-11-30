#[derive(Debug)]
pub(super) struct Manifest {
    pub variants: Vec<Variant>,
    /// Source `\hero\特效\衣服\%03d.img` auras keyed by clothes item class.
    pub cloth_effects: Vec<(u32, ClothEffect)>,
}

#[derive(Debug)]
pub(super) struct Variant {
    pub name: String,
    pub actions: Vec<Action>,
}

#[derive(Debug)]
pub(super) struct Action {
    pub name: String,
    pub frames_per_direction: u32,
    pub layer_orders: Vec<Vec<LayerKind>>,
    pub base_layers: Vec<(LayerKind, Layer)>,
    pub clothes: Vec<(u32, Layer)>,
    pub weapons: Vec<(u32, Layer)>,
    /// Source 武器特效 glow keyed by weapon item class (1 法 .. 4 神).
    pub weapon_effects: Vec<(u32, Layer)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum LayerKind {
    Clothes,
    Weapon,
    Shadow,
}

impl LayerKind {
    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "clothes" => Ok(Self::Clothes),
            "weapon" => Ok(Self::Weapon),
            "shadow" => Ok(Self::Shadow),
            _ => Err(format!("unsupported player layer kind {name:?}")),
        }
    }

    pub fn source(self) -> &'static str {
        match self {
            Self::Clothes => "LayerKind::Clothes",
            Self::Weapon => "LayerKind::Weapon",
            Self::Shadow => "LayerKind::Shadow",
        }
    }
}

#[derive(Debug)]
pub(super) struct Layer {
    pub sheet: String,
    pub cell_width: u32,
    pub cell_height: u32,
    pub frames: Vec<[i64; 4]>,
}

/// One 15-frame, direction-less clothes aura strip (canvas cells).
#[derive(Debug)]
pub(super) struct ClothEffect {
    pub sheet: String,
    pub frame_width: u32,
    pub frame_height: u32,
    pub frame_count: u32,
    pub center_x: i64,
    pub center_y: i64,
}
