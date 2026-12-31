//! What a character may do, or is paid for, so many times a day (owner
//! decisions 2026-12-28 and 2026-12-29).
//!
//! The numbers are `event_rewards` in `data/v3/economy.json`. The counts stand
//! in the `Day` section of the character's task values, which the source day
//! change clears and the save already carries. The scripts ask and count
//! through two hosts of their own, put in when the scripts are loaded:
//! `task_ir::event_rewards` and `death_scripts::daily_rewards`.

use crate::task_state;
use xlqy3_shared::{models::PlayerState, tr};

pub(crate) const DAY: &str = "Day";
/// Tells whoever has had enough, and sets [`REFUSED`].
pub(crate) const ASK: &str = "AskDaily";
/// The same, and counts whoever has not.
pub(crate) const CLAIM: &str = "ClaimDaily";
/// The script variable that is 1 for whoever was told no, and 0 otherwise.
pub(crate) const REFUSED: &str = "DailyRefused";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Daily {
    /// 驱赶年兽: beasts that leave a 春节小礼包.
    Beast,
    /// 锄草: fields weeded with the 寻宝锄.
    Weeding,
    /// 幽冥令: exchanges with 杭州城守将.
    Tokens,
    /// 杭州城怪人: the monsters that they let out.
    Stranger,
    /// 赶走放火人: the soldiers behind the arsonists.
    Arson,
    /// The 天眼灵符 used up for them.
    ArsonCall,
    /// 农田保卫战: the monsters of the fields.
    Farm,
    /// The 五行显形符 used up for them.
    FarmCall,
    /// 惩恶缉毒: the whole task.
    Drugs,
    /// 红娘: wedding invitations to everybody online.
    Invitations,
}

impl Daily {
    pub(crate) const ALL: &'static [Self] = &[
        Self::Beast,
        Self::Weeding,
        Self::Tokens,
        Self::Stranger,
        Self::Arson,
        Self::ArsonCall,
        Self::Farm,
        Self::FarmCall,
        Self::Drugs,
        Self::Invitations,
    ];

    /// The one that is counted under `key`.
    pub(crate) fn of(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|daily| daily.key() == key)
    }

    /// Where the count stands. 年兽, 锄草活动 and 惩恶缉毒 are the source's own.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Beast => tr!("年兽"),
            Self::Weeding => tr!("锄草活动"),
            Self::Tokens => tr!("幽冥令兑换"),
            Self::Stranger => tr!("杭州城怪人"),
            Self::Arson => tr!("赶走放火人"),
            Self::ArsonCall => tr!("天眼灵符"),
            Self::Farm => tr!("农田保卫战"),
            Self::FarmCall => tr!("五行显形符"),
            Self::Drugs => tr!("惩恶缉毒"),
            Self::Invitations => tr!("全服请柬"),
        }
    }

    pub(crate) fn limit(self) -> i32 {
        let rules = crate::v3_config::current().economy.event_rewards;
        match self {
            Self::Beast => rules.beast_chase_daily,
            Self::Weeding => rules.weeding_daily,
            Self::Tokens => rules.token_exchange_daily,
            Self::Stranger => rules.stranger_daily,
            Self::Arson | Self::ArsonCall => rules.arsonist_daily,
            Self::Farm | Self::FarmCall => rules.farmland_daily,
            Self::Drugs => rules.drug_task_daily,
            Self::Invitations => rules.wedding_invitations_daily,
        }
    }

    pub(crate) fn had(self, player: &PlayerState) -> i32 {
        task_state::source_value(player, DAY, self.key())
    }

    /// What a charm calls out is worth nothing to whoever has had today's
    /// rewards.
    fn worth_it(self, player: &PlayerState) -> bool {
        let reward = match self {
            Self::ArsonCall => Self::Arson,
            Self::FarmCall => Self::Farm,
            _ => return true,
        };
        reward.had(player) < reward.limit()
    }

    /// What a player is told who may not have `more` today.
    pub(crate) fn no_more(self, player: &PlayerState, more: i32) -> Option<String> {
        let limit = self.limit();
        if self.had(player).saturating_add(more) <= limit && self.worth_it(player) {
            return None;
        }
        Some(match self {
            Self::Beast => tr!(
                "您今天已经赶跑{}次年兽，今天的奖励领完了，请明天再来。爆竹没有用掉。",
                limit
            ),
            Self::Weeding => tr!("您今天已经锄草{}次，次数用完了，请明天再来。", limit),
            Self::Tokens => tr!(
                "您今天已经用幽冥令兑换了{}次，次数用完了，请明天再来。幽冥令没有用掉。",
                limit
            ),
            Self::Stranger => tr!(
                "杭州城怪人的奖励每天{}次，您今天已经领完，请明天再来。",
                limit
            ),
            Self::Arson => tr!(
                "赶走放火人的奖励每天{}次，您今天已经领完，请明天再来。",
                limit
            ),
            Self::ArsonCall => tr!(
                "赶走放火人每天{}次，您今天的次数用完了，请明天再来。天眼灵符没有用掉。",
                limit
            ),
            Self::Farm => tr!(
                "农田保卫战的奖励每天{}次，您今天已经领完，请明天再来。",
                limit
            ),
            Self::FarmCall => tr!(
                "农田保卫战每天{}次，您今天的次数用完了，请明天再来。五行显形符没有用掉。",
                limit
            ),
            Self::Drugs => tr!("惩恶缉毒每天只能完成{}次，请明天再来。", limit),
            Self::Invitations => tr!(
                "给全服玩家发请柬每人每天{}次，您今天已经发过了，请明天再来。这次没有收您的钱。",
                limit
            ),
        })
    }
}
