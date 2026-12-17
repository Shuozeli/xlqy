use crate::decode::p;
use crate::{apply_s2c_to_world, decode_s2c, S2cKind};
use flatbuffers::FlatBufferBuilder;
use xlqy_core::WorldSnapshot;

fn result_frame(ok: bool, reason: &str, currency: p::ShopCurrency) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let reason = builder.create_string(reason);
    let result = p::S2cShopResult::create(
        &mut builder,
        &p::S2cShopResultArgs {
            ok,
            reason: Some(reason),
            currency,
            gold: 30,
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cShopResult,
            msg: Some(result.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

#[test]
fn a_refused_purchase_tells_the_reason() {
    // Arrange: the server's refusal names no currency.
    let frame = result_frame(
        false,
        "insufficient-gold",
        p::ShopCurrency::ShopCurrencyUnspecified,
    );
    let mut world = WorldSnapshot::default();
    world.char.gold = 30;

    // Act
    apply_s2c_to_world(&mut world, &decode_s2c(&frame));

    // Assert
    let lines: Vec<&str> = world
        .chat_log
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(lines, ["金钱不足"]);
}

#[test]
fn a_purchase_without_a_currency_is_malformed() {
    // Arrange
    let frame = result_frame(true, "", p::ShopCurrency::ShopCurrencyUnspecified);

    // Act
    let event = decode_s2c(&frame);

    // Assert
    assert!(matches!(event, S2cKind::Invalid(_)));
}
