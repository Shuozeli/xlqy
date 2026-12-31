use super::Observation;
use crate::assistant::{source_distance_in_range, source_npcs::in_source_npc_list};
use xlqy3_shared::models::{EntityState, NpcInstance, PlayerState};

/// GetBossNpc uses raw source class and isometric distance only. In particular,
/// a passive or dead map NPC can match; a player's companion cannot.
pub(crate) fn observe<'a>(
    player: &PlayerState,
    npcs: impl IntoIterator<Item = &'a NpcInstance>,
    running: bool,
) -> Observation {
    let mut result = Observation {
        running,
        dead: player.dead,
        casting_or_gathering: matches!(
            player.entity_state,
            EntityState::Magic | EntityState::Gather | EntityState::Dig
        ) || player.pending_skill_cast.is_some()
            || player.pending_resource_action.is_some(),
        moving: matches!(
            player.entity_state,
            EntityState::Run | EntityState::MountedRun
        ),
        ..Default::default()
    };
    for npc in npcs.into_iter().filter(|npc| in_source_npc_list(npc)) {
        for index in 0..4 {
            if usize::from(npc.template.source_class) > index {
                result.within_700[index] |=
                    source_distance_in_range(player.x, player.y, npc.x, npc.y, 700);
                result.within_800[index] |=
                    source_distance_in_range(player.x, player.y, npc.x, npc.y, 800);
            }
        }
    }
    result
}
