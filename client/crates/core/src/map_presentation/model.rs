//! Typed map presentation vocabulary (wire-agnostic).

/// The selected presentation hosts (`protocol.fbs` `MapPresentationKind`).
/// The unspecified wire value never reaches this type: it fails closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapPresentationKind {
    /// A `KmEffect` attached to the receiving client's own character.
    SelfAttachedEffect,
    /// `KmGame::WeatherEffect`: a `KmFallItem` screen-space particle layer.
    WeatherLayer,
}

/// One map-scoped presentation naming a canonical source definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapPresentation {
    pub event_id: String,
    pub map_id: String,
    pub kind: MapPresentationKind,
    pub definition_id: String,
}

/// Everything routed through the client's map presentation inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapPresentationEvent {
    Presentation(MapPresentation),
    /// `S2cLevelUp`: the new level and the total unspent 潜能点.
    LevelUp {
        level: u8,
        base_pts: i32,
    },
}
