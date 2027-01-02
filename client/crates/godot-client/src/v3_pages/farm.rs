//! 打宝: where to fight, 天时灵气, 通天榜 and the ways into 秘境.

use xlqy_core::i18n::display_name;
use xlqy_core::tr;
use xlqy_core::v3_ui::{
    best_map, click_chat_coord, format_money_zh, format_remaining_duration_zh, map_in_filter,
    MapRecUiView, UiChatCoord, UiChatCoordClickResult,
};

use super::page::{key, Card, Page, Tone};
use super::Seen;

const TABS: [&str; 4] = ["maps", "sky", "tower", "realm"];

pub(super) struct Farm {
    pub tab: &'static str,
    pub filter: u8,
}

impl Default for Farm {
    fn default() -> Self {
        Self { tab: TABS[0], filter: 0 }
    }
}

fn fit(status: u8) -> (&'static str, Tone) {
    match status {
        0 => (tr!("轻松割草"), "good"),
        1 => (tr!("黄金推荐"), "gold"),
        2 => (tr!("越级高压"), "warn"),
        _ => (tr!("极度危险"), "bad"),
    }
}

fn times(hundredths: u32) -> f64 {
    f64::from(hundredths) / 100.0
}

fn map_card(map: &MapRecUiView, best: bool) -> Card {
    let (label, tone) = fit(map.status_code);
    let title = format!("{} · {}", display_name(&map.map_name), map.tier_label);
    let card = Card::new(title, if best { "gold" } else { "text" })
        .badge(label, tone)
        .line(
            tr!(
                "推荐战力 {}~{}",
                format_money_zh(map.recommended_cp_min),
                format_money_zh(map.recommended_cp_optimal)
            ),
            "text",
        )
        .line(
            tr!(
                "掉率 {:.2}x · 金词条 {:.2}x · 稀有 {:.2}x · {}",
                times(map.equip_drop_mult_x100),
                times(map.gold_affix_mult_x100),
                times(map.rare_drop_mult_x100),
                map.material_tier_label
            ),
            "muted",
        );
    if map.land_scroll_selectable {
        let go = key(tr!("传送"), "farm_travel", map.map_name.as_str());
        card.key(if best { go.gold() } else { go })
    } else if map.track_code == 3 {
        card.line(tr!("用秘境卷轴进入"), "muted")
    } else {
        card.line(tr!("从外层地图走过去"), "muted")
    }
}

impl Farm {
    pub(super) fn go_to(&mut self, tab: &str) {
        self.tab = TABS.into_iter().find(|id| *id == tab).unwrap_or(self.tab);
    }

    pub(super) fn page(&self, seen: Seen) -> Page {
        let mut page = Page {
            title: tr!("打宝指南").into(),
            tabs: vec![
                ("maps", tr!("战力找图")),
                ("sky", tr!("天时灵气")),
                ("tower", tr!("通天榜")),
                ("realm", tr!("秘境传送")),
            ],
            tab: self.tab,
            ..Page::default()
        };
        match self.tab {
            "sky" => sky(&mut page, seen),
            "tower" => tower(&mut page, seen),
            "realm" => realm(&mut page, seen),
            _ => self.maps(&mut page, seen),
        }
        page
    }

    fn maps(&self, page: &mut Page, seen: Seen) {
        let Some(live) = seen.live else {
            page.empty = tr!("正在从服务端同步权威战力评分...").into();
            return;
        };
        if let Some(power) = &live.combat_power {
            page.line(
                format!("{} {} · {}", tr!("综合战力"), format_money_zh(power.total_cp), power.realm_label),
                "gold",
            );
            let parts = [
                (tr!("输出"), power.offense_score),
                (tr!("生存"), power.survival_score),
                (tr!("词条附魔"), power.gear_score),
                (tr!("灵宠"), power.pet_score),
                (tr!("坐骑称号"), power.mount_title_score),
            ];
            let parts = parts.map(|(label, score)| format!("{label} {}", format_money_zh(score)));
            page.line(parts.join("  ·  "), "text");
            page.line(tr!("提分建议：{}", power.advice), "warn");
        }
        let filters = [tr!("全部地图"), tr!("华中手打"), tr!("华东挂机"), tr!("秘境宝洞")];
        let filters = filters.into_iter().zip(0u8..).map(|(label, id)| {
            key(label, "farm_filter", "").number(id.into()).chosen(self.filter == id)
        });
        page.choices.push((String::new(), filters.collect()));
        // The best one first, then all as the server orders them.
        let maps = &live.map_recommendations;
        let best = best_map(maps).filter(|best| map_in_filter(best, self.filter));
        page.cards.extend(best.map(|map| map_card(map, true)));
        let best = best.map(|map| map.map_name.as_str());
        let rest = maps
            .iter()
            .filter(|map| map_in_filter(map, self.filter) && Some(map.map_name.as_str()) != best);
        page.cards.extend(rest.map(|map| map_card(map, false)));
        page.columns = 2;
    }
}

