//! The auction house was removed (the original game has none). Its union
//! slots stay as empty placeholders so later discriminators keep their wire
//! values; decoding a retired slot must fail closed.

use xlqy3_shared::encode::{decode_c2s, decode_s2c, encode_c2s};
use xlqy3_shared::models::C2sMsg;
use xlqy3_shared::proto::wrapper::xlqy3::proto as gen;

fn c2s_frame(msg_type: gen::AnyC2s) -> Vec<u8> {
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let inner =
        gen::C2sRetiredAuctionList::create(&mut builder, &gen::C2sRetiredAuctionListArgs {});
    let wrapper = gen::C2sWrapper::create(
        &mut builder,
        &gen::C2sWrapperArgs {
            msg_type,
            msg: Some(inner.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

fn s2c_frame(msg_type: gen::AnyS2c) -> Vec<u8> {
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let inner = gen::S2cRetiredAuctionSearchResult::create(
        &mut builder,
        &gen::S2cRetiredAuctionSearchResultArgs {},
    );
    let wrapper = gen::S2cWrapper::create(
        &mut builder,
        &gen::S2cWrapperArgs {
            msg_type,
            msg: Some(inner.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

#[test]
fn retired_auction_client_commands_fail_closed() {
    // Arrange
    let frames = [
        gen::AnyC2s::C2sRetiredAuctionList,
        gen::AnyC2s::C2sRetiredAuctionBid,
        gen::AnyC2s::C2sRetiredAuctionBuyout,
        gen::AnyC2s::C2sRetiredAuctionCancel,
        gen::AnyC2s::C2sRetiredAuctionSearch,
    ]
    .map(c2s_frame);

    // Act
    let results = frames.map(|frame| decode_c2s(&frame));

    // Assert
    assert!(results.iter().all(Result::is_err));
}

#[test]
fn retired_auction_server_results_fail_closed() {
    // Arrange
    let frames = [
        gen::AnyS2c::S2cRetiredAuctionListResult,
        gen::AnyS2c::S2cRetiredAuctionSearchResult,
    ]
    .map(s2c_frame);

    // Act
    let results = frames.map(|frame| decode_s2c(&frame));

    // Assert
    assert!(results.iter().all(Result::is_err));
}

#[test]
fn retired_slots_keep_later_discriminators_stable() {
    // Arrange
    let command = C2sMsg::TopTenRequest { category: 3 };

    // Act
    let frame = encode_c2s(&command);
    let wrapper = flatbuffers::size_prefixed_root::<gen::C2sWrapper>(&frame).unwrap();

    // Assert: values from before the auction removal (wrapper.fbs order).
    assert_eq!(gen::AnyC2s::C2sRetiredAuctionList.0, 70);
    assert_eq!(wrapper.msg_type().0, 75);
    assert_eq!(gen::AnyS2c::S2cRetiredAuctionListResult.0, 56);
    assert_eq!(gen::AnyS2c::S2cTopTen.0, 58);
}
