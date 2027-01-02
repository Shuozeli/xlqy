//! Live animated preview stage projection for Mobile 「外观衣橱」 (`WardrobeStage.gd`).

use serde_json::{json, Value};
use xlqy_core::i18n::display_name;
use xlqy_core::tr;
use xlqy_core::v3_ui::{
    aura_tint_label, aura_tint_rgb_u8, cloth_tier_label, effect_class_label, format_money_zh,
    mount_folder_for_profession, wardrobe_pets, weapon_tier_label, WardrobePreviewDraft,
    WardrobeUiState, COSMETIC_HIDE,
};
use xlqy_core::world::WorldSnapshot;
use xlqy_core::Gender;

use crate::package_assets::frames::parse_equipment_appearance;

use super::page::{key, Card, Page};

fn player_variant(world: &WorldSnapshot) -> String {
    if let Some(base) = world.char.sprite.as_ref().map(|s| s.frame_base.as_str()) {
        if let Some(v) = base
            .strip_prefix("player/")
            .or_else(|| base.strip_prefix("/player/"))
        {
            if !v.is_empty() {
                return v.to_owned();
            }
        }
    }
    let prof = mount_folder_for_profession(&world.char.prof);
    let gender = match world.char.gender {
        Gender::Female => "female",
        _ => "male",
    };
    format!("{prof}-{gender}")
}

fn current_mount_id(world: &WorldSnapshot) -> u8 {
    world
        .char
        .mount_sprite
        .as_ref()
        .and_then(|s| {
            let base = s.frame_base.trim_start_matches('/').strip_prefix("mount/")?;
            let id_str = base.split('-').nth(1)?;
            id_str.parse::<u8>().ok().filter(|id| (1..=10).contains(id))
        })
        .unwrap_or(1)
}

fn preview_pet_chr(world: &WorldSnapshot, draft: &WardrobePreviewDraft) -> (&'static str, String) {
    let pets = wardrobe_pets();
    if !draft.pet_skin_override.is_empty() {
        if let Some(def) = pets.iter().find(|p| p.name == draft.pet_skin_override) {
            return (def.chr_file, display_name(def.name).to_owned());
        }
    }
    if let Some(equipped) = world.equip.iter().find(|it| it.i == 9) {
        if let Some(def) = pets.iter().find(|p| p.name == equipped.name) {
            return (def.chr_file, display_name(def.name).to_owned());
        }
    }
    pets.first()
        .map(|def| (def.chr_file, display_name(def.name).to_owned()))
        .unwrap_or(("", tr!("宠物预览").to_owned()))
}

