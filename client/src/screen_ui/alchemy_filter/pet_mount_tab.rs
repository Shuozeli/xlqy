//! Unified Workshop Tab: 「宠骑养成」
//!
//! Explicitly lets players choose ANY pet or mount — whether EQUIPPED (`[出战]`/`[骑乘]`)
//! OR IN THE BAG (`[背包]`) — and perform all authentic progressions directly:
//! - Pets: Star Enhance (读条 + 自动冲星), Sublimation (升华 action 15),
//!   Revive (复活), Aptitude (兽魂石 0→10, +35% all stats), Spring (灵泉回血).
//! - Mounts: Mount Tier (坐骑灵羽 0→10, 满阶光效), Mount Evolution (60→90级进阶).

use bevy_egui::egui::{self, Align2, Color32};
use xlqy_core::activity_hub::ActivityHubEvent;
use xlqy_core::v3_ui::V3LiveState;
use xlqy_core::world::{ItemInstance, WorldSnapshot};
use xlqy_core::UiEvent;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::v3_panels::{
    glass_pill_button, tier_style, V3HudState, WorkshopCastState, WorkshopTarget,
};

use super::equip_tab::{
    count_bag_item, paint_forge_cast_bar, resolve_native_item, star_cap_for_class, star_rule,
};
use super::{PARENT, WINDOW};

const APTITUDE_COSTS: [u16; 10] = [1, 2, 3, 4, 5, 6, 8, 10, 12, 15];
const APTITUDE_PCTS: [u8; 11] = [0, 3, 6, 9, 12, 15, 18, 22, 26, 30, 35];
const MOUNT_TIER_COSTS: [u16; 10] = [3, 5, 8, 10, 12, 15, 18, 21, 25, 30];

#[derive(Clone)]
struct PetMountEntry {
    target: WorkshopTarget,
    is_pet: bool,
    location_tag: &'static str,
    name: String,
    tier: u8,
    star: u8,
    sub_label: String,
}

fn is_pet_item(it: &ItemInstance) -> bool {
    it.equip_slot == 9 || it.pet_level > 0 || !it.pet_name.is_empty()
}

fn is_mount_item(it: &ItemInstance) -> bool {
    it.equip_slot == 8
}

