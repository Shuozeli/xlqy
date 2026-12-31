//! What the staff reads instead of numbers.

use xlqy3_shared::item_ledger::Kind;
use xlqy3_shared::tr;

use super::diff::MONEY;

pub(super) fn kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Unknown => tr!("来源不明"),
        Kind::Opening => tr!("上线"),
        Kind::Gap => tr!("账本缺口"),
        Kind::FirstSeen => tr!("账本开始时已有"),
        Kind::NewCharacter => tr!("新角色"),
        Kind::Login => tr!("登录"),
        Kind::Admin => tr!("管理改动"),
        Kind::Kill => tr!("击杀"),
        Kind::Pickup => tr!("捡起"),
        Kind::Gather => tr!("采集"),
        Kind::Fight => tr!("战斗"),
        Kind::Death => tr!("死亡掉落"),
        Kind::Robbed => tr!("被抢"),
        Kind::WorldBoss => tr!("世界首领"),
        Kind::Dungeon => tr!("副本"),
        Kind::Tower => tr!("通天塔"),
        Kind::Script => tr!("脚本"),
        Kind::Quest => tr!("任务"),
        Kind::Reward => tr!("奖励"),
        Kind::Mail => tr!("邮件"),
        Kind::GiftCode => tr!("礼包码"),
        Kind::Welfare => tr!("福利"),
        Kind::Commission => tr!("委托与挂机"),
        Kind::ShopBuy => tr!("商店买入"),
        Kind::ShopSell => tr!("卖给商店"),
        Kind::ItemService => tr!("修理等服务"),
        Kind::Trade => tr!("交易"),
        Kind::Stall => tr!("摆摊"),
        Kind::StallFee => tr!("摊位费"),
        Kind::Warehouse => tr!("仓库"),
        Kind::Travel => tr!("移动传送"),
        Kind::Chat => tr!("喊话"),
        Kind::Craft => tr!("制造"),
        Kind::Forge => tr!("强化"),
        Kind::Refine => tr!("洗练"),
        Kind::Inlay => tr!("镶嵌"),
        Kind::Enchant => tr!("附魔"),
        Kind::Recycle => tr!("回收"),
        Kind::Pet => tr!("宠物"),
        Kind::Gacha => tr!("抽取"),
        Kind::Skill => tr!("技能"),
        Kind::Points => tr!("加点"),
        Kind::UseItem => tr!("使用物品"),
        Kind::Discard => tr!("丢弃"),
        Kind::Expired => tr!("过期"),
        Kind::Arrange => tr!("整理"),
        Kind::Revive => tr!("复活"),
        Kind::Guild => tr!("帮派"),
        Kind::Social => tr!("好友婚姻"),
        Kind::Team => tr!("组队"),
        Kind::Settings => tr!("其他操作"),
        Kind::Timer => tr!("定时"),
    }
}

/// The money and points, in the order of [`MONEY`].
pub(super) fn money() -> [&'static str; MONEY.len()] {
    [
        tr!("仙币"),
        tr!("元宝"),
        tr!("元神"),
        tr!("声望"),
        tr!("寻宝积分"),
        tr!("文采"),
    ]
}

/// Kind and detail, as they are stored, in words.
pub(super) fn source(number: u8, detail: &str, assistant: bool) -> String {
    let known = Kind::numbered(number);
    let mut text = known.map_or_else(|| number.to_string(), |known| kind(known).to_owned());
    match known {
        Some(Kind::Unknown) => {
            let (last, detail) = detail.split_once(':').unwrap_or(("", ""));
            if let Ok(last) = last.parse() {
                text += &tr!("（上一步：{}）", source(last, detail, false));
            }
        }
        Some(Kind::Gap) if detail == GAP_QUEUE => text += tr!("（账本来不及写）"),
        Some(Kind::Gap) if detail == GAP_OPENING => text += tr!("（上线时发现）"),
        _ if detail.is_empty() => {}
        Some(Kind::Admin) => text += &tr!("（第 {} 号）", detail),
        _ => text += &format!("：{detail}"),
    }
    if assistant {
        text += tr!("［助手］");
    }
    text
}

/// Details of [`Kind::Gap`].
pub(super) const GAP_QUEUE: &str = "queue";
pub(super) const GAP_OPENING: &str = "opening";
