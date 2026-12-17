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
        (25, crate::tr!("70级神器碎片×5")),
        (40, crate::tr!("强化保护×3")),
        (50, crate::tr!("称号与碎片×10")),
    ]
    .into_iter()
    .map(|(level, contents)| milestone(level, contents.to_owned(), false))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::welfare::WelfareSeasonLevel;

    #[test]
    fn a_milestone_tells_whether_it_is_reached_and_claimed() {
        // Arrange
        let level = |level, major, claimed| WelfareSeasonLevel {
            level,
            major,
            claimed,
            contents: format!("奖励{level}"),
            ..Default::default()
        };
        let welfare = WelfareStatus {
            season_level: 12,
            season_levels: vec![level(9, false, true), level(10, true, true), level(25, true, false)],
            ..Default::default()
        };
        // Act
        let shown = season_milestones(&welfare);
        // Assert
        let states: Vec<_> = shown.iter().map(|m| (m.level, m.reached, m.claimed)).collect();
        assert_eq!(states, [(10, true, true), (25, false, false)]);
        assert_eq!(shown[1].contents, "奖励25");
    }

    #[test]
    fn the_declared_milestones_show_before_the_first_status() {
        // Arrange
        let welfare = WelfareStatus::default();
        // Act
        let levels: Vec<u8> = season_milestones(&welfare).iter().map(|m| m.level).collect();
        // Assert
        assert_eq!(levels, [10, 25, 40, 50]);
    }
}
