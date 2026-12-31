//! What lies under the finger.

use std::collections::HashMap;

use glam::Vec2;
use xlqy_core::RemoteMotionPoint;

use super::{
    overlays::{has_overhead_badge, vending_sign_world_rect},
    state::WorldRenderState,
};
use crate::{
    map_view::{self},
    ui,
    world_click::Aim,
    world_overlays::overlay_frame_top,
    Actions, MapGrid, Walker,
};

/// Smallest half-width, in screen pixels, of an actor's tap box (about 5 mm on
/// a 420 dpi 20:9 phone, whose canvas is 1280x576).
const MIN_ACTOR_TAP_PX: f32 = 44.0;

/// The world point and the actor under a finger.
struct Touched<'a> {
    point: Vec2,
    entity: Option<&'a ui::Entity>,
    /// Something to fight, talk to or skin is under the finger too.
    foe_or_npc: bool,
}

/// Find what is under a finger: a stall by its overhead `vending-sign_f000.png`
/// banner, else the actor, corpse or item whose box centre is nearest. The own
/// pet is last: it must not shield the monster it is fighting.
#[allow(clippy::too_many_arguments)]
fn touch_point<'a>(
    (sx, sy): (f32, f32),
    (vp_w, vp_h): (f32, f32),
    world: &'a ui::WorldSnapshot,
    walker: &Walker,
    grid: &MapGrid,
    remote_positions: &[RemoteMotionPoint],
    render_state: &WorldRenderState,
    signs_open: bool,
) -> Touched<'a> {
    let view = map_view::view_geometry(
        vp_w,
        vp_h,
        walker.view.zoom(),
        map_view::camera_follow(walker, world),
        grid.world_w,
        grid.world_h,
    );
    let point = view.screen_to_world(vp_w, vp_h, Vec2::new(sx, sy));
    let Vec2 { x: wx, y: wy } = point;
    // A zoomed-out world draws actors smaller; the touch slop around a body
    // never drops below `MIN_ACTOR_TAP_PX` screen pixels so a finger can still
    // pick them (the HUD's own touch targets are untouched by the zoom).
    let slop = MIN_ACTOR_TAP_PX / view.scale;

    // 1. Check overhead vending stall sign hit-box first (`vending_sign_world_rect`).
    // 点击摆摊广告 off: the sign is only a picture, as on the desktop.
    for (idx, ent) in world.entities.iter().enumerate() {
        if signs_open && ent.kind == "player" && ent.on_sale {
            let pos = remote_positions
                .get(idx)
                .map(|p| Vec2::new(p.x, p.y))
                .unwrap_or_else(|| Vec2::new(ent.x as f32, ent.y as f32));
            let (x1, y1, x2, y2) = vending_sign_world_rect(
                pos,
                ent.sprite.as_ref(),
                ent.direction,
                Some("打坐"),
                has_overhead_badge(&ent.guild_name, &ent.active_title),
            );
            if wx >= x1 - 6.0 && wx <= x2 + 6.0 && wy >= y1 - 6.0 && wy <= y2 + 6.0 {
                return Touched {
                    point,
                    entity: Some(ent),
                    foe_or_npc: false,
                };
            }
        }
    }

    // 2. Check actor body hit-box anchored on `overlay_frame_top` .. `pos.y + 16`
    let mut best_ent: Option<(&ui::Entity, (bool, f32))> = None;
    let mut foe_or_npc = false;
    for (idx, ent) in world.entities.iter().enumerate() {
        if !crate::corpse_peeling::is_selectable(ent) {
            continue;
        }
        let pos = remote_positions
            .get(idx)
            .map(|p| Vec2::new(p.x, p.y))
            .unwrap_or_else(|| Vec2::new(ent.x as f32, ent.y as f32));
        let (min, max) = actor_tap_box(ent, pos, slop, &render_state.corpse_boxes);
        if wx >= min.x && wx <= max.x && wy >= min.y && wy <= max.y {
            let use_of = crate::world_entity_interaction(world, ent);
            foe_or_npc |= matches!(use_of, Some("attack" | "talk" | "skin"));
            // A pet or summon stands in front of what it fights. It has no use of
            // its own, so anyone else under the finger comes first.
            let in_the_way = use_of.is_none() && matches!(ent.kind.as_str(), "pet" | "summon");
            let d2 = Vec2::new(wx, wy).distance_squared((min + max) * 0.5);
            if best_ent.is_none_or(|(_, best)| (in_the_way, d2) < best) {
                best_ent = Some((ent, (in_the_way, d2)));
            }
        }
    }
    Touched {
        point,
        entity: best_ent.map(|(ent, _)| ent),
        foe_or_npc,
    }
}

