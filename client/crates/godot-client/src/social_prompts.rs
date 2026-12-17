//! 确定 of an input question. What the question shows is in `prompt_projection`.

use xlqy_core::{Modal, UiEvent, UiModel, WorldSnapshot};

use crate::{social_commands::member_index, ui};

/// 确定 of an input box: the box's own limits first, as when typing on the
/// desktop. A guild member is looked up again by name; the list may have moved.
pub fn submit_prompt(
    text: String,
    world: &WorldSnapshot,
    model: &mut UiModel,
    prompt_member: &mut Option<String>,
    ui_events: &mut Vec<UiEvent>,
) {
    if let Some(member) = prompt_member.take() {
        if let Some(idx) = member_box(model) {
            let Some(index) = member_index(world, &member) else {
                ui_events.push(UiEvent::ModalCancel);
                ui_events.push(UiEvent::ShowNotice(format!("{member}已经不在帮派里了")));
                return;
            };
            *idx = index as u64;
        }
    }
    ui::reduce(model, UiEvent::ModalDraftChanged(text));
    ui_events.push(UiEvent::ModalInput(model.modal_draft.clone()));
}

/// The list place in the open box, when that box is about a guild member.
fn member_box(model: &mut UiModel) -> Option<&mut u64> {
    match model.modal.as_mut()? {
        Modal::Input { verb, idx, .. }
            if matches!(
                verb.as_str(),
                "guild-rank-assign"
                    | "guild-title-assign"
                    | "guild-member-kick"
                    | "guild-master-transfer"
            ) =>
        {
            Some(idx)
        }
        _ => None,
    }
}
