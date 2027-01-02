//! Live preview stage & active cosmetics readout for 「外观衣橱」.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Stroke, StrokeKind};
use xlqy_core::i18n::display_name;
use xlqy_core::v3_ui::{
    aura_tint_label, aura_tint_rgb_u8, cloth_tier_label, effect_class_label, format_money_zh,
    mounts_for_profession, weapon_tier_label, V3ActionRequest, WardrobeUiState,
};
use xlqy_core::world::WorldSnapshot;
use xlqy_core::UiEvent;
use xlqy_testkit::UiNodeKind;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::v3_panels::glass_pill_button;

use super::{PARENT, WINDOW};

pub(super) fn draw_stage(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    wardrobe: &WardrobeUiState,
    gold: u64,
    now: f64,
) {
    let s = frame.plane.scale;
    let stage_src: SourceRect = (WINDOW.0 + 16.0, WINDOW.1 + 52.0, 210.0, 428.0);
    let stage_rect = frame.rect(stage_src.0, stage_src.1, stage_src.2, stage_src.3);
    fx::paint_glass_surface(
        ui.painter(),
        stage_rect,
        10.0 * s,
        theme::WELL_BG,
        theme::GLASS_EDGE,
        Color32::TRANSPARENT,
        0.92,
    );
    frame.record(
        "v3.wardrobe.stage",
        PARENT,
        UiNodeKind::Container,
        stage_src,
        Vec::new(),
        None,
    );

    // Animated aura preview medallion at top of left stage
    let med_src: SourceRect = (stage_src.0 + 12.0, stage_src.1 + 12.0, 186.0, 136.0);
    let med_rect = frame.rect(med_src.0, med_src.1, med_src.2, med_src.3);
    let [tr, tg, tb] = aura_tint_rgb_u8(wardrobe.aura_tint);
    let pulse = 0.5 + 0.5 * (now * 2.4).sin() as f32;
    ui.painter().rect_filled(
        med_rect,
        CornerRadius::same((9.0 * s) as u8),
        Color32::from_rgba_unmultiplied(12, 18, 28, 215),
    );
    let center = Pos2::new(med_rect.center().x, med_rect.center().y - 6.0 * s);
    for (radius_mul, alpha) in [(1.0, 32.0 + 22.0 * pulse), (0.72, 54.0 + 30.0 * pulse)] {
        ui.painter().circle_filled(
            center,
            46.0 * radius_mul * s,
            Color32::from_rgba_unmultiplied(tr, tg, tb, alpha as u8),
        );
    }
    ui.painter().circle_stroke(
        center,
        36.0 * s,
        Stroke::new(
            (1.4 + 0.5 * pulse) * s,
            Color32::from_rgba_unmultiplied(tr, tg, tb, 195),
        ),
    );
    let name_line = if world.char.name.is_empty() {
        xlqy_core::tr!("侠客幻形预览").to_owned()
    } else {
        format!("{} · {}", world.char.name, display_name(&world.char.prof))
    };
    glass::text(
        ui,
        frame,
        (med_src.0 + 6.0, med_src.1 + 8.0, med_src.2 - 12.0, 16.0),
        (&name_line, 10.2, theme::GOLD_TITLE),
        Align2::CENTER_CENTER,
    );
    let tint_badge = xlqy_core::tr!("光环色板：{}", aura_tint_label(wardrobe.aura_tint));
    glass::text(
        ui,
        frame,
        (med_src.0 + 6.0, med_src.1 + 114.0, med_src.2 - 12.0, 14.0),
        (&tint_badge, 8.8, Color32::from_rgb(tr, tg, tb)),
        Align2::CENTER_CENTER,
    );

    // Current overrides summary list
    let mounts = mounts_for_profession(&world.char.prof);
    let mount_label = if wardrobe.mount_override == 0 {
        xlqy_core::tr!("跟随坐骑").to_owned()
    } else {
        mounts
            .iter()
            .find(|(id, _)| *id == wardrobe.mount_override)
            .map(|(_, name)| display_name(name).to_owned())
            .unwrap_or_else(|| xlqy_core::tr!("{}号坐骑", wardrobe.mount_override))
    };
    let pet_label = if wardrobe.pet_skin_override.is_empty() {
        xlqy_core::tr!("跟随出战宠物").to_owned()
    } else {
        display_name(&wardrobe.pet_skin_override).to_owned()
    };

    let rows: [(&str, String); 7] = [
        (xlqy_core::tr!("衣服时装"), cloth_tier_label(wardrobe.cloth_override)),
        (xlqy_core::tr!("武器神兵"), weapon_tier_label(wardrobe.weapon_override)),
        (
            xlqy_core::tr!("衣服光环"),
            effect_class_label(wardrobe.cloth_class_override).to_owned(),
        ),
        (
            xlqy_core::tr!("武器流光"),
            effect_class_label(wardrobe.weapon_class_override).to_owned(),
        ),
        (
            xlqy_core::tr!("光环染色"),
            aura_tint_label(wardrobe.aura_tint).to_owned(),
        ),
        (xlqy_core::tr!("坐骑幻化"), mount_label),
        (xlqy_core::tr!("宠物幻化"), pet_label),
    ];

    let mut y = stage_src.1 + 160.0;
    glass::label(
        ui,
        frame,
        (stage_src.0 + 12.0, y, 186.0, 14.0),
        xlqy_core::tr!("当前外观配置"),
        9.6,
        theme::GOLD_TITLE,
    );
    y += 18.0;
    for (k, v) in rows {
        glass::label(
            ui,
            frame,
            (stage_src.0 + 12.0, y, 76.0, 14.0),
            k,
            8.8,
            theme::LABEL_2,
        );
        glass::text(
            ui,
            frame,
            (stage_src.0 + 88.0, y, 110.0, 14.0),
            (v.as_str(), 8.8, theme::LABEL),
            Align2::RIGHT_CENTER,
        );
        y += 18.0;
    }

    // Gold balance + free monetization note
    let gold_src: SourceRect = (stage_src.0 + 12.0, stage_src.1 + 324.0, 186.0, 26.0);
    let gold_rect = frame.rect(gold_src.0, gold_src.1, gold_src.2, gold_src.3);
    ui.painter().rect_filled(
        gold_rect,
        CornerRadius::same((6.0 * s) as u8),
        Color32::from_rgba_unmultiplied(245, 196, 84, 24),
    );
    ui.painter().rect_stroke(
        gold_rect,
        CornerRadius::same((6.0 * s) as u8),
        Stroke::new(0.8 * s, theme::rgba(246, 204, 102, 110)),
        StrokeKind::Inside,
    );
    let gold_line = xlqy_core::tr!("当前持有：{} 钱", format_money_zh(gold));
    glass::text(
        ui,
        frame,
        gold_src,
        (&gold_line, 9.4, theme::GOLD_BRIGHT),
        Align2::CENTER_CENTER,
    );

    glass::label(
        ui,
        frame,
        (stage_src.0 + 12.0, stage_src.1 + 356.0, 186.0, 26.0),
        xlqy_core::tr!("游戏永久免费 · 纯「钱」结算\n仅变外观，100%保留真实属性"),
        8.0,
        theme::IOS_GREEN,
    );

    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.wardrobe.reset_all",
        (stage_src.0 + 12.0, stage_src.1 + 392.0, 186.0, 24.0),
        xlqy_core::tr!("全部恢复默认（免费）"),
        false,
        true,
    ) {
        frame.events.push(UiEvent::V3Action(V3ActionRequest::ApplyCosmetic(
            "reset_all".into(),
        )));
    }
}
