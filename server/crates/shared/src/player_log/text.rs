//! The short Chinese 日志 line of an entry, built only from its typed fields.
//!
//! Every line is one `tr!` template with no two placeholders side by side
//! (a quantity of one and each currency get their own template), so an
//! English session's send boundary can match the line back and translate
//! it (`i18n::panels`).

use super::{PlayerLogEntry, PlayerLogKind, CURRENCY_ITEM_GOLD, KILLER_PLAYER};

fn signed(value: i64) -> String {
    if value > 0 {
        format!("+{value}")
    } else {
        value.to_string()
    }
}

/// Same labels as the clients' `core::assistant::runtime_text::stop_reason_label`
/// (wire `AssistantStopReason`).
fn stop_reason_label(code: i32) -> Option<&'static str> {
    match code {
        1 => Some(crate::tr!("用户停止")),
        2 => Some(crate::tr!("已由手动操作接管")),
        3 => Some(crate::tr!("角色死亡")),
        4 => Some(crate::tr!("地图已切换")),
        5 => Some(crate::tr!("正在进行互斥操作")),
        6 => Some(crate::tr!("没有在线控制端")),
        7 => Some(crate::tr!("没有可用技能")),
        8 => Some(crate::tr!("状态同步异常")),
        9 => Some(crate::tr!("服务端已重启")),
        _ => None,
    }
}

impl PlayerLogEntry {
    fn death_text(&self) -> String {
        let place = if self.place.is_empty() {
            String::new()
        } else {
            crate::tr!("在{}", self.place)
        };
        match (self.counterpart.as_str(), self.before) {
            ("", _) if place.is_empty() => crate::tr!("死亡").into(),
            ("", _) => crate::tr!(fmt "{place}死亡"),
            (killer, KILLER_PLAYER) => crate::tr!(fmt "{place}被玩家{killer}击败"),
            (killer, _) => crate::tr!(fmt "{place}被{killer}击败"),
        }
    }
}

fn spent(gold_delta: i64) -> String {
    if gold_delta < 0 {
        crate::tr!("，花费{}金钱", -gold_delta)
    } else {
        String::new()
    }
}

