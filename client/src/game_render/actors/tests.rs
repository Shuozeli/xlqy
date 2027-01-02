use super::*;
use crate::game_render::frame_wants::Viewed;

#[test]
fn living_action_identity_uses_parent_body_geometry_and_equipment() {
    // Arrange
    let mut descriptor = ui::Sprite {
        frame_base: "sprite/ancient-beast-stand".into(),
        fw: 320.0,
        fh: 240.0,
        cx: 160.0,
        cy: 190.0,
        dirs: 8,
        extra: "cloth=7&weapon=7".into(),
        actions: vec![xlqy_core::SpriteAction {
            name: "攻击".into(),
            frame_base: "sprite/ancient-beast-attack".into(),
            fw: 320.0,
            fh: 240.0,
            // Source actions commonly move their center and may collapse
            // a fixed formation to one direction. Those layout changes
            // must not discard the last loaded pose while its attack
            // texture is still decoding.
            cx: 156.0,
            cy: 156.0,
            dirs: 1,
            ..Default::default()
        }],
        ..Default::default()
    };

    // Act
    let stand = actor_display_identity(&descriptor);
    let attack = actor_display_identity(&descriptor);
    descriptor.extra = "cloth=8&weapon=7".into();
    let changed_equipment = actor_display_identity(&descriptor);
    descriptor.actions[0].fw = 321.0;
    let changed_geometry = actor_display_identity(&descriptor);

    // Assert: frame-size differences between actions (e.g. 站立 vs 跑步)
    // share the same actor identity because FrameFallback carries the
    // displayed frame's own FrameGeometry; equipment changes still reset it.
    assert_eq!(stand, attack, "action atlas hashes are alternate poses");
    assert_ne!(attack, changed_equipment);
    assert_eq!(changed_equipment, changed_geometry);
}

/// `KmMpc::DrawMenpai` returns before painting when `m_Menpai[0] == 0` and
/// otherwise prints `"%s[%s]"`, so an empty 称号 still shows the brackets.
#[test]
fn the_guild_label_follows_the_source_drawmenpai_formatting_and_guard() {
    // Arrange / Act / Assert
    assert_eq!(
        super::guild_label("临安盟", "护法"),
        Some("临安盟[护法]".to_string())
    );
    // A guilded player with no 称号 still shows the brackets.
    assert_eq!(
        super::guild_label("临安盟", ""),
        Some("临安盟[]".to_string())
    );
    // No guild means no label at all, not an empty pair of brackets.
    assert_eq!(super::guild_label("", "护法"), None);
    assert_eq!(super::guild_label("", ""), None);
}

#[test]
fn the_local_character_keeps_guild_identity_separate_from_profession() {
    // Arrange
    let character = ui::CharSnap {
        prof: "道家".into(),
        guild_name: "临安盟".into(),
        guild_title: "护法".into(),
        ..Default::default()
    };

    // Act
    let label = super::guild_label(&character.guild_name, &character.guild_title);

    // Assert
    assert_eq!(label.as_deref(), Some("临安盟[护法]"));
    assert_ne!(label.as_deref(), Some("道家[护法]"));
    assert_eq!(
        super::guild_visual_key("player.local"),
        "actor.player.local.guild"
    );
}

#[test]
fn overhead_title_label_formats_brackets_and_colors_by_tier() {
    assert_eq!(super::title_label(""), None);
    assert_eq!(super::title_label("   "), None);
    assert_eq!(
        super::title_label("通天剑圣"),
        Some("【通天剑圣】".to_string())
    );
    assert_eq!(
        super::title_visual_key("player.local"),
        "actor.player.local.title"
    );
    // Distinct tier colors from 凡 (0) through 神 (4).
    assert_ne!(super::title_tier_color(0), super::title_tier_color(4));
    assert_ne!(super::title_tier_color(2), super::title_tier_color(3));
}

