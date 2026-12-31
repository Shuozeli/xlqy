//! Single selectable title card inside `称号图鉴 · 仙尊称号殿`.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Stroke, StrokeKind};
use xlqy_core::v3_ui::{format_remaining_duration_zh, UiTitleEntry, V3ActionRequest};
use xlqy_core::UiEvent;
use xlqy_testkit::UiNodeKind;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::title_vfx::{classify_motif, palette_for, tier_badge, TitleVfxRuntime};
use crate::screen_ui::v3_panels::{glass_pill_button, V3HudState};

use super::PARENT;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_title_card(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    state: &mut V3HudState,
    vfx_runtime: &mut TitleVfxRuntime,
    entry: &UiTitleEntry,
    csrc: SourceRect,
    is_selected: bool,
    now: f64,
) {
    let s = frame.plane.scale;
    let (cx, cy, card_w, card_h) = csrc;
    let crect = frame.rect(cx, cy, card_w, card_h);
    let motif = classify_motif(&entry.id, entry.tier);
    let pal = palette_for(motif, entry.tier);

    // Clickable left-body selection area (leaves right equip button untouched)
    let sel_src: SourceRect = (cx, cy, card_w - 60.0, card_h);
    let sel_rect = frame.rect(sel_src.0, sel_src.1, sel_src.2, sel_src.3);
    let sel_resp = frame.interact(ui, &format!("v3.titles.select.{}", entry.id), sel_rect);
    frame.record(
        &format!("v3.titles.select.{}", entry.id),
        PARENT,
        UiNodeKind::Button,
        sel_src,
        Vec::new(),
        None,
    );
    if sel_resp.clicked() {
        state.selected_title_id = Some(entry.id.clone());
    }

    // Card glass surface with glowing accent edge when selected or equipped
    let edge_col = if is_selected {
        pal.border_outer
    } else if entry.equipped {
        theme::IOS_ORANGE
    } else if sel_resp.hovered() {
        theme::GLASS_SPECULAR
    } else {
        theme::CARD_EDGE
    };
    fx::paint_glass_surface(
        ui.painter(),
        crect,
        9.0 * s,
        if is_selected {
            Color32::from_rgba_unmultiplied(pal.aura_rgb[0], pal.aura_rgb[1], pal.aura_rgb[2], 32)
        } else if entry.equipped {
            theme::IOS_ORANGE_SOFT
        } else {
            theme::CARD_BG
        },
        edge_col,
        theme::CARD_SPECULAR,
        0.95,
    );
    // Left vertical tier accent stripe
    let stripe = frame.rect(cx + 2.0, cy + 7.0, 3.0, card_h - 14.0);
    ui.painter()
        .rect_filled(stripe, CornerRadius::same((2.0 * s) as u8), pal.border_outer);

    // Top line: Tier badge + Title name + VFX school pill + timed/permanent tag
    let (t_lbl, t_fg, t_bg) = tier_badge(entry.tier);
    let badge_rect = frame.rect(cx + 9.0, cy + 7.0, 20.0, 15.0);
    ui.painter()
        .rect_filled(badge_rect, CornerRadius::same((4.0 * s) as u8), t_bg);
    glass::text(
        ui,
        frame,
        (cx + 9.0, cy + 7.0, 20.0, 15.0),
        (t_lbl, 8.4, t_fg),
        Align2::CENTER_CENTER,
    );
    let name_plate = format!("【{}】", xlqy_core::i18n::display_name(&entry.name));
    glass::text(
        ui,
        frame,
        (cx + 32.0, cy + 6.0, 108.0, 17.0),
        (&name_plate, 10.2, if entry.owned { t_fg } else { theme::LABEL_2 }),
        Align2::LEFT_CENTER,
    );
    let tag_rect = frame.rect(cx + 142.0, cy + 7.5, 48.0, 14.0);
    ui.painter().rect_filled(
        tag_rect,
        CornerRadius::same((4.0 * s) as u8),
        Color32::from_rgba_unmultiplied(pal.aura_rgb[0], pal.aura_rgb[1], pal.aura_rgb[2], 30),
    );
    ui.painter().rect_stroke(
        tag_rect,
        CornerRadius::same((4.0 * s) as u8),
        Stroke::new(
            0.6 * s,
            Color32::from_rgba_unmultiplied(pal.aura_rgb[0], pal.aura_rgb[1], pal.aura_rgb[2], 110),
        ),
        StrokeKind::Inside,
    );
    glass::text(
        ui,
        frame,
        (cx + 142.0, cy + 7.5, 48.0, 14.0),
        (motif.school_label(), 7.6, pal.text_fg),
        Align2::CENTER_CENTER,
    );

    // Second line: Unlock condition
    glass::label(
        ui,
        frame,
        (cx + 9.0, cy + 24.0, card_w - 72.0, 14.0),
        &entry.condition_text,
        8.0,
        theme::LABEL_2,
    );

    // Third line: Passive bonus summary + timed/owned status
    glass::label(
        ui,
        frame,
        (cx + 9.0, cy + 39.0, 142.0, 14.0),
        &entry.bonus_summary,
        8.0,
        if entry.owned { theme::IOS_GREEN } else { theme::LABEL_3 },
    );
    let (dur_txt, dur_col) = if entry.owned && entry.timed {
        (format_remaining_duration_zh(entry.expires_remaining_secs), theme::IOS_ORANGE)
    } else if entry.owned {
        (xlqy_core::tr!("永久").to_string(), theme::IOS_TEAL)
    } else if entry.timed {
        (xlqy_core::tr!("限时7天").to_string(), theme::LABEL_3)
    } else {
        (xlqy_core::tr!("未解锁").to_string(), theme::LABEL_3)
    };
    glass::text(
        ui,
        frame,
        (cx + 154.0, cy + 39.0, 88.0, 14.0),
        (&dur_txt, 7.8, dur_col),
        Align2::RIGHT_CENTER,
    );

    // Far right: Equip / Unequip / Locked pill button (`v3.titles.equip.<id>`)
    let (btn_lbl, btn_primary, btn_enabled) = if entry.equipped {
        (xlqy_core::tr!("卸下"), false, true)
    } else if entry.owned {
        (xlqy_core::tr!("佩戴"), true, true)
    } else {
        (xlqy_core::tr!("未得"), false, false)
    };
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        &format!("v3.titles.equip.{}", entry.id),
        (cx + card_w - 56.0, cy + 16.0, 48.0, 24.0),
        btn_lbl,
        btn_primary,
        btn_enabled,
    ) {
        state.selected_title_id = Some(entry.id.clone());
        let next_id = if entry.equipped {
            String::new()
        } else {
            vfx_runtime.trigger_stage_burst(&entry.name, entry.tier, now);
            entry.id.clone()
        };
        frame
            .events
            .push(UiEvent::V3Action(V3ActionRequest::EquipTitle(next_id)));
    }
}
