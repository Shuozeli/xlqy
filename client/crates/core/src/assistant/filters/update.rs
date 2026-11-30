use super::{Config, Edit, EditError};

impl Config {
    /// Apply one typed draft edit; adapters decide when it is saved.
    pub fn apply(&mut self, edit: Edit) -> Result<bool, EditError> {
        match edit {
            Edit::Enabled(kind, enabled) => {
                let filter = self.get_mut(kind);
                let changed = filter.enabled != enabled;
                filter.enabled = enabled;
                Ok(changed)
            }
            Edit::Lines(kind, text) => {
                let text = text.replace("\r\n", "\n");
                if text.contains(['\r', '\0']) {
                    return Err(EditError::UnsupportedControlCharacter);
                }
                let lines: Vec<String> = if text.is_empty() {
                    vec![]
                } else {
                    text.split('\n').map(str::to_owned).collect()
                };
                let filter = self.get_mut(kind);
                let changed = filter.lines != lines;
                filter.lines = lines;
                Ok(changed)
            }
        }
    }
}
