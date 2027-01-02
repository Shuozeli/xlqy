//! 「外观衣橱」 tab inside Android Godot `万兽仙坛 · 称号殿 · 衣橱` — live animated try-on preview.

use xlqy_core::i18n::display_name;
use xlqy_core::tr;
use xlqy_core::v3_ui::{
    aura_tint_label, cloth_tier_label, effect_class_label, format_money_zh, mounts_for_profession,
    wardrobe_pets, weapon_tier_label, WardrobePreviewDraft, WardrobeUiState, COSMETIC_HIDE,
    STANDARD_AURA_TINT_IDS,
};

use crate::ui::UiEvent;

use super::page::{key, Card, Page, Tone};
use super::wardrobe_stage::{build_stage_json, fill_exclusives};
use super::Seen;

#[derive(Default)]
pub(super) struct WardrobeTab {
    /// `0` 人物 / `1` 光环 / `2` 坐骑 / `3` 宠物 / `4` 典藏
    pub category: u8,
    /// `0` 全部 / `2` 神兽 / `1` 珍稀 / `3` 野生
    pub pet_filter: u8,
    pub pet_page: usize,
    /// Client-side try-on preview draft (zero gold spent until confirmed).
    pub draft: WardrobePreviewDraft,
}

impl WardrobeTab {
    pub(super) fn select_preview(&mut self, key_str: &str, seen: Seen) {
        let equipped = seen
            .live
            .and_then(|live| live.wardrobe.clone())
            .unwrap_or_default();
        self.draft.select_preview_key(key_str, &equipped);
    }

    pub(super) fn reset_preview(&mut self, seen: Seen) {
        let equipped = seen
            .live
            .and_then(|live| live.wardrobe.clone())
            .unwrap_or_default();
        self.draft.reset_to(&equipped);
    }

    pub(super) fn confirm(&mut self, seen: Seen) -> Vec<UiEvent> {
        let equipped = seen
            .live
            .and_then(|live| live.wardrobe.clone())
            .unwrap_or_default();
        let diff = self.draft.diff(&equipped);
        diff.actions.into_iter().map(UiEvent::V3Action).collect()
    }

