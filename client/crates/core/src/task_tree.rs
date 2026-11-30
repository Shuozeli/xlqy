//! Task-log tree rows (source `KmTaskLog::Update`, TaskLog.cpp:143-205).
//!
//! Under 未完成任务 / 已完成任务 each task adds its `[层次]` parents, then its
//! 类型 node, reusing an existing child of the same label (`FindItem` within
//! the parent). Children keep their first-insertion order, so one 类型
//! appears once per parent however its tasks interleave with other types.

use crate::QuestView;

/// One visible row below a status group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskTreeRow {
    /// A `[层次]` or 类型 node. `depth` 0 is directly under the group.
    Node {
        depth: usize,
        label: String,
        /// Index of the first quest under this node (stable widget id).
        first_index: usize,
    },
    /// A task (index into the quest list) under its 类型 node.
    Quest { depth: usize, index: usize },
}

#[derive(Default)]
struct Node {
    label: String,
    first_index: usize,
    children: Vec<Child>,
}

enum Child {
    Node(Node),
    Quest(usize),
}

impl Node {
    fn child(&mut self, label: &str, first_index: usize) -> &mut Node {
        let position = self
            .children
            .iter()
            .position(|child| matches!(child, Child::Node(node) if node.label == label));
        let position = position.unwrap_or_else(|| {
            self.children.push(Child::Node(Node {
                label: label.to_owned(),
                first_index,
                children: Vec::new(),
            }));
            self.children.len() - 1
        });
        match &mut self.children[position] {
            Child::Node(node) => node,
            Child::Quest(_) => unreachable!("position selects a node"),
        }
    }

    fn flatten(&self, depth: usize, rows: &mut Vec<TaskTreeRow>) {
        for child in &self.children {
            match child {
                Child::Node(node) => {
                    rows.push(TaskTreeRow::Node {
                        depth,
                        label: node.label.clone(),
                        first_index: node.first_index,
                    });
                    node.flatten(depth + 1, rows);
                }
                Child::Quest(index) => rows.push(TaskTreeRow::Quest {
                    depth,
                    index: *index,
                }),
            }
        }
    }
}

/// `剩余时间：N 秒` after `elapsed` local seconds since the snapshot value
/// `remaining`, never below zero.
pub fn task_timer_seconds_left(remaining: i64, elapsed: f64) -> i64 {
    (remaining - elapsed.max(0.0).floor() as i64).max(0)
}

/// Rows of one status group (the quests `in_group` accepts), in source order.
pub fn task_tree_rows(
    quests: &[QuestView],
    in_group: impl Fn(&QuestView) -> bool,
) -> Vec<TaskTreeRow> {
    let mut root = Node::default();
    for (index, quest) in quests
        .iter()
        .enumerate()
        .filter(|(_, quest)| in_group(quest))
    {
        let category = if quest.category.is_empty() {
            crate::tr!("其它任务")
        } else {
            quest.category.as_str()
        };
        let mut node = &mut root;
        for level in quest.hierarchy.iter().filter(|level| !level.is_empty()) {
            node = node.child(level, index);
        }
        node.child(category, index)
            .children
            .push(Child::Quest(index));
    }
    let mut rows = Vec::new();
    root.flatten(0, &mut rows);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quest(title: &str, category: &str, hierarchy: &[&str], status: &str) -> QuestView {
        QuestView {
            title: title.into(),
            status: status.into(),
            category: category.into(),
            hierarchy: hierarchy.iter().map(|level| (*level).to_string()).collect(),
            selected: false,
        }
    }

    #[test]
    fn hierarchy_levels_nest_above_the_type_node() {
        // Arrange
        let quests = [quest("一往情深", "【佳偶天成】", &["【结缘篇】"], "进行中")];

        // Act
        let rows = task_tree_rows(&quests, |_| true);

        // Assert
        assert_eq!(
            rows,
            vec![
                TaskTreeRow::Node {
                    depth: 0,
                    label: "【结缘篇】".into(),
                    first_index: 0
                },
                TaskTreeRow::Node {
                    depth: 1,
                    label: "【佳偶天成】".into(),
                    first_index: 0
                },
                TaskTreeRow::Quest { depth: 2, index: 0 },
            ]
        );
    }

    #[test]
    fn one_type_is_merged_however_its_tasks_interleave() {
        // Arrange
        let quests = [
            quest("甲", "新手任务", &[], "进行中"),
            quest("乙", "特殊任务", &[], "进行中"),
            quest("丙", "新手任务", &[], "进行中"),
        ];

        // Act
        let rows = task_tree_rows(&quests, |_| true);

        // Assert
        assert_eq!(
            rows,
            vec![
                TaskTreeRow::Node {
                    depth: 0,
                    label: "新手任务".into(),
                    first_index: 0
                },
                TaskTreeRow::Quest { depth: 1, index: 0 },
                TaskTreeRow::Quest { depth: 1, index: 2 },
                TaskTreeRow::Node {
                    depth: 0,
                    label: "特殊任务".into(),
                    first_index: 1
                },
                TaskTreeRow::Quest { depth: 1, index: 1 },
            ]
        );
    }

    #[test]
    fn task_timer_counts_down_and_stops_at_zero() {
        // Arrange
        let remaining = 900;

        // Act
        let shown =
            [0.0, 1.9, 899.5, 1_000.0].map(|elapsed| task_timer_seconds_left(remaining, elapsed));

        // Assert
        assert_eq!(shown, [900, 899, 1, 0]);
    }

    #[test]
    fn finished_tasks_build_their_own_group() {
        // Arrange
        let quests = [
            quest("甲", "新手任务", &[], "已完成"),
            quest("乙", "新手任务", &[], "进行中"),
        ];

        // Act
        let rows = task_tree_rows(&quests, |quest| quest.status == "已完成");

        // Assert
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1], TaskTreeRow::Quest { depth: 1, index: 0 });
    }
}
