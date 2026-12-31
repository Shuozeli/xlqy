//! The answer of `show`.

use xlqy3_shared::models::ItemSlot;
use xlqy3_shared::v3::currency::format_money_zh;

use super::super::engine::{Rules, Seen};
use super::super::places::Place;
use super::{whether_online, Report};

fn worn(item: &ItemSlot) -> String {
    let mut text = item.name.clone();
    if item.enchant > 0 {
        text += &format!(" +{}", item.enchant);
    }
    let gems: u64 = item.inlay_stacks.iter().map(|s| u64::from(s.count)).sum();
    let mut more = Vec::new();
    if item.bound {
        more.push(xlqy3_shared::tr!("绑定").to_owned());
    }
    if !item.innate_affixes.is_empty() {
        more.push(xlqy3_shared::tr!("{} 条词条", item.innate_affixes.len()));
    }
    if !item.refine_lines.is_empty() {
        more.push(xlqy3_shared::tr!("{} 条洗练", item.refine_lines.len()));
    }
    if gems > 0 {
        more.push(xlqy3_shared::tr!("镶嵌 {} 颗", gems));
    }
    if !more.is_empty() {
        text += &format!("（{}）", more.join("，"));
    }
    text
}

/// `show`. Never the account, which may be a phone number.
pub(in crate::admin) fn character(seen: Seen, rules: &Rules) -> Report {
    let mut report = Report::default();
    let (mut player, record) = (seen.character.player, seen.character.record);
    if !seen.online {
        // A save has no derived numbers.
        let today = crate::inventory::source_local_day_at(rules.now_ms);
        crate::equipment::recalculate_player(&mut player, &rules.data.items, today);
    }
    let power = crate::v3_service::compute_player_combat_power(
        &player,
        None,
        record.as_ref(),
        rules.now_ms,
    );
    report.line(format!("{}（{}）", seen.name, whether_online(seen.online)));
    report.line(xlqy3_shared::tr!(
        "  等级 {}，飞升 {} 次，职业 {}，门派 {}，战力 {}",
        player.level,
        player.asc_class as u8,
        or_none(player.profession.display_name()),
        or_none(&player.menpai),
        format_money_zh(power.total_cp)
    ));
    report.line(xlqy3_shared::tr!(
        "  经验 {}，元神 {}，在 {}（{}，{}）",
        player.exp,
        player.numen,
        player.map,
        player.x,
        player.y
    ));
    report.line(xlqy3_shared::tr!(
        "  仙币 {}，客栈存款 {}，仙侣元宝 {}",
        player.gold,
        player.store_gold,
        player.item_gold
    ));
    report.line(xlqy3_shared::tr!("  身上装备："));
    let equip = player.inventory.equip.iter().flatten();
    for item in equip {
        report.line(format!("    {}", worn(item)));
    }
    for place in [Place::Bag, Place::Store, Place::Sale] {
        if let Some(slots) = place.slots(&player.inventory) {
            report.line(xlqy3_shared::tr!(
                "  {}用了 {} 格，共 {} 格",
                place.label(),
                slots.iter().flatten().count(),
                slots.len()
            ));
        }
    }
    if let Some(record) = &record {
        report.line(xlqy3_shared::tr!(
            "  3.0装备包 {} 件，3.0材料包 {} 种",
            record.bag.equip_bag.len(),
            record.bag.item_bag.len()
        ));
    }
    report.line(xlqy3_shared::tr!(
        "  邮件 {} 封，{} 封还没领",
        player.mailbox.mails.len(),
        player.mailbox.unclaimed()
    ));
    report
}

fn or_none(text: &str) -> &str {
    if text.is_empty() {
        xlqy3_shared::tr!("无")
    } else {
        text
    }
}
