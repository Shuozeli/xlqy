//! 过关特效: a cleared dungeon stage (`S2cStageCleared`) as a client model.
//! Clients play fireworks and a banner; it carries no game state.
//! `xlqy_wire::stage_clear` converts the frame.

/// `StageActivity` wire values.
pub const TOWER: u8 = 0;
pub const BEAST_VALLEY: u8 = 1;
pub const WIND_TERRACE: u8 = 2;

/// Fireworks length (ms): one stage, and the whole run (finale).
pub const STAGE_MS: u32 = 2_600;
pub const FINALE_MS: u32 = 4_200;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StageCleared {
    pub activity: u8,
    /// The cleared stage, 1-based (通天塔: the floor).
    pub stage: u16,
    /// Stages of the run; 0 when open-ended.
    pub stages: u16,
    /// The whole run was cleared (finale fireworks).
    pub finished: bool,
    /// Banner text, e.g. 通过第2个检查点（2/4）.
    pub title: String,
}

impl StageCleared {
    /// How long the fireworks play.
    pub fn duration_ms(&self) -> u32 {
        if self.finished {
            FINALE_MS
        } else {
            STAGE_MS
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finished_run_plays_the_longer_finale() {
        // Arrange
        let stage = StageCleared { stage: 1, stages: 4, ..StageCleared::default() };
        let finale = StageCleared { finished: true, ..stage.clone() };

        // Act
        let lengths = (stage.duration_ms(), finale.duration_ms());

        // Assert
        assert_eq!(lengths, (STAGE_MS, FINALE_MS));
    }
}
