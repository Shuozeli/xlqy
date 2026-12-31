use bevy_egui::egui;

pub fn frame_uri(asset_id: &str, frame: usize) -> String {
    crate::static_asset_url(&format!("assets/ui/game-hud/{asset_id}_f{frame:03}.png"))
}

/// `face/间隔进度.Img` exported as `ui.cooldown` in the skills export manifest.
pub const COOLDOWN_STRIP: &str = "assets/skills/ui_cooldown_fcb69ded8636a449";
/// Frames in `间隔进度.Img`: 0..=31 sweep, 32..=55 ready flash.
pub const COOLDOWN_FRAMES: usize = 56;

pub fn cooldown_uri(frame: usize) -> String {
    crate::static_asset_url(&format!("{COOLDOWN_STRIP}_f{frame:03}.png"))
}

pub fn runtime_uri(reference: &str) -> String {
    if reference.starts_with("xlqy://")
        || reference.starts_with("http://")
        || reference.starts_with("https://")
        || reference.starts_with("assets/")
        || reference.starts_with('/')
    {
        crate::static_asset_url(reference)
    } else {
        crate::asset_url(reference)
    }
}

pub fn paint(ui: &egui::Ui, uri: String, rect: egui::Rect) -> &'static str {
    let state = texture_state(ui.ctx(), &uri);
    crate::screen_ui::loading_placeholder::paint_if_unavailable(ui, rect, state);
    paint_loaded(ui, uri, rect, state)
}

/// Paint a picture that lies over another one, such as the cooling sweep over a
/// skill's icon. Until it is there nothing is drawn: a placeholder would hide
/// what is below it.
pub fn paint_over(ui: &egui::Ui, uri: String, rect: egui::Rect) -> &'static str {
    let state = texture_state(ui.ctx(), &uri);
    paint_loaded(ui, uri, rect, state)
}

fn paint_loaded(ui: &egui::Ui, uri: String, rect: egui::Rect, state: &'static str) -> &'static str {
    if state == "Loaded" {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(rect.size())
            .paint_at(ui, rect);
    }
    state
}

pub fn paint_cropped(ui: &egui::Ui, uri: String, rect: egui::Rect, fraction: f32) -> &'static str {
    let state = texture_state(ui.ctx(), &uri);
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction <= 0.0 {
        return state;
    }
    let clipped =
        egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * fraction, rect.height()));
    egui::Image::from_uri(uri)
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .uv(egui::Rect::from_min_max(
            egui::Pos2::ZERO,
            egui::pos2(fraction, 1.0),
        ))
        .fit_to_exact_size(clipped.size())
        .paint_at(ui, clipped);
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

#[cfg(test)]
#[path = "assets_tests.rs"]
mod tests;
