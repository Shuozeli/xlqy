//! Live 60fps VFX Preview Stage (`实景特效预览台`) and Active Passive Bonus
//! Vault (`图鉴总加成`) for `称号图鉴 · 仙尊称号殿`.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind};
use xlqy_core::v3_ui::{format_remaining_duration_zh, UiTitleEntry, V3ActionRequest};
use xlqy_core::UiEvent;
use xlqy_testkit::UiNodeKind;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::title_vfx::{
    classify_motif, paint_burst, paint_showcase_backdrop, paint_title_crest, palette_for,
    tier_badge, TitleBurst, TitleVfxRuntime,
};
use crate::screen_ui::v3_panels::glass_pill_button;

use super::{PARENT, WINDOW};

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_live_stage(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    selected: Option<&UiTitleEntry>,
    equipped_name: &str,
    equipped_tier: u8,
    vfx_runtime: &mut TitleVfxRuntime,
    now: f64,
) {
    let s = frame.plane.scale;
    let stage_src: SourceRect = (WINDOW.0 + 16.0, WINDOW.1 + 52.0, 372.0, 134.0);
    let stage_rect = frame.rect(stage_src.0, stage_src.1, stage_src.2, stage_src.3);

    let (preview_name, preview_tier, preview_id, is_owned, is_equipped, is_timed, rem_secs, cond) =
        if let Some(entry) = selected {
            (
                entry.name.as_str(),
                entry.tier,
                entry.id.as_str(),
                entry.owned,
                entry.equipped,
                entry.timed,
                entry.expires_remaining_secs,
                entry.condition_text.as_str(),
            )
        } else {
            (
                equipped_name,
                equipped_tier,
                "",
                !equipped_name.is_empty(),
                !equipped_name.is_empty(),
                false,
                0,
                "",
            )
        };

    let motif = classify_motif(
        if preview_id.is_empty() { preview_name } else { preview_id },
        preview_tier,
    );
    let pal = palette_for(motif, preview_tier);
    paint_showcase_backdrop(ui.painter(), stage_rect, s, preview_tier, motif, now);
    frame.record(
        "v3.titles.stage",
        PARENT,
        UiNodeKind::Container,
        stage_src,
        Vec::new(),
        None,
    );

    // Top-left chips: Tier badge + VFX school label + owned/preview status
    let (tier_lbl, tier_fg, tier_bg) = tier_badge(preview_tier);
    let tb_rect = frame.rect(stage_src.0 + 10.0, stage_src.1 + 8.0, 22.0, 16.0);
    ui.painter()
        .rect_filled(tb_rect, CornerRadius::same((5.0 * s) as u8), tier_bg);
    glass::text(
        ui,
        frame,
        (stage_src.0 + 10.0, stage_src.1 + 8.0, 22.0, 16.0),
        (tier_lbl, 8.6, tier_fg),
        Align2::CENTER_CENTER,
    );
    let school_chip = xlqy_core::tr!("{}特效", motif.school_label());
    let sc_rect = frame.rect(stage_src.0 + 36.0, stage_src.1 + 8.0, 74.0, 16.0);
    ui.painter().rect_filled(
        sc_rect,
        CornerRadius::same((5.0 * s) as u8),
        Color32::from_rgba_unmultiplied(pal.aura_rgb[0], pal.aura_rgb[1], pal.aura_rgb[2], 38),
    );
    ui.painter().rect_stroke(
        sc_rect,
        CornerRadius::same((5.0 * s) as u8),
        Stroke::new(
            0.8 * s,
            Color32::from_rgba_unmultiplied(pal.aura_rgb[0], pal.aura_rgb[1], pal.aura_rgb[2], 145),
        ),
        StrokeKind::Inside,
    );
    glass::text(
        ui,
        frame,
        (stage_src.0 + 36.0, stage_src.1 + 8.0, 74.0, 16.0),
        (&school_chip, 8.2, pal.text_fg),
        Align2::CENTER_CENTER,
    );

    let (status_txt, status_col) = if is_equipped {
        (xlqy_core::tr!("当前佩戴中").to_string(), theme::IOS_ORANGE)
    } else if is_owned && is_timed {
        (format_remaining_duration_zh(rem_secs), theme::IOS_ORANGE)
    } else if is_owned {
        (xlqy_core::tr!("已收录 · 点击可佩戴").to_string(), theme::IOS_TEAL)
    } else {
        (xlqy_core::tr!("未解锁 · 特效试穿预览").to_string(), theme::LABEL_2)
    };
    glass::text(
        ui,
        frame,
        (stage_src.0 + 116.0, stage_src.1 + 8.0, stage_src.2 - 126.0, 16.0),
        (&status_txt, 8.4, status_col),
        Align2::RIGHT_CENTER,
    );

    // Center Stage: Subtle miniature Tier 3/4 ground spirit-array preview + Live 60fps Title Crest!
    let crest_center = Pos2::new(stage_rect.center().x, stage_rect.top() + 54.0 * s);
    if !preview_name.is_empty() {
        if preview_tier >= 3 {
            crate::screen_ui::title_vfx::world_layer::paint_ground_aura(
                ui.painter(),
                Pos2::new(stage_rect.center().x, stage_rect.top() + 86.0 * s),
                s * 0.72,
                preview_tier,
                motif,
                &pal,
                now as f32,
                0x51A6_E001,
            );
        }
        paint_title_crest(
            ui.painter(),
            crest_center,
            s * 1.36,
            preview_name,
            preview_tier,
            Some(motif),
            now,
            0x51A6_E001,
        );
    } else {
        glass::text(
            ui,
            frame,
            (stage_src.0, stage_src.1 + 38.0, stage_src.2, 36.0),
            (xlqy_core::tr!("点击下方任意称号预览专属动态特效"), 10.0, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
    }

    // Active equip shockwave burst inside the stage
    if let Some(burst) = vfx_runtime.stage_burst.as_ref() {
        let elapsed = (now - burst.started_at) as f32;
        if elapsed >= 0.0 && (elapsed as f64) < TitleBurst::DURATION {
            paint_burst(ui.painter(), crest_center, s * 1.12, burst, elapsed);
        }
    }

    // Bottom stage bar: VFX recipe description + condition + quick equip CTA
    glass::label(
        ui,
        frame,
        (stage_src.0 + 10.0, stage_src.1 + 94.0, 266.0, 16.0),
        motif.vfx_summary(preview_tier),
        8.3,
        pal.text_fg,
    );
    if !cond.is_empty() {
        glass::label(
            ui,
            frame,
            (stage_src.0 + 10.0, stage_src.1 + 111.0, 266.0, 16.0),
            cond,
            8.2,
            theme::LABEL_2,
        );
    }
    if !preview_id.is_empty() {
        let (btn_lbl, primary, enabled) = if is_equipped {
            (xlqy_core::tr!("卸下外观"), false, true)
        } else if is_owned {
            (xlqy_core::tr!("佩戴此称号"), true, true)
        } else {
            (xlqy_core::tr!("尚未解锁"), false, false)
        };
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            "v3.titles.stage_equip",
            (stage_src.0 + stage_src.2 - 86.0, stage_src.1 + 101.0, 76.0, 24.0),
            btn_lbl,
            primary,
            enabled,
        ) {
            let next_id = if is_equipped {
                String::new()
            } else {
                vfx_runtime.trigger_stage_burst(preview_name, preview_tier, now);
                preview_id.to_string()
            };
            frame
                .events
                .push(UiEvent::V3Action(V3ActionRequest::EquipTitle(next_id)));
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_passive_vault(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    equipped_name: &str,
    equipped_tier: u8,
    owned_count: usize,
    total_count: usize,
    total_bonus_summary: &str,
) {
    let s = frame.plane.scale;
    let vault_src: SourceRect = (WINDOW.0 + 396.0, WINDOW.1 + 52.0, 240.0, 134.0);
    let vault_rect = frame.rect(vault_src.0, vault_src.1, vault_src.2, vault_src.3);
    fx::paint_ios_card(ui.painter(), vault_rect, 10.0 * s, false);

    let (worn_txt, worn_col) = if equipped_name.is_empty() {
        (xlqy_core::tr!("头顶外观：已隐藏").to_string(), theme::LABEL_2)
    } else {
        let (_, col, _) = tier_badge(equipped_tier);
        (xlqy_core::tr!("佩戴：【{}】", equipped_name), col)
    };
    glass::text(
        ui,
        frame,
        (vault_src.0 + 10.0, vault_src.1 + 8.0, 152.0, 20.0),
        (&worn_txt, 9.6, worn_col),
        Align2::LEFT_CENTER,
    );
    if !equipped_name.is_empty()
        && glass_pill_button(
            ui,
            frame,
            PARENT,
            "v3.titles.unequip",
            (vault_src.0 + vault_src.2 - 70.0, vault_src.1 + 7.0, 60.0, 21.0),
            xlqy_core::tr!("隐藏头顶"),
            false,
            true,
        )
    {
        frame
            .events
            .push(UiEvent::V3Action(V3ActionRequest::EquipTitle(String::new())));
    }

    let collected_txt = xlqy_core::tr!("图鉴收集进度：{} / {}", owned_count, total_count);
    glass::text(
        ui,
        frame,
        (vault_src.0 + 10.0, vault_src.1 + 32.0, vault_src.2 - 20.0, 14.0),
        (&collected_txt, 8.5, theme::LABEL_2),
        Align2::LEFT_CENTER,
    );
    let bar_rect = frame.rect(vault_src.0 + 10.0, vault_src.1 + 48.0, vault_src.2 - 20.0, 6.0);
    ui.painter()
        .rect_filled(bar_rect, CornerRadius::same((3.0 * s) as u8), theme::WELL_BG);
    let frac = if total_count > 0 {
        (owned_count as f32 / total_count as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    if frac > 0.0 {
        let fill_rect = Rect::from_min_size(
            bar_rect.min,
            egui::vec2(bar_rect.width() * frac, bar_rect.height()),
        );
        ui.painter()
            .rect_filled(fill_rect, CornerRadius::same((3.0 * s) as u8), theme::IOS_ORANGE);
    }

    glass::text(
        ui,
        frame,
        (vault_src.0 + 10.0, vault_src.1 + 59.0, vault_src.2 - 20.0, 14.0),
        (xlqy_core::tr!("当前永久生效总被动（含图鉴里程碑）"), 8.3, theme::LABEL_3),
        Align2::LEFT_CENTER,
    );
    let tokens: Vec<&str> = total_bonus_summary
        .split('·')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let chip_w = (vault_src.2 - 26.0) * 0.5;
    for (idx, tok) in tokens.iter().take(6).enumerate() {
        let col = idx % 2;
        let row = idx / 2;
        let cx = vault_src.0 + 10.0 + col as f32 * (chip_w + 6.0);
        let cy = vault_src.1 + 76.0 + row as f32 * 18.0;
        let crect = frame.rect(cx, cy, chip_w, 15.5);
        ui.painter().rect_filled(
            crect,
            CornerRadius::same((4.0 * s) as u8),
            Color32::from_rgba_unmultiplied(36, 118, 86, 64),
        );
        ui.painter().rect_stroke(
            crect,
            CornerRadius::same((4.0 * s) as u8),
            Stroke::new(0.7 * s, Color32::from_rgba_unmultiplied(88, 224, 158, 96)),
            StrokeKind::Inside,
        );
        glass::text(
            ui,
            frame,
            (cx + 4.0, cy, chip_w - 8.0, 15.5),
            (tok, 8.3, theme::IOS_GREEN),
            Align2::CENTER_CENTER,
        );
    }
}
