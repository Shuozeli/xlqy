//! The world a message builds or changes.

use std::{collections::HashMap, sync::atomic::Ordering};

use crate::{FBS_CATALOGUE, FBS_WORLD, FBS_WORLD_REVISION, SESSION_INBOX};

pub fn catalogue(
    items: Vec<crate::ui::ItemDef>,
    skills: Vec<crate::ui::SkillDef>,
    visuals: HashMap<String, crate::ui::Sprite>,
    query: Vec<crate::ui::QueryRow>,
    recipes: Vec<crate::ui::CraftRecipeDef>,
) {
    crate::runtime::inbox::install_catalogue((items, skills, visuals, query, recipes));
}

pub(super) fn snapshot(mut incoming: Box<crate::ui::WorldSnapshot>) {
    if let Some(cat) = FBS_CATALOGUE.lock().unwrap().as_ref() {
        xlqy_wire::session_link::hydrate_from_catalogue(&mut incoming, cat);
    }
    let placement_baseline =
        xlqy_wire::session_link::merge_baseline(&mut FBS_WORLD.lock().unwrap(), *incoming);
    FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
    if placement_baseline {
        crate::runtime::inbox::begin_placement();
    }
    crate::runtime_send_gate::set_in_world(true);
    SESSION_INBOX
        .lock()
        .unwrap()
        .push(xlqy_app::SessionEvent::EnteredGame);
}

pub(super) fn apply_world(event: &xlqy_wire::S2cKind) -> bool {
    crate::runtime::inbox::record_npc_death(event);
    let mut ouyezi_step = None;
    let mut daily_step = None;
    let mut recycle_refresh = None;
    let changed = FBS_WORLD.lock().unwrap().as_mut().is_some_and(|world| {
        let changed = xlqy_wire::apply_s2c_to_world(world, event);
        ouyezi_step = xlqy_core::equipment_workshop::take_ouyezi_shortcut(world);
        // 每日日常 answers its 活动大使 page silently.
        daily_step = xlqy_core::daily_panel::take_ambassador_step(world);
        recycle_refresh = world.equipment_recycle.take_refresh();
        changed
    });
    if changed {
        FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
    }
    if let Some(step) = ouyezi_step {
        let (kind, choice_id) = match step.choice_id {
            Some(id) => (xlqy_app::DialogueResponseKind::Choose, id),
            None => (xlqy_app::DialogueResponseKind::Continue, String::new()),
        };
        crate::net::send_bytes(&xlqy_wire::encode_client_command(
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
        crate::net::send_bytes(&xlqy_wire::encode_client_command(&step.into()));
    }
    if let Some(req) = recycle_refresh {
        crate::net::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::EquipmentRecycle(req),
        ));
    }
    changed
}

pub(super) fn apply_without_screen_revision(event: &xlqy_wire::S2cKind) -> bool {
    let changed = FBS_WORLD
        .lock()
        .unwrap()
        .as_mut()
        .is_some_and(|world| xlqy_wire::apply_s2c_to_world(world, event));
    if changed {
        FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
    }
    changed
}
