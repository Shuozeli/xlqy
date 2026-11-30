use bevy::prelude::Component;

/// The exact projected input submitted alongside this actor's Sprite.
/// This is observation only, never a replacement for authoritative game state.
#[derive(Component, Clone, Debug, PartialEq, serde::Serialize)]
pub(crate) struct ActorFrameIntent {
    pub state: Option<i64>,
    pub direction: i64,
    pub action: String,
    pub requested_url: Option<String>,
    pub world_position: [f32; 2],
}