impl PlayerLogEntry {
    pub fn text(&self) -> String {
        let subject = &self.subject;
        // `×n` is shown unless the quantity is one.
        let many = self.quantity != 1;
        let q = self.quantity;
        let item_gold = self.before == CURRENCY_ITEM_GOLD;
        let amount = self.amount;
        match self.kind {
            PlayerLogKind::Kill if self.quantity > 0 => {
                crate::tr!("击败了{subject}，经验+{}", self.quantity)
            }
            PlayerLogKind::Kill => crate::tr!(fmt "击败了{subject}"),
            PlayerLogKind::Pickup if many => crate::tr!("拾取了{subject}×{}", q),
            PlayerLogKind::Pickup => crate::tr!(fmt "拾取了{subject}"),
            PlayerLogKind::ItemGained if !self.counterpart.is_empty() => {
                if many {
                    crate::tr!("从{}处交易获得{subject}×{}", self.counterpart, q)
                } else {
                    crate::tr!("从{}处交易获得{subject}", self.counterpart)
                }
            }
            PlayerLogKind::ItemGained if many => crate::tr!("获得了{subject}×{}", q),
            PlayerLogKind::ItemGained => crate::tr!(fmt "获得了{subject}"),
            PlayerLogKind::ItemLost if !self.counterpart.is_empty() => {
                if many {
                    crate::tr!("交易给{}：{subject}×{}", self.counterpart, q)
                } else {
                    crate::tr!("交易给{}：{subject}", self.counterpart)
                }
            }
            PlayerLogKind::ItemLost if many => crate::tr!("交出了{subject}×{}", q),
            PlayerLogKind::ItemLost => crate::tr!(fmt "交出了{subject}"),
            PlayerLogKind::ShopBuy => match (many, item_gold) {
                (true, true) => crate::tr!("购买了{subject}×{}，花费{}元宝", q, amount),
                (true, false) => crate::tr!("购买了{subject}×{}，花费{}金钱", q, amount),
                (false, true) => crate::tr!("购买了{subject}，花费{}元宝", amount),
                (false, false) => crate::tr!("购买了{subject}，花费{}金钱", amount),
            },
            PlayerLogKind::ShopSell => match (many, item_gold) {
                (true, true) => crate::tr!("出售了{subject}×{}，得到{}元宝", q, amount),
                (true, false) => crate::tr!("出售了{subject}×{}，得到{}金钱", q, amount),
                (false, true) => crate::tr!("出售了{subject}，得到{}元宝", amount),
                (false, false) => crate::tr!("出售了{subject}，得到{}金钱", amount),
            },
            PlayerLogKind::TradeGold => {
                crate::tr!(
                    "与{}交易，金钱{}",
                    self.counterpart,
                    signed(self.gold_delta)
                )
            }
            PlayerLogKind::UpgradeSucceeded => crate::tr!(
                "强化{subject}成功：{}星→{}星{}",
                self.before,
                self.after,
                spent(self.gold_delta)
            ),
            PlayerLogKind::UpgradeFailed => crate::tr!(
                "强化{subject}失败：{}星→{}星{}",
                self.before,
                self.after,
                spent(self.gold_delta)
            ),
            PlayerLogKind::ItemTierUp if self.gold_delta < 0 => crate::tr!(
                "装备升级：{}→{subject}，花费{}金钱",
                self.counterpart,
                -self.gold_delta
            ),
            PlayerLogKind::ItemTierUp => crate::tr!("装备升级：{}→{subject}", self.counterpart),
            PlayerLogKind::QuestAccepted => crate::tr!(fmt "接受了任务「{subject}」"),
            PlayerLogKind::QuestCompleted => crate::tr!(fmt "完成了任务「{subject}」"),
            PlayerLogKind::PlayerLevelUp => crate::tr!("等级提升到{}级", self.after),
            PlayerLogKind::PetLevelUp => crate::tr!("宠物{subject}升到了{}级", self.after),
            PlayerLogKind::Died => self.death_text(),
            PlayerLogKind::GoldChanged => {
                crate::tr!("金钱{}，现有{}", signed(self.gold_delta), self.amount)
            }
            PlayerLogKind::AssistantStarted => crate::tr!("开始挂机（仙侣助手）").into(),
            PlayerLogKind::AssistantStopped => match stop_reason_label(self.before) {
                Some(reason) => crate::tr!(fmt "停止挂机（仙侣助手）：{reason}"),
                None => crate::tr!("停止挂机（仙侣助手）").into(),
            },
            PlayerLogKind::EquipmentEffectExpired => {
                crate::tr!("{subject}的限时特效「{}」已到期", self.counterpart)
            }
            PlayerLogKind::EquipmentEffectApplied => crate::tr!(
                "{subject}获得限时特效「{}」，剩余{}天",
                self.counterpart,
                self.after
            ),
            PlayerLogKind::EquipmentForged => {
                crate::tr!("{subject}锻造成神器{}", spent(self.gold_delta))
            }
            PlayerLogKind::EquipmentRefined => {
                crate::tr!("{subject}洗练：{}", self.counterpart)
            }
            PlayerLogKind::AfkTaskSkipped => {
                crate::tr!("任务挂机跳过「{subject}」：{}", self.counterpart)
            }
            PlayerLogKind::AfkQuestStopped => crate::tr!("任务挂机停止：{}", self.counterpart),
            PlayerLogKind::OfflineSettled => crate::tr!(
                "离线挂机结算{}分钟：元神+{}，仙币+{}",
                self.quantity,
                self.amount,
                self.gold_delta
            ),
            PlayerLogKind::Unknown => String::new(),
        }
    }
}
