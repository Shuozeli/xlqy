use bevy_egui::egui::{self, Align2, Color32, FontId, Pos2};
use xlqy_core::{ItemView, WorldSnapshot};

use super::icons::InvIcon;
use crate::screen_ui::v3_panels::tier_style;
use crate::screen_ui::{root::SourcePlane, source_text};

const GOLD_BRIGHT: Color32 = Color32::from_rgb(232, 198, 122);
const CYAN_ENCHANT: Color32 = Color32::from_rgb(112, 224, 232);

/// The kinds of equipment from hat to weapon; after them come mounts and pets.
pub(super) const WORN_KINDS: std::ops::Range<u8> = 0..7;

pub(crate) struct PaintObservation {
    pub uri: String,
    pub state: &'static str,
}

pub(super) fn is_gear_piece(item: &ItemView) -> bool {
    item.equip_kind
        .is_some_and(|kind| WORN_KINDS.contains(&kind))
}

pub(super) fn tier_short_crest(tier: u8) -> &'static str {
    match tier {
        0 => xlqy_core::tr!("凡"),
        1 => xlqy_core::tr!("法"),
        2 => xlqy_core::tr!("宝"),
        3 => xlqy_core::tr!("仙"),
        _ => xlqy_core::tr!("神"),
    }
}

pub(super) fn tier_border_color(tier: u8) -> Color32 {
    match tier {
        0 => Color32::from_rgb(138, 150, 154),
        1 => Color32::from_rgb(86, 198, 134),
        2 => Color32::from_rgb(86, 164, 240),
        3 => Color32::from_rgb(196, 118, 244),
        _ => Color32::from_rgb(246, 194, 82),
    }
}

pub(super) fn compact_qty(qty: u64) -> String {
    if qty >= 10_000 {
        format!("{}w", qty / 10_000)
    } else if qty >= 1_000 {
        format!("{:.1}k", qty as f64 / 1000.0)
    } else {
        qty.to_string()
    }
}

pub fn paint(
    ui: &egui::Ui,
    plane: SourcePlane,
    rect: egui::Rect,
    item: &ItemView,
) -> Option<PaintObservation> {
    paint_with_world(ui, plane, rect, item, None)
}

pub(super) fn paint_with_world(
    ui: &egui::Ui,
    plane: SourcePlane,
    rect: egui::Rect,
    item: &ItemView,
    world: Option<&WorldSnapshot>,
) -> Option<PaintObservation> {
    let s = plane.scale;
    let mut failed_or_empty = item.icon.is_empty();
    let image = (!item.icon.is_empty()).then(|| {
        let uri = crate::asset_url(&item.icon);
        let state = match ui.ctx().try_load_texture(
            &uri,
            crate::screen_ui::root::sampling::ui_texture_options(),
            egui::load::SizeHint::default(),
        ) {
            Ok(egui::load::TexturePoll::Ready { .. }) => "Loaded",
            Ok(egui::load::TexturePoll::Pending { .. }) => "Loading",
            Err(_) => {
                failed_or_empty = true;
                "Failed"
            }
        };
        if !failed_or_empty {
            egui::Image::from_uri(uri.clone())
                .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
                .fit_to_exact_size(rect.size())
                .paint_at(ui, rect);
        }
        PaintObservation { uri, state }
    });
    if failed_or_empty {
        if let Some(sp) = world.and_then(|w| {
            crate::screen_ui::gacha_wheel::catalog::resolve_icon_sprite(w, &item.name)
        }) {
            sp.paint(ui, rect);
        } else {
            paint_stand_in(ui, plane, rect, item);
        }
    }

    // 1. Top-left rarity crest (`凡/法/宝/仙/神`) for equipment pieces.
    if is_gear_piece(item) {
        let tier = item.item_class.clamp(0, 4) as u8;
        let (_, tier_fg, _) = tier_style(tier);
        ui.painter().text(
            Pos2::new(rect.left() + 1.5 * s, rect.top() + 0.5 * s),
            Align2::LEFT_TOP,
            tier_short_crest(tier),
            FontId::proportional((7.6 * s).max(6.0)),
            tier_fg,
        );
    }

    // 2. Top-right gold affix badge (`★N`) when innate gold affixes are present.
    if item.gold_affix_count > 0 {
        ui.painter().text(
            Pos2::new(rect.right() - 1.5 * s, rect.top() + 0.5 * s),
            Align2::RIGHT_TOP,
            format!("★{}", item.gold_affix_count),
            FontId::proportional((7.2 * s).max(6.0)),
            GOLD_BRIGHT,
        );
    }

    // 3. Bottom-left enhance star (`+N`) — clear of top-left rarity crest.
    if item.enchant > 0 {
        let pos = egui::pos2(rect.left() + 1.0 * s, rect.bottom() - 13.0 * s);
        source_text::paint(
            ui,
            plane,
            pos,
            &[(
                &format!("+{}", item.enchant),
                Color32::from_rgb(235, 214, 128),
            )],
        );
    }

    // 4. Bottom-right compact stack quantity (`1.2k` / `2w`) OR 24h enchant badge (`附`).
    if item.qty > 1 {
        let value = compact_qty(item.qty as u64);
        let x = rect.right() - (source_text::width(&value) + 2.0) * s;
        let y = rect.bottom() - 13.0 * s;
        source_text::paint(
            ui,
            plane,
            egui::pos2(x, y),
            &[(value.as_str(), Color32::from_rgb(235, 203, 139))],
        );
    } else if item.has_v3_enchant {
        ui.painter().text(
            Pos2::new(rect.right() - 1.5 * s, rect.bottom() - 0.5 * s),
            Align2::RIGHT_BOTTOM,
            xlqy_core::tr!("附"),
            FontId::proportional((7.4 * s).max(6.0)),
            CYAN_ENCHANT,
        );
    }

    image
}

/// The picture drawn for an item whose own can not be shown. Only a piece of
/// equipment has one: a pet or a quest item must not look like a weapon.
fn stand_in(item: &ItemView) -> Option<InvIcon> {
    is_gear_piece(item).then(|| InvIcon::for_name(&item.name))
}

/// That picture, or else the first two characters of the name.
fn paint_stand_in(ui: &egui::Ui, plane: SourcePlane, rect: egui::Rect, item: &ItemView) {
    if let Some(icon) = stand_in(item) {
        super::icons::paint(ui, rect, icon, Color32::WHITE);
        return;
    }
    let name = xlqy_core::i18n::display_name(&item.name);
    let short: String = name.chars().take(2).collect();
    let size = egui::vec2(source_text::width(&short), 12.0) * plane.scale;
    let corner = Align2::CENTER_CENTER
        .align_size_within_rect(size, rect)
        .min;
    source_text::paint(
        ui,
        plane,
        corner,
        &[(&short, Color32::from_rgb(236, 202, 126))],
    );
}

#[cfg(test)]
#[path = "item_tests.rs"]
mod tests;
