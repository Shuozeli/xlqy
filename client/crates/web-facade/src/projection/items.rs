use xlqy_core::i18n::DisplayNames;
use xlqy_core::world::{ItemDef, ItemInstance, WorldSnapshot};

use super::ItemRowView;

/// Source equip array order (`EquipSlot::to_idx`).
const EQUIP_LABELS: [&str; 10] = [
    "头戴", "佩戴", "戒指", "戒指", "护腕", "衣服", "鞋子", "武器", "坐骑", "宠物",
];

/// `item-visual/<16 hex>` → `<16 hex>`; anything else has no public icon.
pub(super) fn icon_id(visual: &str) -> String {
    let id = visual.strip_prefix("item-visual/").unwrap_or(visual);
    let valid = id.len() == 16 && id.bytes().all(|byte| byte.is_ascii_hexdigit());
    if valid {
        id.to_ascii_lowercase()
    } else {
        String::new()
    }
}

fn visual_of<'a>(item: &'a ItemInstance, defs: &'a [ItemDef]) -> &'a str {
    if !item.icon.is_empty() {
        return &item.icon;
    }
    defs.iter()
        .find(|def| def.definition_id == item.definition_id)
        .map_or("", |def| def.visual_asset_id.as_str())
}

/// The original item hint (`KmItem::DrawHint`) as plain text lines, without
/// the first name line the row already shows.
fn detail(item: &ItemInstance, world: &WorldSnapshot) -> Vec<String> {
    xlqy_core::item_instance_tooltip(world, item).map_or_else(Vec::new, |tooltip| {
        xlqy_core::item_hint::hint_lines(&tooltip)
            .into_iter()
            .skip(1)
            .map(|line| line.text)
            .collect()
    })
}

fn row(
    item: &ItemInstance,
    world: &WorldSnapshot,
    names: &DisplayNames,
    slot_label: String,
) -> ItemRowView {
    let defs = world.item_defs.as_slice();
    ItemRowView {
        discard_guard: item.discard_guard.to_string(),
        slot: u32::try_from(item.i).unwrap_or(0),
        slot_label,
        // Display only: actions address items by slot, never by name.
        name: names.display(&item.name).to_owned(),
        icon_id: icon_id(visual_of(item, defs)),
        quantity: u32::try_from(item.qty.max(1)).unwrap_or(u32::MAX),
        quality: u32::try_from(item.quality.clamp(0, 3)).unwrap_or(0),
        usable: item.usable,
        equippable: item.equippable,
        detail: detail(item, world),
    }
}

pub(super) fn equipment(
    items: &[ItemInstance],
    world: &WorldSnapshot,
    names: &DisplayNames,
) -> Vec<ItemRowView> {
    let mut rows: Vec<_> = items
        .iter()
        .filter(|item| !item.name.is_empty())
        .map(|item| {
            let label = usize::try_from(item.i)
                .ok()
                .and_then(|index| EQUIP_LABELS.get(index).copied())
                .map_or(xlqy_core::tr!("装备"), |label| xlqy_core::i18n::tr_ui(label));
            row(item, world, names, label.to_owned())
        })
        .collect();
    rows.sort_by_key(|row| row.slot);
    rows
}

pub(super) fn slots(
    items: &[ItemInstance],
    world: &WorldSnapshot,
    names: &DisplayNames,
) -> Vec<ItemRowView> {
    let mut rows: Vec<_> = items
        .iter()
        .filter(|item| !item.name.is_empty())
        .map(|item| row(item, world, names, xlqy_core::tr!("第{}格", item.i + 1)))
        .collect();
    rows.sort_by_key(|row| row.slot);
    rows
}
