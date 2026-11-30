//! The source static obstacle grid (`KsMapObst`) and live actor occupancy.
//!
//! Cells are 64 world units wide and 32 high. `MAP_OBST` is always blocked;
//! `LOW_OBST` blocks walkers and opens for mounted/flying movers. The packed
//! form stores two bits per cell, least-significant pair first.

use std::collections::HashSet;

pub const CELL_WIDTH: u16 = 64;
pub const CELL_HEIGHT: u16 = 32;

/// One static obstacle class of a source cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObstacleClass {
    Passable,
    LowObstacle,
    MapObstacle,
}

impl ObstacleClass {
    fn from_bits(bits: u8) -> Option<Self> {
        match bits {
            0 => Some(Self::Passable),
            1 => Some(Self::LowObstacle),
            2 => Some(Self::MapObstacle),
            _ => None,
        }
    }

    fn bits(self) -> u8 {
        match self {
            Self::Passable => 0,
            Self::LowObstacle => 1,
            Self::MapObstacle => 2,
        }
    }

    pub fn is_passable(self, mounted: bool) -> bool {
        match self {
            Self::Passable => true,
            Self::LowObstacle => mounted,
            Self::MapObstacle => false,
        }
    }
}

/// Why packed obstacle bytes cannot become a grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObstacleGridError {
    Empty,
    Length { expected: usize, actual: usize },
    UnknownClass { cell: usize },
}

/// A complete source obstacle grid for one map.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceObstacleGrid {
    cols: usize,
    rows: usize,
    classes: Vec<ObstacleClass>,
}

impl SourceObstacleGrid {
    /// Decode `cols` x `rows` two-bit classes. Unknown values fail closed.
    pub fn from_packed(cols: usize, rows: usize, packed: &[u8]) -> Result<Self, ObstacleGridError> {
        let cells = cols.checked_mul(rows).ok_or(ObstacleGridError::Empty)?;
        if cells == 0 {
            return Err(ObstacleGridError::Empty);
        }
        let expected = cells.div_ceil(4);
        if packed.len() != expected {
            return Err(ObstacleGridError::Length {
                expected,
                actual: packed.len(),
            });
        }
        let classes = (0..cells)
            .map(|cell| {
                let bits = (packed[cell / 4] >> ((cell % 4) * 2)) & 0b11;
                ObstacleClass::from_bits(bits).ok_or(ObstacleGridError::UnknownClass { cell })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            cols,
            rows,
            classes,
        })
    }

    /// Build a grid from row-major classes (tests and offline tools).
    pub fn from_classes(cols: usize, rows: usize, classes: Vec<ObstacleClass>) -> Option<Self> {
        (cols > 0 && rows > 0 && cols.checked_mul(rows) == Some(classes.len())).then_some(Self {
            cols,
            rows,
            classes,
        })
    }

    /// The packed two-bit form accepted by [`Self::from_packed`].
    pub fn pack(&self) -> Vec<u8> {
        let mut packed = vec![0_u8; self.classes.len().div_ceil(4)];
        for (cell, class) in self.classes.iter().enumerate() {
            packed[cell / 4] |= class.bits() << ((cell % 4) * 2);
        }
        packed
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    /// The class of cell (`col`, `row`), or `None` outside the grid.
    pub fn cell(&self, col: isize, row: isize) -> Option<ObstacleClass> {
        let col = usize::try_from(col).ok()?;
        let row = usize::try_from(row).ok()?;
        (col < self.cols && row < self.rows).then(|| self.classes[row * self.cols + col])
    }

    /// Source `IsPassable` for a world point; outside the map is blocked.
    pub fn is_passable(&self, x: u16, y: u16, mounted: bool) -> bool {
        let col = isize::try_from(x / CELL_WIDTH).unwrap_or(isize::MAX);
        let row = isize::try_from(y / CELL_HEIGHT).unwrap_or(isize::MAX);
        self.cell(col, row)
            .is_some_and(|class| class.is_passable(mounted))
    }
}

/// Live, source-visible actor occupancy (`NPC_OBST`) for an on-foot path
/// decision. Mounted and flying walkers use the source's separate grid,
/// which never receives these marks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceOccupancy {
    cells: HashSet<(u16, u16)>,
}

impl SourceOccupancy {
    pub fn mark(&mut self, x: u16, y: u16) {
        self.cells.insert((x / CELL_WIDTH, y / CELL_HEIGHT));
    }

    pub fn contains_cell(&self, col: isize, row: isize) -> bool {
        match (u16::try_from(col), u16::try_from(row)) {
            (Ok(col), Ok(row)) => self.cells.contains(&(col, row)),
            _ => false,
        }
    }
}
