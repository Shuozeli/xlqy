//! Growing the chosen pet.

use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_pet_stage(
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
    let pet_name = if pet.pet_name.is_empty() { xlqy_core::i18n::display_name(&pet.name) } else { pet.pet_name.clone() };
    let loc_txt = if slot_kind == "equip" { xlqy_core::tr!("出战中") } else { xlqy_core::tr!("背包中") };
    let (tlbl, tcol, _) = tier_style(pet.item_class.clamp(0, 4) as u8);
    let step = enhance_preview_of(world, Some(pet));
    let cap = step.star_cap;
    let cur_star = pet.enchant.clamp(0, 16) as u8;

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
            step.gems_required,
            step.gems_available,
            step.base_success_pct
        ),
        8.6,
        theme::LABEL_2,
    );

    paint_forge_cast_bar(ui, frame, state, now, (x + 10.0, y + 40.0, w - 20.0, 22.0));

    let casting = state.forge.cast.is_some();
    let ready = step.can_enhance;
    let can_enh = ready && !casting && !state.forge.running;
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
        state.forge.start(target, pet, false, now);
    }

    let max_t = cap.max(1);
    let target_star = state.forge.goal.clamp(1, max_t);
    state.forge.goal = target_star;
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.pet.target_minus",
        (x + 124.0, y + 69.0, 22.0, 22.0),
        "-",
        false,
        !state.forge.running && target_star > 1,
    ) {
        state.forge.goal = target_star.saturating_sub(1).max(1);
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
        !state.forge.running && target_star < max_t,
    ) {
        state.forge.goal = (target_star + 1).min(max_t);
    }
    if state.forge.running {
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
            state.forge.stop();
        }
    } else {
        let can_auto = ready && cur_star < target_star && !casting;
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
            state.forge.start(target, pet, true, now);
        }
    }
    // Revive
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
    let _ = live;
    let stones_have = count_item(Some(world), "兽魂石");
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
    let dew_have = count_item(Some(world), "灵泉露");
    let single_have = count_item(Some(world), "单宠灵泉露");
    let numen = world.char.numen;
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
        &xlqy_core::tr!(
            "灵泉露：{} 个  ·  单宠灵泉露：{} 个  ·  元神：{}",
            dew_have,
            single_have,
            numen
        ),
        8.8,
        theme::LABEL_2,
    );
    let width = (w - 32.0) / 3.0;
    let exchanges = [
        ("dew", xlqy_core::tr!("灵泉露 +7天"), dew_have >= 1),
        ("single_dew", xlqy_core::tr!("单宠灵泉露 +1天"), single_have >= 1),
        ("numen", xlqy_core::tr!("元神2万 +7天"), numen >= 20_000),
    ];
    for (place, (id, label, can)) in exchanges.into_iter().enumerate() {
        let left = x + 10.0 + place as f32 * (width + 6.0);
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            &format!("v3.workshop.pet.spring_{id}"),
            (left, sy + 46.0, width, 24.0),
            label,
            can,
            can,
        ) {
            frame.events.push(UiEvent::ActivityHub(
                ActivityHubEvent::OpenAmbassadorPage(format!(
                    "workshop:pet_spring:{id}:{slot_kind}:{slot_idx}"
                )),
            ));
        }
    }
}
