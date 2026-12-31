//! 提纯, 炼丹 and 修理: what the workshop makes of materials.

use xlqy_core::i18n::display_name;
use xlqy_core::tr;
use xlqy_core::v3_ui::{
    alchemy_recipes, filter_recipes, format_money_zh, repair_tiers, shop_note, CATALYST_ITEM,
    DOUBLE_CHANCE_PCT,
};

use super::page::{key, Card, Page};
use super::{needs, Seen};

pub(super) fn purify(page: &mut Page, seen: Seen, family: u8) {
    let families = [tr!("采矿矿石"), tr!("采集药草"), tr!("剥取皮胆"), tr!("灵砂凝炼")];
    let families = families.into_iter().zip(0u8..).map(|(label, id)| {
        key(label, "purify_family", "").number(id.into()).chosen(family == id)
    });
    page.choices.push((String::new(), families.collect()));
    page.line(
        tr!("催化液库存：{} ({}%暴击双倍)", seen.have(CATALYST_ITEM), DOUBLE_CHANCE_PCT),
        "good",
    );
    page.columns = 2;
    for recipe in filter_recipes().filter(|recipe| recipe.family == family) {
        let mut list = vec![(recipe.input_item, recipe.input_count)];
        if recipe.catalyst_count > 0 {
            list.push((CATALYST_ITEM, recipe.catalyst_count));
        }
        list.extend(recipe.extra_item);
        let (mut cost, enough) = needs(seen, &list);
        if recipe.money_fee > 0 {
            cost += &tr!(" · 凝炼费 {} 钱", format_money_zh(recipe.money_fee));
        }
        let mut made = tr!(
            "产出：{} ×{}（现有 {}）",
            display_name(recipe.output_item),
            recipe.output_count,
            seen.have(recipe.output_item)
        );
        if recipe.byproduct_count > 0 && !recipe.byproduct_sand.is_empty() {
            made += &format!(" + {} ×{}", display_name(recipe.byproduct_sand), recipe.byproduct_count);
        }
        let make = |label: &str, batches: i32| {
            key(label, "purify", recipe.id).number(batches).when(enough)
        };
        page.cards.push(
            Card::new(recipe.label, "text")
                .icon(seen.icon(recipe.output_item))
                .line(cost, if enough { "text" } else { "bad" })
                .line(made, "good")
                .key(make("×1", 1))
                .key(make("×10", 10))
                .key(make(tr!("全部"), 0).gold()),
        );
    }
}

pub(super) fn alchemy(page: &mut Page, seen: Seen, track: u8) {
    let tracks = [
        tr!("续航恢复"),
        tr!("刷宝效率"),
        tr!("战力爆发"),
        tr!("保命护体"),
        tr!("五行宠骑"),
        tr!("精工修器包"),
    ];
    let tracks = tracks.into_iter().zip(0u8..).map(|(label, id)| {
        key(label, "alchemy_track", "").number(id.into()).chosen(track == id)
    });
    page.choices.push((String::new(), tracks.collect()));
    page.columns = 2;
    for recipe in alchemy_recipes().filter(|recipe| recipe.track == track) {
        let (mut cost, enough) = needs(seen, recipe.ingredients);
        if recipe.money_fee > 0 {
            cost += &format!(" · {}", tr!("催化 {}钱", format_money_zh(recipe.money_fee)));
        }
        let name = format!("{} ×{}", display_name(recipe.output_item), recipe.output_count);
        page.cards.push(
            Card::new(name, "gold")
                .icon(seen.icon(recipe.output_item))
                .badge(format!("T{}", recipe.tier), "muted")
                .line(recipe.effect, "good")
                .line(cost, if enough { "text" } else { "bad" })
                .line(shop_note(recipe.npc_price), "muted")
                .key(key(tr!("合成×1"), "alchemy_make", recipe.id).number(1).gold().when(enough))
                .key(key("×5", "alchemy_make", recipe.id).number(5).when(enough)),
        );
    }
}

pub(super) fn repair(page: &mut Page, seen: Seen) {
    page.line(
        tr!("按装备品阶与破损比例花钱；耐久剩一半以下的装备先用对应的修器包"),
        "muted",
    );
    page.foot = vec![key(tr!("一键全修"), "repair_with_kits", "all").gold()];
    page.columns = 2;
    for tier in repair_tiers() {
        page.cards.push(
            Card::new(tier.tier_label, "gold")
                .line(tr!("满修参考：{} 钱", format_money_zh(tier.full_cost)), "text")
                .key(key(tr!("修理"), "repair_with_kits", format!("tier:{}", tier.tier))),
        );
    }
    for cap in seen.live.map_or(&[][..], |live| &live.daily_caps) {
        let full = cap.used >= cap.limit;
        page.cards.push(
            Card::new(cap.label.as_str(), "text")
                .badge(format!("{} / {}", cap.used, cap.limit), if full { "warn" } else { "good" })
                .line(tr!("每日产出额度（次日 00:00 重置）"), "muted")
                .bar(cap.used.into(), cap.limit.into()),
        );
    }
}