#[test]
fn vending_sign_uses_original_119_by_19_source_hit_box() {
    let sprite = ui::Sprite {
        cy: 96.0,
        dirs: 8,
        first_frame_offset_y_by_direction: vec![0.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        ..Default::default()
    };
    let rect = vending_sign_world_rect(
        Vec2::new(500.0, 400.0),
        Some(&sprite),
        1,
        Some("打坐"),
        false,
    );
    assert_eq!(rect.min, Vec2::new(440.0, 267.0));
    assert_eq!(rect.width(), 119.0);
    assert_eq!(rect.height(), 19.0);
    assert!(rect.contains(rect.center()));
}

#[test]
fn corpse_and_dead_state_select_the_source_death_action() {
    // Arrange
    let corpse = ui::Entity {
        kind: "corpse".into(),
        ..Default::default()
    };
    let dead_enemy = ui::Entity {
        kind: "enemy".into(),
        state: 8,
        ..Default::default()
    };

    // Act
    let actions = [
        remote_entity_action(&corpse),
        remote_entity_action(&dead_enemy),
    ];

    // Assert
    assert_eq!(actions, [Some("死亡"), Some("死亡")]);
}

#[test]
fn attacking_non_player_actors_select_their_source_attack_clip() {
    for kind in ["enemy", "pet", "summon"] {
        // Arrange
        let entity = ui::Entity {
            kind: kind.into(),
            state: 7,
            ..Default::default()
        };
        // Act
        let action = remote_entity_action(&entity);
        // Assert
        assert_eq!(action, Some("攻击"), "{kind}");
    }
}

#[test]
fn attack_state_does_not_guess_a_player_profession_clip() {
    // Arrange
    let entity = ui::Entity {
        kind: "player".into(),
        state: 7,
        ..Default::default()
    };
    // Act
    let action = remote_entity_action(&entity);
    // Assert
    assert_eq!(action, None);
}

#[test]
fn dead_local_and_remote_actors_hide_life_bars_and_guild_labels() {
    assert_eq!(
        actor_overlay_visibility(true, "player", true, true),
        (false, false)
    );
    assert_eq!(
        actor_overlay_visibility(true, "enemy", true, true),
        (false, false)
    );
    assert_eq!(
        actor_overlay_visibility(true, "corpse", true, true),
        (false, false)
    );
    assert_eq!(
        actor_overlay_visibility(false, "player", true, true),
        (true, true)
    );
    assert_eq!(
        actor_overlay_visibility(false, "player", false, true),
        (false, true)
    );
    assert_eq!(
        actor_overlay_visibility(false, "enemy", false, true),
        (true, true)
    );
    assert_eq!(
        actor_overlay_visibility(false, "npc", true, true),
        (false, true)
    );
}

#[test]
fn local_hurt_anchor_lifts_with_jump_height() {
    let mut walker = crate::Walker::default();
    walker.pos = Vec2::new(250.0, 100.0);
    let grounded = local_hurt_anchor(&walker, None, 0, "站立");

    let flight = xlqy_core::jump::JumpFlight::after_ticks((100, 100), (500, 100), 8)
        .expect("mid-flight jump");
    assert_eq!(flight.z(), 64);
    walker.jump = Some(crate::movement_sync::LocalJump {
        flight,
        tick_carry: 0.0,
        applied: walker.pos,
    });
    let airborne = local_hurt_anchor(&walker, None, 0, "跳跃");

    assert_eq!(airborne.x, grounded.x);
    assert_eq!(grounded.y - airborne.y, 64.0);
}

#[test]
fn ground_item_name_follows_item_name_option_and_hover_override() {
    assert!(actor_name_visible("item", false, true, false));
    assert!(!actor_name_visible("item", true, false, false));
    assert!(actor_name_visible("item", false, false, true));
    assert!(actor_name_visible("player", true, false, false));
    assert!(!actor_name_visible("player", false, true, true));
    assert!(actor_name_visible("npc", false, false, false));
}

#[test]
fn loading_placeholder_distinguishes_local_remote_npc_enemy_and_items() {
    let (local_color, local_size) = loading_placeholder_style("player.local", "player");
    let (remote_color, _) = loading_placeholder_style("entity/player/1", "player");
    let (npc_color, _) = loading_placeholder_style("entity/npc/1", "npc");
    let (enemy_color, _) = loading_placeholder_style("entity/enemy/1", "enemy");
    let (_, item_size) = loading_placeholder_style("entity/item/1", "floor_item");

    assert_ne!(local_color, remote_color);
    assert_ne!(npc_color, enemy_color);
    assert!(local_size.y > item_size.y);
}

#[test]
fn actor_loading_placeholder_spawns_while_sprite_is_unloaded_and_clears_when_loaded() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Image>()
        .init_asset::<Font>()
        .init_resource::<WorldVisualRegistry>()
        .add_systems(
            Update,
            |mut commands: Commands,
             assets: Res<AssetServer>,
             mut registry: ResMut<WorldVisualRegistry>| {
                registry.begin();
                spawn_actor(
                    &mut commands,
                    &assets,
                    "entity/item/1",
                    "灵草",
                    "floor_item",
                    Some("items/herb.png"),
                    None,
                    0,
                    None,
                    Vec2::new(100.0, 100.0),
                    Vec2::new(100.0, 100.0),
                    1.0,
                    0.0,
                    None,
                    1.0,
                    Color::WHITE,
                    None,
                    false,
                    false,
                    "",
                    "",
                    false,
                    "",
                    0,
                    None,
                    None,
                    &mut registry,
                    &Handle::default(),
                );
                registry.finish(&mut commands);
            },
        );

    // Unloaded icon handle -> loading placeholder is spawned.
    app.update();
    assert!(
        app.world()
            .resource::<WorldVisualRegistry>()
            .entities
            .contains_key("actor.entity/item/1.loading_placeholder"),
        "unloaded actor sprite should spawn loading placeholder"
    );

    // Once the image handle is Loaded -> placeholder disappears.
    let loaded_handle = app
        .world_mut()
        .resource::<AssetServer>()
        .add(Image::default());
    let url = crate::asset_url("items/herb.png");
    app.world_mut()
        .resource_mut::<WorldVisualRegistry>()
        .images
        .insert(url, loaded_handle);
    app.update();
    assert!(
        !app.world()
            .resource::<WorldVisualRegistry>()
            .entities
            .contains_key("actor.entity/item/1.loading_placeholder"),
        "loaded actor sprite must remove its loading placeholder"
    );
}

