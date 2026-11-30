use super::TaskPageModel;
use crate::WorldSnapshot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskRowView {
    pub name: String,
    pub level: i64,
    pub npc: String,
    pub completed: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskPageView {
    pub list_revision: u64,
    pub rows: Vec<TaskRowView>,
    pub listed_map: String,
    pub npc_names: Vec<String>,
    pub selected: Option<String>,
    pub feedback: String,
    pub can_refresh: bool,
}

pub fn project_tasks(model: &TaskPageModel, world: &WorldSnapshot) -> TaskPageView {
    TaskPageView {
        list_revision: model.list_revision,
        // Server query_rows is the validated, ordered TaskNPC.ini catalogue.
        // Do not filter by level, taken flag, visible quests, or completion.
        rows: world
            .task_query
            .iter()
            .map(|row| TaskRowView {
                name: row.task.clone(),
                level: row.level,
                npc: row.npc.clone(),
                completed: world
                    .task_completion_counts
                    .as_ref()
                    .map(|counts| counts.get(&row.task).copied().unwrap_or(0)),
            })
            .collect(),
        listed_map: model
            .listed
            .as_ref()
            .map(|v| v.map.clone())
            .unwrap_or_default(),
        npc_names: model
            .listed
            .as_ref()
            .map(|v| v.rows.iter().map(|r| r.name.clone()).collect())
            .unwrap_or_default(),
        selected: model.selected.clone(),
        feedback: model.feedback.clone(),
        can_refresh: model.available.is_some(),
    }
}
