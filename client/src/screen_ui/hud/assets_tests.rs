use super::{cooldown_uri, paint, paint_over, runtime_uri};
use bevy_egui::egui;

#[test]
fn already_packaged_hud_image_is_not_prefixed_a_second_time() {
    // Arrange
    let uri = "xlqy://static/assets/ui/game-hud/main-panel_f000.png";

    // Act
    let resolved = runtime_uri(uri);

    // Assert
    assert_eq!(resolved, uri);
}

#[test]
fn cooldown_strip_matches_the_exported_skill_manifest() {
    // Arrange: test-only read of the offline export manifest.
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../assets/skills/manifest.json"
        ))
        .expect("skills manifest"),
    )
    .expect("manifest json");

    // Act
    let first = manifest["ui"]["cooldown"]["frames"][0]["url"]
        .as_str()
        .unwrap_or_default();

    // Assert
    assert_eq!(
        first,
        format!(
            "/static/{}_f000.png",
            super::COOLDOWN_STRIP.trim_start_matches("assets/")
        )
    );
}

/// Has every picture on its way (`true`) or none at all, and never one ready.
struct NoPictures(bool);

impl egui::load::TextureLoader for NoPictures {
    fn id(&self) -> &str {
        "assets_tests::NoPictures"
    }

    fn load(
        &self,
        _context: &egui::Context,
        _uri: &str,
        _options: egui::TextureOptions,
        _size_hint: egui::load::SizeHint,
    ) -> egui::load::TextureLoadResult {
        if self.0 {
            Ok(egui::load::TexturePoll::Pending { size: None })
        } else {
            Err(egui::load::LoadError::Loading("no such picture".into()))
        }
    }

    fn forget(&self, _uri: &str) {}

    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        0
    }
}

/// How many shapes `painter` draws while its picture is on its way, and when
/// there is none.
fn shapes_without_a_picture(
    painter: fn(&egui::Ui, String, egui::Rect) -> &'static str,
) -> [usize; 2] {
    [true, false].map(|coming| {
        let context = egui::Context::default();
        context.add_texture_loader(std::sync::Arc::new(NoPictures(coming)));
        let slot = egui::Rect::from_min_size(egui::pos2(200.0, 100.0), egui::vec2(30.0, 30.0));
        let output = context.run_ui(egui::RawInput::default(), |ui| {
            painter(ui, cooldown_uri(3), slot);
        });
        output.shapes.len()
    })
}

#[test]
fn a_sweep_that_is_not_there_leaves_the_icon_below_it_visible() {
    // Act
    let shapes = shapes_without_a_picture(paint_over);

    // Assert
    assert_eq!(shapes, [0, 0]);
}

#[test]
fn a_picture_of_its_own_that_is_not_there_has_a_placeholder() {
    // Act
    let shapes = shapes_without_a_picture(paint);

    // Assert
    assert!(shapes.iter().all(|count| *count > 0), "{shapes:?}");
}
