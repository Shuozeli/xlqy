//! Live animated preview stage, try-on diff summary, and confirm controls for 「外观衣橱」.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Stroke, StrokeKind};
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
use crate::screen_ui::v3_panels::{glass_pill_button, V3HudState};

use super::{preview_paint, PARENT, WINDOW};

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_stage(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    state: &mut V3HudState,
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

    // 1. Real animated sprite preview stage + 8-direction rotation & play/pause
    let med_src: SourceRect = (stage_src.0 + 10.0, stage_src.1 + 10.0, 190.0, 160.0);
    let hovered_pet = state.wardrobe_hovered_pet.clone();
    let caption = preview_paint::paint_animated_stage(
        ui,
        frame,
        med_src,
        world,
        &state.wardrobe_draft,
        state.wardrobe_tab,
        hovered_pet.as_deref(),
        &mut state.wardrobe_last_preview_uri,
        now,
    );

    let diff = state.wardrobe_draft.diff(wardrobe);
    let is_previewing = !diff.is_empty() || hovered_pet.is_some();

    glass::text(
        ui,
        frame,
        (med_src.0 + 6.0, med_src.1 + 4.0, med_src.2 - 12.0, 14.0),
        (&caption, 9.4, theme::GOLD_TITLE),
        Align2::CENTER_CENTER,
    );

    let badge_text = if hovered_pet.is_some() {
        xlqy_core::tr!("悬停试看")
    } else if !diff.is_empty() {
        xlqy_core::tr!("试穿预览中 · 未扣费")
    } else {
        xlqy_core::tr!("当前穿戴")
    };
    let badge_col = if is_previewing {
        Color32::from_rgb(232, 186, 255)
    } else {
        theme::IOS_GREEN
    };
    glass::text(
        ui,
        frame,
        (med_src.0 + 6.0, med_src.1 + med_src.3 - 34.0, med_src.2 - 12.0, 12.0),
        (badge_text, 8.0, badge_col),
        Align2::CENTER_CENTER,
    );

    // 8-direction rotation + idle playback controls at bottom of preview box
    let ctrl_y = med_src.1 + med_src.3 - 20.0;
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.wardrobe.rot.left",
        (med_src.0 + 8.0, ctrl_y, 38.0, 16.0),
        "←",
        false,
        true,
    ) {
        state.wardrobe_draft.rotate(-1);
    }
    let play_label = if state.wardrobe_draft.playing {
        xlqy_core::tr!("暂停")
    } else {
        xlqy_core::tr!("播放")
    };
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.wardrobe.play_toggle",
        (med_src.0 + 52.0, ctrl_y, 86.0, 16.0),
        play_label,
        state.wardrobe_draft.playing,
        true,
    ) {
        state.wardrobe_draft.playing = !state.wardrobe_draft.playing;
    }
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.wardrobe.rot.right",
        (med_src.0 + 144.0, ctrl_y, 38.0, 16.0),
        "→",
        false,
        true,
    ) {
        state.wardrobe_draft.rotate(1);
    }

    // 2. Preview vs Equipped summary rows (changed rows highlighted in bright gold)
    let draft = &state.wardrobe_draft;
    let mounts = mounts_for_profession(&world.char.prof);
    let mount_label = |id: u8| {
        if id == 0 {
            xlqy_core::tr!("跟随坐骑").to_owned()
        } else {
            mounts
                .iter()
                .find(|(mid, _)| *mid == id)
                .map(|(_, name)| display_name(name).to_owned())
                .unwrap_or_else(|| xlqy_core::tr!("{}号坐骑", id))
        }
    };
    let pet_label = |skin: &str| {
        if skin.is_empty() {
            xlqy_core::tr!("跟随出战宠物").to_owned()
        } else {
            display_name(skin).to_owned()
        }
    };

    let rows: [(&str, String, bool); 7] = [
        (
            xlqy_core::tr!("衣服时装"),
            cloth_tier_label(draft.cloth_override),
            draft.cloth_override != wardrobe.cloth_override,
        ),
        (
            xlqy_core::tr!("武器神兵"),
            weapon_tier_label(draft.weapon_override),
            draft.weapon_override != wardrobe.weapon_override,
        ),
        (
            xlqy_core::tr!("衣服光环"),
            effect_class_label(draft.cloth_class_override).to_owned(),
            draft.cloth_class_override != wardrobe.cloth_class_override,
        ),
        (
            xlqy_core::tr!("武器流光"),
            effect_class_label(draft.weapon_class_override).to_owned(),
            draft.weapon_class_override != wardrobe.weapon_class_override,
        ),
        (
            xlqy_core::tr!("光环染色"),
            aura_tint_label(draft.aura_tint).to_owned(),
            draft.aura_tint != wardrobe.aura_tint,
        ),
        (
            xlqy_core::tr!("坐骑幻化"),
            mount_label(draft.mount_override),
            draft.mount_override != wardrobe.mount_override,
        ),
        (
            xlqy_core::tr!("宠物幻化"),
            pet_label(&draft.pet_skin_override),
            draft.pet_skin_override != wardrobe.pet_skin_override,
        ),
    ];

    let mut y = stage_src.1 + 178.0;
    for (k, v, changed) in rows {
        let [tr, tg, tb] = aura_tint_rgb_u8(draft.aura_tint);
        let val_col = if changed {
            theme::GOLD_BRIGHT
        } else if k == xlqy_core::tr!("光环染色") {
            Color32::from_rgb(tr, tg, tb)
        } else {
            theme::LABEL
        };
        let shown = if changed { format!("● {v}") } else { v };
        glass::label(
            ui,
            frame,
            (stage_src.0 + 12.0, y, 70.0, 14.0),
            k,
            8.6,
            theme::LABEL_2,
        );
        glass::text(
            ui,
            frame,
            (stage_src.0 + 82.0, y, 116.0, 14.0),
            (&shown, 8.6, val_col),
            Align2::RIGHT_CENTER,
        );
        y += 16.5;
    }

    // 3. Primary Confirm Apply / Unlock button right below summary
    let can_confirm = !diff.is_empty() && gold >= diff.total_cost;
    let confirm_label = if !diff.is_empty() && gold < diff.total_cost {
        xlqy_core::tr!("钱不足（需{}钱）", format_money_zh(diff.total_cost))
    } else {
        state.wardrobe_draft.confirm_button_label(wardrobe)
    };
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.wardrobe.confirm",
        (stage_src.0 + 10.0, stage_src.1 + 300.0, 190.0, 26.0),
        &confirm_label,
        can_confirm,
        can_confirm,
    ) {
        for action in &diff.actions {
            frame.events.push(UiEvent::V3Action(action.clone()));
        }
    }

    // 4. Reset Preview + Reset All Free buttons
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.wardrobe.reset_preview",
        (stage_src.0 + 10.0, stage_src.1 + 332.0, 90.0, 22.0),
        xlqy_core::tr!("重置预览"),
        false,
        !diff.is_empty(),
    ) {
        state.wardrobe_draft.reset_to(wardrobe);
    }
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.wardrobe.reset_all",
        (stage_src.0 + 106.0, stage_src.1 + 332.0, 94.0, 22.0),
        xlqy_core::tr!("恢复默认(免)"),
        false,
        true,
    ) {
        state.wardrobe_draft.reset_to(&WardrobeUiState::default());
        frame.events.push(UiEvent::V3Action(V3ActionRequest::ApplyCosmetic(
            "reset_all".into(),
        )));
    }

    // 5. Gold balance + free monetization note
    let gold_src: SourceRect = (stage_src.0 + 10.0, stage_src.1 + 362.0, 190.0, 24.0);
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
        (&gold_line, 9.2, theme::GOLD_BRIGHT),
        Align2::CENTER_CENTER,
    );

    glass::label(
        ui,
        frame,
        (stage_src.0 + 12.0, stage_src.1 + 392.0, 186.0, 28.0),
        xlqy_core::tr!("点击选项先试穿 · 确认才扣「钱」\n仅变外观，100%保留真实属性"),
        7.9,
        theme::IOS_GREEN,
    );
}
