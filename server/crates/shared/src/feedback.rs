//! `feedback.fbs` frames (问题反馈): a request with the player's words, and
//! one answer.

use anyhow::{anyhow, Result};
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

use crate::{models::C2sMsg, proto::wrapper::xlqy3::proto as p};

/// What became of a feedback (`FeedbackResult` wire values).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FeedbackResult {
    Stored = 0,
    NotStored = 1,
    TooSoon = 2,
    DailyLimit = 3,
    Unsuitable = 4,
    SinglePlayer = 5,
}

pub(crate) fn encode_c2s<'a>(
    b: &mut FlatBufferBuilder<'a>,
    text: &str,
    details: &str,
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    let args = p::C2sFeedbackArgs {
        text: Some(b.create_string(text)),
        details: Some(b.create_string(details)),
    };
    let request = p::C2sFeedback::create(b, &args);
    (p::AnyC2s::C2sFeedback, request.as_union_value())
}

pub(crate) fn decode_c2s(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    let request = wrapper
        .msg_as_c2s_feedback()
        .ok_or_else(|| anyhow!("missing C2sFeedback"))?;
    Ok(C2sMsg::Feedback {
        text: request.text().unwrap_or_default().to_owned(),
        details: request.details().unwrap_or_default().to_owned(),
    })
}

/// Size-prefixed `S2cWrapper { S2cFeedbackResult }`.
pub fn result_frame(result: FeedbackResult) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(48);
    let args = p::S2cFeedbackResultArgs {
        result: p::FeedbackResult(result as u8),
    };
    let body = p::S2cFeedbackResult::create(&mut b, &args);
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cFeedbackResult,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::{decode_c2s, encode_c2s};

    #[test]
    fn the_words_of_the_player_arrive_as_they_were_written() {
        // Arrange
        let sent = C2sMsg::Feedback {
            text: "背包打不开\n第二行".into(),
            details: "电脑版 3.0.2".into(),
        };

        // Act
        let back = decode_c2s(&encode_c2s(&sent)).expect("a valid frame");

        // Assert
        let C2sMsg::Feedback { text, details } = back else {
            panic!("another message: {back:?}");
        };
        assert_eq!((text.as_str(), details.as_str()), ("背包打不开\n第二行", "电脑版 3.0.2"));
    }

    #[test]
    fn the_answer_names_its_result() {
        // Act
        let frame = result_frame(FeedbackResult::DailyLimit);

        // Assert
        let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&frame).unwrap();
        let answer = wrapper.msg_as_s2c_feedback_result().unwrap();
        assert_eq!(answer.result().0, FeedbackResult::DailyLimit as u8);
    }
}
