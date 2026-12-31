//! Connected milestone spine, category tabs, and 2×3 selectable title cards for `称号图鉴 · 仙尊称号殿`.
use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Stroke, StrokeKind};
use xlqy_core::v3_ui::{
    format_remaining_duration_zh, UiTitleEntry, UiTitleMilestone, V3ActionRequest,
};
use xlqy_core::UiEvent;
use xlqy_testkit::UiNodeKind;

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::title_vfx::{classify_motif, palette_for, tier_badge, TitleVfxRuntime};
use crate::screen_ui::v3_panels::{glass_pill_button, V3HudState};

use super::{PARENT, WINDOW};

/// Draw the 5-node connected glowing collection milestone spine (`3 / 6 / 10 / 15 / 20`).
pub(super) fn draw_milestones(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    milestones: &[UiTitleMilestone],
    owned_count: usize,
) {
    let s = frame.plane.scale;
    let ms_y = WINDOW.1 + 192.0;
    let ms_count = milestones.len().clamp(1, 5);
    let gap = 6.0;
    let total_w = WINDOW.2 - 32.0;
    let ms_w = (total_w - gap * (ms_count as f32 - 1.0)) / ms_count as f32;

    for (i, m) in milestones.iter().take(5).enumerate() {
        let mx = WINDOW.0 + 16.0 + i as f32 * (ms_w + gap);
        let msrc: SourceRect = (mx, ms_y, ms_w, 42.0);
        let mrect = frame.rect(msrc.0, msrc.1, msrc.2, msrc.3);
        let reached = m.reached || owned_count >= m.required_count as usize;
        // Draw crisp connector bridge ONLY inside the gap to the next card (never behind text)
        if i + 1 < ms_count {
            let next_reached = milestones
                .get(i + 1)
                .is_some_and(|n| n.reached || owned_count >= n.required_count as usize);
            let cy = mrect.center().y;
            let gap_l = mrect.right();
            let gap_r = mrect.right() + gap * s;
            ui.painter().line_segment(
                [Pos2::new(gap_l, cy), Pos2::new(gap_r, cy)],
                Stroke::new(
                    2.2 * s,
                    if reached && next_reached {
                        theme::IOS_ORANGE
                    } else if reached {
                        Color32::from_rgba_unmultiplied(246, 178, 66, 140)
                    } else {
                        theme::CARD_EDGE
                    },
                ),
            );
        }
        fx::paint_glass_surface(
            ui.painter(),
            mrect,
            8.0 * s,
            if reached {
                Color32::from_rgba_unmultiplied(128, 76, 18, 86)
            } else {
                theme::WELL_BG
            },
            if reached {
                theme::IOS_ORANGE
            } else {
                theme::CARD_EDGE
            },
            theme::CARD_SPECULAR,
            0.94,
        );
        let head = xlqy_core::tr!("{}个 · {}", m.required_count, m.label);
        glass::text(
            ui,
            frame,
            (msrc.0 + 4.0, msrc.1 + 4.0, msrc.2 - 8.0, 16.0),
            (&head, 8.8, if reached { theme::IOS_ORANGE } else { theme::LABEL_2 }),
            Align2::CENTER_CENTER,
        );
        glass::label(
            ui,
            frame,
            (msrc.0 + 6.0, msrc.1 + 22.0, msrc.2 - 12.0, 16.0),
            &m.bonus_summary,
            8.0,
            if reached { theme::IOS_GREEN } else { theme::LABEL_3 },
        );
    }
}

