use bevy::prelude::*;

use super::{companions, right_click, VendingSignHover};
use crate::{game_ui::root::logical_scale, screen_ui::ScreenInputCapture, ui, Actions, Walker};

mod held;
#[cfg(test)]
pub(crate) use held::{follow_centre, FollowGate};
pub use held::{follow_held_pointer, HeldRun};

#[cfg(test)]
mod held_tests;
#[cfg(test)]
mod tests;

/// A left click that reached the ground (not an entity) at its snapped cell.
#[derive(Clone, Copy, Debug, PartialEq)]
struct GroundClick {
    cell: Vec2,
    /// The hero ran there, so holding the button keeps following
    /// (`m_Button` stays `mbLeft`); Shift's companion order does not.
    follow: bool,
}

/// World clicks use the same decision path in native and browser builds.
pub fn world_pointer(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    screen_capture: Res<ScreenInputCapture>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut model: ResMut<ui::UiRes>,
    mut walker: ResMut<Walker>,
    hover: Res<VendingSignHover>,
    mut actions: ResMut<Actions>,
    timeline: Res<crate::clock::RenderTimeline>,
    mut marker: ResMut<crate::game_render::vfx::ClickMarker>,
    mut held: ResMut<HeldRun>,
    preparation: Option<Res<crate::preparation_lifecycle::CastPreparation>>,
    actor_frames: Res<crate::object_selection::ActorFrames>,
) {
    // Avoid cloning the world snapshot on frames without a new pointer press.
    if !mouse.just_pressed(MouseButton::Left) && !mouse.just_pressed(MouseButton::Right) {
        return;
    }
    // Source OnMouseDown clears always-run before any UI or world handling.
    held.press();
    let Ok(window) = windows.single() else { return };
    // Clone the snapshot and release `FBS_WORLD` BEFORE `apply_pointer_click`
    // because click-to-walk (`request_walk_path` -> `run_speed::run_context`)
    // locks `FBS_WORLD` again, which panics on single-threaded WASM.
    // We already early-returned above on non-click frames, so this runs only
    // on the single frame a mouse button is pressed.
    let world_snapshot = crate::FBS_WORLD
        .lock()
        .unwrap()
        .clone()
        .unwrap_or_default();
    let casting = preparation
        .as_deref()
        .is_some_and(|prep| prep.active.is_some() || prep.actor_animation.is_active());
    let ground = apply_pointer_click(
        PointerFrame {
            mouse: &mouse,
            keys: &keys,
            capture: &screen_capture,
            window,
            world: &world_snapshot,
            hover: &hover,
            casting,
            frames: &actor_frames,
        },
        &mut model.0,
        &mut walker,
        &mut actions,
    );
    if model.0.chat_notice.is_some() {
        if let Some(world) = crate::FBS_WORLD.lock().unwrap().as_mut() {
            xlqy_core::action_feedback::log_chat_notice(&mut model.0, world);
        }
    }
    if let Some(ground) = ground {
        let now_ms = (timeline.now_seconds() * 1_000.0).round().max(0.0) as u64;
        // Source SetMousePos: one marker per ground click, before Shift.
        marker.spawn(ground.cell, now_ms);
        if ground.follow {
            if let Some(cursor) = window.cursor_position() {
                held.start(now_ms, held::pointer_offset(window, cursor, walker.view));
            }
        }
    }
}

struct PointerFrame<'a> {
    mouse: &'a ButtonInput<MouseButton>,
    keys: &'a ButtonInput<KeyCode>,
    capture: &'a ScreenInputCapture,
    window: &'a Window,
    world: &'a ui::WorldSnapshot,
    hover: &'a VendingSignHover,
    casting: bool,
    /// The frames actors were drawn with (`KmObj::PtInObj` frame boxes).
    frames: &'a crate::object_selection::ActorFrames,
}

