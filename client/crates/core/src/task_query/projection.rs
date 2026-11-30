use crate::npc_search::SOURCE_VISIBLE_ROWS;
use crate::{UiModel, WindowId, WorldSnapshot};

#[derive(Clone, PartialEq, Debug)]
pub struct QueryRowView {
    pub npc: String,
    pub task: String,
    pub level: i64,
    pub taken: bool,
    pub selected: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct TaskQueryView {
    /// Every TaskNPC.ini slot, unfiltered (source `KmSearchTask::ShowSearch`).
    pub rows: Vec<QueryRowView>,
    pub selected: usize,
    /// First visible row of the source 20-line `KmUiListBox` (`m_LineIndex`).
    pub scroll_start: usize,
}

/// Project the 任务查询 list. The source lists every slot of every section
/// with no level, profession, map, accepted or completion filter; the
/// 280-pixel list box shows 20 lines of 14 pixels and scrolls the rest.
pub fn project_task_query(model: &UiModel, world: &WorldSnapshot) -> TaskQueryView {
    let window = model.win(WindowId::TaskQuery);
    let selected = window.map_or(0, |window| window.selected);
    let requested_scroll = window.map_or(0, |window| window.scroll.max(0.0) as usize);
    let rows: Vec<QueryRowView> = world
        .task_query
        .iter()
        .enumerate()
        .map(|(index, row)| QueryRowView {
            npc: row.npc.clone(),
            task: row.task.clone(),
            level: row.level,
            taken: row.taken,
            selected: index == selected,
        })
        .collect();
    let max_scroll = rows.len().saturating_sub(SOURCE_VISIBLE_ROWS);
    TaskQueryView {
        rows,
        selected,
        scroll_start: requested_scroll.min(max_scroll),
    }
}
