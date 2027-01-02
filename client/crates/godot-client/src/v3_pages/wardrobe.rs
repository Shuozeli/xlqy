//! 「外观衣橱」 tab inside Android Godot `万兽仙坛 · 称号殿 · 衣橱`.

use xlqy_core::i18n::display_name;
use xlqy_core::tr;
use xlqy_core::v3_ui::{
    aura_tint_label, cloth_tier_label, effect_class_label, format_money_zh, mounts_for_profession,
    wardrobe_pets, weapon_tier_label, WardrobeUiState, COSMETIC_HIDE, STANDARD_AURA_TINT_IDS,
};

use super::page::{key, Card, Page, Tone};
use super::Seen;

#[derive(Default)]
pub(super) struct WardrobeTab {
    /// `0` 人物 / `1` 光环 / `2` 坐骑 / `3` 宠物 / `4` 典藏
    pub category: u8,
    /// `0` 全部 / `2` 神兽 / `1` 珍稀 / `3` 野生
    pub pet_filter: u8,
    pub pet_page: usize,
}

impl WardrobeTab {
    pub(super) fn fill(&self, page: &mut Page, seen: Seen) {
        let wardrobe = seen
            .live
            .and_then(|live| live.wardrobe.clone())
            .unwrap_or_default();
        let gold = seen.world.char.gold.max(0) as u64;

        page.line(
            tr!(
                "当前持有：{} 钱 · 纯金币幻化（恢复默认免费 · 100%保留真实属性）",
                format_money_zh(gold)
            ),
            "gold",
        );

        let cats = [
            (0u8, tr!("人物")),
            (1u8, tr!("光环")),
            (2u8, tr!("坐骑")),
            (3u8, tr!("宠物")),
            (4u8, tr!("典藏")),
        ];
        let cat_keys: Vec<_> = cats
            .into_iter()
            .map(|(id, label)| {
                key(label, "wardrobe_cat", "")
                    .number(i32::from(id))
                    .chosen(self.category == id)
            })
            .collect();
        page.choices.push((String::new(), cat_keys));
        page.foot = vec![key(tr!("全部恢复默认(免费)"), "wardrobe_apply", "reset_all")];

        match self.category {
            0 => fill_gear(page, &wardrobe, gold),
            1 => fill_aura(page, &wardrobe, gold),
            2 => fill_mounts(page, &wardrobe, &seen.world.char.prof, gold),
            3 => self.fill_pets(page, &wardrobe, gold),
            _ => fill_exclusives(page, &wardrobe, gold),
        }
    }

    fn fill_pets(&self, page: &mut Page, w: &WardrobeUiState, gold: u64) {
        let std_fee = format_money_zh(w.pet_standard_price);
        let myth_fee = format_money_zh(w.pet_mythic_price);
        page.line(
            tr!(
                "宠物幻化：普通 {} 钱 / 神兽 {} 钱（保留16★属性与神兽被动）",
                std_fee,
                myth_fee
            ),
            "muted",
        );

        let filters = [
            (0u8, tr!("全部138")),
            (2u8, tr!("神兽14")),
            (1u8, tr!("珍稀30")),
            (3u8, tr!("野生94")),
        ];
        let mut row: Vec<_> = filters
            .into_iter()
            .map(|(fid, label)| {
                key(label, "wardrobe_pet_filter", "")
                    .number(i32::from(fid))
                    .chosen(self.pet_filter == fid)
            })
            .collect();
        row.push(
            key(tr!("恢复原貌(免费)"), "wardrobe_apply", "pet:")
                .chosen(w.pet_skin_override.is_empty()),
        );
        page.choices.push((String::new(), row));

        let filtered: Vec<_> = wardrobe_pets()
            .iter()
            .filter(|p| match self.pet_filter {
                2 => p.tier == 2,
                1 => p.tier == 1,
                3 => p.tier == 0,
                _ => true,
            })
            .collect();
        const PER_PAGE: usize = 16;
        let total_pages = filtered.len().div_ceil(PER_PAGE).max(1);
        let cur_page = self.pet_page.min(total_pages - 1);
        let start = cur_page * PER_PAGE;
        let slice = &filtered[start..(start + PER_PAGE).min(filtered.len())];

        let mut nav = Vec::new();
        if cur_page > 0 {
            nav.push(key(tr!("◀ 上一页"), "wardrobe_pet_page", "").number((cur_page - 1) as i32));
        }
        if cur_page + 1 < total_pages {
            nav.push(key(tr!("下一页 ▶"), "wardrobe_pet_page", "").number((cur_page + 1) as i32));
        }
        if !nav.is_empty() {
            page.choices.push((
                tr!("第 {} / {} 页", cur_page + 1, total_pages),
                nav,
            ));
        }

        page.cards = slice
            .iter()
            .map(|pet| {
                let active = w.pet_skin_override == pet.name;
                let is_mythic = pet.tier == 2;
                let price = if is_mythic {
                    w.pet_mythic_price
                } else {
                    w.pet_standard_price
                };
                let tone: Tone = match pet.tier {
                    2 => "tier4",
                    1 => "tier3",
                    _ => "text",
                };
                let badge = if active {
                    tr!("当前幻化")
                } else if is_mythic {
                    tr!("传世神兽")
                } else if pet.tier == 1 {
                    tr!("珍稀灵兽")
                } else {
                    tr!("经典野生")
                };
                let fee_text = if is_mythic { &myth_fee } else { &std_fee };
                let btn = if active {
                    key(tr!("已幻化"), "wardrobe_apply", format!("pet:{}", pet.name)).chosen(true)
                } else {
                    key(
                        tr!("{}钱幻化", fee_text),
                        "wardrobe_apply",
                        format!("pet:{}", pet.name),
                    )
                    .gold()
                    .when(gold >= price)
                };
                Card::new(display_name(pet.name), tone)
                    .badge(badge, if active { "good" } else { tone })
                    .key(btn)
            })
            .collect();
    }
}

