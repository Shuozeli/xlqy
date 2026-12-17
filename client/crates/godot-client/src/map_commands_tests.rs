use super::*;
use crate::ui::{reduce, ServerAction, UiModel};

fn run(model: &mut UiModel, verb: &str, arg: &str) -> Vec<ServerAction> {
    let cmd = MobileCmd {
        verb: verb.into(),
        arg: arg.into(),
        a: 0,
        b: 0,
    };
    events(&cmd)
        .into_iter()
        .flat_map(|event| reduce(model, event))
        .collect()
}

#[test]
fn typed_coordinates_walk_to_the_place_the_label_names() {
    // Arrange
    let mut model = UiModel::default();

    // Act: typed on a Chinese keyboard.
    let actions = run(&mut model, "map_goto", "80，104");

    // Assert
    assert!(
        matches!(
            actions.as_slice(),
            [ServerAction::NavigateNpc {
                x: 10_240,
                y: 6_656,
                ..
            }]
        ),
        "{actions:?}"
    );
    assert!(model.modal.is_none());
}

#[test]
fn the_size_key_steps_through_the_three_sizes() {
    // Arrange
    let mut model = UiModel::default();
    let first = model.minimap_state;

    // Act
    let mut sizes = Vec::new();
    for _ in 0..3 {
        run(&mut model, "minimap_size", "");
        sizes.push(model.minimap_state);
    }

    // Assert
    assert_eq!(sizes.last(), Some(&first));
    sizes.sort_unstable();
    assert_eq!(sizes, [0, 1, 2]);
}

#[test]
fn the_world_map_mark_lies_on_the_picture() {
    // Act
    let mark = world_map("杭州城");

    // Assert
    assert!(mark["x"].as_f64() < mark["w"].as_f64());
    assert!(mark["y"].as_f64() < mark["h"].as_f64());
}
