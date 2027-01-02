//! Everybody else.

use glam::Vec2;
use godot::builtin::Color;
use xlqy_core::EntityInteraction;

use super::{
    actor::{draw_actor_sprite, draw_cloth_effect, draw_ground_shadow, draw_npc_task_mark},
    overlays::{has_overhead_badge, title_place, vending_sign_world_rect, QueuedOverlay},
    Frame, Shown,
};
use crate::{
    map_view::ViewGeometry,
    title_view::title_lift,
    world_overlays::{
        actor_name_visible, actor_overlay_visibility, bubble_world_y, entity_label, guild_label,
        name_color, overlay_frame_top, pet_transmog_tag, remote_pose, rgb8, transmog_tag_color,
        CorpsePresentation,
    },
};

/// Everybody else.
pub(super) fn draw_remote_actor(frame: &mut Frame, idx: usize) {
    let world = frame.world;
    let model = frame.model;
    let remote_positions = frame.remote_positions;
    let remote_poses = frame.remote_poses;
    let remote_lifts = frame.remote_lifts;
    let now_sec = frame.now_sec;
    let now_ms = frame.now_ms;
    let ViewGeometry { scale, .. } = frame.view;
    let Shown {
        show_char_name,
        show_char_life,
        show_guild_title,
        show_item_name,
        show_overhead_chat,
        show_life_numbers,
        viewer_find_hide,
    } = frame.shown;
    let to_screen = frame.to_screen();
    let canvas = &mut *frame.canvas;
    let render_state = &mut *frame.render_state;
    let tex_cache = &mut *frame.tex_cache;
    let overlays = &mut frame.overlays;
    let remote_corpse_fade = &frame.remote_corpse_fade;
    let remote_phase_ms = &frame.remote_phase_ms;
    let font_px_12 = (12.0 * scale).round().clamp(12.0, 24.0) as i32;
    let ent = &world.entities[idx];
    let (proj_dir, proj_app, proj_state) =
        remote_poses
            .get(idx)
            .copied()
            .unwrap_or((ent.direction, ent.appearance_action, ent.state));
    let mut proj_ent = ent.clone();
    proj_ent.direction = proj_dir;
    proj_ent.appearance_action = proj_app;
    proj_ent.state = proj_state;

    let pos = remote_positions
        .get(idx)
        .map(|p| Vec2::new(p.x, p.y))
        .unwrap_or_else(|| Vec2::new(ent.x as f32, ent.y as f32));
    let j_lift = remote_lifts.get(idx).copied().unwrap_or(0);
    let phase_ms = remote_phase_ms.get(idx).copied().unwrap_or(0);
    let fade = remote_corpse_fade
        .get(idx)
        .copied()
        .unwrap_or(CorpsePresentation::Opaque);

    let (entity_action, action_frame) = remote_pose(
        &proj_ent,
        phase_ms,
        &mut render_state.one_shot_clips,
        now_ms,
    );
    let dead = proj_ent.state == 8
        || proj_ent.kind == "corpse"
        || crate::corpse_peeling::is_dead_enemy(&proj_ent);

    let is_teammate =
        proj_ent.kind == "player" && world.team.members.iter().any(|m| m.name == proj_ent.name);
    let stealth_alpha = xlqy_core::entity_stealth_alpha(&proj_ent, viewer_find_hide, is_teammate);
    if stealth_alpha == 1 {
        return; // completely hidden stealth actor
    }

    let remote_mounted = proj_ent.kind == "player"
        && (matches!(proj_ent.state, 4 | 5)
            || proj_ent
                .sprite
                .as_ref()
                .is_some_and(|s| s.frame_base.trim_start_matches('/').starts_with("mount/")));
    let own_title = (proj_ent.kind == "player" && show_guild_title && !dead && stealth_alpha == 0)
        .then(|| {
            title_place(
                &ent.id,
                &ent.active_title,
                ent.active_title_tier,
                ent.on_sale,
            )
        })
        .flatten();
    if let Some(place) = &own_title {
        let foot = to_screen(pos.x, pos.y + j_lift as f32);
        render_state
            .titles
            .draw_ring(canvas.get_canvas_item(), place, foot, scale, now_sec);
    }
    if remote_mounted || (proj_ent.kind == "player" && j_lift > 0) {
        draw_ground_shadow(
            canvas,
            &to_screen,
            Vec2::new(pos.x, pos.y + j_lift as f32),
            scale,
        );
    }

    let mut opacity = match fade {
        CorpsePresentation::Fading(a) => a,
        CorpsePresentation::Opaque => 1.0,
        CorpsePresentation::Removed => 0.0,
    };
    if stealth_alpha > 0 {
        opacity = f32::from(stealth_alpha) / 32.0;
    }
    let selected = model.locked_target_id.as_deref() == Some(ent.id.as_str());
    // Exact `KmObj` `m_Blend = 1` brighten on locked/selected living target
    let rgb_mult = if selected && !dead { 1.41 } else { 1.0 };
    let modulate = Color::from_rgba(rgb_mult, rgb_mult, rgb_mult, opacity);

    let ready = draw_actor_sprite(
        canvas,
        &ent.id,
        proj_ent.sprite.as_ref(),
        Some(proj_ent.item_icon.as_str()),
        &proj_ent.kind,
        proj_ent.direction,
        entity_action,
        action_frame,
        pos,
        &to_screen,
        scale,
        now_sec,
        modulate,
        render_state,
        tex_cache,
    );
    if !ready {
        frame.all_actors_ready = false;
    }
    draw_cloth_effect(
        canvas,
        proj_ent.sprite.as_ref(),
        entity_action,
        pos,
        &to_screen,
        scale,
        now_sec,
        Color::from_rgba(1.0, 1.0, 1.0, opacity),
        tex_cache,
    );

    // Animated 10-frame NPC task mark (`assets/ui/tasks/{asset_id}_f000..009.png`)
    if proj_ent.kind == "npc"
        && proj_ent.interaction == EntityInteraction::Talk
        && proj_ent.state != 8
    {
        if let Some(mark) =
            crate::runtime::inbox::npc_task_marks::mark(&world.char.map, &proj_ent.name)
        {
            draw_npc_task_mark(
                canvas,
                mark,
                proj_ent.sprite.as_ref(),
                proj_ent.direction,
                entity_action,
                pos,
                &to_screen,
                scale,
                now_sec,
                tex_cache,
            );
        }
    }

    let overlay_top = overlay_frame_top(
        pos,
        proj_ent.sprite.as_ref(),
        proj_ent.direction,
        entity_action,
    );
    let stealthed = stealth_alpha > 0;
    let (remote_show_life, remote_show_guild) = if stealthed {
        (false, false)
    } else {
        actor_overlay_visibility(dead, &proj_ent.kind, show_char_life, show_guild_title)
    };

    if remote_show_life && proj_ent.hp_max > 0 {
        overlays.push(QueuedOverlay::HpBar {
            wx: pos.x,
            overlay_top,
            hp: proj_ent.hp,
            hp_max: proj_ent.hp_max,
            show_numbers: show_life_numbers,
        });
    }

    if !stealthed && actor_name_visible(&proj_ent.kind, show_char_name, show_item_name, selected) {
        if let Some(lbl) = entity_label(&proj_ent) {
            let tag = (!dead)
                .then(|| pet_transmog_tag(&proj_ent))
                .flatten();
            let line1_y = if tag.is_some() { overlay_top - 26.0 } else { overlay_top - 14.0 };
            overlays.push(QueuedOverlay::CenteredLabel {
                wx: pos.x,
                wy: line1_y,
                text: lbl,
                color: name_color(&proj_ent),
                font_px: font_px_12,
            });
            if let Some(tag_text) = tag {
                overlays.push(QueuedOverlay::CenteredLabel {
                    wx: pos.x,
                    wy: overlay_top - 14.0,
                    text: tag_text,
                    color: transmog_tag_color(),
                    font_px: (font_px_12 - 1).max(10),
                });
            }
        }
    }

    let has_visible_guild = if let Some(gl) = remote_show_guild
        .then(|| guild_label(&proj_ent.guild_name, &proj_ent.guild_title))
        .flatten()
    {
        overlays.push(QueuedOverlay::CenteredLabel {
            wx: pos.x,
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
        let lift = title_lift(has_visible_guild, proj_ent.on_sale);
        let head = Vec2::new(pos.x, overlay_top - lift);
        overlays.push(QueuedOverlay::title(place, head));
        render_state
            .titles
            .wear(place, to_screen(head.x, head.y), scale);
    }
    if proj_ent.on_sale {
        let ad = if proj_ent.sale_ad.is_empty() {
            format!("{}的摊位", proj_ent.name)
        } else {
            proj_ent.sale_ad.clone()
        };
        overlays.push(QueuedOverlay::VendingSign {
            rect: vending_sign_world_rect(
                pos,
                proj_ent.sprite.as_ref(),
                proj_ent.direction,
                Some("打坐"),
                has_overhead_badge(&proj_ent.guild_name, &proj_ent.active_title),
            ),
            ad_text: ad,
            highlighted: selected,
        });
    }

    if show_overhead_chat && proj_ent.kind == "player" && !dead {
        if let Some(bubble_txt) = render_state
            .overhead_chat
            .active_text(&proj_ent.name, now_sec)
        {
            overlays.push(QueuedOverlay::SpeechBubble {
                wx: pos.x,
                wy: bubble_world_y(overlay_top, has_visible_guild, proj_ent.on_sale),
                text: bubble_txt.to_owned(),
            });
        }
    }
}
