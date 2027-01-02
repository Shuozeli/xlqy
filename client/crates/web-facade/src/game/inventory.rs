//! 移动 / 拆分 / 整理, 加点 and 仓库金钱 through the shared typed commands.

use xlqy_app::ClientCommand;
use xlqy_core::ServerAction;

use super::items::{first_free, ItemAction, BAG_SLOTS};
use super::Panel;
use crate::WebClient;

/// Source stat order of the 加点 form (`alloc` argument names).
pub const STATS: [(&str, &str); 4] = [
    ("strength", "力量"),
    ("celerity", "敏捷"),
    ("body", "体质"),
    ("soul", "灵力"),
];

fn slot(value: u32) -> Result<u16, String> {
    u16::try_from(value).map_err(|_| xlqy_core::tr!("无效的格子").to_owned())
}

impl WebClient {
    pub(super) fn inventory_command(&self, action: ItemAction) -> Result<ClientCommand, String> {
        let world = self.world().ok_or(xlqy_core::tr!("尚未进入游戏"))?;
        let action = match action {
            ItemAction::Move { bag_slot, to_slot } => {
                if bag_slot == to_slot || to_slot >= BAG_SLOTS {
                    return Err(xlqy_core::tr!("请选择另一个背包格子").into());
                }
                ServerAction::Act {
                    verb: "movebag".into(),
                    arg: bag_slot.to_string(),
                    idx: u64::from(to_slot),
                }
            }
            ItemAction::Split { bag_slot, quantity } => {
                let item = world
                    .bag
                    .iter()
                    .find(|item| item.i == i64::from(bag_slot) && !item.name.is_empty())
                    .ok_or(xlqy_core::tr!("这一格没有物品"))?;
                if item.qty < 2 || quantity == 0 || i64::from(quantity) >= item.qty {
                    return Err(xlqy_core::tr!("拆分数量应在 1 到 {} 之间", (item.qty - 1).max(1)));
                }
                let free = first_free(
                    world
                        .bag
                        .iter()
                        .filter(|item| !item.name.is_empty())
                        .map(|item| item.i),
                    BAG_SLOTS,
                )
                .ok_or(xlqy_core::tr!("背包已满"))?;
                return Ok(ClientCommand::SplitItem {
                    from_slot: slot(bag_slot)?,
                    quantity: u16::try_from(quantity).unwrap_or(u16::MAX),
                    to_slot: slot(free)?,
                });
            }
            ItemAction::Sort => ServerAction::Act {
                verb: "sortbag".into(),
                arg: String::new(),
                idx: 0,
            },
            ItemAction::Allocate { stat, points } => {
                let (name, _) = STATS.get(stat as usize).ok_or(xlqy_core::tr!("无效的属性"))?;
                let available = world.char.base_pts.max(0);
                if points == 0 || i64::from(points) > available {
                    return Err(xlqy_core::tr!(fmt "可分配点数为 {available}"));
                }
                ServerAction::Act {
                    verb: "alloc".into(),
                    arg: (*name).into(),
                    idx: u64::from(
                        u8::try_from(points).map_err(|_| xlqy_core::tr!("每次最多分配255点"))?,
                    ),
                }
            }
            ItemAction::StoreBatch { deposit, picks } => {
                if !matches!(self.game.panel, Panel::Warehouse { .. }) {
                    return Err(xlqy_core::tr!("请先到客栈找店小二打开仓库").into());
                }
                ServerAction::StoreBatch { deposit, picks }
            }
            ItemAction::StoreGold { deposit, amount } => {
                if !matches!(self.game.panel, Panel::Warehouse { .. }) {
                    return Err(xlqy_core::tr!("请先到客栈找店小二打开仓库").into());
                }
                let available = if deposit {
                    world.char.gold
                } else {
                    world.store_gold
                };
                let amount = i64::from(amount);
                if amount > available {
                    return Err(xlqy_core::tr!("余额不足，请重新输入金额").into());
                }
                if amount == 0 {
                    return Err(xlqy_core::tr!("没有可存取的金钱").into());
                }
                ServerAction::TransferStoreGold {
                    amount: if deposit { amount } else { -amount },
                }
            }
            _ => return Err("无法执行这个操作".into()),
        };
        ClientCommand::try_from(action).map_err(|_| xlqy_core::tr!("无法执行这个操作").to_owned())
    }
}
