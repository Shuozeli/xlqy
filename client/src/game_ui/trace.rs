//! Metadata required to explain Bevy UI output without inspecting pixels.

use bevy::prelude::*;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

/// The only supported way for a non-semantic Bevy UI entity to contribute to
/// a semantic component's rendering. Interactive entities must always carry
/// their own `SemanticId` and may not delegate through this component.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceOwnedRole {
    Label,
    Icon,
}

impl TraceOwnedRole {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Label => "label",
            Self::Icon => "icon",
        }
    }
}

#[derive(Component, Clone, Debug)]
pub struct TraceOwnedBy {
    pub owner_id: String,
    pub role: TraceOwnedRole,
}

#[derive(Component, Clone, Debug)]
pub struct UiTraceMetadata {
    pub kind: UiNodeKind,
    pub paint: Vec<UiPaintTrace>,
    pub interaction: Option<String>,
}
