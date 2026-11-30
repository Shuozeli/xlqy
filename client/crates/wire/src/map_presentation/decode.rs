//! Verified wrapper → [`S2cKind`] for the two map presentation messages.
//! An unspecified kind or a missing identity fails closed as `Invalid`.

use xlqy_core::{MapPresentation, MapPresentationEvent, MapPresentationKind};

use crate::decode::S2cKind;
use crate::proto::wrapper::xlqy3::proto as p;

/// Decode a verified `S2cMapPresentation` or `S2cLevelUp` wrapper.
pub(crate) fn decode(w: &p::S2cWrapper<'_>) -> S2cKind {
    if let Some(level_up) = w.msg_as_s2c_level_up() {
        return S2cKind::LevelUp {
            level: level_up.level(),
            base_pts: level_up.base_pts(),
        };
    }
    let Some(presentation) = w.msg_as_s2c_map_presentation() else {
        return S2cKind::Other(w.msg_type().0);
    };
    let kind = match presentation.kind() {
        p::MapPresentationKind::SelfAttachedEffect => MapPresentationKind::SelfAttachedEffect,
        p::MapPresentationKind::WeatherLayer => MapPresentationKind::WeatherLayer,
        _ => return S2cKind::Invalid("unspecified map presentation kind".into()),
    };
    let field = |value: Option<&str>| value.filter(|value| !value.is_empty()).map(str::to_owned);
    let (Some(event_id), Some(map_id), Some(definition_id)) = (
        field(presentation.event_id()),
        field(presentation.map_id()),
        field(presentation.definition_id()),
    ) else {
        return S2cKind::Invalid("incomplete map presentation".into());
    };
    S2cKind::MapPresentation {
        event_id,
        map_id,
        kind,
        definition_id,
    }
}

impl S2cKind {
    /// The map presentation inbox event carried by this message, if any.
    pub fn into_map_presentation(self) -> Option<MapPresentationEvent> {
        match self {
            Self::MapPresentation {
                event_id,
                map_id,
                kind,
                definition_id,
            } => Some(MapPresentationEvent::Presentation(MapPresentation {
                event_id,
                map_id,
                kind,
                definition_id,
            })),
            Self::LevelUp { level, base_pts } => {
                Some(MapPresentationEvent::LevelUp { level, base_pts })
            }
            _ => None,
        }
    }
}
