#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssistantUiAction {
    ToggleActivity(u8),
    OpenFilter(u8),
    ApplyFilter,
    CancelPopup,
    Save,
    Reload,
    Start,
    Stop,
    OpenSkill {
        support: bool,
        index: usize,
    },
    SelectQuickSlot {
        support: bool,
        index: usize,
        quick_slot: xlqy_core::AssistantQuickSlot,
    },
    ClearSkill {
        support: bool,
        index: usize,
    },
    ToggleSkill {
        support: bool,
        index: usize,
    },
    AdjustInterval {
        support: bool,
        index: usize,
        delta_seconds: i32,
    },
    ToggleGrade(u8),
    CycleBossPolicy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssistantInputField {
    IncludeNames,
    ExcludeNames,
    PriorityNames,
    SkillQuery,
}

/// The browser/debug harness activates the same semantic adapter as egui.  It
/// never mutates the editor directly and therefore proves the actual button
/// boundary without synthesizing pointer coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssistantSemanticCommand {
    Action(AssistantUiAction),
    Input(AssistantInputField, String),
}

pub fn parse_semantic_command(value: &str) -> Option<AssistantSemanticCommand> {
    let parts = value.split(':').collect::<Vec<_>>();
    let action = |value| Some(AssistantSemanticCommand::Action(value));
    match parts.as_slice() {
        ["assistant-action", "reload"] => action(AssistantUiAction::Reload),
        ["assistant-action", "save"] => action(AssistantUiAction::Save),
        ["assistant-action", "start"] => action(AssistantUiAction::Start),
        ["assistant-action", "stop"] => action(AssistantUiAction::Stop),
        ["assistant-activity", kind, "toggle"] => {
            action(AssistantUiAction::ToggleActivity(kind.parse().ok()?))
        }
        ["assistant-activity", kind, "filter"] => {
            action(AssistantUiAction::OpenFilter(kind.parse().ok()?))
        }
        ["assistant-filter", "apply"] => action(AssistantUiAction::ApplyFilter),
        ["assistant-filter", "cancel"] => action(AssistantUiAction::CancelPopup),
        ["assistant-filter", "boss-policy"] => action(AssistantUiAction::CycleBossPolicy),
        ["assistant-filter", "grade", grade] => {
            action(AssistantUiAction::ToggleGrade(grade.parse().ok()?))
        }
        ["assistant-filter-input", field, input @ ..] if !input.is_empty() => {
            let field = match *field {
                "include" => AssistantInputField::IncludeNames,
                "exclude" => AssistantInputField::ExcludeNames,
                "priority" => AssistantInputField::PriorityNames,
                "skill-query" => AssistantInputField::SkillQuery,
                _ => return None,
            };
            Some(AssistantSemanticCommand::Input(field, input.join(":")))
        }
        ["assistant-skill", group, index, operation] => {
            let support = skill_group(group)?;
            let index = skill_index(index, support)?;
            action(match *operation {
                "open" => AssistantUiAction::OpenSkill { support, index },
                "clear" => AssistantUiAction::ClearSkill { support, index },
                "toggle" => AssistantUiAction::ToggleSkill { support, index },
                "interval-minus" => AssistantUiAction::AdjustInterval {
                    support,
                    index,
                    delta_seconds: -5,
                },
                "interval-plus" => AssistantUiAction::AdjustInterval {
                    support,
                    index,
                    delta_seconds: 5,
                },
                _ => return None,
            })
        }
        ["assistant-skill", group, index, "quick", key] => {
            let support = skill_group(group)?;
            action(AssistantUiAction::SelectQuickSlot {
                support,
                index: skill_index(index, support)?,
                quick_slot: xlqy_core::AssistantQuickSlot::from_index(key.parse().ok()?)?,
            })
        }
        _ => None,
    }
}

fn skill_group(value: &str) -> Option<bool> {
    match value {
        "attack" => Some(false),
        "buff" => Some(true),
        _ => None,
    }
}

fn skill_index(value: &str, support: bool) -> Option<usize> {
    let index = value.parse::<usize>().ok()?;
    (index < super::skill_slot_count(support)).then_some(index)
}

