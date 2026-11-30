pub(crate) use xlqy3_shared::assistant_medicine::Config;
#[cfg(test)]
pub(crate) use xlqy3_shared::assistant_medicine::Rule;
pub(crate) type ItemUse = crate::assistant::item_use::Selection;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Resource {
    Life,
    Thew,
    Mana,
    PetLife,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Vitals {
    pub current: i32,
    pub maximum: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Observation {
    pub dead: bool,
    pub life: Vitals,
    pub thew: Vitals,
    pub mana: Vitals,
    pub pet_life: Vitals,
}

/// Reasons are observations, not permission to skip to the next medicine row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Decision {
    Disabled,
    Dead,
    Healthy,
    WaitingForInterval(Resource),
    MissingItem(Resource),
    Use(Resource, ItemUse),
}
