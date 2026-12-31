//! 问题反馈 (`WindowId::Feedback`, `docs/feedback.md`): the player writes what
//! is wrong, the server keeps it for the operator. The text stays in the
//! window until the server says that it is kept.

use crate::{ServerAction, UiModel, WindowId};

/// The longest text the window takes; the server's own limit is the same.
pub const MAX_CHARS: usize = 500;

/// What is sent (`C2sFeedback`): the player's words, and what the client
/// knows about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeedbackRequest {
    pub text: String,
    pub details: String,
}

/// The server's answer (`FeedbackResult` wire values).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackAnswer {
    Stored,
    NotStored,
    TooSoon,
    DailyLimit,
    Unsuitable,
    SinglePlayer,
}

impl FeedbackAnswer {
    /// An answer this client does not know means that the text may be lost.
    pub fn from_wire(value: u8) -> Self {
        match value {
            0 => Self::Stored,
            2 => Self::TooSoon,
            3 => Self::DailyLimit,
            4 => Self::Unsuitable,
            5 => Self::SinglePlayer,
            _ => Self::NotStored,
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Stored => crate::tr!("已收到，谢谢你的反馈！"),
            Self::NotStored => crate::tr!("没有发送成功，请稍后再试"),
            Self::TooSoon => crate::tr!("发送得太快了，请过半分钟再试"),
            Self::DailyLimit => crate::tr!("今天的反馈次数已经用完，明天再来吧"),
            Self::Unsuitable => crate::tr!("请写 1 到 500 个字"),
            Self::SinglePlayer => crate::tr!("单机游戏不能发送反馈，请进入联机游戏，或在玩家群里告诉我们"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FeedbackEvent {
    /// The text as it is now.
    Edit(String),
    /// 发送, with what the client says about itself.
    Send { details: String },
    Answer(FeedbackAnswer),
    /// The session changed: an answer will not come any more.
    Reset,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeedbackState {
    pub draft: String,
    /// Sent, and not answered yet.
    pub sending: bool,
    pub answer: Option<FeedbackAnswer>,
}

/// The 问题反馈 window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedbackView {
    pub draft: String,
    pub chars: usize,
    pub sending: bool,
    pub can_send: bool,
    pub answer: Option<FeedbackAnswer>,
}

pub fn project(model: &UiModel) -> FeedbackView {
    let state = &model.feedback;
    FeedbackView {
        draft: state.draft.clone(),
        chars: state.draft.chars().count(),
        sending: state.sending,
        can_send: !state.sending && !state.draft.trim().is_empty(),
        answer: state.answer,
    }
}

pub(crate) fn reduce_event(model: &mut UiModel, event: FeedbackEvent) -> Vec<ServerAction> {
    let open = model.is_open(WindowId::Feedback);
    let state = &mut model.feedback;
    match event {
        FeedbackEvent::Edit(text) => {
            if open && !state.sending {
                state.draft = text.chars().take(MAX_CHARS).collect();
                state.answer = None;
            }
        }
        FeedbackEvent::Send { details } => {
            let text = state.draft.trim().to_owned();
            if open && !state.sending && !text.is_empty() {
                state.sending = true;
                state.answer = None;
                return vec![ServerAction::Feedback(FeedbackRequest { text, details })];
            }
        }
        FeedbackEvent::Answer(answer) => {
            state.sending = false;
            state.answer = Some(answer);
            if answer == FeedbackAnswer::Stored {
                state.draft.clear();
            }
        }
        FeedbackEvent::Reset => {
            if std::mem::take(&mut state.sending) {
                state.answer = Some(FeedbackAnswer::NotStored);
            }
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests;
