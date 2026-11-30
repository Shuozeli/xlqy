//! 任务查询 rows match the original `KmSearchTask::ShowSearch` list.
//!
//! The original iterates every merged TaskNPC.ini section and lists slots
//! `1..=数量` (blank and unresolved task names included). The digest was
//! computed from `\Task\TaskNPC.ini` in the selected `task.big` with
//! KmIniFile semantics (duplicate sections merge, first key wins) as
//! `sha256("npc\ttask\tlevel" rows joined by "\n")`.

use sha2::{Digest, Sha256};

use super::*;

const ORIGINAL_ROW_COUNT: usize = 181;
const ORIGINAL_ROWS_SHA256: &str =
    "a9a5a3cf1fac2ebae3e27a1ed199a8d25ac93ff75b1b964cef58be12d0561c1c";

fn production_rows() -> Vec<TaskQueryRow> {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    TaskIrCatalogue::load(&data)
        .expect("task IR")
        .query_rows()
        .to_vec()
}

#[test]
fn task_query_rows_equal_the_original_search_task_list() {
    // Arrange
    let rows = production_rows();

    // Act
    let joined = rows
        .iter()
        .map(|row| format!("{}\t{}\t{}", row.npc, row.task_id, row.level))
        .collect::<Vec<_>>()
        .join("\n");
    let digest = Sha256::digest(joined.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();

    // Assert
    assert_eq!(rows.len(), ORIGINAL_ROW_COUNT);
    assert_eq!(digest, ORIGINAL_ROWS_SHA256);
}

#[test]
fn task_query_lists_blank_and_unresolved_source_slots() {
    // Arrange
    let rows = production_rows();

    // Act
    let find = |npc: &str, task: &str| {
        rows.iter()
            .find(|row| row.npc == npc && row.task_id == task)
            .map(|row| row.level)
    };

    // Assert
    assert_eq!(find("彩霞", ""), Some(1));
    assert_eq!(find("故事老人", "主线任务"), Some(1));
    // The duplicate [公子禹] section merges; its first 任务1 wins.
    assert_eq!(find("公子禹", "护院猛兽"), Some(52));
    assert_eq!(find("公子禹", "豹之报"), None);
}
