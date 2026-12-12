//! NPC dialogue replies (source `KmTalk` 说话/结束对话/输入/取消) as typed
//! commands, shared by the graphical and the text web client.

use xlqy_core::{Convo, DialogueNodeKind};

use super::{ClientCommand, CommandError, DialogueResponseKind};

/// Reply to the open dialogue node. `verb` is one of `say` (continue, or
/// choose `index` when the node has choices), `endtalk`, `dialogue-input`
/// (`argument` is the text) and `dialogue-cancel`. A node that does not wait
/// for a reply, or a reply its kind does not allow, fails closed.
///
/// `endtalk` on a plain text line is the source `KmTalk::NextPage` on its
/// last page: a Talk only ends by being clicked through, and the server's
/// line capability accepts nothing but Continue (it refuses a generic
/// Close). Its reply is the next node or the End node that clears the
/// dialogue — what the graphical client sends when its panel is clicked.
///
/// `endtalk` on a table or an input that allows 取消 is that Cancel: the
/// server's table and input capabilities accept only Choose/SubmitInput or
/// Cancel, so a generic Close was refused (对话响应无效) and the dialogue
/// could never be closed (新手指导员's 游戏帮助 menu, found by the device E2E).
pub fn dialogue_response(
    convo: Option<&Convo>,
    verb: &str,
    argument: &str,
    index: u64,
) -> Result<ClientCommand, CommandError> {
    let invalid_argument = || CommandError::InvalidArgument {
        verb: verb.into(),
        value: argument.into(),
    };
    let dialogue = convo
        .filter(|dialogue| {
            dialogue.requires_response
                && !dialogue.interaction_id.is_empty()
                && !dialogue.node_id.is_empty()
        })
        .ok_or_else(invalid_argument)?;
    let (kind, choice_id, input_value) = match verb {
        "endtalk" if dialogue.kind == DialogueNodeKind::Line => {
            (DialogueResponseKind::Continue, String::new(), String::new())
        }
        "endtalk"
            if dialogue.allow_cancel
                && matches!(
                    dialogue.kind,
                    DialogueNodeKind::ChoiceTable | DialogueNodeKind::Input
                ) =>
        {
            (DialogueResponseKind::Cancel, String::new(), String::new())
        }
        "endtalk" => (DialogueResponseKind::Close, String::new(), String::new()),
        "dialogue-cancel" => {
            if !matches!(
                dialogue.kind,
                DialogueNodeKind::ChoiceTable | DialogueNodeKind::Input
            ) || !dialogue.allow_cancel
            {
                return Err(invalid_argument());
            }
            (DialogueResponseKind::Cancel, String::new(), String::new())
        }
        "dialogue-input" => {
            if dialogue.kind != DialogueNodeKind::Input {
                return Err(invalid_argument());
            }
            (
                DialogueResponseKind::SubmitInput,
                String::new(),
                argument.to_string(),
            )
        }
        "say" if dialogue.choices.is_empty() => {
            (DialogueResponseKind::Continue, String::new(), String::new())
        }
        "say" => {
            let choice_id = dialogue
                .choices
                .get(usize::try_from(index).unwrap_or(usize::MAX))
                .map(|choice| &choice.id)
                .filter(|choice_id| !choice_id.is_empty())
                .cloned()
                .ok_or_else(|| CommandError::InvalidIndex {
                    verb: verb.into(),
                    value: index,
                })?;
            (DialogueResponseKind::Choose, choice_id, String::new())
        }
        _ => return Err(invalid_argument()),
    };
    Ok(ClientCommand::DialogueResponse {
        interaction_id: dialogue.interaction_id.clone(),
        node_id: dialogue.node_id.clone(),
        kind,
        choice_id,
        input_value,
    })
}

/// The silent 活动大使 answer of the 每日日常 panel.
impl From<xlqy_core::daily_panel::AmbassadorStep> for ClientCommand {
    fn from(step: xlqy_core::daily_panel::AmbassadorStep) -> Self {
        let (kind, choice_id) = match step.choice_id {
            Some(id) => (DialogueResponseKind::Choose, id),
            None => (DialogueResponseKind::Continue, String::new()),
        };
        Self::DialogueResponse {
            interaction_id: step.interaction_id,
            node_id: step.node_id,
            kind,
            choice_id,
            input_value: String::new(),
        }
    }
}
