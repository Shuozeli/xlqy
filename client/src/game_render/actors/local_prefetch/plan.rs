use bevy::platform::collections::HashSet;

use crate::game_render::prepared_images::MAX_LOCAL_IMAGES;
use crate::game_render::sprite::{frame_geometry, frame_url_with_override};
use xlqy_core::CharSnap;

fn action_urls(descriptor: &xlqy_core::Sprite, direction: i64, action: &str) -> Vec<String> {
    let clip = descriptor.actions.iter().find(|clip| clip.name == action);
    if action != "站立" && clip.is_none() {
        return Vec::new();
    }
    let frames = clip.map_or(descriptor.frames, |clip| clip.frames);
    let geometry = frame_geometry(descriptor, Some(action));
    if !(1..=8).contains(&geometry.dirs)
        || !(1..=16).contains(&frames)
        || !geometry.fw.is_finite()
        || !geometry.fh.is_finite()
        || geometry.fw < 1.0
        || geometry.fh < 1.0
    {
        return Vec::new();
    }
    (0..frames as usize)
        .filter_map(|frame| {
            frame_url_with_override(descriptor, direction, Some(action), 0.0, Some(frame))
        })
        .collect()
}

fn action_bridge_urls(descriptor: &xlqy_core::Sprite, action: &str) -> Vec<String> {
    if action != "站立" && !descriptor.actions.iter().any(|clip| clip.name == action) {
        return Vec::new();
    }
    let geometry = frame_geometry(descriptor, Some(action));
    (0..geometry.dirs.clamp(0, 8))
        .filter_map(|direction| {
            frame_url_with_override(descriptor, direction, Some(action), 0.0, Some(0))
        })
        .collect()
}

fn extend_unique(urls: &mut Vec<String>, seen: &mut HashSet<String>, next: Vec<String>) {
    urls.extend(next.into_iter().filter(|url| seen.insert(url.clone())));
}

pub(crate) fn frame_urls(character: &CharSnap, direction: i64, active_action: &str) -> Vec<String> {
    // Prepare only the active direction. The old plan retained every frame of
    // every body and mount action in all eight directions (up to 1,288 decoded
    // RGBA textures) for the lifetime of an ordinary page. Frame fallback
    // already keeps the last compatible pose visible while a newly requested
    // direction/action finishes loading, so cold directions do not need
    // permanent speculative leases.
    let mut urls = Vec::new();
    let mut seen = HashSet::new();
    let active = if character.mount {
        character.mount_sprite.as_ref()
    } else {
        character.sprite.as_ref()
    };
    if let Some(descriptor) = active {
        extend_unique(
            &mut urls,
            &mut seen,
            action_urls(descriptor, direction, active_action),
        );
    }
    // Source Assistant can change form, action and direction in one snapshot.
    // Put one locomotion pose for the alternate form in the very next
    // admission window, then retain the reverse bridge as well. Distinct body
    // and mount identities must not reuse each other's displayed texture, so
    // both directions need a decoded bridge before the authoritative toggle.
    if let (Some(body), Some(mount)) = (character.sprite.as_ref(), character.mount_sprite.as_ref())
    {
        let forms = if character.mount {
            [(body, ["站立", "跑步"]), (mount, ["骑站", "骑行"])]
        } else {
            [(mount, ["骑站", "骑行"]), (body, ["站立", "跑步"])]
        };
        for (descriptor, actions) in forms {
            for action in actions {
                extend_unique(&mut urls, &mut seen, action_bridge_urls(descriptor, action));
            }
        }
    }
    // The authoritative spell event can turn the actor toward its target in
    // the same frame that it changes the action. Keep only the opening spell
    // pose for each direction ready. Preparing all spell frames in all
    // directions would reintroduce the old unbounded decoded-texture footprint.
    if let Some(body) = character.sprite.as_ref() {
        extend_unique(&mut urls, &mut seen, action_bridge_urls(body, "法术"));
        // ActionMenu expressions are persistent one-frame poses. Preparing
        // the current facing for all nine rows prevents the actor from
        // flashing back to standing while the chosen source IMG arrives.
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
            extend_unique(&mut urls, &mut seen, action_urls(body, direction, action));
        }
    }
    if let Some(body) = character.sprite.as_ref() {
        for action in ["站立", "跑步", "死亡"] {
            extend_unique(&mut urls, &mut seen, action_urls(body, direction, action));
        }
        // Meditation is one held source pose per direction and is cheap enough
        // to keep ready before Z changes the authoritative action.
        for sit_direction in 0..frame_geometry(body, Some("打坐")).dirs.clamp(0, 8) {
            extend_unique(
                &mut urls,
                &mut seen,
                action_urls(body, sit_direction, "打坐"),
            );
        }
    }
    if let Some(mount) = character.mount_sprite.as_ref() {
        for action in ["骑站", "骑行"] {
            extend_unique(&mut urls, &mut seen, action_urls(mount, direction, action));
        }
    }
    // Specialized active clips can make the complete optional tail exceed the
    // retained local budget. Priority above is intentional: keep the active
    // clip and both form-transition bridges, then drop only the cold tail.
    urls.truncate(MAX_LOCAL_IMAGES);
    urls
}
