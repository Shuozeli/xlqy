use bevy_egui::egui;
use xlqy_core::ItemView;

use super::icons::InvIcon;
use crate::screen_ui::{root::SourcePlane, source_text};

pub(crate) struct PaintObservation {
    pub uri: String,
    pub state: &'static str,
}

pub fn paint(
    ui: &egui::Ui,
    plane: SourcePlane,
    rect: egui::Rect,
    item: &ItemView,
) -> Option<PaintObservation> {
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
        paint_stand_in(ui, plane, rect, item);
    }
    if item.enchant > 0 {
        source_text::paint(
            ui,
            plane,
            rect.min,
            &[(
                &format!("+{}", item.enchant),
                egui::Color32::from_rgb(235, 214, 128),
            )],
        );
    }
    if item.qty > 1 {
        let value = item.qty.to_string();
        let x = rect.right() - (source_text::width(&value) + 2.0) * plane.scale;
        let y = rect.bottom() - 13.0 * plane.scale;
        source_text::paint(
            ui,
            plane,
            egui::pos2(x, y),
            &[(value.as_str(), egui::Color32::from_rgb(235, 203, 139))],
        );
    }
    image
}

/// The kinds of equipment from hat to weapon; after them come mounts and pets.
const WORN_KINDS: std::ops::Range<u8> = 0..7;

/// The picture drawn for an item whose own can not be shown. Only a piece of
/// equipment has one: a pet or a quest item must not look like a weapon.
fn stand_in(item: &ItemView) -> Option<InvIcon> {
    let worn = item
        .equip_kind
        .is_some_and(|kind| WORN_KINDS.contains(&kind));
    worn.then(|| InvIcon::for_name(&item.name))
}

/// That picture, or else the first two characters of the name.
fn paint_stand_in(ui: &egui::Ui, plane: SourcePlane, rect: egui::Rect, item: &ItemView) {
    if let Some(icon) = stand_in(item) {
        super::icons::paint(ui, rect, icon, egui::Color32::WHITE);
        return;
    }
    let name = xlqy_core::i18n::display_name(&item.name);
    let short: String = name.chars().take(2).collect();
    let size = egui::vec2(source_text::width(&short), 12.0) * plane.scale;
    let corner = egui::Align2::CENTER_CENTER
        .align_size_within_rect(size, rect)
        .min;
    source_text::paint(
        ui,
        plane,
        corner,
        &[(&short, egui::Color32::from_rgb(236, 202, 126))],
    );
}

#[cfg(test)]
#[path = "item_tests.rs"]
mod tests;
