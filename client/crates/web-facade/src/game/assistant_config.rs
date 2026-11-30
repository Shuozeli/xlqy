//! 仙侣助手设置 as text forms over the shared editor
//! (`xlqy_wire::assistant_editor::AssistantConfigEditor`): the same draft,
//! validation, save handshake and `C2sAssistantUpdateConfig` frame as the
//! graphical client's assistant window.

use xlqy_core::assistant::medicine::{Edit as MedicineEdit, Resource};
use xlqy_core::assistant::protection::Edit as ProtectionEdit;
use xlqy_core::AssistantQuickSlot;
use xlqy_wire::assistant_editor::BasicToggle;

use crate::WebClient;

/// Source medicine rows in form order.
pub const MEDICINE_RESOURCES: [(Resource, &str); 4] = [
    (Resource::Life, "生命"),
    (Resource::Thew, "体力"),
    (Resource::Mana, "法力"),
    (Resource::PetLife, "宠物生命"),
];

/// One edit of the 挂机设置 form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssistantConfigAction {
    Activity {
        kind: u8,
        enabled: bool,
    },
    /// `key` is a `BasicToggle` key (`auto_mount`, `show_life`, …).
    Basic {
        key: String,
        enabled: bool,
    },
    MedicineMaster(bool),
    Medicine {
        row: u32,
        enabled: bool,
        threshold: i32,
        interval: i32,
        item: String,
    },
    MeditationMaster(bool),
    EscapeMaster(bool),
    /// `quick` 0..9 = F1..F10, anything else clears the slot.
    SkillSlot {
        support: bool,
        index: u32,
        quick: i32,
    },
    SkillInterval {
        support: bool,
        index: u32,
        seconds: u32,
    },
    ToggleSkillSlot {
        support: bool,
        index: u32,
    },
    /// 目标过滤 / 打坐 / 逃跑 / 效率保护 / 自动聊天.
    Page(super::AssistantPageEdit),
    Save,
    Revert,
}

impl WebClient {
    pub(crate) fn assistant_config(&mut self, action: AssistantConfigAction) {
        let editor = &mut self.game.assistant_editor;
        match action {
            AssistantConfigAction::Activity { kind, enabled } => {
                editor.set_activity_enabled(kind, enabled)
            }
            AssistantConfigAction::Basic { key, enabled } => {
                if let Some(toggle) = BasicToggle::from_key(&key) {
                    editor.set_basic_toggle(toggle, enabled);
                }
            }
            AssistantConfigAction::MedicineMaster(on) => {
                editor.edit_medicine(MedicineEdit::Master(on))
            }
            AssistantConfigAction::Medicine {
                row,
                enabled,
                threshold,
                interval,
                item,
            } => {
                if let Some((resource, _)) = MEDICINE_RESOURCES.get(row as usize) {
                    editor.edit_medicine(MedicineEdit::Enabled(*resource, enabled));
                    editor.edit_medicine(MedicineEdit::Threshold(*resource, threshold));
                    editor.edit_medicine(MedicineEdit::Interval(*resource, interval));
                    editor.edit_medicine(MedicineEdit::ItemName(*resource, item));
                }
            }
            AssistantConfigAction::MeditationMaster(on) => {
                editor.edit_protection(ProtectionEdit::MeditationMaster(on))
            }
            AssistantConfigAction::EscapeMaster(on) => {
                editor.edit_protection(ProtectionEdit::EscapeMaster(on))
            }
            AssistantConfigAction::SkillSlot {
                support,
                index,
                quick,
            } => {
                let key = u8::try_from(quick)
                    .ok()
                    .and_then(AssistantQuickSlot::from_index);
                editor.set_skill_slot(support, index as usize, key);
            }
            AssistantConfigAction::SkillInterval {
                support,
                index,
                seconds,
            } => editor.set_skill_interval_seconds(support, index as usize, seconds),
            AssistantConfigAction::ToggleSkillSlot { support, index } => {
                editor.toggle_skill_slot(support, index as usize)
            }
            AssistantConfigAction::Page(edit) => super::assistant_pages::apply(editor, edit),
            AssistantConfigAction::Save => self.save_assistant_config(),
            AssistantConfigAction::Revert => editor.revert(),
        }
        self.revision = self.revision.wrapping_add(1);
    }

    fn save_assistant_config(&mut self) {
        self.game.assistant_request_id = self.game.assistant_request_id.wrapping_add(1);
        let request_id = self.game.assistant_request_id;
        let (run_id, runtime_revision) = self.game.assistant.as_ref().map_or((0, 0), |state| {
            let running = state.run_checkbox_checked || state.phase != 0;
            (
                if running { state.run_id } else { 0 },
                state.runtime_revision,
            )
        });
        let editor = &mut self.game.assistant_editor;
        match editor.begin_save(request_id) {
            Ok(()) => {
                let frame = editor.encode_save(request_id, run_id, runtime_revision);
                self.outbox.push_back(frame);
            }
            Err(reason) => editor.feedback = reason.to_owned(),
        }
    }

    /// Server configuration from a snapshot, state change or broadcast.
    /// A delayed packet never rewinds a newer editor view.
    pub(crate) fn receive_assistant_config(
        &mut self,
        version: u32,
        revision: u64,
        config: xlqy_wire::AssistantConfigState,
    ) {
        let editor = &mut self.game.assistant_editor;
        if editor.initialized && revision < editor.server_revision {
            return;
        }
        editor.apply_server(version, revision, config);
    }
}
