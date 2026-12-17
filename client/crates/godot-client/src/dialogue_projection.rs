//! Projects the open NPC dialogue node for the phone UI (the `convo` section).
//!
//! The speaker's name and head follow the same rules as the desktop dialogue
//! (`client/src/screen_ui/dialogue/view.rs`): the server resolves both in
//! `DialoguePresentation`, so a player's own line (主角) carries the player's
//! name and chosen head. Input boxes and choice tables have no presentation
//! and therefore no head, as on the desktop.

use std::hash::{Hash, Hasher};

use serde_json::{json, Value};

use crate::mobile_snapshot_impl::strip_color_tags;
use crate::screen_ui::dialogue::{assets, DialogueState};
use crate::ui;

/// Everything `project_convo` shows; a change publishes a new `convo` section.
pub(crate) fn hash_convo<H: Hasher>(
    convo: Option<&ui::Convo>,
    dialogue_state: &DialogueState,
    h: &mut H,
) {
    dialogue_state.page.hash(h);
    let Some(c) = convo else {
        0usize.hash(h);
        return;
    };
    // The node's identity covers two nodes that look alike but for the head
    // or the choice labels.
    c.interaction_id.hash(h);
    c.node_id.hash(h);
    c.npc_id.hash(h);
    c.speaker.hash(h);
    c.text.hash(h);
    c.choices.len().hash(h);
    c.input_max_bytes.hash(h);
    (c.requires_response, c.allow_cancel).hash(h);
    c.presentation.speaker_text.hash(h);
    c.presentation.resolved_portrait.hash(h);
    c.presentation.portrait_loaded.hash(h);
}

/// Packaged image of the speaker's head, or empty when the node has none.
/// `registry` maps source head paths to their images.
fn portrait_uri(presentation: &ui::DialoguePresentation, registry: &[(&str, &str)]) -> String {
    presentation
        .portrait_loaded
        .then(|| assets::portrait_in(registry, &presentation.resolved_portrait))
        .flatten()
        .unwrap_or_default()
}

/// The speaker's name. The resolved text ends in the source's "："; the raw
/// speaker of a player's line is only the word 主角.
fn speaker_name(c: &ui::Convo) -> String {
    let resolved = c.presentation.speaker_text.trim_end_matches('：');
    strip_color_tags(if resolved.is_empty() {
        &c.speaker
    } else {
        resolved
    })
}

/// What ✕ and 返回 answer, when the open node has an answer that ends it.
///
/// A line goes on by being clicked through, a table and an input have 取消.
/// A plain choice has no way out but its choices: the server waits for one, so
/// hiding the box would leave the player in a conversation he cannot see.
pub(crate) fn close_event(convo: &ui::Convo) -> Option<ui::UiEvent> {
    use ui::DialogueNodeKind as Kind;
    if !convo.requires_response {
        return None;
    }
    match convo.kind {
        Kind::Line => Some(ui::UiEvent::DialogueClose),
        Kind::ChoiceTable | Kind::Input if convo.allow_cancel => Some(ui::UiEvent::DialogueCancel),
        Kind::Choice if convo.allow_cancel => Some(ui::UiEvent::DialogueClose),
        _ => None,
    }
}

pub(crate) fn project_convo(
    convo: Option<&ui::Convo>,
    dialogue_state: &DialogueState,
) -> Option<Value> {
    use ui::DialogueNodeKind as Kind;
    // Nothing is drawn for a finished conversation, as on the desktop.
    let c = convo.filter(|c| !matches!(c.kind, Kind::End | Kind::Error))?;
    let kind = format!("{:?}", c.kind);
    let choices: Vec<Value> = c
        .choices
        .iter()
        .enumerate()
        .map(|(idx, ch)| {
            json!({
                "idx": idx,
                "label": strip_color_tags(&ch.display_text()),
                // A table row's cells, drawn under each other.
                "columns": if c.kind == ui::DialogueNodeKind::ChoiceTable && ch.columns.len() > 1 {
                    ch.columns.iter().map(|cell| strip_color_tags(cell)).collect()
                } else {
                    Vec::new()
                },
            })
        })
        .collect();
    let page_count = c.presentation.pages.len().max(1);
    let page = dialogue_state.page.min(page_count - 1);
    let page_text = c
        .presentation
        .pages
        .get(page)
        .map(|p| p.plain_text.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| strip_color_tags(&c.text));
    Some(json!({
        "npcId": c.npc_id,
        "speaker": speaker_name(c),
        "portraitUri": portrait_uri(&c.presentation, assets::DIALOGUE_PORTRAITS),
        "text": page_text,
        "page": page,
        "pageCount": page_count,
        "kind": kind,
        "choices": choices,
        "inputMax": c.input_max_bytes,
        "requiresResponse": c.requires_response,
        "canClose": close_event(c).is_some(),
        "password": c.password_input,
    }))
}

#[cfg(test)]
#[path = "dialogue_projection_tests.rs"]
mod tests;