/// A finger at `at` on the world. A tap is the desktop's left click: it
/// fights, talks, gathers, picks up, skins or opens what is there, opens a
/// vending player's stall or a person's player menu, and lets go of the target
/// on empty ground. It never walks there (movement uses the enlarged 8-way
/// directional pad). With `aim` a held key acts there instead. Returns whether
/// the hero does something now.
#[allow(clippy::too_many_arguments)]
pub fn touch(
    aim: Option<Aim>,
    at: (f32, f32),
    viewport: (f32, f32),
    world: &ui::WorldSnapshot,
    model: &mut ui::UiModel,
    walker: &mut Walker,
    grid: &MapGrid,
    remote_positions: &[RemoteMotionPoint],
    actions: &mut Actions,
    render_state: &WorldRenderState,
) -> bool {
    if world.char.name.is_empty() || world.char.dead || world.convo.is_some() {
        return false;
    }
    crate::world_click::cancel_exit(model);
    let touched = touch_point(
        at,
        viewport,
        world,
        walker,
        grid,
        remote_positions,
        render_state,
        model.system_options[ui::SystemOption::StallAdvertisement.index()],
    );
    if let Some(aim) = aim {
        let (point, entity) = (touched.point, touched.entity);
        crate::world_click::fire(aim, point, entity, world, model, walker, actions);
        return aim != Aim::Companion;
    }
    let Some(ent) = touched.entity else {
        return crate::world_click::click_ground(world, model, walker, actions);
    };
    if ent.kind == "player" && ent.on_sale {
        model.locked_target_id = Some(ent.id.clone());
        actions.push_typed(xlqy_app::ClientCommand::Vending {
            command: xlqy_core::VendingCommand::View,
            target_id: ent.id.clone(),
            slot: 0,
            unit_price: 0,
            advertisement: String::new(),
        });
        return false;
    }
    // A monster or an NPC under the same finger: the tap may have been
    // meant for it, so no menu comes up in the middle of a fight.
    if !touched.foe_or_npc {
        let at = [at.0.round() as i16, at.1.round() as i16];
        if let Some(menu) = crate::player_menu::for_tap(world, ent, at) {
            ui::reduce(model, ui::UiEvent::PlayerMenuOpened(menu));
        }
    }
    crate::world_click::click_entity(world, ent, model, walker, actions)
}

/// An actor's tap box in world pixels around its drawn feet `pos`. A living
/// actor's box runs from above its first frame top down to just under its
/// feet. A corpse lies around, below or beside its feet, so its box is the
/// visible box of the 死亡 frame it was drawn with (`KmObj::PtInObj`,
/// KmObj.cpp:395-439). Both keep the `slop` finger margin.
fn actor_tap_box(
    ent: &ui::Entity,
    pos: Vec2,
    slop: f32,
    corpse_boxes: &HashMap<String, (Vec2, Vec2)>,
) -> (Vec2, Vec2) {
    if crate::corpse_peeling::is_dead_enemy(ent) {
        if let Some((min, max)) = corpse_boxes.get(&ent.id) {
            let centre = pos + (*min + *max) * 0.5;
            let half = ((*max - *min) * 0.5).max(Vec2::splat(slop));
            return (centre - half, centre + half);
        }
    }
    // An item lies flat at its point.
    if crate::entity_interaction(ent) == Some("pickup") {
        let half = Vec2::splat(slop.max(24.0));
        return (pos - half, pos + half);
    }
    let top = overlay_frame_top(pos, ent.sprite.as_ref(), ent.direction, None);
    let half_width = 40.0_f32.max(slop);
    (
        Vec2::new(
            pos.x - half_width,
            (top - 12.0).min(pos.y - 68.0).min(pos.y - slop * 2.0),
        ),
        Vec2::new(pos.x + half_width, (pos.y + 18.0).max(pos.y + slop)),
    )
}

/// Source `GameMain.cpp:667-686`: selecting an object replaces the owner's
/// `m_Spc.m_Object`; an idle pet or summon adopts an attackable one and keeps
/// fighting it after the owner walks away (`KmNpc.cpp:1136-1146`). A tap or
/// the attack key is the phone's click, so it publishes the same object.
pub fn publish_combat_object(
    world: &ui::WorldSnapshot,
    target: &ui::Entity,
    actions: &mut Actions,
) {
    if let Some(command) = xlqy_app::companions::combat_object_command(
        false,
        xlqy_app::companions::has_living_companion(world),
        &world.char.map,
        Some(target),
    ) {
        actions.push_typed(xlqy_app::ClientCommand::Companion(command));
    }
}
