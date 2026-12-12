//! The open NPC dialogue node.

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Convo {
    pub interaction_id: String,
    pub node_id: String,
    pub npc_id: String,
    pub kind: crate::DialogueNodeKind,
    pub speaker: String,
    pub portrait: String,
    pub text: String,
    pub choices: Vec<crate::DialogueChoice>,
    pub input_max_bytes: u16,
    pub requires_response: bool,
    pub allow_cancel: bool,
    pub password_input: bool,
    pub presentation: crate::DialoguePresentation,
}
