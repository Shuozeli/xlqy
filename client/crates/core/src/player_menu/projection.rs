use super::{PlayerMenu, PlayerMenuAction, PlayerMenuSource};
use crate::WorldSnapshot;

/// Items shown for `menu`, top to bottom.
///
/// World: the source PopMenu order 组队/交易/好友/私聊/属性/装备/帮派/资料
/// (属性/装备 work on any player on the same map, as SeeState/SeeEquip
/// do), then 申请; 交易 needs
/// the player's nearby-list row. Team HUD: the own row can only leave; a
/// leader can also kick or hand over leadership.
pub fn player_menu_actions(world: &WorldSnapshot, menu: &PlayerMenu) -> Vec<PlayerMenuAction> {
    use PlayerMenuAction::*;
    match menu.source {
        PlayerMenuSource::World { nearby_index, .. } => {
            let mut actions = vec![Team];
            if nearby_index.is_some() {
                actions.push(Trade);
            }
            actions.extend([
                Friend, Whisper, Attributes, Equipment, Guild, Profile, Apply,
            ]);
            actions
        }
        PlayerMenuSource::TeamHud { .. } if menu.name == world.char.name => vec![Leave],
        PlayerMenuSource::TeamHud { .. } => {
            let mut actions = vec![Whisper];
            if world.team.is_leader {
                actions.extend([Kick, Transfer]);
            }
            actions.push(Leave);
            actions
        }
    }
}
