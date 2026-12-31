use serde_json::json;

use super::*;

#[test]
fn the_added_entry_wins_and_the_others_stay() {
    // Arrange
    let base = json!({ "a": 1, "b": 2 });

    // Act
    let joined = with(base, json!({ "b": 3, "c": 4 }));

    // Assert
    assert_eq!(joined, json!({ "a": 1, "b": 3, "c": 4 }));
}
