use super::*;
use std::path::Path;

#[test]
fn catalogue_preserves_every_items_source_cost_by_definition_identity() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).unwrap();
    let tasks = crate::task_ir::TaskIrCatalogue::load(&data).unwrap();
    // Act
    let bytes = encode_catalogue(
        &items,
        &Default::default(),
        &Default::default(),
        &Default::default(),
        &tasks,
        super::sprite_catalogue::test_catalogue(),
    );
    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(&bytes).unwrap();
    let catalogue = wrapper.msg_as_s2c_catalogue().unwrap();
    let definitions = catalogue.item_defs().unwrap();
    assert_eq!(definitions.len(), items.len());
    assert!(!definitions.is_empty());
    for item in definitions {
        let source = items
            .definition_by_id(item.definition_id().unwrap())
            .unwrap();
        assert!(item.source_cost_known());
        assert_eq!(item.source_cost(), source.economy.base_price);
    }
}
