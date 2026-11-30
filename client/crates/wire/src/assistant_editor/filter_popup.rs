use super::ACTIVITY_SKIN;
use crate::{AssistantTargetFilterState, AssistantTargetPreferenceState};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FilterPopupDraft {
    pub kind: u8,
    pub filter: AssistantTargetFilterState,
    pub include_names_input: String,
    pub exclude_names_input: String,
    pub priority_names_input: String,
}

impl FilterPopupDraft {
    pub(super) fn new(kind: u8, filter: AssistantTargetFilterState) -> Self {
        let mut preferred = filter.preferences.clone();
        preferred.sort_by_key(|entry| entry.priority);
        Self {
            kind,
            include_names_input: filter.include_exact_names.join("，"),
            exclude_names_input: filter.exclude_exact_names.join("，"),
            priority_names_input: preferred
                .into_iter()
                .filter_map(|entry| (!entry.exact_name.is_empty()).then_some(entry.exact_name))
                .collect::<Vec<_>>()
                .join("，"),
            filter,
        }
    }

    pub fn normalize_inputs(&mut self) {
        self.filter.include_exact_names = parse_names(&self.include_names_input);
        self.filter.exclude_exact_names = parse_names(&self.exclude_names_input);
        let names = parse_names(&self.priority_names_input);
        let mut template_preferences = self
            .filter
            .preferences
            .iter()
            .filter(|entry| entry.exact_name.is_empty())
            .cloned()
            .collect::<Vec<_>>();
        template_preferences.extend(names.into_iter().enumerate().map(|(index, exact_name)| {
            AssistantTargetPreferenceState {
                exact_name,
                priority: u16::try_from(index + 1).unwrap_or(u16::MAX),
                ..Default::default()
            }
        }));
        self.filter.preferences = template_preferences;
        // Transitional legacy editor: only an explicit name-only edit can
        // declare the v7 source switch. Preserve advanced rules for review.
        self.filter.name_filter_enabled = (self.kind != ACTIVITY_SKIN
            && self.filter.include_template_ids.is_empty()
            && self.filter.exclude_template_ids.is_empty()
            && self.filter.exclude_exact_names.is_empty()
            && self.filter.excluded_monster_grades.is_empty()
            && self.filter.boss_policy == 0
            && self.filter.preferences.is_empty())
        .then_some(!self.filter.include_exact_names.is_empty());
    }
}

fn parse_names(input: &str) -> Vec<String> {
    let mut names = input
        .split([',', '，', '\n', '\r'])
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    names.dedup();
    names
}
