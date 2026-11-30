use bevy_egui::egui;

pub fn image_uri(asset_id: &str, frame: usize) -> String {
    crate::static_asset_url(&format!(
        "assets/ui/character-team/images/{asset_id}_f{frame:03}.png"
    ))
}

pub fn portrait_uri(gender: &str, portrait: i64) -> String {
    crate::static_asset_url(&format!(
        "assets/ui/character-team/portraits/{gender}/{:03}_f000.png",
        portrait.rem_euclid(51)
    ))
}

pub fn paint(ui: &egui::Ui, uri: String, rect: egui::Rect) -> &'static str {
    let state = texture_state(ui.ctx(), &uri);
    crate::screen_ui::loading_placeholder::paint_if_unavailable(ui, rect, state);
    if state == "Loaded" {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(rect.size())
            .paint_at(ui, rect);
    }
    state
}

fn texture_state(context: &egui::Context, uri: &str) -> &'static str {
    match context.try_load_texture(
        uri,
        crate::screen_ui::root::sampling::ui_texture_options(),
        egui::load::SizeHint::default(),
    ) {
        Ok(egui::load::TexturePoll::Ready { .. }) => "Loaded",
        Ok(egui::load::TexturePoll::Pending { .. }) => "Loading",
        Err(_) => "Failed",
    }
}
