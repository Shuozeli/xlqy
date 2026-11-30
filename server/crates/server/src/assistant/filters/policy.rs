use crate::assistant::ConfigError;
use xlqy3_shared::models::{
    StoredAssistantActivityKind as Kind, StoredAssistantBossPolicy, StoredAssistantConfig,
    StoredAssistantTargetFilter as Filter,
};

pub(crate) fn rejection_reason(error: ConfigError) -> &'static str {
    match error {
        ConfigError::LegacyTargetFilter => "legacy-target-filter-requires-review",
        ConfigError::InvalidNameFilter => "invalid-source-name-filter",
        _ => "invalid-config",
    }
}

pub(super) fn valid_lines(lines: &[String]) -> bool {
    lines
        .iter()
        .all(|line| !line.contains(['\0', '\r', '\n']) && !encoding_rs::GBK.encode(line).2)
}

pub(super) fn has_advanced(filter: &Filter) -> bool {
    !filter.include_template_ids.is_empty()
        || !filter.exclude_template_ids.is_empty()
        || !filter.exclude_exact_names.is_empty()
        || !filter.excluded_monster_grades.is_empty()
        || filter.boss_policy != StoredAssistantBossPolicy::Any
        || !filter.preferences.is_empty()
}

pub(super) fn valid_source(kind: Kind, filter: &Filter) -> bool {
    filter.name_filter_enabled.is_none()
        || (kind != Kind::Skin && !has_advanced(filter) && valid_lines(&filter.include_exact_names))
}

pub(crate) fn validate(config: &StoredAssistantConfig) -> Result<(), ConfigError> {
    for activity in &config.activities {
        if !valid_source(activity.kind, &activity.filter) {
            return Err(ConfigError::InvalidNameFilter);
        }
        // Absent and empty is the declared default (no filter). Other absent
        // switches retain the legacy payload for explicit resolution, not Run.
        if activity.filter.name_filter_enabled.is_none()
            && (has_advanced(&activity.filter) || !activity.filter.include_exact_names.is_empty())
        {
            return Err(ConfigError::LegacyTargetFilter);
        }
    }
    Ok(())
}

pub(crate) fn allows(enabled: Option<bool>, lines: &[String], name: &str) -> bool {
    match enabled {
        Some(false) => true,
        Some(true) => lines.iter().any(|line| !line.is_empty() && line == name),
        // Retained only for existing pure reducer fixtures. Stored configurations
        // with nonempty legacy rules cannot enter the runnable reducer above.
        None => lines.is_empty() || lines.iter().any(|line| line == name),
    }
}
