//! `feedback.fbs` ⇄ `xlqy_core::feedback`: the text out, one answer in.

use xlqy_core::feedback::{FeedbackAnswer, FeedbackRequest};

use crate::proto::wrapper::xlqy3::proto as p;

/// Whether an `S2cKind::Other` discriminant is the answer to a 问题反馈.
pub fn is_feedback_kind(kind: u8) -> bool {
    kind == p::AnyS2c::S2cFeedbackResult.0
}

/// Size-prefixed `C2sWrapper { C2sFeedback }`.
pub fn encode_feedback(request: &FeedbackRequest) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(256);
    let args = p::C2sFeedbackArgs {
        text: Some(b.create_string(&request.text)),
        details: Some(b.create_string(&request.details)),
    };
    let body = p::C2sFeedback::create(&mut b, &args);
    let wrapper = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sFeedback,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

/// Decode a size-prefixed `S2cFeedbackResult`; `None` for anything else or a
/// frame that fails verification.
pub fn decode_feedback_frame(frame: &[u8]) -> Option<FeedbackAnswer> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    let answer = wrapper.msg_as_s2c_feedback_result()?;
    Some(FeedbackAnswer::from_wire(answer.result().0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer_frame(result: u8) -> Vec<u8> {
        let mut b = flatbuffers::FlatBufferBuilder::new();
        let args = p::S2cFeedbackResultArgs { result: p::FeedbackResult(result) };
        let body = p::S2cFeedbackResult::create(&mut b, &args);
        let args = p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cFeedbackResult,
            msg: Some(body.as_union_value()),
        };
        let wrapper = p::S2cWrapper::create(&mut b, &args);
        b.finish_size_prefixed(wrapper, None);
        b.finished_data().to_vec()
    }

    #[test]
    fn the_request_carries_the_text_and_the_details() {
        // Arrange
        let request = FeedbackRequest { text: "打不开".into(), details: "网页版".into() };

        // Act
        let frame = encode_feedback(&request);

        // Assert
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
        let sent = wrapper.msg_as_c2s_feedback().unwrap();
        assert_eq!((sent.text(), sent.details()), (Some("打不开"), Some("网页版")));
    }

    #[test]
    fn every_answer_of_the_server_is_told_apart() {
        // Act
        let answers = [0, 1, 2, 3, 4, 5, 200].map(|value| decode_feedback_frame(&answer_frame(value)));

        // Assert
        use FeedbackAnswer::{DailyLimit, NotStored, SinglePlayer, Stored, TooSoon, Unsuitable};
        let expected = [Stored, NotStored, TooSoon, DailyLimit, Unsuitable, SinglePlayer, NotStored];
        assert_eq!(answers, expected.map(Some));
    }

    #[test]
    fn a_broken_frame_is_no_answer() {
        // Act
        let answer = decode_feedback_frame(b"\x04\x00\x00\x00junk");

        // Assert
        assert_eq!(answer, None);
    }
}
