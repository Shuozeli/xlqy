use crate::assistant_editor::AssistantConfigEditor;
use xlqy_core::assistant::{
    filters::{Command, Edit, Kind},
    CONFIG_SCHEMA_VERSION,
};

impl AssistantConfigEditor {
    pub fn edit_filters(&mut self, command: Command) {
        if !self.editable() || self.config_version != CONFIG_SCHEMA_VERSION {
            return;
        }
        let view = self.filter_view();
        match command {
            Command::Edit(edit) => {
                if !view.legacy.is_empty() {
                    return;
                }
                let kind = match &edit {
                    Edit::Enabled(kind, _) | Edit::Lines(kind, _) => *kind,
                    Edit::AttackGrade(..) | Edit::AllGrades => Kind::Combat,
                };
                let mut config = view.config;
                match config.apply(edit) {
                    Ok(true) => {
                        let changed = config.get(kind);
                        let filter = &mut self.ensure_activity(kind.activity()).filter;
                        filter.name_filter_enabled = Some(changed.enabled);
                        filter.include_exact_names = changed.lines.clone();
                        if kind == Kind::Combat {
                            filter.excluded_monster_grades = config.excluded_grades.clone();
                        }
                        self.mark_dirty();
                    }
                    Ok(false) => (),
                    Err(_) => self.feedback = xlqy_core::tr!("名单包含无效控制字符，未修改草稿").into(),
                }
            }
            Command::DiscardLegacy { activity } => {
                if activity > 4 || !view.legacy.iter().any(|group| group.activity == activity) {
                    return;
                }
                let filter = &mut self.ensure_activity(activity).filter;
                *filter = Default::default();
                if activity != 1 {
                    filter.name_filter_enabled = Some(false);
                }
                self.mark_dirty();
                self.feedback = xlqy_core::tr!("仅清除了该组旧规则草稿；应用设置后保存，重新载入可撤销").into();
            }
        }
    }
}
