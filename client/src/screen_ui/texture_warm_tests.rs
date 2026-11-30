use super::*;

#[test]
fn static_set_covers_hud_cursors_cooldown_sweep_and_dialogue() {
    // Arrange
    let assets = super::super::assets::ScreenAssets::default();

    // Act
    let uris = static_uris(&assets);

    // Assert
    let count = |needle: &str| uris.iter().filter(|uri| uri.contains(needle)).count();
    assert!(count("/assets/ui/game-hud/") >= 72);
    assert_eq!(count("/assets/ui/cursors/"), 27);
    assert_eq!(
        count("ui_cooldown_"),
        super::super::hud::assets::COOLDOWN_FRAMES
    );
    assert_eq!(count("/assets/ui/dialogue/"), 6);
}

#[test]
fn cooldown_uris_match_the_quick_bar_painter() {
    // Arrange
    let assets = super::super::assets::ScreenAssets::default();

    // Act
    let uris = static_uris(&assets);

    // Assert
    assert!(uris.contains(&super::super::hud::assets::cooldown_uri(17)));
}

#[test]
fn enqueue_ignores_already_queued_uris() {
    // Arrange
    let mut warm_state = TextureWarm::default();
    warm_state.enqueue(["a.png".to_owned()]);

    // Act
    warm_state.enqueue(["a.png".to_owned(), "b.png".to_owned()]);

    // Assert
    assert_eq!(warm_state.pending, vec!["a.png", "b.png"]);
}

#[test]
fn leaving_the_game_screen_keeps_learned_portraits() {
    // Arrange
    let mut warm_state = TextureWarm::default();
    warm_state.started = true;
    warm_state.enqueue(["a.png".to_owned()]);
    warm_state.portraits.insert("npc".into(), "head.png".into());

    // Act
    warm_state.reset();

    // Assert
    assert!(!warm_state.started && warm_state.pending.is_empty());
    assert_eq!(
        warm_state.portraits.get("npc").map(String::as_str),
        Some("head.png")
    );
}

#[test]
fn image_no_loader_can_serve_is_dropped_from_the_warm_queue() {
    // Arrange
    let context = egui::Context::default();

    // Act
    let remaining = warm(&context, vec!["unknown://image.png".into()], egui::TextureOptions::NEAREST, 3.0);

    // Assert
    assert!(remaining.is_empty());
}

#[test]
fn spent_budget_defers_the_rest_of_the_queue() {
    // Arrange
    let context = egui::Context::default();

    // Act
    let remaining = warm(&context, vec!["unknown://a.png".into()], egui::TextureOptions::NEAREST, 0.0);

    // Assert
    assert_eq!(remaining, vec!["unknown://a.png"]);
}

#[test]
fn warmed_images_are_the_textures_the_painters_ask_for_at_eighty_percent() {
    // Arrange: one UI image, warmed with the 80% 界面缩放 options.
    let context = egui::Context::default();
    egui_extras::install_image_loaders(&context);
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 200, 10, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let uri = "bytes://warm-options.png";
    context.include_bytes(uri, png);
    let options = crate::screen_ui::root::sampling::texture_options(0.8);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !warm(&context, vec![uri.into()], options, 100.0).is_empty() {
        assert!(std::time::Instant::now() < deadline, "image never warmed");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let warmed = context.tex_manager().read().num_allocated();

    // Act: a painter at 80% loads it.
    let painted = context.try_load_texture(uri, options, egui::load::SizeHint::default());

    // Assert: ready at once, no second upload.
    assert!(matches!(painted, Ok(egui::load::TexturePoll::Ready { .. })));
    assert_eq!(context.tex_manager().read().num_allocated(), warmed);
}
