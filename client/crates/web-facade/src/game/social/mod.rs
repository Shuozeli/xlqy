//! 好友 / 队伍 / 帮派 / 交易 through the shared typed commands. Names and ids
//! are resolved from the authoritative world projection here; the page only
//! sends row indices and form text.

mod friends_team;
mod guild;
mod model;
mod trade;

pub use model::{GuildAction, SocialAction, TradeAction};
pub use trade::TRADE_SLOTS;
