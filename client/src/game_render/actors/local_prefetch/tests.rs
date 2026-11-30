/// The plan's package frames in readable identity form (see `sprite::describe`).
fn frame_urls(character: &xlqy_core::CharSnap, direction: i64, action: &str) -> Vec<String> {
    crate::game_render::sprite::describe_all(&super::frame_urls(character, direction, action))
}

use xlqy_core::{CharSnap, Sprite, SpriteAction};

const MOUNT_FRAMES: i64 = 10;

fn character() -> CharSnap {
    let sprite = |base: &str, actions: &[&str]| Sprite {
        frame_base: base.into(),
        fw: 320.0,
        fh: 240.0,
        dirs: 8,
        frames: 16,
        extra: "cloth=7&weapon=7".into(),
        actions: actions
            .iter()
            .map(|name| SpriteAction {
                name: (*name).into(),
                dirs: 8,
                frames: if matches!(
                    *name,
                    "打坐"
                        | "抱拳"
                        | "跪拜"
                        | "睡觉"
                        | "吹笛子"
                        | "吹萧"
                        | "弹琴"
                        | "坐椅子"
                        | "打伞"
                        | "提灯笼"
                ) {
                    1
                } else {
                    16
                },
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    CharSnap {
        sprite: Some(sprite(
            "player/taoist-female",
            &[
                "站立",
                "跑步",
                "攻01",
                "攻02",
                "法术",
                "采集",
                "采矿",
                "死亡",
                "打坐",
                "抱拳",
                "跪拜",
                "睡觉",
                "吹笛子",
                "吹萧",
                "弹琴",
                "坐椅子",
                "打伞",
                "提灯笼",
            ],
        )),
        // Source mount clips have ten frames per direction; the package
        // mount key wraps any larger index, so the fixture matches the source.
        mount_sprite: Some({
            let mut mount = sprite("mount/道士-5-女", &["骑站", "骑行"]);
            mount.frames = MOUNT_FRAMES;
            for clip in &mut mount.actions {
                clip.frames = MOUNT_FRAMES;
            }
            mount
        }),
        ..Default::default()
    }
}

#[test]
fn equipped_mount_and_on_foot_clips_are_prepared_before_first_toggle() {
    // Arrange
    let mut character = character();
    let on_foot = frame_urls(&character, 3, "站立");
    character.mount = true;
    // Act
    let mounted = frame_urls(&character, 3, "骑站");
    // Assert: toggling the active bit changes priority, not the retained set.
    assert_eq!(
        on_foot.iter().collect::<std::collections::HashSet<_>>(),
        mounted.iter().collect::<std::collections::HashSet<_>>()
    );
    assert_eq!(on_foot.len(), 3 * 16 + 2 * 10 + 3 * 8 + 20 + 9);
    assert_eq!(
        on_foot.iter().filter(|u| u.contains("&a=跑步")).count(),
        16 + 7
    );
    assert_eq!(on_foot.iter().filter(|u| u.contains("&a=死亡")).count(), 16);
    for action in ["骑行", "骑站"] {
        assert_eq!(
            on_foot
                .iter()
                .filter(|u| u.contains(&format!("&a={action}")))
                .count(),
            10 + 7
        );
    }
    assert_eq!(
        on_foot.iter().filter(|url| url.contains("&a=法术")).count(),
        8
    );
    for action in [
        "抱拳",
        "跪拜",
        "睡觉",
        "吹笛子",
        "吹萧",
        "弹琴",
        "坐椅子",
        "打伞",
        "提灯笼",
    ] {
        assert_eq!(
            on_foot
                .iter()
                .filter(|url| url.contains(&format!("&a={action}")))
                .count(),
            1,
            "{action}"
        );
    }
    assert!(on_foot.iter().all(|url| !url.contains("d=2&")
        || !url.contains("&a=")
        || ["跑步", "打坐", "法术", "骑站", "骑行"]
            .iter()
            .any(|action| url.contains(&format!("&a={action}")))));
}

#[test]
fn equipped_mount_keeps_one_locomotion_bridge_frame_in_every_direction() {
    // Arrange: the owner is still on foot. The Assistant can mount and begin
    // moving in a different direction in the same authoritative snapshot.
    let character = character();

    // Act
    let urls = frame_urls(&character, 6, "站立");

    // Assert: a cold mount direction always has one decoded-compatible pose
    // while the requested animation frame finishes loading.
    for action in ["骑站", "骑行"] {
        for direction in 0..8 {
            assert!(
                urls.iter().any(|url| {
                    url.contains(&format!("d={direction}&f=0&"))
                        && url.contains(&format!("&a={action}&"))
                }),
                "missing {action} bridge for direction {direction}"
            );
        }
    }
}

#[test]
fn mounted_actor_keeps_on_foot_bridge_frames_ahead_of_optional_clips() {
    // Arrange: auto-meditation can dismount and continue the current route in
    // one authoritative snapshot. The prior plan only bridged the opposite
    // on-foot -> mount direction, which exposed one empty body frame here.
    let mut character = character();
    character.mount = true;

    // Act
    let urls = frame_urls(&character, 3, "骑行");

    // Assert: after the 10 active mount frames, the first admission window is
    // reserved for one standing/running body pose in all eight directions.
    let bridge_window = &urls[10..26];
    for direction in 0..8 {
        assert!(
            bridge_window.iter().any(|url| {
                url.contains("player/taoist-female?")
                    && url.contains(&format!("d={direction}&f=0&"))
                    && (!url.contains("&a=") || url.contains("&a=跑步&"))
            }),
            "missing on-foot bridge for direction {direction}"
        );
    }
    assert!(bridge_window.iter().any(|url| url.contains("&a=跑步&")));
}

#[test]
fn spell_keeps_one_target_facing_bridge_frame_in_every_direction() {
    // Arrange: the actor is still standing toward direction six. The accepted
    // spell can target direction seven in the same authoritative update.
    let character = character();

    // Act
    let urls = frame_urls(&character, 6, "站立");

    // Assert: every target-facing direction has one compatible spell pose
    // ready before the finite active-direction clip is requested.
    for direction in 0..8 {
        assert!(
            urls.iter().any(|url| {
                url.contains(&format!("d={direction}&f=0&")) && url.contains("&a=法术&")
            }),
            "missing spell bridge for direction {direction}"
        );
    }
}

#[test]
fn unequipping_mount_drops_only_the_unequipped_form() {
    // Arrange
    let mut character = character();
    character.mount_sprite = None;
    // Act
    let urls = frame_urls(&character, 3, "站立");
    // Assert
    assert_eq!(urls.len(), 4 * 16 + 9);
    assert!(urls.iter().all(|u| !u.starts_with("mount/")));
}

#[test]
fn basic_body_movement_is_admitted_before_specialized_action_clips() {
    // Arrange: production admission follows plan order with only 16 pending
    // requests. A complete movement clip at the end can miss the first walk.
    let character = character();
    // Act
    let urls = frame_urls(&character, 3, "站立");
    // Assert: the active stand clip remains first; mounted bridge poses are
    // then admitted ahead of optional full clips, and body running is retained.
    assert_eq!(urls.len(), 3 * 16 + 2 * 10 + 3 * 8 + 20 + 9);
    // Standing deliberately omits the action query, matching the renderer's
    // canonical idle URL (covered by idle_prefetch's source URL tests).
    assert!(urls[..16]
        .iter()
        .all(|url| url.contains("player/taoist-female?") && !url.contains("&a=")));
    assert_eq!(
        urls.iter().filter(|url| url.contains("&a=跑步")).count(),
        16 + 7
    );
    assert_eq!(
        urls.iter().collect::<std::collections::HashSet<_>>().len(),
        urls.len()
    );
}

#[test]
fn local_plan_does_not_retain_every_action_in_every_direction() {
    // Arrange: one 320x240 RGBA player frame is roughly 300 KiB before GPU
    // upload, so the old 1,288-frame startup plan could retain hundreds of
    // MiB in both the renderer and GPU process during an ordinary session.
    let character = character();

    // Act
    let urls = frame_urls(&character, 3, "站立");

    // Assert: startup may prepare the active-direction locomotion and the
    // equipped alternate form, but cold specialized directions load on use.
    assert!(
        urls.len() <= 9 * 16,
        "local startup plan retained {} frames",
        urls.len()
    );
}

#[test]
fn specialized_action_adds_only_the_active_direction_clip() {
    // Arrange
    let character = character();

    // Act
    let urls = frame_urls(&character, 6, "法术");

    // Assert
    let spells = urls
        .iter()
        .filter(|url| url.contains("&a=法术"))
        .collect::<Vec<_>>();
    assert_eq!(spells.len(), 16 + 7);
    for direction in 0..8 {
        assert!(spells
            .iter()
            .any(|url| url.contains(&format!("d={direction}&"))));
    }
    assert!(urls.len() <= 9 * 16);
}
