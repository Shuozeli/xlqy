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

pub(crate) fn project_convo(
    convo: Option<&ui::Convo>,
    dialogue_state: &DialogueState,
) -> Option<Value> {
    let c = convo?;
    let kind = format!("{:?}", c.kind);
    let choices: Vec<Value> = c
        .choices
        .iter()
        .enumerate()
        .map(|(idx, ch)| {
            json!({
                "idx": idx,
                "label": strip_color_tags(&ch.display_text()),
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
        "allowCancel": c.allow_cancel,
        "password": c.password_input,
    }))
}

#[cfg(test)]
#[path = "dialogue_projection_tests.rs"]
mod tests;
