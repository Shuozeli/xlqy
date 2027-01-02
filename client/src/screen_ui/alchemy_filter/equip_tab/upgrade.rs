//! The tier page.

use super::*;

pub(super) fn draw_upgrade_subtab(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: Option<&WorldSnapshot>,
    live: Option<&V3LiveState>,
    selected: WorkshopTarget,
    area: SourceRect,
) {
    let (x, y, w, _h) = area;
    let s = frame.plane.scale;
    let Some((kind, idx)) = selected.wire_slot() else {
        glass::text(
            ui,
            frame,
            (x, y + 36.0, w, 40.0),
            (xlqy_core::tr!("请在左侧选择原版身上/背包装备进行同系列 +10 级升级"), 9.4, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
        return;
    };
    let Some(item) = world.and_then(|w| selected.item(w)) else {
        return;
    };
    let _ = live;
    let flawless = count_item(world, "无瑕升级宝石");
    let perfect = count_item(world, "完美升级宝石");

    fx::paint_ios_card(ui.painter(), frame.rect(x, y, w, 128.0), 8.0 * s, false);
    glass::label(
        ui,
        frame,
        (x + 12.0, y + 10.0, w - 24.0, 16.0),
        &xlqy_core::tr!("同系列升级：{} (+{}★)", xlqy_core::i18n::display_name(&item.name), item.enchant),
        10.5,
        theme::GOLD_TITLE,
    );
    glass::label(
        ui,
        frame,
        (x + 12.0, y + 32.0, w - 24.0, 15.0),
        xlqy_core::tr!("• 仙器消耗无瑕升级宝石、神器消耗完美升级宝石，+10级至最高90级"),
        9.0,
        theme::LABEL,
    );
    glass::label(
        ui,
        frame,
        (x + 12.0, y + 50.0, w - 24.0, 15.0),
        xlqy_core::tr!("• 100% 保留当前强化星级与全部宝石镶嵌；已移除神器碎片锻造"),
        9.0,
        theme::IOS_GREEN,
    );
    glass::label(
        ui,
        frame,
        (x + 12.0, y + 70.0, w - 24.0, 15.0),
        &xlqy_core::tr!(
            "背包库存：无瑕升级宝石 {} · 完美升级宝石 {} · 钱 {}",
            flawless,
            perfect,
            format_money_zh(world.map(|w| w.char.gold.max(0) as u64).unwrap_or(0))
        ),
        8.8,
        theme::LABEL_2,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.workshop.equip.upgrade_confirm",
        (x + 12.0, y + 92.0, 136.0, 26.0),
        xlqy_core::tr!("执行同系列升级"),
        true,
        true,
    ) {
        frame.events.push(UiEvent::ActivityHub(
            ActivityHubEvent::OpenAmbassadorPage(format!("workshop:upgrade:{kind}:{idx}")),
        ));
    }
}
