/// One immutable location shared by the top bar and minimap in this frame.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HudLocation {
    pub map: String,
    pub position: (f32, f32),
    /// World point of the source minimap search ring (`m_SearchX/Y`) while
    /// its auto-move lasts.
    pub search: Option<(f32, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MinimapProjection {
    pub size: (f32, f32),
    pub source_origin: (f32, f32),
    pub source_size: (f32, f32),
    pub image_size: (f32, f32),
    pub world_size: (f32, f32),
}