fn fill_gear(page: &mut Page, w: &WardrobeUiState, gold: u64) {
    let cloth_fee = format_money_zh(w.cloth_price);
    let weapon_fee = format_money_zh(w.weapon_price);
    page.line(
        tr!("衣服/武器每次幻化 {} 钱 · 恢复跟随装备免费", cloth_fee),
        "muted",
    );

    let mut cards = Vec::new();
    for id in 0u8..=11u8 {
        let active = w.cloth_override == id;
        let cmd = format!("cloth:{id}");
        let btn = if active {
            key(tr!("当前使用"), "wardrobe_apply", &cmd).chosen(true)
        } else if id == 0 {
            key(tr!("免费恢复"), "wardrobe_apply", &cmd)
        } else {
            key(tr!("{}钱幻化", cloth_fee), "wardrobe_apply", &cmd)
                .gold()
                .when(gold >= w.cloth_price)
        };
        cards.push(
            Card::new(cloth_tier_label(id), if active { "gold" } else { "text" })
                .badge(tr!("衣服"), if active { "good" } else { "muted" })
                .key(btn),
        );
    }

    let mut weapon_vals = vec![(0u8, "weapon:0".to_owned()), (COSMETIC_HIDE, "weapon:hide".to_owned())];
    for id in 1u8..=11u8 {
        weapon_vals.push((id, format!("weapon:{id}")));
    }
    for (val, cmd) in weapon_vals {
        let active = w.weapon_override == val;
        let btn = if active {
            key(tr!("当前使用"), "wardrobe_apply", &cmd).chosen(true)
        } else if val == 0 {
            key(tr!("免费恢复"), "wardrobe_apply", &cmd)
        } else {
            key(tr!("{}钱幻化", weapon_fee), "wardrobe_apply", &cmd)
                .gold()
                .when(gold >= w.weapon_price)
        };
        cards.push(
            Card::new(weapon_tier_label(val), if active { "gold" } else { "text" })
                .badge(tr!("武器"), if active { "good" } else { "muted" })
                .key(btn),
        );
    }
    page.cards = cards;
}

