//! ! / ? marks from the server frame into the NPC lists.

use super::*;
use crate::testing::map_digest;

fn marks(map: &str, rows: &[(&str, p::NpcTaskMarkKind)]) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let rows: Vec<_> = rows
        .iter()
        .map(|(name, kind)| {
            let name = b.create_string(name);
            p::NpcTaskMark::create(
                &mut b,
                &p::NpcTaskMarkArgs {
                    name: Some(name),
                    kind: *kind,
                },
            )
        })
        .collect();
    let rows = b.create_vector(&rows);
    let map_id = b.create_string(map);
    let body = p::S2cNpcTaskMarks::create(
        &mut b,
        &p::S2cNpcTaskMarksArgs {
            map_id: Some(map_id),
            marks: Some(rows),
        },
    );
    crate::testing::finish(b, p::AnyS2c::S2cNpcTaskMarks, body.as_union_value())
}

#[test]
fn offer_mark_shows_an_exclamation_next_to_the_npc_in_both_lists() {
    // Arrange
    let mut client = in_world(&[NPC], &[]);
    client.on_map_digest(&map_digest(MAP, &[NPC]));

    // Act
    client.on_message(&marks(MAP, &[("药店老板", p::NpcTaskMarkKind::Offer)]));

    // Assert
    let view = crate::projection::project_app(&client).play.unwrap();
    assert_eq!(view.navigation.map_npcs[0].mark, "!");
    assert_eq!(view.navigation.nearby[0].mark, "!");
}

#[test]
fn question_mark_shows_a_question_mark() {
    // Arrange
    let mut client = in_world(&[NPC], &[]);

    // Act
    client.on_message(&marks(
        MAP,
        &[("药店老板", p::NpcTaskMarkKind::VipQuestion)],
    ));

    // Assert
    let view = crate::projection::project_app(&client).play.unwrap();
    assert_eq!(view.navigation.nearby[0].mark, "?");
}

#[test]
fn marks_of_another_map_are_not_shown() {
    // Arrange
    let mut client = in_world(&[NPC], &[]);

    // Act
    client.on_message(&marks("江陵府", &[("药店老板", p::NpcTaskMarkKind::Offer)]));

    // Assert
    let view = crate::projection::project_app(&client).play.unwrap();
    assert_eq!(view.navigation.nearby[0].mark, "");
}
