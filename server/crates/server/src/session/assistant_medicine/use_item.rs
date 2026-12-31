use crate::assistant::medicine::ItemUse;
use anyhow::Result;
use xlqy3_shared::models::{C2sMsg, EntityState, PlayerState};

pub(super) trait Port {
    fn player(&self) -> &PlayerState;
    fn execute(&mut self, command: C2sMsg) -> impl std::future::Future<Output = Result<()>> + Send;
}

/// True means an ordinary UseItem was attempted, not accepted. This distinction
/// is intentional: source GpEquip->UseItem is void and AddUseItemStat follows it.
pub(super) async fn execute(port: &mut impl Port, request: &ItemUse) -> Result<bool> {
    if crate::social::is_feud_locked(port.player()) {
        return Ok(false);
    }
    if request.command(&port.player().inventory).is_none() {
        return Ok(false);
    }
    if crate::travel_scrolls::wants_a_stop(&request.item_name) {
        let player = port.player();
        if player.entity_state != EntityState::Stand
            || player.move_running
            || player.basic_attack_phase != super::super::BASIC_ATTACK_IDLE
        {
            let stand = C2sMsg::Stand {
                x: player.x,
                y: player.y,
                direction: player.move_direction,
                appearance_action: 0,
                contact_name: String::new(),
            };
            port.execute(stand).await?;
        }
        if port.player().is_mounted() {
            port.execute(C2sMsg::SetMount { mounted: false }).await?;
        }
    }
    let Some(command) = request.command(&port.player().inventory) else {
        return Ok(false);
    };
    port.execute(command).await?;
    Ok(true)
}