fn fill_aura(page: &mut Page, w: &WardrobeUiState, gold: u64) {
    let aura_fee = format_money_zh(w.cloth_aura_price);
    let glow_fee = format_money_zh(w.weapon_glow_price);
    let tint_fee = format_money_zh(w.aura_tint_price);
    page.line(
        tr!("光环 / 流光 / 10款染色色板：{} 钱/次 · 恢复默认免费", aura_fee),
        "muted",
    );

    let opts = [(0u8, "0"), (1, "1"), (2, "2"), (3, "3"), (4, "4"), (COSMETIC_HIDE, "hide")];
    let mut cards = Vec::new();
    for (val, suf) in opts {
        let active = w.cloth_class_override == val;
        let cmd = format!("cloth_aura:{suf}");
        let btn = if active {
            key(tr!("当前使用"), "wardrobe_apply", &cmd).chosen(true)
        } else if val == 0 {
            key(tr!("免费恢复"), "wardrobe_apply", &cmd)
        } else {
            key(tr!("{}钱应用", aura_fee), "wardrobe_apply", &cmd)
                .gold()
                .when(gold >= w.cloth_aura_price)
        };
        cards.push(
            Card::new(effect_class_label(val), if active { "gold" } else { "tier3" })
                .badge(tr!("衣服光环"), if active { "good" } else { "muted" })
                .key(btn),
        );
    }
    for (val, suf) in opts {
        let active = w.weapon_class_override == val;
        let cmd = format!("weapon_glow:{suf}");
        let btn = if active {
            key(tr!("当前使用"), "wardrobe_apply", &cmd).chosen(true)
        } else if val == 0 {
            key(tr!("免费恢复"), "wardrobe_apply", &cmd)
        } else {
            key(tr!("{}钱应用", glow_fee), "wardrobe_apply", &cmd)
                .gold()
                .when(gold >= w.weapon_glow_price)
        };
        cards.push(
            Card::new(effect_class_label(val), if active { "gold" } else { "tier2" })
                .badge(tr!("武器流光"), if active { "good" } else { "muted" })
                .key(btn),
        );
    }

    let mut tints = vec![0u8];
    tints.extend_from_slice(&STANDARD_AURA_TINT_IDS);
    for t in tints {
        let active = w.aura_tint == t;
        let cmd = format!("aura_tint:{t}");
        let btn = if active {
            key(tr!("当前色板"), "wardrobe_apply", &cmd).chosen(true)
        } else if t == 0 {
            key(tr!("免费原色"), "wardrobe_apply", &cmd)
        } else {
            key(tr!("{}钱染色", tint_fee), "wardrobe_apply", &cmd)
                .gold()
                .when(gold >= w.aura_tint_price)
        };
        cards.push(
            Card::new(aura_tint_label(t), if active { "gold" } else { "text" })
                .badge(tr!("光环染色"), if active { "good" } else { "muted" })
                .key(btn),
        );
    }
    page.cards = cards;
}

fn fill_mounts(page: &mut Page, w: &WardrobeUiState, prof: &str, gold: u64) {
    let fee = format_money_zh(w.mount_price);
    page.line(
        tr!("本职业坐骑幻化：{} 钱/次 · 100%保留当前装备坐骑的真实速度与属性", fee),
        "muted",
    );
    let mut cards = vec![Card::new(tr!("恢复跟随坐骑"), if w.mount_override == 0 { "gold" } else { "text" })
        .badge(tr!("默认"), if w.mount_override == 0 { "good" } else { "muted" })
        .key(
            key(tr!("免费恢复"), "wardrobe_apply", "mount:0")
                .chosen(w.mount_override == 0),
        )];
    for (id, name) in mounts_for_profession(prof) {
        let active = w.mount_override == id;
        let cmd = format!("mount:{id}");
        let btn = if active {
            key(tr!("当前幻化"), "wardrobe_apply", &cmd).chosen(true)
        } else {
            key(tr!("{}钱幻化", fee), "wardrobe_apply", &cmd)
                .gold()
                .when(gold >= w.mount_price)
        };
        cards.push(
            Card::new(format!("{id}. {}", display_name(name)), if active { "gold" } else { "tier2" })
                .badge(tr!("坐骑"), if active { "good" } else { "muted" })
                .key(btn),
        );
    }
    page.cards = cards;
}

fn fill_exclusives(page: &mut Page, w: &WardrobeUiState, gold: u64) {
    page.line(
        tr!("典藏限定 · 纯金币永久收藏 · 游戏永久免费（收藏后永久免费切换）"),
        "tier4",
    );
    page.cards = w
        .exclusives
        .iter()
        .map(|e| {
            let active = w.aura_tint == e.aura_tint_id;
            let btn = if e.owned {
                key(
                    if active { tr!("当前穿戴中") } else { tr!("免费穿戴") },
                    "wardrobe_apply",
                    format!("exclusive:{}", e.id),
                )
                .chosen(active)
            } else {
                key(
                    tr!("{}钱永久收藏", format_money_zh(e.price_money)),
                    "wardrobe_unlock",
                    e.id.as_str(),
                )
                .gold()
                .when(gold >= e.price_money)
            };
            Card::new(format!("★ {}", e.name), "tier4")
                .badge(
                    if e.owned { tr!("已收藏") } else { tr!("典藏限定") },
                    if e.owned { "good" } else { "tier4" },
                )
                .line(e.description.as_str(), "muted")
                .key(btn)
        })
        .collect();
}
