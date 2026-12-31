#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum RankingCategory {
    #[default]
    Level = 0,
    Numen = 1,
    // 2 was the original's 财富: nobody sees what others own.
    Favor = 3,
    Killer = 4,
    Guild = 5,
}

impl RankingCategory {
    pub const ALL: [Self; 5] = [
        Self::Level,
        Self::Numen,
        Self::Favor,
        Self::Killer,
        Self::Guild,
    ];

    pub fn from_source(value: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|category| *category as u8 == value)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Level => crate::tr!("等级排行榜"),
            Self::Numen => crate::tr!("元神排行榜"),
            Self::Favor => crate::tr!("好感排行榜"),
            Self::Killer => crate::tr!("杀手排行榜"),
            Self::Guild => crate::tr!("帮派排行榜"),
        }
    }

    pub fn columns(self) -> [&'static str; 4] {
        let value = match self {
            Self::Level => crate::tr!("等级"),
            Self::Numen => crate::tr!("元神"),
            Self::Favor => crate::tr!("好感"),
            Self::Killer => crate::tr!("PK值"),
            Self::Guild => {
                return [crate::tr!("名称"), crate::tr!("等级"), crate::tr!("人数"), crate::tr!("帮主")]
            }
        };
        // TopTen::UpdateTopTen uses this exact source spelling.
        [crate::tr!("名称"), crate::tr!("姓别"), crate::tr!("职业"), value]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankingRow {
    pub cells: [String; 4],
}

impl RankingRow {
    pub fn validate_batch(rows: &[Self]) -> Result<(), &'static str> {
        if rows.len() > 10 || rows.iter().any(|row| row.cells[0].is_empty()) {
            Err("invalid-ranking-rows")
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RankingState {
    pub selected: RankingCategory,
    pub selected_row: Option<usize>,
    pub category_scroll: usize,
    pub row_scroll: usize,
    pub(super) rows: [Vec<RankingRow>; 6],
    pub(super) pending: [bool; 6],
}
