//! Who may hand goods or money to other characters (`docs/design/trade-lock.md`).
//!
//! Every new character starts with money, so without a limit one player could
//! make characters all day and collect it. A character trades, keeps a stall,
//! buys from one or gives to a guild only after so many days on which it
//! finished all its daily tasks; the days need not follow each other.
//!
//! The number of days is read again every few seconds
//! (`data/operations/trading.json`, or the file named by
//! `XLQY_TRADING_RULES`): a change counts without a restart. 0 lifts the limit.

use anyhow::{ensure, Result};
use serde::Deserialize;
use xlqy3_shared::models::PlayerState;

use crate::live_file::LiveRules;
use crate::world::World;

const FORMAT: &str = "xlqy-trading";
const VERSION: u32 = 1;
const MOST_DAYS: u16 = 365;

/// Refusal codes; the client has the words.
pub(crate) const LOCKED: &str = "trade-locked";
pub(crate) const PARTNER_LOCKED: &str = "partner-trade-locked";
pub(crate) const RED_LOCKED: &str = "red-trade-locked";
pub(crate) const PARTNER_RED_LOCKED: &str = "partner-red-trade-locked";
pub(crate) const SAME_IP_LOCKED: &str = "same-ip-trade-locked";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct TradingFile<'a> {
    format: &'a str,
    version: u32,
    unlock_daily_days: u16,
}

/// The days of finished daily tasks a character needs (0: no limit).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct TradingRules {
    pub(crate) unlock_daily_days: u16,
}

impl LiveRules for TradingRules {
    const PATH: &'static str = "operations/trading.json";
    const NAME: &'static str = "trading rules";

    fn parse(bytes: &[u8]) -> Result<Self> {
        let file: TradingFile<'_> = serde_json::from_slice(bytes)?;
        ensure!(
            file.format == FORMAT && file.version == VERSION,
            "unknown format {} {}",
            file.format,
            file.version
        );
        ensure!(
            file.unlock_daily_days <= MOST_DAYS,
            "unlock_daily_days must be at most {MOST_DAYS}, not {}",
            file.unlock_daily_days
        );
        Ok(Self { unlock_daily_days: file.unlock_daily_days })
    }

    fn install(self, world: &mut World) {
        world.trading = self;
    }
}

impl TradingRules {
    pub(crate) fn unlocked(self, player: &PlayerState) -> bool {
        player.afk.daily.finished_days() >= self.unlock_daily_days
    }

    /// What a refused character is told: the rule and how far it has come.
    pub(crate) fn explain(self, player: &PlayerState) -> String {
        xlqy3_shared::tr!(
            "新角色要做完{}天每日任务（不用连续）才能交易、摆摊、买摊位物品和捐献帮费，现在完成了{}天",
            self.unlock_daily_days,
            player.afk.daily.finished_days()
        )
    }
}

/// Why `player` and `partner` may not trade, if so.
pub(crate) fn refusal(
    world: &World,
    player: &PlayerState,
    partner: Option<&PlayerState>,
) -> Option<&'static str> {
    if world.data.pk_rules.is_red(player) {
        Some(RED_LOCKED)
    } else if partner.is_some_and(|partner| world.data.pk_rules.is_red(partner)) {
        Some(PARTNER_RED_LOCKED)
    } else if let Some(partner) =
        partner.filter(|partner| world.players_share_login_ip(&player.name, &partner.name))
    {
        tracing::warn!(
            target: "xlqy_audit",
            event = "same_ip_trade_blocked",
            player = %player.name,
            partner = %partner.name,
            "blocked same-IP trade between accounts"
        );
        Some(SAME_IP_LOCKED)
    } else if !world.trading.unlocked(player) {
        Some(LOCKED)
    } else if partner.is_some_and(|partner| !world.trading.unlocked(partner)) {
        Some(PARTNER_LOCKED)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live_file::LiveFile;
    use std::path::Path;

    fn file(days: u32) -> Vec<u8> {
        format!(r#"{{"format":"{FORMAT}","version":{VERSION},"unlock_daily_days":{days}}}"#).into()
    }

    fn after(days: u16) -> PlayerState {
        let mut player = PlayerState::default();
        player.afk.daily.earlier_days = days;
        player
    }

    fn watch() -> LiveFile<TradingRules> {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        LiveFile::open(&data, None).unwrap()
    }

    #[test]
    fn the_shipped_file_asks_for_seven_days() {
        // Arrange
        let rules = *watch().rules();

        // Act
        let unlocked = [0, 6, 7].map(|days| rules.unlocked(&after(days)));

        // Assert
        assert_eq!(rules.unlock_daily_days, 7);
        assert_eq!(unlocked, [false, false, true]);
    }

    #[test]
    fn zero_days_lift_the_limit() {
        // Arrange
        let rules = TradingRules::parse(&file(0)).unwrap();

        // Act
        let unlocked = rules.unlocked(&after(0));

        // Assert
        assert!(unlocked);
    }

    #[test]
    fn a_changed_file_gives_the_new_rules_once() {
        // Arrange
        let mut watch = watch();

        // Act
        let answers = [7, 10, 10].map(|days| watch.changed(Ok(file(days))).unwrap());

        // Assert
        assert_eq!(answers, [None, Some(TradingRules { unlock_daily_days: 10 }), None]);
    }

    #[test]
    fn a_broken_or_missing_file_keeps_the_rules() {
        // Arrange
        let mut watch = watch();
        let gone = std::io::Error::from(std::io::ErrorKind::NotFound);

        // Act
        let answers = [Ok(b"{".to_vec()), Ok(file(9_999)), Err(gone)]
            .map(|read| watch.changed(read).is_err());

        // Assert
        assert_eq!(answers, [true; 3]);
        assert_eq!(watch.rules().unlock_daily_days, 7);
    }

    #[test]
    fn either_side_can_stand_in_the_way_of_a_trade() {
        // Arrange
        let mut world = World::new(
            Default::default(),
            Default::default(),
            crate::passability::PassabilityMap::new(),
            Default::default(),
        );
        world.trading = TradingRules { unlock_daily_days: 7 };
        let (new, old) = (after(3), after(7));

        // Act
        let answers = [(&new, &old), (&old, &new), (&old, &old)]
            .map(|(player, partner)| refusal(&world, player, Some(partner)));

        // Assert
        assert_eq!(answers, [Some(LOCKED), Some(PARTNER_LOCKED), None]);
    }
}