#[test]
fn moving_into_a_cold_run_frame_with_different_size_holds_loaded_stand_frame_without_flicker() {
    // Arrange: stand (96x120) is loaded; run (128x128) is still loading.
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(bevy::asset::AssetPlugin::default())
        .init_asset::<Image>()
        .init_resource::<WorldVisualRegistry>();
    let stand_handle = app
        .world_mut()
        .resource::<AssetServer>()
        .add(Image::default());
    let stand_url = "stand_0_0.png".to_string();
    let run_url = "run_0_0.png".to_string();
    let stand_geo = crate::game_render::sprite::FrameGeometry {
        fw: 96.0,
        fh: 120.0,
        cx: 48.0,
        cy: 110.0,
        dirs: 8,
    };
    let run_geo = crate::game_render::sprite::FrameGeometry {
        fw: 128.0,
        fh: 128.0,
        cx: 64.0,
        cy: 116.0,
        dirs: 8,
    };
    let descriptor = ui::Sprite {
        frame_base: "char/hero".into(),
        extra: "cloth=1&weapon=2".into(),
        ..Default::default()
    };
    app.world_mut()
        .resource_mut::<WorldVisualRegistry>()
        .images
        .insert(stand_url.clone(), stand_handle.clone());
    app.update();

    // Act: first draw stand (loaded), then transition to cold run (different fw/fh).
    let (first_img, _, first_geo) = {
        let assets = app.world().resource::<AssetServer>().clone();
        let mut registry = app.world_mut().resource_mut::<WorldVisualRegistry>();
        registry.displayed_actor_image(
            &assets,
            "actor.player.local.sprite",
            actor_display_identity(&descriptor),
            stand_url,
            None,
            stand_geo,
            &[],
            Viewed::LocalPlayer,
        )
    };
    let (second_img, _, second_geo) = {
        let assets = app.world().resource::<AssetServer>().clone();
        let mut registry = app.world_mut().resource_mut::<WorldVisualRegistry>();
        registry.displayed_actor_image(
            &assets,
            "actor.player.local.sprite",
            actor_display_identity(&descriptor),
            run_url,
            None,
            run_geo,
            &[],
            Viewed::LocalPlayer,
        )
    };

    // Assert: cold run keeps the loaded stand handle AND its stand geometry.
    assert_eq!(first_img.id(), stand_handle.id());
    assert_eq!(first_geo.fw, 96.0);
    assert_eq!(second_img.id(), stand_handle.id());
    assert_eq!(second_geo.fw, 96.0);
    assert_eq!(second_geo.fh, 120.0);
}
