use xlqy3_shared::models::{C2sMsg, EntityState, PlayerState, S2cMsg};

/// The original client predicted its own DoSit/DoStand and the map broadcast
/// excludes its owner. A server-driven assistant has no such local input.
/// Echo only an actual post-transaction pose, without changing that broadcast
/// contract or deriving animation from the assistant's decision phase.
pub(in crate::session) enum OwnerPose {
    Sit,
    Stand {
        appearance_action: u8,
        contact_name: String,
    },
}

impl OwnerPose {
    pub(in crate::session) fn for_command(command: &C2sMsg) -> Option<Self> {
        match command {
            C2sMsg::Sit => Some(Self::Sit),
            C2sMsg::Stand {
                appearance_action,
                contact_name,
                ..
            } => Some(Self::Stand {
                appearance_action: *appearance_action,
                contact_name: contact_name.clone(),
            }),
            _ => None,
        }
    }

    pub(in crate::session) fn confirmed(self, player: &PlayerState) -> Option<S2cMsg> {
        if player.actor.dead || player.motion.move_running {
            return None;
        }
        let id = crate::world::player_entity_id(&player.name);
        match self {
            Self::Sit if player.actor.entity_state == EntityState::Sit => {
                Some(S2cMsg::PlayerSit { id })
            }
            Self::Stand {
                appearance_action,
                contact_name,
            } if player.actor.entity_state == EntityState::Stand => Some(S2cMsg::PlayerStand {
                id,
                x: player.location.x,
                y: player.location.y,
                direction: player.location.move_direction,
                appearance_action,
                contact_name,
            }),
            _ => None,
        }
    }
}
