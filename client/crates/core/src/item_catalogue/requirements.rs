//! Equip requirements and stat blocks of a catalogue item definition.

#[derive(Clone, PartialEq, Debug, Default)]
pub struct ItemReq {
    pub gender: i64,
    pub profession: i64,
    pub level: i64,
    pub numen: i64,
    pub strength: i64,
    pub celerity: i64,
    pub body: i64,
    pub soul: i64,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct ItemStats {
    pub attack: [i64; 6],
    pub defend: [i64; 6],
    pub accuracy: i64,
    pub dodge: i64,
    pub life: i64,
    pub thew: i64,
    pub mana: i64,
    pub enhance: [i64; 4],
    pub restore: [i64; 4],
    pub fetch: [i64; 4],
    pub luck: i64,
    pub speed: i64,
    pub gem_max: i64,
    /// Source `m_WearMax` before any instance quality scaling.
    pub durability_max: i64,
}
