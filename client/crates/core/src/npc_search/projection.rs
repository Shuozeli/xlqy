use std::collections::HashSet;

use crate::{MapNpcBehavior, MapNpcPlacement, UiModel, WindowId};

pub const SOURCE_VISIBLE_ROWS: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NpcSearchRowView {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub source_x: i32,
    pub source_y: i32,
    pub selected: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NpcSearchView {
    pub rows: Vec<NpcSearchRowView>,
    pub selected: usize,
    pub scroll_start: usize,
}

/// Project the source `KmSearchNpc::ShowSearch` list from the complete static
/// map declaration. Friendly rows retain source order and duplicate names use
/// the first placement, exactly as the original list box does.
pub fn project_npc_search(model: &UiModel, placements: &[MapNpcPlacement]) -> NpcSearchView {
    let window = model.win(WindowId::NpcSearch);
    let requested_selected = window.map_or(0, |window| window.selected);
    let requested_scroll = window.map_or(0, |window| window.scroll.max(0.0) as usize);
    let mut names = HashSet::new();
    let mut rows = placements
        .iter()
        .filter(|placement| placement.behavior == MapNpcBehavior::Friendly)
        .filter(|placement| names.insert(placement.name.clone()))
        .map(|placement| NpcSearchRowView {
            name: placement.name.clone(),
            x: placement.x,
            y: placement.y,
            source_x: placement.x / 128,
            source_y: placement.y / 64,
            selected: false,
        })
        .collect::<Vec<_>>();
    let selected = requested_selected.min(rows.len().saturating_sub(1));
    if let Some(row) = rows.get_mut(selected) {
        row.selected = true;
    }
    let max_scroll = rows.len().saturating_sub(SOURCE_VISIBLE_ROWS);
    NpcSearchView {
        rows,
        selected,
        scroll_start: requested_scroll.min(max_scroll),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placement(name: &str, x: i32, y: i32, behavior: MapNpcBehavior) -> MapNpcPlacement {
        MapNpcPlacement {
            name: name.into(),
            x,
            y,
            behavior,
        }
    }

    #[test]
    fn source_projection_filters_enemies_and_keeps_first_exact_name() {
        let placements = [
            placement("铁铺掌柜", 6587, 8428, MapNpcBehavior::Friendly),
            placement("山鸡", 1, 2, MapNpcBehavior::PassiveEnemy),
            placement("铁铺掌柜", 9999, 9999, MapNpcBehavior::Friendly),
            placement("东施", 4117, 9630, MapNpcBehavior::Friendly),
        ];
        let view = project_npc_search(&UiModel::default(), &placements);
        assert_eq!(view.rows.len(), 2);
        assert_eq!(view.rows[0].name, "铁铺掌柜");
        assert_eq!((view.rows[0].source_x, view.rows[0].source_y), (51, 131));
        assert_eq!(view.rows[1].name, "东施");
    }

    #[test]
    fn selection_and_scroll_fail_closed_to_available_rows() {
        let placements = (0..25)
            .map(|index| {
                placement(
                    &format!("NPC{index}"),
                    index * 128,
                    index * 64,
                    MapNpcBehavior::Friendly,
                )
            })
            .collect::<Vec<_>>();
        let mut model = UiModel::default();
        let window = model.windows.entry(WindowId::NpcSearch).or_default();
        window.selected = 99;
        window.scroll = 99.0;
        let view = project_npc_search(&model, &placements);
        assert_eq!((view.selected, view.scroll_start), (24, 5));
        assert!(view.rows[24].selected);
    }
}
