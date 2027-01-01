use super::{Config, Edit, EditError, MONSTER_GRADES};

impl Config {
    /// Apply one typed draft edit; adapters decide when it is saved.
    pub fn apply(&mut self, edit: Edit) -> Result<bool, EditError> {
        match edit {
            Edit::AllGrades => {
                let changed = !self.excluded_grades.is_empty();
                self.excluded_grades.clear();
                Ok(changed)
            }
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
            Edit::AttackGrade(grade, attack) => {
                if !MONSTER_GRADES.iter().any(|(known, _)| *known == grade)
                    || self.attacks_grade(grade) == attack
                {
                    return Ok(false);
                }
                if attack {
                    self.excluded_grades.retain(|value| *value != grade);
                } else {
                    self.excluded_grades.push(grade);
                    self.excluded_grades.sort_unstable();
                }
                Ok(true)
            }
        }
    }
}
