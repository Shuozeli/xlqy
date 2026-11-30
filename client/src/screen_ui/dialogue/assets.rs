include!(concat!(env!("OUT_DIR"), "/dialogue_registry.rs"));

pub const PANEL: &str = "assets/ui/dialogue/images/panel-dialogue_f000.png";
pub const CHOICE_PANEL: &str = "assets/ui/dialogue/images/panel-choice_f000.png";
pub const INPUT_PANEL: &str = "assets/ui/dialogue/images/panel-input_f000.png";
pub const BUTTON: [&str; 2] = [
    "assets/ui/dialogue/images/button-choice_f000.png",
    "assets/ui/dialogue/images/button-choice_f001.png",
];
pub const FONT: &str = "assets/ui/dialogue/font/song12.png";

pub fn uri(path: &str) -> String {
    crate::static_asset_url(path)
}

pub fn portrait(path: &str) -> Option<String> {
    let normalized = path
        .trim()
        .trim_start_matches(['/', '\\'])
        .replace('\\', "/")
        .to_lowercase();
    DIALOGUE_PORTRAITS
        .binary_search_by_key(&normalized.as_str(), |(path, _)| *path)
        .ok()
        .map(|index| uri(DIALOGUE_PORTRAITS[index].1))
}
