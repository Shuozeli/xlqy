use super::{NpcCatalogue, TaskPageEvent, TaskPageModel};
use crate::{MapNpcPlacement, ServerAction};
use std::collections::HashSet;

/// MAP_INBOX is an asynchronous port. An old map response must never become
/// the destination catalogue for the newly placed player.
pub fn observe_map(
    model: &mut TaskPageModel,
    current_map: &str,
    loaded_map: &str,
    placements: &[MapNpcPlacement],
    open: bool,
) {
    model.current_map = current_map.into();
    if current_map.is_empty() || current_map != loaded_map {
        model.available = None;
        return;
    }
    let mut names = HashSet::new();
    let rows = placements
        .iter()
        // Assistant::LoadNpcList does NOT apply SearchNpc's friendly filter.
        .filter(|p| names.insert(p.name.as_str()))
        .cloned()
        .collect();
    model.available = Some(NpcCatalogue {
        map: loaded_map.into(),
        rows,
    });
    // FormShow loads only an empty list; map changes don't silently refresh it.
    if open
        && model
            .listed
            .as_ref()
            .is_none_or(|list| list.rows.is_empty())
    {
        refresh(model);
    }
}

fn refresh(model: &mut TaskPageModel) {
    if let Some(available) = model.available.clone() {
        model.list_revision = model.list_revision.wrapping_add(1);
        model.listed = Some(available);
        model.selected = None;
        model.feedback.clear();
    } else {
        model.feedback = crate::tr!("当前地图 NPC 数据尚未加载，请稍后刷新").into();
    }
}

pub fn update_tasks(model: &mut TaskPageModel, event: TaskPageEvent) -> Vec<ServerAction> {
    let (map, name, navigate) = match event {
        TaskPageEvent::Refresh => {
            refresh(model);
            return Vec::new();
        }
        TaskPageEvent::AfkStatus(status) => {
            model.afk = Some(*status);
            model.afk_pending = false;
            return Vec::new();
        }
        TaskPageEvent::Select { map, name } => (map, name, false),
        TaskPageEvent::Navigate { map, name } => (map, name, true),
    };
    let listed = model
        .listed
        .as_ref()
        .is_some_and(|list| list.map == map && list.rows.iter().any(|row| row.name == name));
    if !listed || (navigate && model.selected.as_ref() != Some(&name)) {
        model.feedback = crate::tr!("NPC 列表或选择已变化，请重新选择").into();
        return Vec::new();
    }
    if !navigate {
        model.selected = Some(name);
        model.feedback.clear();
        return Vec::new();
    }
    // SearchNpc resolves the first exact name on the CURRENT map, even when
    // the form's cached list came from a previous map. Never reuse old coords.
    let row = model
        .available
        .as_ref()
        .filter(|list| list.map == model.current_map)
        .and_then(|list| list.rows.iter().find(|row| row.name == name));
    match row {
        Some(row) if !name.trim().is_empty() && row.x >= 0 && row.y >= 0 => {
            model.feedback.clear();
            vec![ServerAction::NavigateNpc {
                name,
                x: row.x,
                y: row.y,
            }]
        }
        _ => {
            model.feedback = crate::tr!("当前地图没有您要找的NPC或者此NPC不能自动查找").into();
            Vec::new()
        }
    }
}
