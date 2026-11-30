use super::shop_entry;
use crate::decode::p;
use flatbuffers::FlatBufferBuilder;

#[test]
fn cash_shelf_row_decodes_the_delivered_item_attributes() {
    // Arrange
    let mut builder = FlatBufferBuilder::new();
    let item_id = builder.create_string("item/3fcbea77a46ca601");
    let item_name = builder.create_string("灵风");
    let offset = p::ShopEntry::create(
        &mut builder,
        &p::ShopEntryArgs {
            item_id: Some(item_id),
            item_name: Some(item_name),
            unit_price: 10_000,
            currency: p::ShopCurrency::ItemGold,
            available: true,
            configured_quantity: 1,
            item_class: 3,
            quality: 4,
            wu_xing: p::WuXing::Fire,
            bound: true,
            appearance_flags: 3_146_241,
            expires_at_day: 20_030,
            ..Default::default()
        },
    );
    builder.finish(offset, None);
    let encoded = flatbuffers::root::<p::ShopEntry>(builder.finished_data()).unwrap();

    // Act
    let entry = shop_entry(encoded).expect("valid shelf row");

    // Assert
    assert_eq!((entry.item_class, entry.quality), (3, 4));
    assert_eq!(entry.wu_xing, 4, "source m_WuXing index of 火");
    assert!(entry.bound);
    assert_eq!(entry.appearance_flags, 3_146_241);
    assert_eq!(entry.expires_at_day, 20_030);
}
