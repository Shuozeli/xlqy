//! The player.

use glam::Vec2;
use godot::builtin::Color;

use super::{
    actor::{draw_actor_sprite, draw_cloth_effect, draw_ground_shadow},
    overlays::{has_overhead_badge, title_place, vending_sign_world_rect, QueuedOverlay},
    Frame, Shown,
};
use crate::{
    map_view::ViewGeometry,
    title_view::{title_lift, LOCAL},
    ui,
    world_overlays::{
        actor_overlay_visibility, bubble_world_y, guild_label, local_action, overlay_frame_top,
        player_color, player_label, rgb8, source_actor_action_frame,
        source_actor_action_frame_held, LocalPoseInput, PoseSource,
    },
    Walker,
};

fn active_local_act_frame(
    descriptor: Option<&ui::Sprite>,
    walker: &Walker,
    now_sec: f64,
) -> Option<usize> {
    if walker.act.is_empty() {
        return None;
    }
    let phase_ms = ((now_sec - walker.act_started_at).max(0.0) * 1_000.0).round() as u64;
    if walker.act_until.is_infinite() {
        source_actor_action_frame_held(descriptor, &walker.act, phase_ms)
    } else {
        source_actor_action_frame(descriptor, &walker.act, phase_ms)
    }
}

/// The player.
pub(super) fn draw_local_player(frame: &mut Frame) {
    let world = frame.world;
    let walker = frame.walker;
    let preparation = frame.preparation;
    let now_sec = frame.now_sec;
    let now_ms = frame.now_ms;
    let ViewGeometry { scale, .. } = frame.view;
    let hero_pos = frame.hero_pos;
    let Shown {
        show_char_name,
        show_char_life,
        show_guild_title,
        show_overhead_chat,
        show_life_numbers,
        ..
    } = frame.shown;
    let to_screen = frame.to_screen();
    let canvas = &mut *frame.canvas;
    let render_state = &mut *frame.render_state;
    let tex_cache = &mut *frame.tex_cache;
    let overlays = &mut frame.overlays;
    let font_px_12 = (12.0 * scale).round().clamp(12.0, 24.0) as i32;
    let mounted = world.char.mount && world.char.mount_sprite.is_some();
    let desc = if mounted {
        world.char.mount_sprite.as_ref()
    } else {
        world.char.sprite.as_ref()
    };
    let dir = i64::from(walker.shown_direction());
    let prep_act = preparation.active.as_ref().map(|a| a.actor_action.as_str());
    let (action, pose_source) = local_action(LocalPoseInput {
        dead: world.char.dead,
        on_sale: world.on_sale,
        mounted,
        moving: walker.moving,
        preparation_action: prep_act,
        act: &walker.act,
    });

    let frame_override = match pose_source {
        PoseSource::Death => {
            let phase = render_state
                .pose_clock
                .phase_ms("player.local", "死亡", now_ms);
            source_actor_action_frame_held(desc, "死亡", phase)
        }
        PoseSource::Preparation => preparation.active.as_ref().and_then(|a| {
            let phase = now_ms.saturating_sub(a.started_at_ms);
            source_actor_action_frame_held(desc, action, phase)
        }),
        PoseSource::Act => active_local_act_frame(desc, walker, now_sec),
        PoseSource::Locomotion => desc.map(|d| {
            render_state
                .pose_clock
                .frame("player.local", d, action, now_ms)
        }),
        PoseSource::Sale => None,
    };

    let own_title = (show_guild_title && !world.char.dead)
        .then(|| {
            title_place(
                LOCAL,
                &world.char.active_title,
                world.char.active_title_tier,
                world.on_sale,
            )
        })
        .flatten();
    if let Some(place) = &own_title {
        let foot = to_screen(hero_pos.x, hero_pos.y);
        render_state
            .titles
            .draw_ring(canvas.get_canvas_item(), place, foot, scale, now_sec);
    }
    if mounted || walker.jump.is_some() {
        draw_ground_shadow(canvas, &to_screen, hero_pos, scale);
    }

    let draw_pos = walker.jump.as_ref().map_or(hero_pos, |j| {
        Vec2::new(hero_pos.x, hero_pos.y - j.flight.z() as f32)
    });
    let stealth_opacity = if walker.control.hidden() || world.control.hide_seconds > 0 {
        0.5
    } else {
        1.0
    };
    let modulate = Color::from_rgba(1.0, 1.0, 1.0, stealth_opacity);

    frame.local_ready = draw_actor_sprite(
        canvas,
        "actor.player.local",
        desc,
        None,
        "player",
        dir,
        Some(action),
        frame_override,
        draw_pos,
        &to_screen,
        scale,
        now_sec,
        modulate,
        render_state,
        tex_cache,
    );
    draw_cloth_effect(
        canvas,
        desc,
        Some(action),
        draw_pos,
        &to_screen,
        scale,
        now_sec,
        modulate,
        tex_cache,
    );

    let overlay_top = overlay_frame_top(draw_pos, desc, dir, Some(action));
    let (local_show_life, local_show_guild) =
        actor_overlay_visibility(world.char.dead, "player", show_char_life, show_guild_title);
    if local_show_life && world.char.life[1] > 0 {
        overlays.push(QueuedOverlay::HpBar {
            wx: draw_pos.x,
            overlay_top,
            hp: world.char.life[0],
            hp_max: world.char.life[1],
            show_numbers: show_life_numbers,
        });
    }
    if show_char_name {
        overlays.push(QueuedOverlay::CenteredLabel {
            wx: draw_pos.x,
            wy: overlay_top - 14.0,
            text: player_label(&world.char.name, i64::from(world.char.pk_mode)),
            color: player_color(world.char.asc_class, world.char.honor),
            font_px: font_px_12,
        });
    }
    let has_visible_guild = if let Some(gl) = local_show_guild
        .then(|| guild_label(&world.char.guild_name, &world.char.guild_title))
        .flatten()
    {
        overlays.push(QueuedOverlay::CenteredLabel {
            wx: draw_pos.x,
            wy: overlay_top - 26.0,
            text: gl,
            color: rgb8(0, 219, 255),
            font_px: font_px_12,
        });
        true
    } else {
        false
    };
    if let Some(place) = &own_title {
        let lift = title_lift(has_visible_guild, world.on_sale);
        let head = Vec2::new(draw_pos.x, overlay_top - lift);
        overlays.push(QueuedOverlay::title(place, head));
        render_state
            .titles
            .wear(place, to_screen(head.x, head.y), scale);
    }
    if world.on_sale {
        let ad = if world.sale_ad.is_empty() {
            format!("{}的摊位", world.char.name)
        } else {
            world.sale_ad.clone()
        };
        overlays.push(QueuedOverlay::VendingSign {
            rect: vending_sign_world_rect(
                hero_pos,
                world.char.sprite.as_ref(),
                dir,
                Some("打坐"),
                has_overhead_badge(&world.char.guild_name, &world.char.active_title),
            ),
            ad_text: ad,
            highlighted: false,
        });
    }
    if show_overhead_chat && !world.char.dead {
        if let Some(bubble_txt) = render_state
            .overhead_chat
            .active_text(&world.char.name, now_sec)
        {
            overlays.push(QueuedOverlay::SpeechBubble {
                wx: draw_pos.x,
                wy: bubble_world_y(overlay_top, has_visible_guild, world.on_sale),
                text: bubble_txt.to_owned(),
            });
        }
    }
}