pub(crate) fn apply_semantic_command(command: AssistantSemanticCommand) {
    match command {
        AssistantSemanticCommand::Action(action) => apply(action),
        AssistantSemanticCommand::Input(field, value) => set_input(field, value),
    }
}

pub(crate) fn apply(action: AssistantUiAction) {
    match action {
        AssistantUiAction::ToggleActivity(kind) => {
            let mut view = crate::ASSISTANT_SERVER_VIEW.lock().unwrap();
            let enabled = view.config_editor.activity_enabled(kind);
            view.config_editor.set_activity_enabled(kind, !enabled);
        }
        AssistantUiAction::OpenFilter(kind) => crate::ASSISTANT_SERVER_VIEW
            .lock()
            .unwrap()
            .config_editor
            .open_filter_popup(kind),
        AssistantUiAction::ApplyFilter => crate::ASSISTANT_SERVER_VIEW
            .lock()
            .unwrap()
            .config_editor
            .apply_filter_popup(),
        AssistantUiAction::CancelPopup => {
            let mut view = crate::ASSISTANT_SERVER_VIEW.lock().unwrap();
            view.config_editor.cancel_filter_popup();
            view.config_editor.cancel_skill_picker();
        }
        AssistantUiAction::Reload => {
            let mut view = crate::ASSISTANT_SERVER_VIEW.lock().unwrap();
            let request_id = crate::ASSISTANT_CLIENT_REQUEST_ID
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            view.config_editor.begin_sync();
            let payload = xlqy_wire::encode_assistant_snapshot_request(request_id);
            if crate::net::try_send_bytes(&payload).is_err() {
                view.config_editor.revert();
            }
        }
        AssistantUiAction::Save => {
            let mut view = crate::ASSISTANT_SERVER_VIEW.lock().unwrap();
            let request_id = crate::ASSISTANT_CLIENT_REQUEST_ID
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if view.config_editor.begin_save(request_id).is_ok() {
                let run_id = if view.phase == super::AssistantPhase::Idle {
                    0
                } else {
                    view.run_id
                };
                crate::net::send_bytes(&xlqy_wire::encode_assistant_config(
                    request_id,
                    run_id,
                    view.runtime_revision,
                    view.config_editor.base_revision,
                    view.config_editor.config_version.max(1),
                    &view.config_editor.draft,
                ));
            }
        }
        AssistantUiAction::Start => {
            let view = crate::ASSISTANT_SERVER_VIEW.lock().unwrap().clone();
            if view.can_start() {
                crate::net::send_bytes(&xlqy_wire::encode_assistant_start(
                    crate::ASSISTANT_CLIENT_REQUEST_ID
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                    view.runtime_revision,
                    view.config_revision,
                ));
            }
        }
        AssistantUiAction::Stop => {
            let view = crate::ASSISTANT_SERVER_VIEW.lock().unwrap().clone();
            if view.can_stop() {
                crate::net::send_bytes(&xlqy_wire::encode_assistant_stop(
                    crate::ASSISTANT_CLIENT_REQUEST_ID
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                    view.run_id,
                    view.runtime_revision,
                ));
            }
        }
        AssistantUiAction::OpenSkill { support, index } => crate::ASSISTANT_SERVER_VIEW
            .lock()
            .unwrap()
            .config_editor
            .open_skill_picker(support, index),
        AssistantUiAction::SelectQuickSlot {
            support,
            index,
            quick_slot,
        } => {
            let mut view = crate::ASSISTANT_SERVER_VIEW.lock().unwrap();
            view.config_editor
                .set_skill_slot(support, index, Some(quick_slot));
            view.config_editor.cancel_skill_picker();
        }
        AssistantUiAction::ToggleSkill { support, index } => crate::ASSISTANT_SERVER_VIEW
            .lock()
            .unwrap()
            .config_editor
            .toggle_skill_slot(support, index),
        AssistantUiAction::ClearSkill { support, index } => crate::ASSISTANT_SERVER_VIEW
            .lock()
            .unwrap()
            .config_editor
            .set_skill_slot(support, index, None),
        AssistantUiAction::AdjustInterval {
            support,
            index,
            delta_seconds,
        } => {
            let mut view = crate::ASSISTANT_SERVER_VIEW.lock().unwrap();
            let seconds = view
                .config_editor
                .skill_slot(support, index)
                .map(|slot| slot.min_interval_ms / 1_000)
                .unwrap_or(if support { 30 } else { 3 });
            view.config_editor.set_skill_interval_seconds(
                support,
                index,
                seconds.saturating_add_signed(delta_seconds),
            );
        }
        AssistantUiAction::ToggleGrade(grade) => {
            let mut view = crate::ASSISTANT_SERVER_VIEW.lock().unwrap();
            if let Some(popup) = &mut view.config_editor.filter_popup {
                if let Some(index) = popup
                    .filter
                    .excluded_monster_grades
                    .iter()
                    .position(|value| *value == grade)
                {
                    popup.filter.excluded_monster_grades.remove(index);
                } else {
                    popup.filter.excluded_monster_grades.push(grade);
                }
            }
        }
        AssistantUiAction::CycleBossPolicy => {
            let mut view = crate::ASSISTANT_SERVER_VIEW.lock().unwrap();
            if let Some(popup) = &mut view.config_editor.filter_popup {
                popup.filter.boss_policy = (popup.filter.boss_policy + 1) % 3;
            }
        }
    }
}

