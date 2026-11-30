use super::policy::{has_advanced, valid_lines, valid_source};
use anyhow::{bail, Result};
use xlqy3_shared::models::{
    AssistantProfile, StoredAssistantActivityConfig, StoredAssistantActivityKind as Kind,
};

/// Prepare the complete replacement without mutating a partially valid profile.
/// Unsupported legacy rules stay byte-for-byte intact and non-runnable; login
/// can still display them and normal gameplay need not be disabled.
pub(crate) fn migrated_activities(
    profile: &AssistantProfile,
) -> Result<Vec<StoredAssistantActivityConfig>> {
    let mut activities = profile.config.activities.clone();
    for activity in &mut activities {
        let filter = &mut activity.filter;
        if profile.schema_version <= 6 && filter.name_filter_enabled.is_some() {
            bail!("legacy assistant version cannot declare source name filter");
        }
        if !valid_source(activity.kind, filter) {
            bail!("invalid assistant source name filter");
        }
        if profile.schema_version <= 6
            && activity.kind != Kind::Skin
            && !has_advanced(filter)
            && valid_lines(&filter.include_exact_names)
            && filter
                .include_exact_names
                .iter()
                .all(|line| !line.is_empty())
        {
            filter.name_filter_enabled = Some(!filter.include_exact_names.is_empty());
        }
    }
    Ok(activities)
}