    pub(super) fn fill(&self, page: &mut Page, seen: Seen) {
        let wardrobe = seen
            .live
            .and_then(|live| live.wardrobe.clone())
            .unwrap_or_default();
        let mut effective_draft = self.draft.clone();
        effective_draft.sync_from_equipped(&wardrobe);
        let gold = seen.world.char.gold.max(0) as u64;

        page.wardrobe_stage = Some(build_stage_json(
            seen.world,
            &wardrobe,
            &effective_draft,
            self.category,
            gold,
        ));

        page.line(
            tr!(
                "当前持有：{} 钱 · 先试穿预览再确认扣费（恢复默认免费 · 100%保留真实属性）",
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
            0 => fill_gear(page, &wardrobe, &effective_draft),
            1 => fill_aura(page, &wardrobe, &effective_draft),
            2 => fill_mounts(page, &wardrobe, &effective_draft, &seen.world.char.prof),
            3 => self.fill_pets(page, &wardrobe, &effective_draft),
            _ => fill_exclusives(page, &wardrobe, &effective_draft),
        }
    }

    fn fill_pets(&self, page: &mut Page, w: &WardrobeUiState, draft: &WardrobePreviewDraft) {
        let std_fee = format_money_zh(w.pet_standard_price);
        let myth_fee = format_money_zh(w.pet_mythic_price);
        page.line(
            tr!(
                "点击卡片试看宠物动画 · 确认幻化：普通 {} 钱 / 神兽 {} 钱",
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
            key(tr!("预览原貌(免费)"), "wardrobe_preview", "pet:")
                .chosen(draft.pet_skin_override.is_empty()),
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
            page.choices
                .push((tr!("第 {} / {} 页", cur_page + 1, total_pages), nav));
        }

        page.cards = slice
            .iter()
            .map(|pet| {
                let equipped = w.pet_skin_override == pet.name;
                let previewed = draft.pet_skin_override == pet.name;
                let is_mythic = pet.tier == 2;
                let tone: Tone = match pet.tier {
                    2 => "tier4",
                    1 => "tier3",
                    _ => "text",
                };
                let badge = if previewed && !equipped {
                    tr!("预览中")
                } else if equipped {
                    tr!("当前幻化")
                } else if is_mythic {
                    tr!("传世神兽")
                } else if pet.tier == 1 {
                    tr!("珍稀灵兽")
                } else {
                    tr!("经典野生")
                };
                let fee_text = if is_mythic { &myth_fee } else { &std_fee };
                let btn_label = if previewed && !equipped {
                    tr!("正在预览").to_owned()
                } else if equipped {
                    tr!("当前穿戴").to_owned()
                } else {
                    tr!("试看 ({}钱)", fee_text)
                };
                let btn = key(btn_label, "wardrobe_preview", format!("pet:{}", pet.name))
                    .chosen(previewed);
                Card::new(display_name(pet.name), tone)
                    .badge(
                        badge,
                        if previewed && !equipped {
                            "tier3"
                        } else if equipped {
                            "good"
                        } else {
                            tone
                        },
                    )
                    .key(btn)
            })
            .collect();
    }
}

fn preview_btn(
    equipped: bool,
    previewed: bool,
    is_free: bool,
    fee: &str,
    cmd: &str,
) -> super::page::Key {
    let label = if previewed && !equipped {
        tr!("正在预览").to_owned()
    } else if equipped {
        tr!("当前穿戴").to_owned()
    } else if is_free {
        tr!("试看(免费)").to_owned()
    } else {
        tr!("试穿({}钱)", fee)
    };
    key(label, "wardrobe_preview", cmd).chosen(previewed)
}

fn fill_gear(page: &mut Page, w: &WardrobeUiState, draft: &WardrobePreviewDraft) {
    let cloth_fee = format_money_zh(w.cloth_price);
    let weapon_fee = format_money_zh(w.weapon_price);
    page.line(
        tr!("点击试穿即时预览 · 确认应用 {} 钱 · 恢复跟随装备免费", cloth_fee),
        "muted",
    );

    let mut cards = Vec::new();
    for id in 0u8..=11u8 {
        let equipped = w.cloth_override == id;
        let previewed = draft.cloth_override == id;
        let cmd = format!("cloth:{id}");
        cards.push(
            Card::new(
                cloth_tier_label(id),
                if previewed { "gold" } else { "text" },
            )
            .badge(
                if previewed && !equipped { tr!("预览中") } else { tr!("衣服") },
                if previewed && !equipped { "tier3" } else if equipped { "good" } else { "muted" },
            )
            .key(preview_btn(equipped, previewed, id == 0, &cloth_fee, &cmd)),
        );
    }

    let mut weapon_vals = vec![(0u8, "weapon:0".to_owned()), (COSMETIC_HIDE, "weapon:hide".to_owned())];
    for id in 1u8..=11u8 {
        weapon_vals.push((id, format!("weapon:{id}")));
    }
    for (val, cmd) in weapon_vals {
        let equipped = w.weapon_override == val;
        let previewed = draft.weapon_override == val;
        cards.push(
            Card::new(
                weapon_tier_label(val),
                if previewed { "gold" } else { "text" },
            )
            .badge(
                if previewed && !equipped { tr!("预览中") } else { tr!("武器") },
                if previewed && !equipped { "tier3" } else if equipped { "good" } else { "muted" },
            )
            .key(preview_btn(equipped, previewed, val == 0, &weapon_fee, &cmd)),
        );
    }
    page.cards = cards;
}

fn fill_aura(page: &mut Page, w: &WardrobeUiState, draft: &WardrobePreviewDraft) {
    let aura_fee = format_money_zh(w.cloth_aura_price);
    let glow_fee = format_money_zh(w.weapon_glow_price);
    let tint_fee = format_money_zh(w.aura_tint_price);
    page.line(
        tr!("光环 / 流光 / 10款染色色板：点击预览 · 确认应用 {} 钱", aura_fee),
        "muted",
    );

    let opts = [(0u8, "0"), (1, "1"), (2, "2"), (3, "3"), (4, "4"), (COSMETIC_HIDE, "hide")];
    let mut cards = Vec::new();
    for (val, suf) in opts {
        let equipped = w.cloth_class_override == val;
        let previewed = draft.cloth_class_override == val;
        let cmd = format!("cloth_aura:{suf}");
        cards.push(
            Card::new(effect_class_label(val), if previewed { "gold" } else { "tier3" })
                .badge(
                    if previewed && !equipped { tr!("预览中") } else { tr!("衣服光环") },
                    if previewed && !equipped { "tier3" } else if equipped { "good" } else { "muted" },
                )
                .key(preview_btn(equipped, previewed, val == 0, &aura_fee, &cmd)),
        );
    }
    for (val, suf) in opts {
        let equipped = w.weapon_class_override == val;
        let previewed = draft.weapon_class_override == val;
        let cmd = format!("weapon_glow:{suf}");
        cards.push(
            Card::new(effect_class_label(val), if previewed { "gold" } else { "tier2" })
                .badge(
                    if previewed && !equipped { tr!("预览中") } else { tr!("武器流光") },
                    if previewed && !equipped { "tier3" } else if equipped { "good" } else { "muted" },
                )
                .key(preview_btn(equipped, previewed, val == 0, &glow_fee, &cmd)),
        );
    }

    let mut tints = vec![0u8];
    tints.extend_from_slice(&STANDARD_AURA_TINT_IDS);
    for t in tints {
        let equipped = w.aura_tint == t;
        let previewed = draft.aura_tint == t;
        let cmd = format!("aura_tint:{t}");
        cards.push(
            Card::new(aura_tint_label(t), if previewed { "gold" } else { "text" })
                .badge(
                    if previewed && !equipped { tr!("预览中") } else { tr!("光环染色") },
                    if previewed && !equipped { "tier3" } else if equipped { "good" } else { "muted" },
                )
                .key(preview_btn(equipped, previewed, t == 0, &tint_fee, &cmd)),
        );
    }
    page.cards = cards;
}

fn fill_mounts(page: &mut Page, w: &WardrobeUiState, draft: &WardrobePreviewDraft, prof: &str) {
    let fee = format_money_zh(w.mount_price);
    page.line(
        tr!("点击试骑预览 · 确认应用 {} 钱/次 · 100%保留真实速度与属性", fee),
        "muted",
    );
    let mut cards = vec![Card::new(
        tr!("恢复跟随坐骑"),
        if draft.mount_override == 0 { "gold" } else { "text" },
    )
    .badge(
        if draft.mount_override == 0 && w.mount_override != 0 { tr!("预览中") } else { tr!("默认") },
        if w.mount_override == 0 { "good" } else { "muted" },
    )
    .key(preview_btn(w.mount_override == 0, draft.mount_override == 0, true, &fee, "mount:0"))];
    for (id, name) in mounts_for_profession(prof) {
        let equipped = w.mount_override == id;
        let previewed = draft.mount_override == id;
        let cmd = format!("mount:{id}");
        cards.push(
            Card::new(format!("{id}. {}", display_name(name)), if previewed { "gold" } else { "tier2" })
                .badge(
                    if previewed && !equipped { tr!("预览试骑") } else { tr!("坐骑") },
                    if previewed && !equipped { "tier3" } else if equipped { "good" } else { "muted" },
                )
                .key(preview_btn(equipped, previewed, false, &fee, &cmd)),
        );
    }
    page.cards = cards;
}
