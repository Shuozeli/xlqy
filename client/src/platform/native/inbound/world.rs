use std::sync::atomic::{AtomicBool, Ordering};

use crate::{FBS_CATALOGUE, FBS_WORLD, FBS_WORLD_REVISION, SESSION_INBOX, UI_INBOX};

/// This connection has not delivered its first world yet. That world always
/// places the player, also after a reconnect that kept the last picture.
static AWAITING_WORLD: AtomicBool = AtomicBool::new(true);

pub(super) fn expect_first_world() {
    AWAITING_WORLD.store(true, Ordering::Release);
}

pub(in crate::net) fn entered_world() -> bool {
    !AWAITING_WORLD.load(Ordering::Acquire)
}

pub(super) fn catalogue(
    items: Vec<crate::ui::ItemDef>,
    skills: Vec<crate::ui::SkillDef>,
    visuals: std::collections::HashMap<String, crate::ui::Sprite>,
    query: Vec<crate::ui::QueryRow>,
    recipes: Vec<crate::ui::CraftRecipeDef>,
) {
    crate::runtime::inbox::install_catalogue((items, skills, visuals, query, recipes));
}

pub(super) fn snapshot(mut incoming: Box<crate::ui::WorldSnapshot>) {
    if let Some(catalogue) = FBS_CATALOGUE.lock().unwrap().as_ref() {
        xlqy_wire::session_link::hydrate_from_catalogue(&mut incoming, catalogue);
    }
    let first_world = AWAITING_WORLD.swap(false, Ordering::AcqRel);
    let placement_baseline =
        xlqy_wire::session_link::merge_baseline(&mut FBS_WORLD.lock().unwrap(), *incoming)
            || first_world;
    FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
    if placement_baseline {
        crate::runtime::inbox::begin_placement();
    }
    // The server put this connection in the world (see `runtime::send_gate`).
    crate::runtime::send_gate::set_in_world(true);
    SESSION_INBOX
        .lock()
        .unwrap()
        .push(xlqy_app::SessionEvent::EnteredGame);
}

pub(super) fn apply(event: &xlqy_wire::S2cKind) -> bool {
    crate::runtime::inbox::record_npc_death(event);
    crate::craft_preparation::enqueue_from_s2c(event);
    let mut ouyezi_step = None;
    let mut daily_step = None;
    let mut auto_select = None;
    let mut refresh = None;
    let mut refine_refresh = None;
    let mut inlay_refresh = None;
    let mut recycle_refresh = None;
    let changed = FBS_WORLD.lock().unwrap().as_mut().is_some_and(|world| {
        let changed = xlqy_wire::apply_s2c_to_world(world, event);
        ouyezi_step = xlqy_core::equipment_workshop::take_ouyezi_shortcut(world);
        // 每日日常 answers its 活动大使 page silently.
        daily_step = xlqy_core::daily_panel::take_ambassador_step(world);
        auto_select = xlqy_core::equipment_workshop::take_auto_select(world);
        refresh = world.equipment_upgrade.take_refresh();
        refine_refresh = world.equipment_refine.take_refresh();
        inlay_refresh = world.equipment_inlay.take_refresh();
        recycle_refresh = world.equipment_recycle.take_refresh();
        changed
    });
    if changed && shows_on_screen(event) {
        FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
    }
    if changed {
        open_windows(event);
    }
    if let Some(step) = ouyezi_step {
        let (kind, choice_id) = match step.choice_id {
            Some(id) => (xlqy_app::DialogueResponseKind::Choose, id),
            None => (xlqy_app::DialogueResponseKind::Continue, String::new()),
        };
        super::super::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::DialogueResponse {
                interaction_id: step.interaction_id,
                node_id: step.node_id,
                kind,
                choice_id,
                input_value: String::new(),
            },
        ));
    }
    if let Some(step) = daily_step {
        super::super::send_bytes(&xlqy_wire::encode_client_command(&step.into()));
    }
    if let Some(action) = auto_select {
        if let Ok(command) = xlqy_app::ClientCommand::try_from(action) {
            super::super::send_bytes(&xlqy_wire::encode_client_command(&command));
        }
    }
    // An inventory frame while the 欧冶子 window is open asks for a fresh plan.
    if let Some(request) = refresh {
        super::super::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::EquipmentUpgrade(request),
        ));
    }
    // The 洗练 view too (equipment progression v2).
    if let Some(request) = refine_refresh {
        super::super::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::EquipmentRefine(request),
        ));
    }
    if let Some(request) = inlay_refresh {
        super::super::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::EquipmentInlay(request),
        ));
    }
    if let Some(request) = recycle_refresh {
        super::super::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::EquipmentRecycle(request),
        ));
    }
    changed
}

/// Frequent actor updates change no window, so they do not rebuild the
/// screen (the browser build's rule).
fn shows_on_screen(event: &xlqy_wire::S2cKind) -> bool {
    !matches!(
        event,
        xlqy_wire::S2cKind::NpcUpdate { .. }
            | xlqy_wire::S2cKind::EntityMovement(_)
            | xlqy_wire::S2cKind::PlayerJump(_)
    )
}

/// Answers that open their window.
fn open_windows(event: &xlqy_wire::S2cKind) {
    match event {
        xlqy_wire::S2cKind::ShopList(shop) => crate::shop_windows::receive(shop),
        xlqy_wire::S2cKind::VendingView(_) => {
            UI_INBOX.lock().unwrap().push("open:VendingBuyer".into());
        }
        xlqy_wire::S2cKind::VendingWords(_) => {
            UI_INBOX.lock().unwrap().push("open:VendingMessages".into());
        }
        _ => {}
    }
}

/// Movement is consumed by the actor transport, not a screen-space UI
/// projection. Keep its world state current without invalidating every UI
/// panel on each Run/Stand packet (matching the browser receive path).
pub(super) fn apply_without_screen_revision(event: &xlqy_wire::S2cKind) -> bool {
    FBS_WORLD
        .lock()
        .unwrap()
        .as_mut()
        .is_some_and(|world| xlqy_wire::apply_s2c_to_world(world, event))
}
