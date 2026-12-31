//! Walking to an NPC from a list.

use super::*;

/// SmallMap.cpp OnInput0Ok: "x,y" auto-moves to that source cell; any
/// other text of at least two bytes is an exact current-map NPC name.
pub(super) fn locate_npc(model: &mut UiModel, value: &str, out: &mut Vec<ServerAction>) {
    let value = crate::truncate_source_bytes(value, NPC_LOCATE_MAX_BYTES);
    if crate::source_byte_len(value) < 2 {
        return;
    }
    if let Some((x, y)) = value.split_once(',') {
        out.push(ServerAction::NavigateNpc {
            name: String::new(),
            x: source_atoi(x).saturating_mul(128),
            y: source_atoi(y).saturating_mul(64),
        });
        return;
    }
    match model
        .npc_locate_targets
        .iter()
        .find(|npc| npc.name == value)
    {
        Some(npc) => out.push(ServerAction::NavigateNpc {
            name: npc.name.clone(),
            x: npc.x,
            y: npc.y,
        }),
        None => {
            // SmallMap.cpp:620-623 opens a message box (GpGame->ShowMessage).
            model.modal = Some(Modal::Notice {
                owner: ModalOwner::Shared,
                msg: crate::tr!("当前地图没有您要找的NPC或者此NPC不能自动查找").into(),
            });
        }
    }
}
