use bevy_egui::egui;

pub fn guild_uri(asset: &str, frame: usize) -> String {
    crate::static_asset_url(&format!("assets/ui/guild/{asset}_f{frame:03}.png"))
}

pub fn shared_uri(asset: &str, frame: usize) -> String {
    crate::static_asset_url(&format!(
        "assets/ui/character-team/images/{asset}_f{frame:03}.png"
    ))
}

pub fn paint(ui: &egui::Ui, uri: String, rect: egui::Rect) -> &'static str {
    let state = match ui.ctx().try_load_texture(
        &uri,
        crate::screen_ui::root::sampling::ui_texture_options(),
        egui::load::SizeHint::default(),
    ) {
        Ok(egui::load::TexturePoll::Ready { .. }) => "Loaded",
        Ok(egui::load::TexturePoll::Pending { .. }) => "Loading",
        Err(_) => "Failed",
    };
    crate::screen_ui::loading_placeholder::paint_if_unavailable(ui, rect, state);
    if state == "Loaded" {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(rect.size())
            .paint_at(ui, rect);
    }
    state
}
