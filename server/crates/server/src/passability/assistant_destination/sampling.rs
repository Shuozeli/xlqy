use super::super::{PassabilityMap, CELL_HEIGHT, CELL_WIDTH};
use rand::Rng;

impl PassabilityMap {
    /// Assistant.cpp RandomMove: sample once in inclusive 100..map dimension.
    /// GmSystem.cpp GmRandom clamps Max to Min for a smaller dimension. Unlike
    /// NPC spawn placement, this neither snaps to cell centres nor retries for
    /// obstacles/city. The caller remembers the point before testing the city.
    pub(crate) fn sample_assistant_destination(
        &self,
        map_name: &str,
        rng: &mut impl Rng,
    ) -> Option<(u16, u16)> {
        let grid = self.grid(map_name)?;
        let width = u32::try_from(grid.cols)
            .ok()?
            .checked_mul(u32::from(CELL_WIDTH))?;
        let height = u32::try_from(grid.rows)
            .ok()?
            .checked_mul(u32::from(CELL_HEIGHT))?;
        let x = rng.gen_range(100..=width.max(100));
        let y = rng.gen_range(100..=height.max(100));
        Some((u16::try_from(x).ok()?, u16::try_from(y).ok()?))
    }
}