/// Small test seam around the production pointer decision. The transport and
/// OS window are deliberately outside it; a synthetic Bevy `Window` retains
/// the real cursor scaling and hit-testing behavior in unit tests.
fn apply_pointer_click(
    frame: PointerFrame<'_>,
    model: &mut ui::UiModel,
    walker: &mut Walker,
    actions: &mut Actions,
) -> Option<GroundClick> {
    let left = frame.mouse.just_pressed(MouseButton::Left);
    let right = frame.mouse.just_pressed(MouseButton::Right);
    if (!left && !right) || model.modal.is_some() || frame.world.convo.is_some() {
        return None;
    }
    // Source KmGame::OnMouseDown (GameMain.cpp:642-647): a dead player's
    // clicks do nothing, so no local walk starts and snaps back.
    if frame.world.char.dead {
        return None;
    }
    let cursor = frame.window.cursor_position()?;
    if frame.capture.contains_point(cursor.x, cursor.y) {
        return None;
    }
    // Source KmGame::OnMouseDown (GameMain.cpp:587-591): right-clicking outside
    // UI cancels the active 修理 cursor before the shop-open block.
    if right && model.shop_service.is_some() {
        crate::apply_ui_event(model, ui::UiEvent::SetShopService(None), actions);
        return None;
    }
    // Source KmGame::OnMouseDown: a world click cancels a pending
    // PK-mode exit countdown (`CancelLogout`) before anything else.
    if model.pk.logout_countdown.is_some() {
        let cancel = ui::UiEvent::Pk(xlqy_core::pk_mode::PkUiEvent::CancelLogout);
        crate::apply_ui_event(model, cancel, actions);
    }
    // Source KmGame::OnMouseDown, in order: no world clicks while buying or
    // selling (shop, storage, a viewed stall); a click while holding an item
    // or skill only drops it (KmEquip::DropItem / DropPickSkill), never walks.
    if [
        ui::WindowId::Shop,
        ui::WindowId::Storage,
        ui::WindowId::VendingBuyer,
    ]
    .into_iter()
    .any(|window| model.is_open(window))
    {
        return None;
    }
    if model.carried.is_some() || model.picked_skill.is_some() {
        crate::apply_ui_event(model, ui::UiEvent::GroundClickWhileCarrying, actions);
        return None;
    }
    if left {
        if let Some(target_id) = frame.hover.entity_id.as_deref() {
            if frame
                .world
                .entities
                .iter()
                .any(|entity| entity.id == target_id && entity.kind == "player" && entity.on_sale)
            {
                actions.push_typed(xlqy_app::ClientCommand::Vending {
                    command: xlqy_core::VendingCommand::View,
                    target_id: target_id.to_owned(),
                    slot: 0,
                    unit_price: 0,
                    advertisement: String::new(),
                });
                return None;
            }
        }
    }
    // 画面缩放: the plane offset under the cursor, then the world offset.
    let scale = logical_scale(frame.window.width(), frame.window.height());
    let screen = Vec2::new(
        cursor.x - frame.window.width() * 0.5,
        cursor.y - frame.window.height() * 0.5,
    );
    let offset = walker.view.screen_offset_to_world(scale, screen)?;
    let plane = screen / scale + Vec2::new(400.0, 300.0);
    let target = walker.display_camera() + offset;
    if left {
        // Source: a left click on the world ends the minimap pan.
        model.minimap_pan = None;
    }
    // Source KmGame::OnMouseDown acts on `m_SelObj`, the object
    // `SelectObject` picked for the cursor: the same `PtInObj` box and the
    // item -> NPC -> player order (KmObj::PtInObj also lets unpeelable
    // corpses and stealthed actors fall through to the ground).
    let unzoomed = walker.view.plane_to_unzoomed(plane);
    let nearest = crate::object_selection::hover_target_for_world(
        frame.world,
        frame.frames,
        walker.display_camera(),
        unzoomed.x,
        unzoomed.y,
    )
    .map(|entity| (entity, Vec2::new(entity.x as f32, entity.y as f32)));
    if right {
        let control = frame
            .keys
            .any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
        let selected = nearest.as_ref().map(|(entity, _)| *entity);
        // The pop-up menu is screen UI: it opens at the cursor's plane point.
        if let Some(menu) = right_click::popmenu(control, frame.world, selected, plane) {
            if let Some(entity) = selected {
                model.locked_target_id = Some(entity.id.clone());
            }
            crate::apply_ui_event(model, ui::UiEvent::PlayerMenuOpened(menu), actions);
            return None;
        }
        // Source KmGame::UseQuickSkill (GameMain.cpp:2287-2299): vending blocks
        // skill casting; jumping/casting ignores the press; running shortens
        // the path to the next waypoint without advancing the rotation cursor.
        if frame.world.on_sale {
            model.chat_notice = Some(xlqy_core::tr!("摆摊时不能使用技能").into());
            return None;
        }
        if walker.jump.is_some() || frame.casting {
            return None;
        }
        if walker.is_running() && walker.server_motion.is_none() {
            xlqy_movement::cast::stop_at_next_point(walker);
            return None;
        }
        // A skill looks through loot and corpses to the actor behind them.
        let selected = crate::object_selection::hover_skill_target_for_world(
            frame.world,
            frame.frames,
            walker.display_camera(),
            unzoomed.x,
            unzoomed.y,
        );
        let locked_target_id = model.locked_target_id.clone();
        let aim = right_click::Aim {
            hero: walker.pos,
            cursor_world: target,
            selected,
            locked_target_id: locked_target_id.as_deref(),
        };
        let (skill_id, next_cursor) = match right_click::pick_skill_slot(
            model.current_quick_skill,
            model.right_click_rr_cursor,
            frame.world,
            &aim,
        ) {
            right_click::RightClickSkillPick::Cast {
                skill_id,
                next_cursor,
                ..
            } => (skill_id, next_cursor),
            right_click::RightClickSkillPick::Refused(refusal) => {
                // blade2 KmSpc::UseSkill (KmSpc.cpp:282-317): refuse locally
                // without sending a packet; suppressed while assistant runs
                // and coalesced against the latest system line.
                let text = refusal.text();
                let duplicate = frame.world.chat_log.last().is_some_and(|line| {
                    line.channel == xlqy_core::chat_channel::SYSTEM
                        && line.from.is_empty()
                        && line.text == text
                });
                if !frame.world.assistant_running && !duplicate {
                    model.chat_notice = Some(text);
                }
                return None;
            }
            right_click::RightClickSkillPick::Empty => return None,
        };
        if let Some(entity) = selected {
            // Source GameMain.cpp:2302 + KmSpc.cpp:288-324: hovering a valid
            // actor updates `m_Spc.m_Npc`; ground items, corpses and gather/dig
            // nodes never lock onto the combat target bar.
            if xlqy_core::is_skill_lockable_actor(frame.world, &skill_id, entity) {
                model.locked_target_id = Some(entity.id.clone());
            }
        } else if let Some(locked_id) = model.locked_target_id.as_deref() {
            let still_valid = frame
                .world
                .entities
                .iter()
                .find(|entity| entity.id == locked_id)
                .is_some_and(|entity| {
                    xlqy_core::is_skill_lockable_actor(frame.world, &skill_id, entity)
                        && (entity.x - frame.world.char.x).abs() <= 400
                        && (entity.y - frame.world.char.y).abs() <= 300
                });
            if !still_valid {
                model.locked_target_id = None;
            }
        }
        model.right_click_rr_cursor = next_cursor;
        actions.push_typed(aim.command(frame.world, &skill_id));
        return None;
    }
    // Source GameMain.cpp:663-664 snaps the ground point to its cell
    // centre: X = X - X % 64 + 32, Y = Y - Y % 32 + 16.
    let cell = Vec2::new(
        (target.x / 64.0).floor() * 64.0 + 32.0,
        (target.y / 32.0).floor() * 32.0 + 16.0,
    );
    if companions::pointer(
        frame.keys,
        frame.world,
        nearest.as_ref().map(|(entity, _)| *entity),
        target,
        actions,
        walker,
    ) {
        // Source SetMousePos precedes the Shift branch for ground clicks,
        // which then resets m_Button: a marker, but no held follow.
        return nearest.is_none().then_some(GroundClick {
            cell,
            follow: false,
        });
    }
    if let Some((entity, point)) = nearest {
        model.locked_target_id = Some(entity.id.clone());
        if let Some(action) = crate::world_entity_interaction(frame.world, entity) {
            crate::interact_or_request_approach(walker, actions, action, &entity.id, point);
        } else {
            walker.pending = None;
            crate::request_walk_path(walker, target);
        }
        return None;
    }
    model.locked_target_id = None;
    // Source GameMain.cpp:728-733: "摆摊时不能行动" - a vending player's ground
    // click neither runs nor jumps (the server would reject the walk). The
    // `SetMousePos` marker (GameMain.cpp:713) already ran before that return,
    // so the click still marks the ground, with no held follow.
    if frame.world.on_sale {
        return Some(GroundClick {
            cell,
            follow: false,
        });
    }
    // Source GameMain.cpp:736-744 (强制攻击): Ctrl swings at the snapped cell
    // (`DoCommand(NPC_ATTACK)`); the server picks whatever the swing hits.
    if frame
        .keys
        .any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight])
    {
        crate::movement_sync::stop_for_action(walker);
        actions.push_typed(xlqy_app::ClientCommand::ForcedAttack {
            x: cell.x.max(0.0) as u16,
            y: cell.y.max(0.0) as u16,
        });
        return Some(GroundClick {
            cell,
            follow: false,
        });
    }
    // Source GameMain.cpp:745-751: after the Ctrl force-attack branch, Alt
    // jumps to the snapped cell (`DoCommand(NPC_JUMP)`), never runs.
    if crate::movement_sync::wants_jump(frame.keys) {
        walker.requested_jump = Some(cell);
        return Some(GroundClick {
            cell,
            follow: false,
        });
    }
    walker.pending = None;
    crate::request_walk_path(walker, cell);
    // Source: a ground click always runs; the "close windows when moving"
    // option only decides whether CloseAllWindow follows the run.
    if model.system_options[ui::SystemOption::CloseWindowsOnMove.index()] {
        let open = model
            .z_order
            .iter()
            .copied()
            // The chat popup is made to stay open while playing.
            .filter(|id| model.is_open(*id) && *id != ui::WindowId::Chat)
            .collect::<Vec<_>>();
        for window in open {
            // Closing the trade window cancels the trade (source
            // CloseAllWindow), so dispatch whatever the close emits.
            crate::apply_ui_event(model, ui::UiEvent::CloseWindow(window), actions);
        }
    }
    Some(GroundClick { cell, follow: true })
}
