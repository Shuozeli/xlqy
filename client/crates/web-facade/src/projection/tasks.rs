//! 任务 page: the task log (title, status, current step, NPCs, objectives
//! with progress, rewards) and 任务查询 (who offers which task at which
//! level), from the authoritative `S2cTaskSnapshot` and login catalogue.
//!
//! Identity names (task titles, NPC names, objective targets) stay Chinese
//! on the wire and are shown through the session's name table; the step,
//! description and reward texts arrive localized from the server. One flat,
//! read-only class (parallel arrays) keeps the wasm-bindgen glue small.

use xlqy_core::i18n::DisplayNames;
use xlqy_core::world::{Quest, QuestObj, WorldSnapshot};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

/// The source TaskLog status of a finished task (`task_status_label(5)`).
const DONE: &str = "已完成";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct TaskLogView {
    /// Finished tasks in the log (完成任务 n / total).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub done: u32,
    /// One entry per task, unfinished first (parallel arrays).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub titles: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub statuses: Vec<String>,
    /// 1 when the task is finished.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub finished: Vec<u8>,
    /// Task type / chapter.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub categories: Vec<String>,
    /// NPCs of the current step.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub npcs: Vec<String>,
    /// What to do next (requirement, or the failure reason).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub steps: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub descriptions: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub rewards: Vec<String>,
    /// Objective lines (`击败 野狼 3/10`), one task's lines joined by `\n`.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub objectives: Vec<String>,
    /// 任务查询 rows: NPC, task, level, already taken (parallel arrays).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub query_npcs: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub query_tasks: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub query_levels: Vec<u32>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub query_taken: Vec<u8>,
}

/// The verb of an objective kind code (`task_objective_kind_label`).
fn verb(kind: &str) -> &'static str {
    match kind {
        "talk" => xlqy_core::tr!("对话"),
        "item" => xlqy_core::tr!("收集"),
        "kill" => xlqy_core::tr!("击败"),
        "travel" => xlqy_core::tr!("前往"),
        "interact" => xlqy_core::tr!("调查"),
        "gather" => xlqy_core::tr!("采集"),
        "timer" => xlqy_core::tr!("等待"),
        "escort" => xlqy_core::tr!("护送"),
        "party" => xlqy_core::tr!("组队"),
        _ => xlqy_core::tr!("完成"),
    }
}

fn objective(objective: &QuestObj, names: &DisplayNames) -> String {
    let target = names.display(&objective.target);
    let line = format!(
        "{} {target} {}/{}",
        verb(&objective.kind),
        objective.progress,
        objective.required
    );
    line.trim().to_owned()
}

/// `a、b` (the record's NPC list) with each name shown for this session.
fn npc_list(npcs: &str, names: &DisplayNames) -> String {
    // The source list separator is Chinese punctuation.
    let separator = match xlqy_core::i18n::ui_locale() {
        xlqy_core::i18n::Locale::ZhCn => "、",
        _ => ", ",
    };
    npcs.split('、')
        .filter(|name| !name.is_empty())
        .map(|name| names.display(name))
        .collect::<Vec<_>>()
        .join(separator)
}

fn finished(quest: &Quest) -> bool {
    quest.status == DONE
}

