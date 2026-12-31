use super::*;

#[test]
fn a_standing_pet_is_the_same_part_of_either_sheet() {
    // Arrange: a sheet of the package, and what is drawn of its first cell.
    let id = "8abbeaddd52b631a49d3";
    let pet = |set| standing_pet(id, [100.0, 40.0, 200.0, 160.0], set);

    // Act
    let original = pet(ArtSet::Original);
    let enlarged = pet(ArtSet::Enlarged);

    // Assert
    let part = original.part.unwrap();
    assert!(original.uri.ends_with(&format!("assets/pets/sheets/{id}.png")));
    assert_eq!(part.from, [100.0 / 3200.0, 40.0 / 1920.0]);
    assert_eq!(part.to, [200.0 / 3200.0, 160.0 / 1920.0]);
    assert!((part.aspect - 100.0 / 120.0).abs() < 1e-5);
    // Without the art in the checkout there is only the original.
    if let Some(cut) = art_set::enlarged_cell(&format!("pets/sheets/{id}.png"), ArtSet::Enlarged) {
        let part = enlarged.part.unwrap();
        let [x, _, width, _] = cut.kept.map(|v| v as f32);
        assert!(enlarged.uri.ends_with(&format!("assets/hd/pets/sheets/{id}.webp")));
        assert!((part.from[0] - (100.0 - x) / (width * 10.0)).abs() < 1e-5);
        assert!((part.aspect - 100.0 / 120.0).abs() < 1e-5);
    }
}
