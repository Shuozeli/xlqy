use super::*;
use flatbuffers::FlatBufferBuilder;

fn encoded(args: &p::SnapItemDefArgs) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let offset = p::SnapItemDef::create(&mut builder, args);
    builder.finish(offset, None);
    builder.finished_data().to_vec()
}

#[test]
fn restore_percentages_decode_per_resource() {
    // Arrange
    let bytes = encoded(&p::SnapItemDefArgs {
        life_pct_bp: 400,
        thew_pct_bp: 460,
        mana_pct_bp: 1_000,
        ..Default::default()
    });
    let definition = flatbuffers::root::<p::SnapItemDef>(&bytes).unwrap();
    // Act
    let item = item_def(definition);
    // Assert
    assert_eq!(item.restore_pct_bp, [400, 460, 1_000]);
}

#[test]
fn absent_restore_percentages_decode_as_flat() {
    // Arrange: a catalogue built before the fields existed omits them.
    let bytes = encoded(&p::SnapItemDefArgs::default());
    let definition = flatbuffers::root::<p::SnapItemDef>(&bytes).unwrap();
    // Act
    let item = item_def(definition);
    // Assert
    assert_eq!(item.restore_pct_bp, [0; 3]);
}