/// Build the `wardrobeStage` JSON payload rendered by `V3Page.gd` -> `WardrobeStage.gd`.
pub(super) fn build_stage_json(
    world: &WorldSnapshot,
    wardrobe: &WardrobeUiState,
    draft: &WardrobePreviewDraft,
    category: u8,
    gold: u64,
) -> Value {
    let base_app = world
        .char
        .sprite
        .as_ref()
        .and_then(|s| parse_equipment_appearance(&s.extra))
        .unwrap_or_default();
    let base_cloth = (base_app.cloth & 0xff).max(1);
    let base_weapon = base_app.weapon & 0xff;

    let cloth = if draft.cloth_override > 0 {
        u32::from(draft.cloth_override)
    } else {
        base_cloth
    };
    let weapon = if draft.weapon_override == COSMETIC_HIDE {
        0
    } else if draft.weapon_override > 0 {
        u32::from(draft.weapon_override)
    } else {
        base_weapon
    };
    let mut cloth_class = if draft.cloth_class_override == COSMETIC_HIDE {
        0
    } else if draft.cloth_class_override > 0 {
        draft.cloth_class_override
    } else {
        base_app.cloth_class
    };
    if (category == 1 || category == 4)
        && cloth_class == 0
        && draft.cloth_class_override != COSMETIC_HIDE
        && draft.aura_tint > 0
    {
        cloth_class = 4;
    }
    let weapon_class = if weapon == 0 || draft.weapon_class_override == COSMETIC_HIDE {
        0
    } else if draft.weapon_class_override > 0 {
        draft.weapon_class_override
    } else {
        base_app.weapon_class
    };
    let mount_id = if draft.mount_override > 0 {
        draft.mount_override
    } else {
        current_mount_id(world)
    };

    let (mode, chr_file, caption) = match category {
        3 => {
            let (chr, name) = preview_pet_chr(world, draft);
            ("pet", chr, name)
        }
        2 => ("mount", "", tr!("{}号坐骑 · 骑乘预览", mount_id)),
        _ => (
            "player",
            "",
            if world.char.name.is_empty() {
                tr!("侠客幻形预览").to_owned()
            } else {
                format!("{} · {}", world.char.name, display_name(&world.char.prof))
            },
        ),
    };

    let diff = draft.diff(wardrobe);
    let can_confirm = !diff.is_empty() && gold >= diff.total_cost;
    let confirm_label = if !diff.is_empty() && gold < diff.total_cost {
        tr!("钱不足（需{}钱）", format_money_zh(diff.total_cost))
    } else {
        draft.confirm_button_label(wardrobe)
    };

    let status_line = if diff.is_empty() {
        (tr!("当前穿戴外观（点击下方选项可免费试穿预览）").to_owned(), "good")
    } else {
        (
            tr!("试穿预览中（未扣费）：{}", diff.changes.join(" · ")),
            "tier3",
        )
    };
    let look_line = (
        tr!(
            "时装：{} · 神兵：{} · 光环：{} · 色板：{}",
            cloth_tier_label(draft.cloth_override),
            weapon_tier_label(draft.weapon_override),
            effect_class_label(draft.cloth_class_override),
            aura_tint_label(draft.aura_tint),
        ),
        "muted",
    );

    let confirm_key = key(confirm_label, "wardrobe_confirm", "")
        .gold()
        .when(can_confirm);
    let reset_key = key(tr!("重置预览"), "wardrobe_reset_preview", "").when(!diff.is_empty());
    let rot_left = key("←", "wardrobe_dir", "left").number(-1);
    let rot_right = key("→", "wardrobe_dir", "right").number(1);

    let [tr_u8, tg_u8, tb_u8] = aura_tint_rgb_u8(draft.aura_tint);
    json!({
        "mode": mode,
        "variant": player_variant(world),
        "direction": draft.direction,
        "cloth": cloth,
        "weapon": weapon,
        "clothClass": cloth_class,
        "weaponClass": weapon_class,
        "mountId": if mode == "mount" { mount_id } else { 0 },
        "auraTintRgb": [tr_u8, tg_u8, tb_u8],
        "chrFile": chr_file,
        "caption": caption,
        "previewing": !diff.is_empty(),
        "lines": [
            { "text": status_line.0, "tone": status_line.1 },
            { "text": look_line.0, "tone": look_line.1 },
        ],
        "keys": [
            super::page::key_to_json(&confirm_key),
            super::page::key_to_json(&reset_key),
        ],
        "rotLeft": super::page::key_to_json(&rot_left),
        "rotRight": super::page::key_to_json(&rot_right),
    })
}

pub(super) fn fill_exclusives(page: &mut Page, w: &WardrobeUiState, draft: &WardrobePreviewDraft) {
    page.line(
        tr!("典藏限定 · 先试穿预览 · 纯金币永久收藏（收藏后永久免费切换）"),
        "tier4",
    );
    page.cards = w
        .exclusives
        .iter()
        .map(|e| {
            let equipped = w.aura_tint == e.aura_tint_id;
            let previewed = draft.selected_exclusive_id.as_deref() == Some(e.id.as_str())
                || draft.aura_tint == e.aura_tint_id;
            let btn_label = if previewed && !equipped {
                tr!("预览中 · 上方确认").to_owned()
            } else if equipped {
                tr!("当前穿戴中").to_owned()
            } else if e.owned {
                tr!("试穿预览(免费)").to_owned()
            } else {
                tr!("试穿预览({}钱收藏)", format_money_zh(e.price_money))
            };
            let btn = key(btn_label, "wardrobe_preview", format!("exclusive:{}", e.id))
                .chosen(previewed);
            Card::new(format!("★ {}", e.name), "tier4")
                .badge(
                    if previewed && !equipped {
                        tr!("预览中")
                    } else if e.owned {
                        tr!("已收藏")
                    } else {
                        tr!("典藏限定")
                    },
                    if previewed && !equipped {
                        "tier3"
                    } else if e.owned {
                        "good"
                    } else {
                        "tier4"
                    },
                )
                .line(e.description.as_str(), "muted")
                .key(btn)
        })
        .collect();
}
