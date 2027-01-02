//! Growing the chosen mount.

use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_mount_stage(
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
    let _ = live;
    let feathers = count_item(Some(world), "坐骑灵羽");
    let [fine, flawless, perfect] =
        ["精致升级宝石", "无瑕升级宝石", "完美升级宝石"].map(|gem| count_item(Some(world), gem));

    // 1. Mount Tier (坐骑灵羽 0→10)
    fx::paint_ios_card(ui.painter(), frame.rect(x, y, w, 120.0), 8.0 * s, false);
    glass::label(
        ui,
        frame,
        (x + 12.0, y + 10.0, w - 24.0, 16.0),
        &xlqy_core::tr!("坐骑「{}」({}) · 升阶 {}/10阶", xlqy_core::i18n::display_name(&mount.name), loc_txt, tier),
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

    // 2. Mount Evolution (50→60→70→80→90)
    let ey = y + 132.0;
    fx::paint_ios_card(ui.painter(), frame.rect(x, ey, w, 120.0), 8.0 * s, false);
    glass::label(
        ui,
        frame,
        (x + 12.0, ey + 10.0, w - 24.0, 16.0),
        xlqy_core::tr!("坐骑进阶（50 → 60 → 70 → 80 → 90级）"),
        10.4,
        theme::GOLD_TITLE,
    );
    glass::label(
        ui,
        frame,
        (x + 12.0, ey + 32.0, w - 24.0, 15.0),
        xlqy_core::tr!("释：雷霆→灵风→锦簇→烨火→天灵焰  ·  儒：乱羽→金华→青黛→风火→云晶雀  ·  道：幻象→耀仙→御天→逐仙→化神剑"),
        8.4,
        theme::LABEL_2,
    );
    glass::label(
        ui,
        frame,
        (x + 12.0, ey + 52.0, w - 24.0, 15.0),
        &xlqy_core::tr!("消耗：升级宝石 4/5/10/15 + 坐骑灵羽 10/20/40/60（现{}） · 100%保留阶数与宝石", feathers),
        8.8,
        theme::IOS_GREEN,
    );
    glass::label(
        ui,
        frame,
        (x + 12.0, ey + 67.0, w - 24.0, 15.0),
        &xlqy_core::tr!(
            "升级宝石看坐骑类别：宝器精致（现{}） · 仙器无瑕（现{}） · 神器完美（现{}）",
            fine,
            flawless,
            perfect
        ),
        8.4,
        theme::LABEL_2,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.mount.evolve",
        (x + 12.0, ey + 86.0, 134.0, 28.0),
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