pub(super) fn draw_pet_mount_tab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    now: f64,
    state: &mut V3HudState,
) {
    let (wx, wy, ww, wh) = WINDOW;
    let s = frame.plane.scale;
    let body_y = wy + 82.0;
    let body_h = wh - 116.0;

    // Collect EVERY pet and mount across BOTH equipped slots AND all 40 bag slots!
    let mut entries: Vec<PetMountEntry> = Vec::new();
    if let Some(w) = world {
        for it in &w.equip {
            if it.i == 9 {
                let disp = if it.pet_name.is_empty() { &it.name } else { &it.pet_name };
                entries.push(PetMountEntry {
                    target: WorkshopTarget::Equip(9),
                    is_pet: true,
                    location_tag: xlqy_core::tr!("出战"),
                    name: disp.to_owned(),
                    tier: it.item_class.clamp(0, 4) as u8,
                    star: it.enchant.clamp(0, 16) as u8,
                    sub_label: xlqy_core::tr!("+{}★ · 资{}级", it.enchant, it.pet_aptitude),
                });
            } else if it.i == 8 {
                entries.push(PetMountEntry {
                    target: WorkshopTarget::Equip(8),
                    is_pet: false,
                    location_tag: xlqy_core::tr!("骑乘"),
                    name: it.name.clone(),
                    tier: it.item_class.clamp(0, 4) as u8,
                    star: it.enchant.clamp(0, 16) as u8,
                    sub_label: xlqy_core::tr!("{}阶坐骑", it.mount_tier),
                });
            }
        }
        for it in &w.bag {
            if is_pet_item(it) {
                let disp = if it.pet_name.is_empty() { &it.name } else { &it.pet_name };
                entries.push(PetMountEntry {
                    target: WorkshopTarget::Bag(it.i as usize),
                    is_pet: true,
                    location_tag: xlqy_core::tr!("背包"),
                    name: disp.to_owned(),
                    tier: it.item_class.clamp(0, 4) as u8,
                    star: it.enchant.clamp(0, 16) as u8,
                    sub_label: xlqy_core::tr!("+{}★ · 资{}级", it.enchant, it.pet_aptitude),
                });
            } else if is_mount_item(it) {
                entries.push(PetMountEntry {
                    target: WorkshopTarget::Bag(it.i as usize),
                    is_pet: false,
                    location_tag: xlqy_core::tr!("背包"),
                    name: it.name.clone(),
                    tier: it.item_class.clamp(0, 4) as u8,
                    star: it.enchant.clamp(0, 16) as u8,
                    sub_label: xlqy_core::tr!("{}阶坐骑", it.mount_tier),
                });
            }
        }
    }

    let filtered: Vec<&PetMountEntry> = entries
        .iter()
        .filter(|e| match state.workshop_pet_filter {
            1 => e.is_pet,
            2 => !e.is_pet,
            _ => true,
        })
        .collect();

    let valid_sel = state
        .workshop_selected_pet_mount
        .is_some_and(|sel| filtered.iter().any(|e| e.target == sel));
    if !valid_sel {
        state.workshop_selected_pet_mount = filtered.first().map(|e| e.target);
    }

    // Left selector column (Equipped + Bag Pets & Mounts)
    let lx = wx + 16.0;
    let lw = 204.0;
    let l_rect = frame.rect(lx, body_y, lw, body_h);
    fx::paint_ios_card(ui.painter(), l_rect, 10.0 * s, false);
    glass::label(
        ui,
        frame,
        (lx + 10.0, body_y + 7.0, lw - 20.0, 14.0),
        xlqy_core::tr!("宠骑列表（支持任选背包）"),
        9.8,
        theme::GOLD_TITLE,
    );

    // Filter pills: 全部 / 宠物 / 坐骑
    let f_tabs: [(u8, &str, &str); 3] = [
        (0, "v3.workshop.pet.filter.all", xlqy_core::tr!("全部")),
        (1, "v3.workshop.pet.filter.pet", xlqy_core::tr!("宠物")),
        (2, "v3.workshop.pet.filter.mount", xlqy_core::tr!("坐骑")),
    ];
    let fw = (lw - 16.0 - 8.0) / 3.0;
    for (fi, fid, flbl) in f_tabs {
        let fx_x = lx + 8.0 + f32::from(fi) * (fw + 4.0);
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            fid,
            (fx_x, body_y + 25.0, fw, 19.0),
            flbl,
            state.workshop_pet_filter == fi,
            true,
        ) {
            state.workshop_pet_filter = fi;
        }
    }

    if filtered.is_empty() {
        glass::text(
            ui,
            frame,
            (lx + 10.0, body_y + 72.0, lw - 20.0, 60.0),
            (xlqy_core::tr!("身上与背包暂无宠物或坐骑"), 9.4, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
    } else {
        for (idx, entry) in filtered.iter().take(9).enumerate() {
            let ry = body_y + 50.0 + idx as f32 * 34.0;
            let r_src: SourceRect = (lx + 8.0, ry, lw - 16.0, 30.0);
            let r_rect = frame.rect(r_src.0, r_src.1, r_src.2, r_src.3);
            let selected = state.workshop_selected_pet_mount == Some(entry.target);
            let resp = frame.interact(ui, &format!("v3.workshop.pet.row.{idx}"), r_rect);
            let (fill, edge) = if selected {
                (theme::HUD_GLASS_ACTIVE, theme::GOLD_TITLE)
            } else if resp.hovered() {
                (theme::HUD_GLASS_HOVER, theme::GLASS_EDGE)
            } else {
                (theme::WELL_BG, theme::CARD_EDGE)
            };
            fx::paint_glass_surface(ui.painter(), r_rect, 7.0 * s, fill, edge, Color32::TRANSPARENT, 0.9);
            let (_, tcol, _) = tier_style(entry.tier);
            let badge_col = if entry.location_tag == xlqy_core::tr!("背包") {
                theme::IOS_BLUE
            } else {
                theme::IOS_GREEN
            };
            glass::label(ui, frame, (r_src.0 + 6.0, ry + 3.0, 30.0, 12.0), entry.location_tag, 8.2, badge_col);
            glass::label(ui, frame, (r_src.0 + 36.0, ry + 2.0, r_src.2 - 42.0, 14.0), &entry.name, 9.4, tcol);
            glass::label(ui, frame, (r_src.0 + 36.0, ry + 16.0, r_src.2 - 42.0, 12.0), &entry.sub_label, 8.2, theme::LABEL_2);
            if resp.clicked() {
                state.workshop_selected_pet_mount = Some(entry.target);
                state.workshop_auto_enhance = false;
            }
        }
    }

    // Right progression stage
    let rx = lx + lw + 10.0;
    let rw = ww - 32.0 - lw - 10.0;
    let r_rect = frame.rect(rx, body_y, rw, body_h);
    fx::paint_ios_card(ui.painter(), r_rect, 10.0 * s, false);

    let Some(sel_target) = state.workshop_selected_pet_mount else {
        glass::text(
            ui,
            frame,
            (rx + 12.0, body_y + 80.0, rw - 24.0, 44.0),
            (xlqy_core::tr!("请在左侧选择任意宠物或坐骑（出战、骑乘或背包中的均可直接培养）"), 9.6, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    };
    let Some(w) = world else {
        return;
    };
    let Some(item) = resolve_native_item(w, sel_target) else {
        return;
    };
    let Some((slot_kind, slot_idx)) = sel_target.wire_slot() else {
        return;
    };

    let area: SourceRect = (rx + 12.0, body_y + 10.0, rw - 24.0, body_h - 20.0);
    if is_pet_item(item) || matches!(sel_target, WorkshopTarget::Equip(9)) {
        draw_pet_stage(ui, frame, w, live, item, sel_target, slot_kind, slot_idx, now, state, area);
    } else {
        draw_mount_stage(ui, frame, w, live, item, slot_kind, slot_idx, area);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_pet_stage(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    live: Option<&V3LiveState>,
    pet: &ItemInstance,
    target: WorkshopTarget,
    slot_kind: &'static str,
    slot_idx: usize,
    now: f64,
    state: &mut V3HudState,
    area: SourceRect,
) {
    let (x, y, w, _h) = area;
    let s = frame.plane.scale;
    let pet_name = if pet.pet_name.is_empty() { &pet.name } else { &pet.pet_name };
    let loc_txt = if slot_kind == "equip" { xlqy_core::tr!("出战中") } else { xlqy_core::tr!("背包中") };
    let (tlbl, tcol, _) = tier_style(pet.item_class.clamp(0, 4) as u8);
    let cap = star_cap_for_class(pet.item_class);
    let cur_star = pet.enchant.clamp(0, 16) as u8;
    let (base_pct, gems_req, _) = star_rule(cur_star);
    let gems_have = count_bag_item(Some(world), live, xlqy_core::tr!("强化宝石"));

    // 1. Pet Star Enhance Card (same authentic cast-bar + auto-enhance!)
    fx::paint_ios_card(ui.painter(), frame.rect(x, y, w, 120.0), 8.0 * s, false);
    glass::label(
        ui,
        frame,
        (x + 10.0, y + 6.0, w - 20.0, 15.0),
        &xlqy_core::tr!("[{}] {} ({}) · Lv.{} · 强化 {}★/{}★", tlbl, pet_name, loc_txt, pet.pet_level, cur_star, cap),
        10.2,
        tcol,
    );
    glass::label(
        ui,
        frame,
        (x + 10.0, y + 23.0, w - 20.0, 13.0),
        &xlqy_core::tr!(
            "宠物冲星：消耗强化宝石 {}（现有 {}）· 基础成功率 {}% · 读条淬炼与自动冲星",
            gems_req,
            gems_have,
            base_pct
        ),
        8.6,
        theme::LABEL_2,
    );

    paint_forge_cast_bar(ui, frame, state, now, (x + 10.0, y + 40.0, w - 20.0, 22.0));

    let casting = state.workshop_cast.is_some();
    let gem_ok = gems_have >= u64::from(gems_req);
    let can_enh = cap > 0 && cur_star < cap && gem_ok && !casting && !state.workshop_auto_enhance;
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.pet.enhance_once",
        (x + 10.0, y + 68.0, 108.0, 24.0),
        xlqy_core::tr!("宠物强化一次"),
        can_enh,
        can_enh,
    ) {
        state.workshop_cast = Some(WorkshopCastState {
            target,
            target_cmd: format!("workshop:enhance:{slot_kind}:{slot_idx}"),
            label: xlqy_core::tr!("淬炼宠物 {} ({}★→{}★)", pet_name, cur_star, cur_star + 1),
            started_at: now,
            duration: 0.75,
            auto_mode: false,
            pre_star: pet.enchant,
            sent_at: None,
        });
    }

    let max_t = cap.max(1);
    let target_star = state.workshop_target_star.clamp(1, max_t);
    state.workshop_target_star = target_star;
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.pet.target_minus",
        (x + 124.0, y + 69.0, 22.0, 22.0),
        "-",
        false,
        !state.workshop_auto_enhance && target_star > 1,
    ) {
        state.workshop_target_star = target_star.saturating_sub(1).max(1);
    }
    glass::text(
        ui,
        frame,
        (x + 148.0, y + 69.0, 32.0, 22.0),
        (&format!("{target_star}★"), 10.0, theme::IOS_ORANGE),
        Align2::CENTER_CENTER,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.pet.target_plus",
        (x + 182.0, y + 69.0, 22.0, 22.0),
        "+",
        false,
        !state.workshop_auto_enhance && target_star < max_t,
    ) {
        state.workshop_target_star = (target_star + 1).min(max_t);
    }
    if state.workshop_auto_enhance {
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            "v3.workshop.pet.auto_stop",
            (x + 210.0, y + 68.0, 74.0, 24.0),
            xlqy_core::tr!("停止冲星"),
            true,
            true,
        ) {
            state.workshop_auto_enhance = false;
            state.workshop_cast = None;
        }
    } else {
        let can_auto = cap > 0 && cur_star < target_star && gem_ok && !casting;
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            "v3.workshop.pet.auto_start",
            (x + 210.0, y + 68.0, 74.0, 24.0),
            xlqy_core::tr!("自动冲星"),
            can_auto,
            can_auto,
        ) {
            state.workshop_auto_enhance = true;
            state.workshop_cast = Some(WorkshopCastState {
                target,
                target_cmd: format!("workshop:enhance:{slot_kind}:{slot_idx}"),
                label: xlqy_core::tr!("自动淬炼 {} ({}★→{}★)", pet_name, cur_star, cur_star + 1),
                started_at: now,
                duration: 0.40,
                auto_mode: true,
                pre_star: pet.enchant,
                sent_at: None,
            });
        }
    }
    // Pet Sublimation (action 15) + Revive right beside
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.pet.sublimate",
        (x + w - 96.0, y + 68.0, 86.0, 24.0),
        xlqy_core::tr!("宠物升华"),
        false,
        !casting,
    ) {
        frame.events.push(UiEvent::ActivityHub(
            ActivityHubEvent::OpenAmbassadorPage(format!(
                "workshop:pet_sublimate:{slot_kind}:{slot_idx}"
            )),
        ));
    }
    glass::label(
        ui,
        frame,
        (x + 10.0, y + 98.0, w - 110.0, 15.0),
        &xlqy_core::tr!("升华进度：{}/20（升品阶与成长；原版宠物升华保留）", pet.item_class * 5 + pet.quality),
        8.5,
        theme::LABEL_2,
    );
    if pet.pet_life <= 0 {
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            "v3.workshop.pet.revive",
            (x + w - 96.0, y + 96.0, 86.0, 20.0),
            xlqy_core::tr!("复活宠物"),
            true,
            true,
        ) {
            frame.events.push(UiEvent::ActivityHub(
                ActivityHubEvent::OpenAmbassadorPage(format!(
                    "workshop:pet_revive:{slot_kind}:{slot_idx}"
                )),
            ));
        }
    }

    // 2. Pet Aptitude Card (兽魂石 0→10, 100% success, up to +35% all stats)
    let ay = y + 128.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, ay, w, 74.0), 8.0 * s, false);
    let apt = pet.pet_aptitude.clamp(0, 10) as usize;
    let cur_pct = APTITUDE_PCTS[apt];
    let stones_have = count_bag_item(Some(world), live, xlqy_core::tr!("兽魂石"));
    glass::label(
        ui,
        frame,
        (x + 10.0, ay + 8.0, w - 120.0, 16.0),
        &xlqy_core::tr!("宠物资质：{}/10级（全属性 +{}% · 100%成功）", apt, cur_pct),
        10.0,
        theme::GOLD_TITLE,
    );
    fx::paint_ios_bar(
        ui.painter(),
        frame.rect(x + 10.0, ay + 29.0, w - 126.0, 6.0),
        apt as f32 / 10.0,
        theme::IOS_GREEN,
    );
    let apt_cost_txt = if apt >= 10 {
        xlqy_core::tr!("资质已满级（全属性+35%）").to_string()
    } else {
        let req = APTITUDE_COSTS[apt];
        xlqy_core::tr!("下级(+{}%) 需 兽魂石×{}（现有 {} · 灵兽谷产出）", APTITUDE_PCTS[apt + 1], req, stones_have)
    };
    glass::label(ui, frame, (x + 10.0, ay + 44.0, w - 126.0, 18.0), &apt_cost_txt, 8.8, theme::LABEL_2);
    let can_apt = apt < 10 && stones_have >= u64::from(APTITUDE_COSTS[apt]);
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.pet.aptitude",
        (x + w - 104.0, ay + 24.0, 94.0, 28.0),
        xlqy_core::tr!("提升资质"),
        can_apt,
        can_apt,
    ) {
        frame.events.push(UiEvent::ActivityHub(
            ActivityHubEvent::OpenAmbassadorPage(format!(
                "workshop:pet_aptitude:{slot_kind}:{slot_idx}"
            )),
        ));
    }

    // 3. Pet Spring Card (灵泉回血: 500 HP / 5s, 7d/step, max 14d)
    let sy = ay + 82.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, sy, w, 78.0), 8.0 * s, false);
    let dew_have = count_bag_item(Some(world), live, xlqy_core::tr!("灵泉露"));
    let spring_state = if pet.pet_spring_expires_day > 0 {
        xlqy_core::tr!("宠物灵泉回血：已激活（每5秒回500血 · 绑定本宠）")
    } else {
        xlqy_core::tr!("宠物灵泉回血：未注入（每5秒回500血，7天/次，上限14天）")
    };
    glass::label(ui, frame, (x + 10.0, sy + 8.0, w - 20.0, 16.0), spring_state, 9.6, theme::IOS_TEAL);
    glass::label(
        ui,
        frame,
        (x + 10.0, sy + 27.0, w - 20.0, 14.0),
        &xlqy_core::tr!("背包 灵泉露：{} 个  ·  当前元神：{}", dew_have, world.char.numen),
        8.8,
        theme::LABEL_2,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.pet.spring_dew",
        (x + 10.0, sy + 46.0, 140.0, 24.0),
        xlqy_core::tr!("灵泉露×1 (+7天)"),
        dew_have >= 1,
        dew_have >= 1,
    ) {
        frame.events.push(UiEvent::ActivityHub(
            ActivityHubEvent::OpenAmbassadorPage(format!(
                "workshop:pet_spring:dew:{slot_kind}:{slot_idx}"
            )),
        ));
    }
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.pet.spring_numen",
        (x + 160.0, sy + 46.0, 148.0, 24.0),
        xlqy_core::tr!("元神2万 (+7天)"),
        world.char.numen >= 20_000,
        world.char.numen >= 20_000,
    ) {
        frame.events.push(UiEvent::ActivityHub(
            ActivityHubEvent::OpenAmbassadorPage(format!(
                "workshop:pet_spring:numen:{slot_kind}:{slot_idx}"
            )),
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_mount_stage(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    live: Option<&V3LiveState>,
    mount: &ItemInstance,
    slot_kind: &'static str,
    slot_idx: usize,
    area: SourceRect,
) {
    let (x, y, w, _h) = area;
    let s = frame.plane.scale;
    let loc_txt = if slot_kind == "equip" { xlqy_core::tr!("骑乘中") } else { xlqy_core::tr!("背包中") };
    let tier = mount.mount_tier.clamp(0, 10) as usize;
    let feathers = count_bag_item(Some(world), live, xlqy_core::tr!("坐骑灵羽"));
    let flawless = count_bag_item(Some(world), live, xlqy_core::tr!("无瑕升级宝石"));

    // 1. Mount Tier (坐骑灵羽 0→10)
    fx::paint_ios_card(ui.painter(), frame.rect(x, y, w, 120.0), 8.0 * s, false);
    glass::label(
        ui,
        frame,
        (x + 12.0, y + 10.0, w - 24.0, 16.0),
        &xlqy_core::tr!("坐骑「{}」({}) · 升阶 {}/10阶", mount.name, loc_txt, tier),
        10.8,
        theme::GOLD_TITLE,
    );
    fx::paint_ios_bar(
        ui.painter(),
        frame.rect(x + 12.0, y + 34.0, w - 24.0, 7.0),
        tier as f32 / 10.0,
        theme::IOS_TEAL,
    );
    let tier_txt = if tier >= 10 {
        xlqy_core::tr!("已达最高 10 阶（生命+1000 · 攻+100 · 防+120 · 满阶光效）").to_string()
    } else {
        let req = MOUNT_TIER_COSTS[tier];
        xlqy_core::tr!("升至 {} 阶（100%成功）：需 坐骑灵羽×{}（现有 {} · 御风台产出）", tier + 1, req, feathers)
    };
    glass::label(ui, frame, (x + 12.0, y + 50.0, w - 24.0, 16.0), &tier_txt, 9.2, theme::LABEL);
    let can_tier = tier < 10 && feathers >= u64::from(MOUNT_TIER_COSTS[tier]);
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.mount.tier_up",
        (x + 12.0, y + 78.0, 134.0, 28.0),
        xlqy_core::tr!("坐骑升阶"),
        can_tier,
        can_tier,
    ) {
        frame.events.push(UiEvent::ActivityHub(
            ActivityHubEvent::OpenAmbassadorPage(format!(
                "workshop:mount_tier:{slot_kind}:{slot_idx}"
            )),
        ));
    }

    // 2. Mount Evolution (60→70→80→90)
    let ey = y + 132.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, ey, w, 120.0), 8.0 * s, false);
    glass::label(
        ui,
        frame,
        (x + 12.0, ey + 10.0, w - 24.0, 16.0),
        xlqy_core::tr!("坐骑进阶（60 → 70 → 80 → 90级）"),
        10.4,
        theme::GOLD_TITLE,
    );
    glass::label(
        ui,
        frame,
        (x + 12.0, ey + 32.0, w - 24.0, 15.0),
        xlqy_core::tr!("释：灵风→锦簇→烨火→天灵焰  ·  儒：金华→青黛→风火→云晶雀  ·  道：耀仙→御天→逐仙→化神剑"),
        8.4,
        theme::LABEL_2,
    );
    glass::label(
        ui,
        frame,
        (x + 12.0, ey + 52.0, w - 24.0, 15.0),
        &xlqy_core::tr!("消耗：无瑕升级宝石(5/10/15，现{}) + 坐骑灵羽(20/40/60，现{}) · 100%保留阶数与宝石", flawless, feathers),
        8.8,
        theme::IOS_GREEN,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.mount.evolve",
        (x + 12.0, ey + 78.0, 134.0, 28.0),
        xlqy_core::tr!("执行坐骑进阶"),
        true,
        true,
    ) {
        frame.events.push(UiEvent::ActivityHub(
            ActivityHubEvent::OpenAmbassadorPage(format!(
                "workshop:upgrade:{slot_kind}:{slot_idx}"
            )),
        ));
    }
}
