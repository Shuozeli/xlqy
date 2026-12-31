use bevy_egui::egui;

pub fn uri(path: &str) -> String {
    crate::static_asset_url(&format!("assets/ui/{path}"))
}

pub fn paint(ui: &egui::Ui, uri: String, rect: egui::Rect) -> &'static str {
    let options = crate::screen_ui::root::sampling::ui_texture_options();
    let state = match ui.ctx().try_load_texture(
        &uri,
        options,
        egui::load::SizeHint::default(),
    ) {
        Ok(egui::load::TexturePoll::Ready { .. }) => "Loaded",
        Ok(egui::load::TexturePoll::Pending { .. }) => "Loading",
        Err(_) => "Failed",
    };
    crate::screen_ui::loading_placeholder::paint_if_unavailable(ui, rect, state);
    if state == "Loaded" {
        egui::Image::from_uri(uri)
            .texture_options(options)
            .fit_to_exact_size(rect.size())
            .paint_at(ui, rect);
    }
    state
}

pub fn background(screen: &str) -> String {
    uri(match screen {
        "login" => "session/login-background-generated.png",
        "select" => "session/character-background.jpg",
        _ => "character-creation/background-generated-v3.png",
    })
}

#[cfg(test)]
mod tests {
    use super::{background, hero_frame, voice};

    #[test]
    fn login_uses_the_unbranded_generated_background() {
        // Arrange
        let screen = "login";

        // Act
        let url = background(screen);

        // Assert
        assert!(url.ends_with("/assets/ui/session/login-background-generated.png"));
    }

    #[test]
    fn character_creation_uses_the_generated_v3_background() {
        // Arrange
        let screen = "create";

        // Act
        let url = background(screen);

        // Assert
        assert!(url.ends_with("/assets/ui/character-creation/background-generated-v3.png"));
    }

    #[test]
    fn every_declared_character_creation_animation_frame_exists() {
        // Arrange
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../assets/ui/character-creation/heroes");
        let declarations = [
            (xlqy_app::SourceArchetype::WarriorMale, 10, 24),
            (xlqy_app::SourceArchetype::WarriorFemale, 10, 29),
            (xlqy_app::SourceArchetype::MageMale, 16, 19),
            (xlqy_app::SourceArchetype::MageFemale, 11, 20),
            (xlqy_app::SourceArchetype::TaoistMale, 11, 29),
            (xlqy_app::SourceArchetype::TaoistFemale, 11, 25),
        ];

        // Act
        let missing = declarations
            .into_iter()
            .flat_map(|(archetype, standing, action)| {
                [("standing", standing), ("action", action)]
                    .into_iter()
                    .flat_map(move |(phase, count)| {
                        (0..count).map(move |frame| (archetype, phase, frame))
                    })
            })
            .filter_map(|(archetype, phase, frame)| {
                let url = hero_frame(archetype, phase, frame);
                let relative = url.split("/assets/").nth(1)?;
                (!root
                    .join(relative.trim_start_matches("ui/character-creation/heroes/"))
                    .is_file())
                .then_some(url)
            })
            .collect::<Vec<_>>();

        // Assert
        assert!(missing.is_empty(), "missing hero frames: {missing:?}");
    }

    #[test]
    fn every_declared_character_voice_has_a_valid_wave_header() {
        // Arrange
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/ui");

        // Act
        let invalid = xlqy_app::SourceArchetype::ALL
            .into_iter()
            .filter_map(|archetype| {
                let url = voice(archetype);
                let is_wave = url
                    .split("/assets/ui/")
                    .nth(1)
                    .and_then(|relative| std::fs::read(root.join(relative)).ok())
                    .is_some_and(|bytes| {
                        bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE"
                    });
                (!is_wave).then_some(url)
            })
            .collect::<Vec<_>>();

        // Assert
        assert!(invalid.is_empty(), "invalid character voices: {invalid:?}");
    }

    #[test]
    fn every_archetype_keeps_its_source_voice_mapping() {
        // Arrange
        let expected = [
            (xlqy_app::SourceArchetype::WarriorMale, "voice-000.wav"),
            (xlqy_app::SourceArchetype::WarriorFemale, "voice-001.wav"),
            (xlqy_app::SourceArchetype::MageMale, "voice-002.wav"),
            (xlqy_app::SourceArchetype::MageFemale, "voice-003.wav"),
            (xlqy_app::SourceArchetype::TaoistMale, "voice-004.wav"),
            (xlqy_app::SourceArchetype::TaoistFemale, "voice-005.wav"),
        ];

        // Act
        let actual = expected
            .iter()
            .map(|(archetype, _)| voice(*archetype))
            .collect::<Vec<_>>();

        // Assert
        for ((_, filename), url) in expected.iter().zip(actual) {
            assert!(url.ends_with(filename), "unexpected voice mapping: {url}");
        }
    }
}

#[allow(dead_code)]
pub fn hero(archetype: xlqy_app::SourceArchetype) -> String {
    hero_frame(archetype, "standing", 0)
}

pub fn hero_frame(archetype: xlqy_app::SourceArchetype, phase: &str, frame: usize) -> String {
    uri(&format!(
        "character-creation/heroes/{}_{phase}_f{frame:03}.png",
        archetype.asset_key(),
    ))
}

pub fn voice(archetype: xlqy_app::SourceArchetype) -> String {
    let filename = match archetype {
        xlqy_app::SourceArchetype::WarriorMale => "voice-000.wav",
        xlqy_app::SourceArchetype::WarriorFemale => "voice-001.wav",
        xlqy_app::SourceArchetype::MageMale => "voice-002.wav",
        xlqy_app::SourceArchetype::MageFemale => "voice-003.wav",
        xlqy_app::SourceArchetype::TaoistMale => "voice-004.wav",
        xlqy_app::SourceArchetype::TaoistFemale => "voice-005.wav",
    };
    uri(&format!("character-creation/sound/{filename}"))
}

pub fn play_voice(archetype: xlqy_app::SourceArchetype) {
    crate::play_sound(&voice(archetype));
}

/// Every frame of a hero's two animations.
fn hero_frames(archetype: xlqy_app::SourceArchetype) -> impl Iterator<Item = String> {
    use super::character_animation::{action_frame_count, standing_frame_count};
    let phases = [
        ("standing", standing_frame_count(archetype)),
        ("action", action_frame_count(archetype)),
    ];
    phases
        .into_iter()
        .flat_map(move |(phase, count)| (0..count).map(move |frame| hero_frame(archetype, phase, frame)))
}

/// Load the frames of the hero that is shown, and only of that one: the
/// enlarged animations of a hero have 400 to 500 MB.
pub fn preload_hero_frames(context: &egui::Context, archetype: xlqy_app::SourceArchetype) -> bool {
    let id = egui::Id::new("xlqy.session.hero-frames");
    let before = context.data_mut(|data| {
        let before = data.get_temp::<xlqy_app::SourceArchetype>(id);
        data.insert_temp(id, archetype);
        before
    });
    if let Some(before) = before.filter(|before| *before != archetype) {
        for uri in hero_frames(before) {
            context.forget_image(&uri);
        }
    }
    let options = crate::screen_ui::root::sampling::ui_texture_options();
    let mut ready = true;
    for uri in hero_frames(archetype) {
        ready &= matches!(
            context.try_load_texture(&uri, options, egui::load::SizeHint::default()),
            Ok(egui::load::TexturePoll::Ready { .. })
        );
    }
    ready
}

pub fn archetype(archetype: xlqy_app::SourceArchetype) -> String {
    uri(&format!(
        "character-creation/images/archetype-{}_f000.png",
        archetype.asset_key()
    ))
}
