use super::{ItemContainer, ItemListModel, ItemListView, ItemRow, ItemSelection};
use crate::{ItemDef, ItemInstance, ItemKind, WorldSnapshot};

pub(super) fn instances(world: &WorldSnapshot, container: ItemContainer) -> &[ItemInstance] {
    match container {
        ItemContainer::Equipment => &world.equip,
        ItemContainer::Bag => &world.bag,
        ItemContainer::Storage => &world.store,
        ItemContainer::Sale => &world.sale,
        ItemContainer::Craft => &world.craft,
        ItemContainer::Trade => &world.trade.mine.items,
    }
}

pub(super) fn definition<'a>(world: &'a WorldSnapshot, item: &ItemInstance) -> Option<&'a ItemDef> {
    crate::item_catalogue::definition_by_id(&world.item_defs, &item.definition_id)
}

pub(super) fn current(world: &WorldSnapshot, selection: &ItemSelection) -> bool {
    let mut matches = instances(world, selection.container)
        .iter()
        .filter(|i| i.i == selection.item.i);
    matches.next() == Some(&selection.item) && matches.next().is_none()
}

fn kind_label(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Hat => crate::tr!("帽子"),
        ItemKind::Adorn => crate::tr!("佩戴"),
        ItemKind::Ring => crate::tr!("戒指"),
        ItemKind::Wrist => crate::tr!("护腕"),
        ItemKind::Cloth => crate::tr!("衣服"),
        ItemKind::Shoes => crate::tr!("鞋子"),
        ItemKind::Weapon => crate::tr!("武器"),
        ItemKind::Mount => crate::tr!("坐骑"),
        ItemKind::Pet => crate::tr!("宠物"),
        ItemKind::Gem => crate::tr!("宝石"),
        ItemKind::Material => crate::tr!("材料"),
        ItemKind::Food => crate::tr!("食物"),
        ItemKind::PetFood => crate::tr!("宠粮"),
        ItemKind::Charm => "符纸",
        ItemKind::Task => "任务",
        ItemKind::Obj => crate::tr!("物品"),
        ItemKind::Unknown => crate::tr!("未知"),
    }
}

pub fn project_items(model: &ItemListModel, world: &WorldSnapshot) -> ItemListView {
    let selected = model
        .selected
        .as_ref()
        .filter(|s| s.container == model.container && current(world, s))
        .cloned();
    let rows = instances(world, model.container)
        .iter()
        .map(|item| {
            let def = definition(world, item);
            let selection = ItemSelection {
                container: model.container,
                item: item.clone(),
            };
            ItemRow {
                selected: selected.as_ref() == Some(&selection),
                selection,
                columns: [
                    item.name.clone(),
                    def.map_or(crate::tr!("未知"), |d| kind_label(d.kind)).into(),
                    item.qty.to_string(),
                    def.map(|d| d.req.level.to_string())
                        .unwrap_or_else(|| "—".into()),
                    def.and_then(|d| d.source_cost)
                        .map(|cost| (cost / 2).to_string())
                        .unwrap_or_else(|| "—".into()),
                    usize::try_from(item.item_class)
                        .ok()
                        .and_then(|i| [crate::tr!("凡器"), crate::tr!("法器"), crate::tr!("宝器"), crate::tr!("仙器"), crate::tr!("神器")].get(i).copied())
                        .unwrap_or(crate::tr!("未知"))
                        .into(),
                    [crate::tr!("无"), crate::tr!("金"), crate::tr!("木"), crate::tr!("水"), crate::tr!("火"), crate::tr!("土")]
                        .get(usize::from(item.wu_xing))
                        .copied()
                        .unwrap_or(crate::tr!("未知"))
                        .into(),
                    item.wear.to_string(),
                    def.map(|d| d.description.clone())
                        .unwrap_or_else(|| crate::tr!("缺少物品定义").into()),
                ],
            }
        })
        .collect();
    let feedback = if !model.feedback.is_empty() {
        model.feedback.clone()
    } else {
        world
            .last_shop_result
            .as_ref()
            .filter(|r| r.shop_id.is_empty() && r.quantity > 0)
            .map(|r| {
                if r.ok {
                    crate::tr!("已出售 {} × {}", crate::i18n::display_name(&r.item_name), r.quantity)
                } else {
                    match r.reason.as_str() {
                        "normal-shop-disabled-outside-city" => crate::tr!("回城后才能出售！").into(),
                        "sell-bound-item" => crate::tr!("认主绑定物品不能卖出").into(),
                        "sell-cash-shop-item" => crate::tr!("藏珍阁物品不能卖出").into(),
                        "item-cannot-be-traded" => crate::tr!("此物品不可交易").into(),
                        _ => crate::action_feedback::rejection_message(&r.reason),
                    }
                }
            })
            .unwrap_or_default()
    };
    ItemListView {
        selected_shop: model.selected_shop,
        container: model.container,
        rows,
        selected,
        feedback,
    }
}