pub(crate) fn set_input(field: AssistantInputField, value: String) {
    let mut view = crate::ASSISTANT_SERVER_VIEW.lock().unwrap();
    match field {
        AssistantInputField::IncludeNames => {
            if let Some(popup) = &mut view.config_editor.filter_popup {
                popup.include_names_input = value;
            }
        }
        AssistantInputField::ExcludeNames => {
            if let Some(popup) = &mut view.config_editor.filter_popup {
                popup.exclude_names_input = value;
            }
        }
        AssistantInputField::PriorityNames => {
            if let Some(popup) = &mut view.config_editor.filter_popup {
                popup.priority_names_input = value;
            }
        }
        AssistantInputField::SkillQuery => {
            if let Some(picker) = &mut view.config_editor.skill_picker {
                picker.query = value;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_commands_cover_actual_assistant_controls() {
        assert_eq!(
            parse_semantic_command("assistant-action:save"),
            Some(AssistantSemanticCommand::Action(AssistantUiAction::Save))
        );
        assert_eq!(
            parse_semantic_command("assistant-activity:4:filter"),
            Some(AssistantSemanticCommand::Action(
                AssistantUiAction::OpenFilter(4)
            ))
        );
        assert_eq!(
            parse_semantic_command("assistant-filter-input:include:花蝴蝶,蓝蝴蝶"),
            Some(AssistantSemanticCommand::Input(
                AssistantInputField::IncludeNames,
                "花蝴蝶,蓝蝴蝶".into()
            ))
        );
        assert_eq!(
            parse_semantic_command("assistant-skill:buff:3:interval-plus"),
            Some(AssistantSemanticCommand::Action(
                AssistantUiAction::AdjustInterval {
                    support: true,
                    index: 3,
                    delta_seconds: 5,
                }
            ))
        );
        assert_eq!(
            parse_semantic_command("assistant-skill:attack:0:quick:9"),
            Some(AssistantSemanticCommand::Action(
                AssistantUiAction::SelectQuickSlot {
                    support: false,
                    index: 0,
                    quick_slot: xlqy_core::AssistantQuickSlot::ALL[9],
                }
            ))
        );
    }

    #[test]
    fn semantic_commands_fail_closed_for_unknown_or_out_of_range_controls() {
        for value in [
            "assistant-action:erase",
            "assistant-activity:x:toggle",
            "assistant-filter:grade:x",
            "assistant-skill:attack:6:open",
            "assistant-skill:buff:4:open",
            "assistant-skill:unknown:0:clear",
            "assistant-skill:buff:0:select",
        ] {
            assert_eq!(parse_semantic_command(value), None, "{value}");
        }
    }
}
