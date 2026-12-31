//! The fixed milestones (`major` levels) of the 赛季 track, shared by every
//! client's 周常 page.

use crate::welfare::WelfareStatus;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeasonMilestone {
    pub level: u8,
    pub contents: String,
    pub reached: bool,
    pub claimed: bool,
}

/// The server's milestones, or the declared defaults until its first status.
pub fn season_milestones(welfare: &WelfareStatus) -> Vec<SeasonMilestone> {
    let milestone = |level: u8, contents: String, claimed: bool| SeasonMilestone {
        level,
        contents,
        reached: welfare.season_level >= level,
        claimed,
    };
    let told: Vec<SeasonMilestone> = welfare
        .season_levels
        .iter()
        .filter(|level| level.major)
        .take(4)
        .map(|level| milestone(level.level, level.contents.clone(), level.claimed))
        .collect();
    if !told.is_empty() {
        return told;
    }
    [
        (10, crate::tr!("升级宝石×10")),
        (25, crate::tr!("强化保护×5")),
        (40, crate::tr!("强化保护×3")),
        (50, crate::tr!("称号与强化保护×10")),
    ]
    .into_iter()
    .map(|(level, contents)| milestone(level, contents.to_owned(), false))
    .collect()
}

#[cfg(test)]
#[path = "season_tests.rs"]
mod tests;
