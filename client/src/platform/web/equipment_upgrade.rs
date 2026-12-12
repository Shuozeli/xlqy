//! 欧冶子 upgrade window: an inventory frame while it is open asks the server
//! for a fresh plan, so changing the craft slot updates the preview.

pub(super) fn send_refresh(world: Option<&mut xlqy_core::WorldSnapshot>) {
    let Some(world) = world else {
        return;
    };
    if let Some(step) = xlqy_core::equipment_workshop::take_ouyezi_shortcut(world) {
        let (kind, choice_id) = match step.choice_id {
            Some(id) => (xlqy_app::DialogueResponseKind::Choose, id),
            None => (xlqy_app::DialogueResponseKind::Continue, String::new()),
        };
        super::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::DialogueResponse {
                interaction_id: step.interaction_id,
                node_id: step.node_id,
                kind,
                choice_id,
                input_value: String::new(),
            },
        ));
    }
    // 每日日常 answers its 活动大使 page silently.
    if let Some(step) = xlqy_core::daily_panel::take_ambassador_step(world) {
        super::send_bytes(&xlqy_wire::encode_client_command(&step.into()));
    }
    if let Some(action) = xlqy_core::equipment_workshop::take_auto_select(world) {
        if let Ok(command) = xlqy_app::ClientCommand::try_from(action) {
            super::send_bytes(&xlqy_wire::encode_client_command(&command));
        }
    }
    if let Some(request) = world.equipment_upgrade.take_refresh() {
        super::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::EquipmentUpgrade(request),
        ));
    }
    // The 洗练 view too (equipment progression v2).
    if let Some(request) = world.equipment_refine.take_refresh() {
        super::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::EquipmentRefine(request),
        ));
    }
    if let Some(request) = world.equipment_inlay.take_refresh() {
        super::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::EquipmentInlay(request),
        ));
    }
    if let Some(request) = world.equipment_recycle.take_refresh() {
        super::send_bytes(&xlqy_wire::encode_client_command(
            &xlqy_app::ClientCommand::EquipmentRecycle(request),
        ));
    }
}
