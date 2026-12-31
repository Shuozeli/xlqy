use crate::world::SessionVisibility;
use anyhow::Result;
use xlqy3_shared::models::{C2sMsg, EntityState, PlayerState};

/// Read the authoritative result after every ordinary command. A successful
/// transport alone does not mean Stand or SetMount was accepted.
pub(in crate::session) trait Port {
    fn player(&self) -> &PlayerState;
    fn execute(&mut self, command: C2sMsg) -> impl std::future::Future<Output = Result<()>> + Send;
    /// What the client has.
    fn visibility(&self) -> Option<&SessionVisibility> {
        None
    }
}

pub(in crate::session) async fn prepare(port: &mut impl Port) -> Result<bool> {
    let player = port.player();
    if player.dead
        || player.is_body_transformed()
        || player.pending_skill_cast.is_some()
        || player.skill_release_tail.is_some()
        || player.pending_resource_action.is_some()
        || player.pending_craft.is_some()
        || player.pending_item_use.is_some()
    {
        return Ok(false);
    }
    // Source GetDownMount calls DoStand before asking to get off the mount.
    // In particular, cancelling a navigation plan alone only emits its stop
    // message; the ordinary Stand command must stop authoritative movement.
    if player.entity_state != EntityState::Stand
        || player.move_running
        || player.basic_attack_phase != super::super::BASIC_ATTACK_IDLE
    {
        let command = C2sMsg::Stand {
            x: player.x,
            y: player.y,
            direction: player.move_direction,
            appearance_action: 0,
            contact_name: String::new(),
        };
        port.execute(command).await?;
    }
    let player = port.player();
    if player.dead
        || player.entity_state != EntityState::Stand
        || player.move_running
        || player.basic_attack_phase != super::super::BASIC_ATTACK_IDLE
    {
        return Ok(false);
    }
    if player.is_mounted() {
        port.execute(C2sMsg::SetMount { mounted: false }).await?;
    }
    let player = port.player();
    Ok(is_ready(player))
}

pub(crate) fn is_ready(player: &PlayerState) -> bool {
    !player.dead
        && !player.is_mounted()
        && !player.is_body_transformed()
        && player.pending_skill_cast.is_none()
        && player.skill_release_tail.is_none()
        && player.pending_resource_action.is_none()
        && player.pending_craft.is_none()
        && player.pending_item_use.is_none()
        && !player.move_running
        && player.entity_state == EntityState::Stand
        && player.basic_attack_phase == super::super::BASIC_ATTACK_IDLE
}
