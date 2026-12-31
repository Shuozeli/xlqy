//! Name, enchant, quantity, price, and requirement lines.
use super::model::{HintLine, HintTone};
use crate::{ItemKind, ItemTooltip};

pub(super) const WEAPON: usize = 6;
pub(super) const PET: usize = 8;
pub(super) const FOOD: usize = 11;
pub(super) const PET_FOOD: usize = 12;

const STARS: [&str; 16] = [
    "★☆☆☆☆☆☆☆☆☆☆",
    "★★☆☆☆☆☆☆☆☆☆",
    "★★★☆☆☆☆☆☆☆☆",
    "★★★★☆☆☆☆☆☆☆",
    "★★★★★☆☆☆☆☆☆",
    "★★★★★★☆☆☆☆☆",
    "★★★★★★★☆☆☆☆",
    "★★★★★★★★☆☆☆",
    "★★★★★★★★★☆☆",
    "★★★★★★★★★★☆",
    "★★★★★★★★★★★",
    "●★★★★★★★★★★",
    "●●★★★★★★★★★",
    "●●●★★★★★★★★",
    "●●●●★★★★★★★",
    "●●●●●★★★★★★",
];

/// The source item-kind index (ITEM_*) and its label.
pub(super) fn kind_index(kind: ItemKind) -> usize {
    kind_entry(kind).1
}

fn kind_entry(kind: ItemKind) -> (&'static str, usize) {
    match kind {
        ItemKind::Hat => (crate::tr!("帽子"), 0),
        ItemKind::Adorn => (crate::tr!("佩戴"), 1),
        ItemKind::Ring => (crate::tr!("戒指"), 2),
        ItemKind::Wrist => (crate::tr!("护腕"), 3),
        ItemKind::Cloth => (crate::tr!("衣服"), 4),
        ItemKind::Shoes => (crate::tr!("鞋子"), 5),
        ItemKind::Weapon => (crate::tr!("武器"), WEAPON),
        ItemKind::Mount => (crate::tr!("坐骑"), 7),
        ItemKind::Pet => (crate::tr!("宠物"), PET),
        ItemKind::Gem => (crate::tr!("宝石"), 9),
        ItemKind::Material => (crate::tr!("材料"), 10),
        ItemKind::Food => (crate::tr!("食物"), FOOD),
        ItemKind::PetFood => (crate::tr!("宠粮"), PET_FOOD),
        ItemKind::Charm => (crate::tr!("符纸"), 13),
        ItemKind::Task => (crate::tr!("任务"), 14),
        ItemKind::Obj | ItemKind::Unknown => (crate::tr!("物品"), 15),
    }
}

pub(super) fn lines(tooltip: &ItemTooltip, kind: usize) -> Vec<HintLine> {
    let label = kind_entry(tooltip.kind).0;
    let name = if kind == PET && !tooltip.pet_name.is_empty() {
        tooltip.pet_name.clone()
    } else {
        // i18n: the session's display name; the identity name stays Chinese.
        crate::i18n::display_name(&tooltip.name)
    };
    let mut lines = vec![HintLine::new(
        format!("{name}[{label}]"),
        HintTone::class(tooltip.item_class),
    )];
    if tooltip.enchant > 0 && tooltip.enchant <= 16 {
        let tone = if tooltip.enchant <= 11 {
            HintTone::class(tooltip.enchant / 2)
        } else {
            HintTone::Class(6)
        };
        lines.push(HintLine::new(STARS[tooltip.enchant as usize - 1], tone));
    }
    if tooltip.qty > 1 {
        lines.push(HintLine::new(
            crate::tr!("数量 {}", tooltip.qty),
            HintTone::White,
        ));
    }
    if tooltip.sale_price > 0 {
        let price = if tooltip.qty > 1 {
            crate::tr!("摆摊标价 {}×{}", tooltip.sale_price, tooltip.qty)
        } else {
            crate::tr!("摆摊标价 {}", tooltip.sale_price)
        };
        lines.push(HintLine::new(price, HintTone::Yellow));
        if tooltip.sale_price >= 10_000 {
            let zh = crate::v3_ui::format_money_zh(tooltip.sale_price as u64);
            lines.push(HintLine::new(
                crate::tr!("折合 {} 钱 · 0%税", zh),
                HintTone::Yellow,
            ));
        }
    }
    if let Some(price) = price_line(tooltip) {
        lines.push(HintLine::new(price, HintTone::White));
    }
    requirement_lines(tooltip, kind, &mut lines);
    lines
}

