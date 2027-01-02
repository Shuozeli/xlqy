//! 背包 / 装备 / 仓库 / 商店 actions through the shared typed commands
//! (`ServerAction` → `ClientCommand` with the app's validation).

use xlqy_app::ClientCommand;
use xlqy_core::{ServerAction, SlotRef};

use super::Panel;
use crate::WebClient;

/// Capacities shared by the warehouse and bag panels.
pub const STORE_SLOTS: u32 = xlqy_core::STORE_SLOT_COUNT;
pub const BAG_SLOTS: u32 = xlqy_core::BAG_SLOT_COUNT;

/// A text-client item intent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemAction {
    Use {
        bag_slot: u32,
    },
    Equip {
        bag_slot: u32,
    },
    Unequip {
        equip_slot: u32,
    },
    /// Guard is captured before opening the drawer's confirmation.
    Discard {
        bag_slot: u32,
        guard: u64,
        menu: bool,
    },
    StoreBatch {
        deposit: bool,
        picks: Vec<(u16, u64)>,
    },
    Deposit {
        bag_slot: u32,
    },
    Withdraw {
        store_slot: u32,
    },
    Buy {
        index: u32,
        quantity: u32,
    },
    Sell {
        bag_slot: u32,
        quantity: u32,
    },
    ClosePanel,
    /// 移动 a bag item to another bag slot (swap when occupied).
    Move {
        bag_slot: u32,
        to_slot: u32,
    },
    /// 拆分 `quantity` into the first empty bag slot.
    Split {
        bag_slot: u32,
        quantity: u32,
    },
    /// 整理背包.
    Sort,
    /// 加点: 0 力量 1 敏捷 2 体质 3 灵力.
    Allocate {
        stat: u32,
        points: u32,
    },
    /// 仓库金钱: deposit (存钱) or withdraw (取钱).
    StoreGold {
        deposit: bool,
        amount: u32,
    },
}

pub(super) fn first_free(occupied: impl Iterator<Item = i64>, capacity: u32) -> Option<u32> {
    let taken: std::collections::HashSet<i64> = occupied.collect();
    (0..capacity).find(|slot| !taken.contains(&i64::from(*slot)))
}

impl WebClient {
    pub(crate) fn item_action(&mut self, action: ItemAction) {
        match self.item_command(action) {
            Ok(Some(command)) => self.send_command(&command),
            Ok(None) => {}
            Err(reason) => self.game.notice(reason),
        }
        self.revision = self.revision.wrapping_add(1);
    }

    fn item_command(&mut self, action: ItemAction) -> Result<Option<ClientCommand>, String> {
        let world = self.world().ok_or(xlqy_core::tr!("尚未进入游戏"))?;
        let act = |verb: &str, arg: String, idx: u32| ServerAction::Act {
            verb: verb.into(),
            arg,
            idx: u64::from(idx),
        };
        let action = match action {
            ItemAction::Use { bag_slot } => act("use", String::new(), bag_slot),
            ItemAction::Equip { bag_slot } => act("equip", String::new(), bag_slot),
            ItemAction::Unequip { equip_slot } => act("unequip", String::new(), equip_slot),
            ItemAction::Discard {
                bag_slot,
                guard,
                menu,
            } => {
                let item = world
                    .bag
                    .iter()
                    .find(|item| item.i == i64::from(bag_slot) && !item.name.is_empty())
                    .ok_or(xlqy_core::tr!("这一格没有物品"))?;
                if guard == 0 || item.discard_guard == 0 {
                    return Err(xlqy_core::tr!("物品信息未同步，请更新客户端并重新登录。").into());
                }
                if guard != item.discard_guard {
                    return Err(xlqy_core::tr!("物品已变化，请重新确认").into());
                }
                let slot = u16::try_from(bag_slot).map_err(|_| xlqy_core::tr!("无效的格子"))?;
                let target = if menu {
                    xlqy_core::DiscardTarget::Menu(slot)
                } else {
                    xlqy_core::DiscardTarget::Drop {
                        slot,
                        quantity: u16::try_from(item.qty)
                            .map_err(|_| xlqy_core::tr!("数量无效"))?,
                    }
                };
                ServerAction::Discard { target, guard }
            }
            ItemAction::Deposit { bag_slot } => {
                if !matches!(self.game.panel, Panel::Warehouse { .. }) {
                    return Err(xlqy_core::tr!("请先到客栈找店小二打开仓库").into());
                }
                let free = first_free(
                    world
                        .store
                        .iter()
                        .filter(|item| !item.name.is_empty())
                        .map(|item| item.i),
                    STORE_SLOTS,
                )
                .ok_or(xlqy_core::tr!("仓库已满"))?;
                ServerAction::MoveItem {
                    from: SlotRef::Bag(bag_slot),
                    to: SlotRef::Storage(free),
                }
            }
            ItemAction::Withdraw { store_slot } => {
                if !matches!(self.game.panel, Panel::Warehouse { .. }) {
                    return Err(xlqy_core::tr!("请先到客栈找店小二打开仓库").into());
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
                ServerAction::MoveItem {
                    from: SlotRef::Storage(store_slot),
                    to: SlotRef::Bag(free),
                }
            }
            ItemAction::Buy { index, quantity } => {
                let shop = world
                    .shop
                    .as_ref()
                    .filter(|_| self.game.panel == Panel::Shop);
                let shop = shop.ok_or(xlqy_core::tr!("商店没有打开"))?;
                let entry = shop.items.get(index as usize).ok_or(xlqy_core::tr!("没有这件商品"))?;
                // Never reduce a purchase: the server charges what is sent.
                let quantity = u16::try_from(quantity)
                    .ok()
                    .filter(|quantity| (1..=xlqy_core::ITEM_STACK_LIMIT).contains(quantity))
                    .ok_or(xlqy_core::tr!("一次最多购买10000个"))?;
                ServerAction::BuyItem {
                    shop_id: shop.shop_id.clone(),
                    npc_id: shop.npc_id.clone(),
                    item_name: entry.item_name.clone(),
                    quantity,
                }
            }
            ItemAction::Sell { bag_slot, quantity } => {
                let shop = world
                    .shop
                    .as_ref()
                    .filter(|_| self.game.panel == Panel::Shop);
                let shop = shop.ok_or(xlqy_core::tr!("商店没有打开"))?;
                ServerAction::SellItem {
                    shop_id: shop.shop_id.clone(),
                    npc_id: shop.npc_id.clone(),
                    bag_slot: u16::try_from(bag_slot).map_err(|_| xlqy_core::tr!("无效的格子"))?,
                    quantity: u16::try_from(quantity).unwrap_or(u16::MAX),
                }
            }
            ItemAction::ClosePanel => {
                self.game.panel = Panel::None;
                return Ok(None);
            }
            other => return self.inventory_command(other).map(Some),
        };
        ClientCommand::try_from(action)
            .map(Some)
            .map_err(|_| xlqy_core::tr!("无法执行这个操作").to_owned())
    }
}
