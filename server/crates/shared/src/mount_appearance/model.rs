/// Server-derived composite geometry; never guessed from a mount ID by clients.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MountSpriteDescriptor {
    pub frame_base: String,
    pub frame_width: u32,
    pub frame_height: u32,
    pub directions: u32,
    pub frames_per_direction: u32,
    pub center_x: i64,
    pub center_y: i64,
    pub cloth_appearance: u16,
    pub weapon_appearance: u16,
    pub stand_frame_ms: u32,
    pub run_frame_ms: u32,
    /// Per-direction first-frame OffsetY of the rider clothes layer, already
    /// translated into composite-canvas coordinates. Source `KmObj::DrawName`
    /// and `KmMpc::DrawMenpai` anchor the overhead labels to `m_Image[0]`
    /// (the rider 衣服 image), not to the mount or the composite canvas.
    #[serde(default)]
    pub stand_first_frame_offset_y_by_direction: Vec<i32>,
    #[serde(default)]
    pub run_first_frame_offset_y_by_direction: Vec<i32>,
}