/// What an NPC pays for one of an owned item, before the durability and
/// red-name discounts.
pub fn sell_price(tooltip: &ItemTooltip) -> i64 {
    // `m_Class` is 0..=4 in the source data; the clamp only keeps a
    // corrupt value from overflowing the shift.
    let class = tooltip.item_class.clamp(0, 16) as u32;
    (tooltip.sell_cost / 2) << class
}

/// `DrawHintPos` 买卖价格 (B/KmItem.cpp:439-472), white `Color[0]`, drawn
/// only when `m_Cost` is set. An owned item (`m_SellCost`) shows what an NPC
/// pays for it, before the durability and red-name discounts; a shelf item
/// shows its buy price.
fn price_line(tooltip: &ItemTooltip) -> Option<String> {
    if tooltip.sell_cost > 0 {
        let price = sell_price(tooltip);
        return Some(if tooltip.qty > 1 {
            crate::tr!("卖出价格 {}×{}", price, tooltip.qty)
        } else {
            crate::tr!("卖出价格 {}", price)
        });
    }
    (tooltip.shop_price > 0).then(|| match tooltip.shop_currency {
        crate::ShopCurrency::ItemGold => crate::tr!("买入价格 {}元宝", tooltip.shop_price),
        _ => crate::tr!("买入价格 {}", tooltip.shop_price),
    })
}

fn requirement(met: bool) -> HintTone {
    if met {
        HintTone::White
    } else {
        HintTone::Red
    }
}

fn requirement_lines(tooltip: &ItemTooltip, kind: usize, lines: &mut Vec<HintLine>) {
    if tooltip.req_gender > 0 {
        let value = [crate::tr!("无"), crate::tr!("男"), crate::tr!("女")]
            .get(tooltip.req_gender as usize)
            .copied()
            .unwrap_or(crate::tr!("无"));
        lines.push(HintLine::new(
            crate::tr!(fmt "需要性别 {value}"),
            requirement(tooltip.req_gender_met),
        ));
    }
    if tooltip.req_profession > 0 {
        let value = [crate::tr!("释家"), crate::tr!("儒家"), crate::tr!("道家")]
            .get(tooltip.req_profession.saturating_sub(1) as usize)
            .copied()
            .unwrap_or(crate::tr!("未知"));
        lines.push(HintLine::new(
            crate::tr!(fmt "需要职业 {value}"),
            requirement(tooltip.req_profession_met),
        ));
    }
    // The level requirement applies to every kind, the others up to pets.
    // `KmItem.cpp:496` tests `m_Level`, the base level without the star bonus.
    if tooltip.req_base_level > 0 {
        lines.push(HintLine::new(
            format!("{} {}", crate::tr!("需要等级"), tooltip.req_level),
            requirement(tooltip.req_level_met),
        ));
    }
    for (label, value, met) in [
        (crate::tr!("需要元神"), tooltip.req_numen, tooltip.req_numen_met),
        (crate::tr!("需要力量"), tooltip.req_strength, tooltip.req_strength_met),
        (crate::tr!("需要敏捷"), tooltip.req_celerity, tooltip.req_celerity_met),
        (crate::tr!("需要体质"), tooltip.req_body, tooltip.req_body_met),
        (crate::tr!("需要精神"), tooltip.req_soul, tooltip.req_soul_met),
    ] {
        if value > 0 && kind <= PET {
            lines.push(HintLine::new(format!("{label} {value}"), requirement(met)));
        }
    }
}
