use bevy::prelude::*;
/// Stable semantic identity used by tests and accessibility tooling.
#[derive(Component, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SemanticId(pub String);

/// Renderer-to-application boundary. Raw pointer/keyboard input never crosses it.
#[derive(Resource, Default)]
pub struct UiEventQueue(pub Vec<xlqy_core::UiEvent>);

#[derive(Component)]
pub struct UiLayer(pub i32);