pub fn project_tasks(world: &WorldSnapshot, names: &DisplayNames) -> TaskLogView {
    let mut quests: Vec<&Quest> = world.quests.iter().collect();
    // Unfinished first (the source TaskLog tree), log order within a group.
    quests.sort_by_key(|quest| finished(quest));
    let mut view = TaskLogView {
        done: quests.iter().filter(|quest| finished(quest)).count() as u32,
        ..TaskLogView::default()
    };
    for quest in quests {
        view.titles.push(names.display(&quest.title).to_owned());
        view.statuses
            .push(xlqy_core::i18n::tr_ui(&quest.status).to_owned());
        view.finished.push(u8::from(finished(quest)));
        view.categories.push(quest.category.clone());
        view.npcs.push(npc_list(&quest.npc, names));
        view.steps.push(quest.text.clone());
        view.descriptions.push(quest.description.clone());
        view.rewards.push(quest.reward_text.clone());
        view.objectives.push(
            quest
                .objectives
                .iter()
                .map(|line| objective(line, names))
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    for row in &world.task_query {
        view.query_npcs.push(names.display(&row.npc).to_owned());
        view.query_tasks.push(names.display(&row.task).to_owned());
        view.query_levels
            .push(u32::try_from(row.level.max(0)).unwrap_or(u32::MAX));
        view.query_taken.push(u8::from(row.taken));
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlqy_core::i18n::{with_ui_locale, Locale};
    use xlqy_core::world::QueryRow;

    fn quest(title: &str, status: &str) -> Quest {
        Quest {
            id: title.into(),
            title: title.into(),
            status: status.into(),
            text: "去杭州找韩闯".into(),
            npc: "陈老汉、韩闯".into(),
            reward_text: "经验：100".into(),
            objectives: vec![QuestObj {
                kind: "kill".into(),
                target: "野狼".into(),
                progress: 3,
                required: 10,
                complete: false,
            }],
            ..Quest::default()
        }
    }

    fn world() -> WorldSnapshot {
        WorldSnapshot {
            quests: vec![quest("除妖", DONE), quest("寻人", "进行中")],
            task_query: vec![QueryRow {
                npc: "陈老汉".into(),
                task: "除妖".into(),
                level: 5,
                taken: true,
                destinations: Vec::new(),
            }],
            ..WorldSnapshot::default()
        }
    }

    fn english_names() -> DisplayNames {
        DisplayNames::from_pairs([
            ("寻人".to_owned(), "The Search".to_owned()),
            ("陈老汉".to_owned(), "Old Chen".to_owned()),
            ("野狼".to_owned(), "Wild Wolf".to_owned()),
        ])
    }

    #[test]
    fn chinese_task_log_lists_unfinished_tasks_first_with_source_text() {
        // Arrange
        let world = world();

        // Act
        let view = with_ui_locale(Locale::ZhCn, || {
            project_tasks(&world, &DisplayNames::default())
        });

        // Assert
        assert_eq!(view.done, 1);
        assert_eq!(view.titles, ["寻人", "除妖"]);
        assert_eq!(view.finished, [0, 1]);
        assert_eq!(view.npcs[0], "陈老汉、韩闯");
        assert_eq!(view.steps[0], "去杭州找韩闯");
        assert_eq!(view.objectives[0], "击败 野狼 3/10");
        assert_eq!(view.query_npcs, ["陈老汉"]);
        assert_eq!(view.query_levels, [5]);
        assert_eq!(view.query_taken, [1]);
    }

    #[test]
    fn english_task_log_shows_names_through_the_name_table() {
        // Arrange
        let world = world();
        let names = english_names();

        // Act
        let view = with_ui_locale(Locale::En, || project_tasks(&world, &names));

        // Assert
        assert_eq!(view.titles[0], "The Search");
        assert!(view.npcs[0].starts_with("Old Chen"), "{}", view.npcs[0]);
        assert!(!view.npcs[0].contains('、'), "{}", view.npcs[0]);
        assert!(
            view.objectives[0].contains("Wild Wolf 3/10"),
            "{}",
            view.objectives[0]
        );
        assert!(
            !xlqy_core::i18n::text::contains_cjk(&view.statuses[0]),
            "{}",
            view.statuses[0]
        );
        assert_eq!(view.query_npcs, ["Old Chen"]);
        assert_eq!(view.titles[1], "除妖", "an untranslated name stays Chinese");
    }

    #[test]
    fn an_activity_task_is_listed_with_its_live_objective() {
        // Arrange: a 每日委托 accepted at the 活动大使.
        let world = WorldSnapshot {
            quests: vec![Quest {
                id: "activity:commission/kill/仙霞岭/野狗".into(),
                title: "每日委托：击败野狗".into(),
                status: "进行中".into(),
                text: "到仙霞岭击败野狗，共30只".into(),
                category: "活动任务".into(),
                npc: "活动大使".into(),
                reward_text: "元神×30、铜钱×10000".into(),
                objectives: vec![QuestObj {
                    kind: "kill".into(),
                    target: "野狗".into(),
                    progress: 1,
                    required: 30,
                    complete: false,
                }],
                activity: true,
                location: "仙霞岭".into(),
                ..Quest::default()
            }],
            ..WorldSnapshot::default()
        };

        // Act
        let view = with_ui_locale(Locale::ZhCn, || {
            project_tasks(&world, &DisplayNames::default())
        });

        // Assert
        assert_eq!(view.titles, ["每日委托：击败野狗"]);
        assert_eq!(view.categories, ["活动任务"]);
        assert_eq!(view.finished, [0]);
        assert_eq!(view.npcs, ["活动大使"]);
        assert_eq!(view.objectives, ["击败 野狗 1/30"]);
        assert_eq!(view.rewards, ["元神×30、铜钱×10000"]);
    }
}