/// Draw category filter pills, 2×3 title cards (click card to preview live VFX,
/// click button to equip/unequip), and footer pagination.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_filter_and_cards(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    state: &mut V3HudState,
    vfx_runtime: &mut TitleVfxRuntime,
    all_titles: &[UiTitleEntry],
    selected_id: Option<&str>,
    server_msg: Option<&(bool, String)>,
    now: f64,
) {
    let s = frame.plane.scale;

    // Category tabs + owned-only toggle
    let tab_y = WINDOW.1 + 242.0;
    let cat_tabs: [(u8, &str); 6] = [
        (0, xlqy_core::tr!("全部")),
        (1, xlqy_core::tr!("打宝")),
        (2, xlqy_core::tr!("周榜")),
        (3, xlqy_core::tr!("宠骑")),
        (4, xlqy_core::tr!("经商")),
        (5, xlqy_core::tr!("成长")),
    ];
    for (i, (code, lbl)) in cat_tabs.into_iter().enumerate() {
        let tx = WINDOW.0 + 16.0 + i as f32 * 64.0;
        if glass_pill_button(
            ui,
            frame,
            PARENT,
            &format!("v3.titles.cat.{code}"),
            (tx, tab_y, 58.0, 22.0),
            lbl,
            state.title_category_filter == code,
            true,
        ) {
            state.title_category_filter = code;
            state.title_page = 0;
        }
    }
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.titles.only_owned",
        (WINDOW.0 + WINDOW.2 - 106.0, tab_y, 90.0, 22.0),
        if state.title_only_owned {
            xlqy_core::tr!("仅已解锁")
        } else {
            xlqy_core::tr!("仅看已解锁")
        },
        state.title_only_owned,
        true,
    ) {
        state.title_only_owned = !state.title_only_owned;
        state.title_page = 0;
    }

    // Filtered paginated 2×3 card grid (6 per page, zero overlap)
    let filtered: Vec<&UiTitleEntry> = all_titles
        .iter()
        .filter(|t| {
            (state.title_category_filter == 0 || t.category == state.title_category_filter)
                && (!state.title_only_owned || t.owned)
        })
        .collect();
    let page_size = 6usize;
    let total_pages = filtered.len().div_ceil(page_size).max(1);
    if state.title_page >= total_pages {
        state.title_page = total_pages - 1;
    }
    let start = state.title_page * page_size;
    let page_slice = &filtered[start..filtered.len().min(start + page_size)];

    let grid_y = WINDOW.1 + 272.0;
    if page_slice.is_empty() {
        let empty_src: SourceRect = (WINDOW.0 + 16.0, grid_y, WINDOW.2 - 32.0, 56.0);
        fx::paint_ios_card(
            ui.painter(),
            frame.rect(empty_src.0, empty_src.1, empty_src.2, empty_src.3),
            8.0 * s,
            false,
        );
        glass::text(
            ui,
            frame,
            empty_src,
            (xlqy_core::tr!("当前筛选下暂无称号记录"), 10.0, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
    } else {
        let card_gap_x = 8.0;
        let card_gap_y = 6.0;
        let card_w = (WINDOW.2 - 32.0 - card_gap_x) * 0.5;
        let card_h = 56.0;

        for (idx, entry) in page_slice.iter().enumerate() {
            let col = idx % 2;
            let row = idx / 2;
            let cx = WINDOW.0 + 16.0 + col as f32 * (card_w + card_gap_x);
            let cy = grid_y + row as f32 * (card_h + card_gap_y);
            let csrc: SourceRect = (cx, cy, card_w, card_h);
            let crect = frame.rect(csrc.0, csrc.1, csrc.2, csrc.3);
            let is_selected = selected_id == Some(entry.id.as_str());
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
                Stroke::new(0.6 * s, Color32::from_rgba_unmultiplied(pal.aura_rgb[0], pal.aura_rgb[1], pal.aura_rgb[2], 110)),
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
    }

    // Footer pagination + server feedback
    let foot_y = WINDOW.1 + WINDOW.3 - 32.0;
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.titles.prev",
        (WINDOW.0 + 16.0, foot_y, 54.0, 22.0),
        xlqy_core::tr!("< 上页"),
        false,
        state.title_page > 0,
    ) {
        state.title_page = state.title_page.saturating_sub(1);
    }
    let page_txt = format!("{} / {}", state.title_page + 1, total_pages);
    glass::text(
        ui,
        frame,
        (WINDOW.0 + 74.0, foot_y, 46.0, 22.0),
        (&page_txt, 9.2, theme::LABEL_2),
        Align2::CENTER_CENTER,
    );
    if glass_pill_button(
        ui,
        frame,
        PARENT,
        "v3.titles.next",
        (WINDOW.0 + 124.0, foot_y, 54.0, 22.0),
        xlqy_core::tr!("下页 >"),
        false,
        state.title_page + 1 < total_pages,
    ) {
        state.title_page = (state.title_page + 1).min(total_pages - 1);
    }
    if let Some((ok, msg)) = server_msg {
        glass::text(
            ui,
            frame,
            (WINDOW.0 + 190.0, foot_y, WINDOW.2 - 206.0, 22.0),
            (msg, 9.2, if *ok { theme::IOS_GREEN } else { theme::IOS_RED }),
            Align2::RIGHT_CENTER,
        );
    }
}
