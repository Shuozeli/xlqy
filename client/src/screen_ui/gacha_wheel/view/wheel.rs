//! The ring of sixteen prizes.

use super::*;

fn color([r, g, b, a]: Rgba) -> Color32 {
    theme::rgba(r, g, b, a)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_wheel_stage(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    gacha_view: &GachaWheelUiView,
    slots: &[PrizeSlot; 16],
    state: &mut GachaWheelState,
    now: f64,
) {
    let (wx, wy, ww, _) = WINDOW;
    let s = frame.plane.scale;
    let gx = wx + 14.0;
    let gy = wy + 90.0;
    let gw = ww - 28.0; // 636.0
    let gap = 6.0;
    let cell_w = (gw - gap * 4.0) / 5.0; // 122.4
    let cell_h = 70.0;

    let overlay_blocking = !matches!(state.phase, GachaPhase::Idle | GachaPhase::Spinning { .. })
        || state.rates_modal_open
        || state.history_modal_open;
    let mut new_hover: Option<usize> = None;

    // Paint all 16 clockwise perimeter slots (honoring dynamic slot_override so
    // even off-ring Rare pets & 极品高乐 display verbatim on the exact stop slot!)
    for (idx, (row, col)) in GRID_POS.iter().copied().enumerate() {
        let prize = &slots[idx];
        let (slot_item, slot_label, slot_tier) = match &state.slot_override {
            Some((ov_idx, ov_name, ov_tier)) if *ov_idx == idx => {
                (ov_name.as_str(), xlqy_core::i18n::display_name(ov_name), *ov_tier)
            }
            _ => (prize.canonical_item, prize.short_label.to_owned(), prize.tier),
        };
        let sx = gx + col as f32 * (cell_w + gap);
        let sy = gy + row as f32 * (cell_h + gap);
        let c_src: SourceRect = (sx, sy, cell_w, cell_h);
        let base_rect = frame.rect(c_src.0, c_src.1, c_src.2, c_src.3);

        let id = format!("v3.gacha.slot.{idx}");
        let resp = frame.interact(ui, &id, base_rect);
        if !overlay_blocking && resp.hovered() {
            new_hover = Some(idx);
        }

        let look = SlotLook::of(state, idx);
        let draw_rect = base_rect.expand(look.grows() * s);
        let (fill, edge, stroke_w) = slot_colors(look, slot_tier);
        let (fill, edge) = (color(fill), color(edge));

        let cr = CornerRadius::same((9.0 * s) as u8);
        if let Some(halo) = slot_halo(look, slot_tier) {
            ui.painter().rect_filled(draw_rect.expand(2.8 * s), cr, color(halo));
        }
        ui.painter().rect_filled(draw_rect, cr, fill);
        ui.painter().rect_stroke(draw_rect, cr, Stroke::new(stroke_w, edge), StrokeKind::Inside);

        // Top-left tier badge pill
        let pill_src: SourceRect = (sx + 5.0, sy + 4.0, 26.0, 12.0);
        let pill_rect = frame.rect(pill_src.0, pill_src.1, pill_src.2, pill_src.3);
        let (pbg, pfg) = tier_pill_colors(slot_tier);
        ui.painter().rect_filled(pill_rect, CornerRadius::same((3.5 * s) as u8), pbg);
        glass::text(
            ui,
            frame,
            pill_src,
            (slot_tier.short_badge(), 7.6, pfg),
            Align2::CENTER_CENTER,
        );

        // Center sprite (34×34)
        let icon_rect = Rect::from_center_size(
            Pos2::new(draw_rect.center().x, draw_rect.top() + 31.0 * s),
            Vec2::splat(34.0 * s),
        );
        paint_item_or_emblem(ui, icon_rect, world, slot_item, slot_tier, s);

        // Bottom prize name
        let name_col = match slot_tier {
            GachaTier::Mythic => theme::GOLD_BRIGHT,
            GachaTier::Rare => Color32::from_rgb(236, 206, 255),
            GachaTier::Growth => theme::LABEL,
        };
        glass::text(
            ui,
            frame,
            (sx + 4.0, sy + cell_h - 17.0, cell_w - 8.0, 14.0),
            (&slot_label, 9.2, name_col),
            Align2::CENTER_CENTER,
        );

        frame.record(&id, PARENT, UiNodeKind::Panel, c_src, Vec::new(), None);
    }
    state.hovered_slot = new_hover;

    let altar: SourceRect = (
        gx + cell_w + gap,
        gy + cell_h + gap,
        cell_w * 3.0 + gap * 2.0,
        cell_h * 3.0 + gap * 2.0,
    );
    draw_altar(ui, frame, world, slots, state, now, altar, overlay_blocking);
    draw_pull_buttons(ui, frame, gacha_view, state, now, altar, overlay_blocking);
}