fn sky(page: &mut Page, seen: Seen) {
    let Some(board) = seen.live.and_then(|live| live.sky_board.as_ref()) else {
        page.empty = tr!("正在同步天时灵气").into();
        return;
    };
    page.line(board.period_label.as_str(), "gold");
    page.line(
        tr!(
            "装备掉率 {:.2}x · 金词条 {:.2}x · 稀有掉落 {:.2}x",
            board.equip_drop_mult,
            board.gold_affix_mult,
            board.rare_drop_mult
        ),
        "text",
    );
    page.line(
        tr!("灵气潮汐（{} 后轮换）", format_remaining_duration_zh(board.next_rotation_secs)),
        "muted",
    );
    for (place, (map_name, [x, y])) in board.tide_maps.iter().enumerate() {
        let coord = UiChatCoord { map_name: map_name.clone(), x: *x, y: *y };
        let here = matches!(
            click_chat_coord(&seen.world.char.map, &coord),
            UiChatCoordClickResult::WalkTo { .. }
        );
        let walk = key(tr!("寻路"), "farm_tide_walk", "").number(place as i32);
        page.cards.push(
            Card::new(format!("{} ({x}, {y})", display_name(map_name)), "text")
                .badge("1.3x", "gold")
                .key(if here { walk.gold().then("close") } else { walk }),
        );
    }
}

fn tower(page: &mut Page, seen: Seen) {
    page.foot = vec![
        key(tr!("挑战下一层"), "tower_challenge", "").gold(),
        key(tr!("刷新"), "v3_refresh", ""),
    ];
    page.empty = tr!("本周暂无记录").into();
    for row in seen.live.map_or(&[][..], |live| &live.tower_ranks) {
        page.cards.push(
            Card::new(format!("#{} {}", row.rank, row.player_name), if row.rank == 1 { "gold" } else { "text" })
                .badge(tr!("{}层", row.highest_floor), "gold")
                .line(
                    tr!("{} · 用时 {} 秒", display_name(&row.profession), row.clear_time_secs),
                    "muted",
                )
                .line(row.weekly_reward_preview.as_str(), "good"),
        );
    }
}

fn realm(page: &mut Page, seen: Seen) {
    let money = seen.world.char.gold.max(0) as u64;
    page.line(tr!("携带：{} 钱", format_money_zh(money)), "gold");
    page.empty = tr!("正在同步秘境").into();
    page.columns = 2;
    let options = seen.live.map_or(&[][..], |live| &live.realm_options);
    let current_map = seen.world.char.map.as_str();
    for option in xlqy_core::v3_ui::ordered_realms(options) {
        if option.timed_tiers.is_empty() {
            let ready = money >= option.entry_fee;
            let travel = key(tr!("传送 ({})", option.entry_fee_zh), "realm_travel", option.id.as_str());
            page.cards.push(
                Card::new(option.label.as_str(), "text").key(travel.gold().when(ready).then("close")),
            );
            continue;
        }
        let inside = current_map == option.map_name;
        let mut card = Card::new(option.label.as_str(), "gold");
        if option.active_remaining_secs > 0 {
            let hms = xlqy_core::v3_ui::format_hms_countdown(option.active_remaining_secs);
            card = card.badge(tr!("剩余 {}", hms), "good");
            if !inside {
                card = card.key(
                    key(tr!("免费重进"), "realm_travel_timed", option.id.as_str())
                        .number(0)
                        .gold()
                        .then("close"),
                );
            }
        }
        for tier in &option.timed_tiers {
            let ready = money >= tier.fee;
            let lbl = if inside || option.active_remaining_secs > 0 {
                tr!("续时 {} ({})", tier.label, tier.fee_zh)
            } else {
                tr!("{} ({})", tier.label, tier.fee_zh)
            };
            card = card.key(
                key(lbl, "realm_travel_timed", option.id.as_str())
                    .number(tier.minutes as i32)
                    .gold()
                    .when(ready)
                    .then("close"),
            );
        }
        page.cards.push(card);
    }
}
