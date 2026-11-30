use super::*;
use crate::{MapNpcBehavior, MapNpcPlacement, UiEvent};

fn placement(name: &str, x: i32, y: i32, behavior: MapNpcBehavior) -> MapNpcPlacement {
    MapNpcPlacement {
        name: name.into(),
        x,
        y,
        behavior,
    }
}

#[test]
fn a_task_npc_on_the_current_map_becomes_a_link_with_source_cell_text() {
    // Arrange
    let placements = [
        placement("铁铺掌柜", 3_200, 1_600, MapNpcBehavior::Friendly),
        placement("村长", 1_300, 700, MapNpcBehavior::Friendly),
    ];

    // Act
    let links = project_task_npc_links("村长", &placements);

    // Assert
    assert_eq!(
        links,
        vec![TaskNpcLink {
            name: "村长".into(),
            x: 1_300,
            y: 700,
            source_x: 10,
            source_y: 10,
        }]
    );
}

#[test]
fn every_placed_npc_of_a_multi_npc_step_gets_its_own_link() {
    // Arrange
    let placements = [
        placement("吕洞宾", 1_280, 640, MapNpcBehavior::Friendly),
        placement("何仙姑", 2_560, 1_280, MapNpcBehavior::Friendly),
    ];

    // Act
    let links = project_task_npc_links("吕洞宾、汉钟离、何仙姑", &placements);

    // Assert
    assert_eq!(
        links.iter().map(|link| link.name.as_str()).collect::<Vec<_>>(),
        ["吕洞宾", "何仙姑"]
    );
    assert_eq!((links[1].source_x, links[1].source_y), (20, 20));
}

#[test]
fn a_task_npc_missing_from_the_current_map_stays_plain_text() {
    // Arrange
    let placements = [placement("村长", 1_300, 700, MapNpcBehavior::Friendly)];

    // Act
    let links = project_task_npc_links("药店老板", &placements);

    // Assert
    assert!(links.is_empty());
}

#[test]
fn names_match_exactly_after_trimming_and_empty_names_never_link() {
    // Arrange
    let placements = [placement("村长", 1_300, 700, MapNpcBehavior::Friendly)];

    // Act
    let padded = project_task_npc_links(" 村长 ", &placements);
    let partial = project_task_npc_links("村", &placements);
    let empty = project_task_npc_links("  ", &placements);

    // Assert
    assert_eq!(padded.len(), 1);
    assert!(partial.is_empty());
    assert!(empty.is_empty());
}

#[test]
fn the_first_placement_of_any_behaviour_wins_and_negative_points_are_rejected() {
    // Arrange
    let placements = [
        placement("山贼", -5, 10, MapNpcBehavior::ActiveEnemy),
        placement("山贼", 640, 320, MapNpcBehavior::ActiveEnemy),
        placement("山贼", 900, 900, MapNpcBehavior::Friendly),
    ];

    // Act
    let links = project_task_npc_links("山贼", &placements);

    // Assert
    assert_eq!(links.len(), 1);
    assert_eq!((links[0].x, links[0].y), (640, 320));
}

#[test]
fn clicking_a_link_requests_the_shared_auto_find() {
    // Arrange
    let link = TaskNpcLink {
        name: "村长".into(),
        x: 1_300,
        y: 700,
        source_x: 10,
        source_y: 10,
    };

    // Act
    let event = link.event();

    // Assert
    assert!(matches!(
        event,
        UiEvent::AutoFindNpc { ref name, x: 1_300, y: 700 } if name == "村长"
    ));
}
