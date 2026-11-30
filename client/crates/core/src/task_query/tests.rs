use super::project_task_query;
use crate::{QueryRow, UiEvent, UiModel, WindowId, WorldSnapshot};

fn world(count: usize) -> WorldSnapshot {
    WorldSnapshot {
        task_query: (0..count)
            .map(|index| QueryRow {
                npc: format!("npc{index}"),
                task: if index == 1 {
                    String::new()
                } else {
                    format!("task{index}")
                },
                level: index as i64,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn every_source_slot_is_projected_including_blank_task_names() {
    // Arrange
    let world = world(181);

    // Act
    let view = project_task_query(&UiModel::default(), &world);

    // Assert
    assert_eq!(view.rows.len(), 181);
    assert_eq!(view.rows[1].task, "");
    assert_eq!(view.rows[180].npc, "npc180");
    assert_eq!(view.scroll_start, 0);
}

#[test]
fn scroll_reaches_the_last_page_and_clamps_past_it() {
    // Arrange
    let world = world(181);
    let mut model = UiModel::default();
    crate::reduce(&mut model, UiEvent::ScrollTaskQuery(500));

    // Act
    let view = project_task_query(&model, &world);

    // Assert: 181 rows - 20 visible lines = first visible row 161.
    assert_eq!(view.scroll_start, 161);
}

#[test]
fn selection_beyond_the_first_page_is_kept() {
    // Arrange
    let world = world(181);
    let mut model = UiModel::default();
    model.win_mut(WindowId::TaskQuery).scroll = 160.0;
    crate::reduce(&mut model, UiEvent::SelectQueryRow(175));

    // Act
    let view = project_task_query(&model, &world);

    // Assert
    assert_eq!((view.selected, view.scroll_start), (175, 160));
    assert!(view.rows[175].selected);
}
