/// One member row of the source team list HUD.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamHudRow {
    pub name: String,
    /// `组队列表.Img` frame: `TmNetTeamMember::Head = Profession * 2 + Sex`.
    pub frame: u8,
    /// `m_TeamHeader` row, drawn in 0xfff0 instead of white.
    pub leader: bool,
    /// The local character's own row.
    pub me: bool,
    /// Not in the game now; the place in the team is kept.
    pub offline: bool,
    /// `[life, life_max]` for the 95-pixel `组队血值.Img` bar.
    pub life: [i64; 2],
}

impl TeamHudRow {
    /// Filled share of the life bar, clamped to `0.0..=1.0`.
    pub fn life_fraction(&self) -> f32 {
        let [life, max] = self.life;
        if max <= 0 || self.offline {
            return 0.0;
        }
        (life.clamp(0, max) as f64 / max as f64) as f32
    }
}
