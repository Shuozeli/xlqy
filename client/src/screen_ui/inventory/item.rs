use bevy_egui::egui;
use xlqy_core::ItemView;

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
        let fallback = super::icons::InvIcon::for_v3_equip(0, &item.name);
        super::icons::paint(ui, rect, fallback, egui::Color32::WHITE);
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
