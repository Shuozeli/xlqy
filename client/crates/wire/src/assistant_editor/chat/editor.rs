use crate::assistant_editor::AssistantConfigEditor;
use xlqy_core::assistant::chat::Edit;

impl AssistantConfigEditor {
    pub fn edit_chat(&mut self, edit: Edit) {
        if !self.editable() {
            return;
        }
        let before = self.draft.chat.clone();
        match edit {
            Edit::Enabled(value) => self.draft.chat.enabled = value,
            Edit::Channel(channel) if channel <= xlqy_core::chat_channel::GUILD => {
                self.draft.chat.channel = channel
            }
            Edit::Channel(_) => return,
            Edit::Interval(seconds) => self.draft.chat.interval_seconds = seconds,
            Edit::Lines(text) => {
                self.draft.chat.lines = if text.is_empty() {
                    vec![]
                } else {
                    text.replace("\r\n", "\n")
                        .split('\n')
                        .map(str::to_owned)
                        .collect()
                }
            }
        }
        if self.draft.chat != before {
            self.mark_dirty();
        }
    }
}
