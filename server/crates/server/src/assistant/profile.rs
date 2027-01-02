//! Explicit v1..v12 -> v13 migration. Unrepresentable legacy rules are preserved.
use anyhow::{bail, Result};
use xlqy3_shared::models::{AssistantProfile, ASSISTANT_CONFIG_SCHEMA_VERSION};

pub(crate) fn migrate_profile(profile: &mut AssistantProfile) -> Result<bool> {
    let activities = super::filters::migrated_activities(profile)?;
    let config = &profile.config;
    if !super::chat::valid_config(&config.chat) {
        bail!("invalid assistant chat configuration");
    }
    if matches!(profile.schema_version, 1..=5) && config.chat != Default::default() {
        bail!("legacy assistant version cannot declare chat configuration");
    }
    if matches!(profile.schema_version, 1..=7) && config.auto_team {
        bail!("legacy assistant version cannot declare auto team configuration");
    }
    if matches!(profile.schema_version, 1..=8) && config.auto_repair {
        bail!("legacy assistant version cannot declare maintenance configuration");
    }
    if matches!(profile.schema_version, 1..=9) && config.auto_open_package {
        bail!("legacy assistant version cannot declare auto-open configuration");
    }
    if matches!(profile.schema_version, 1..=10) && config.efficiency != Default::default() {
        bail!("legacy assistant version cannot declare efficiency configuration");
    }
    // v12 added the source 生命显示 flag. Older saves never stored it and the
    // remake always showed life numbers, so they can only carry that default.
    if matches!(profile.schema_version, 1..=11) && !config.show_life {
        bail!("legacy assistant version cannot declare life display configuration");
    }
    // v13 added the remake-only 自动捕捉 flag; older saves can only carry OFF.
    if matches!(profile.schema_version, 1..=12) && config.auto_capture {
        bail!("legacy assistant version cannot declare auto capture configuration");
    }
    if matches!(profile.schema_version, 1..=12) && config.auto_open_treasure {
        bail!("legacy assistant version cannot declare auto open treasure configuration");
    }
    if matches!(profile.schema_version, 1..=4) && config.auto_mount {
        bail!("legacy assistant version cannot declare auto mount configuration");
    }
    if matches!(profile.schema_version, 1..=4) && config.escape != Default::default() {
        bail!("legacy assistant version cannot declare escape configuration");
    }
    if matches!(profile.schema_version, 1..=4) && config.meditation != Default::default() {
        bail!("legacy assistant version cannot declare meditation configuration");
    }
    if matches!(profile.schema_version, 1..=3) && config.medicine != Default::default() {
        bail!("legacy assistant version cannot declare medicine configuration");
    }
    let slots = || config.attack_skills.iter().chain(&config.support_skills);
    if config.attack_skills.len() > 6
        || config.support_skills.len() > 4
        || slots().any(|slot| {
            slot.quick_slot.is_some_and(|index| index >= 10)
                || (slot.quick_slot.is_some() && !slot.skill_id.is_empty())
        })
    {
        bail!("invalid assistant quick-key configuration");
    }
    match profile.schema_version {
        ASSISTANT_CONFIG_SCHEMA_VERSION => Ok(false),
        3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 => {
            profile.config.activities = activities;
            profile.schema_version = ASSISTANT_CONFIG_SCHEMA_VERSION;
            Ok(true)
        }
        1 | 2 => {
            if slots().any(|slot| slot.quick_slot.is_some())
                || (profile.schema_version == 1
                    && slots().any(|slot| slot.disabled || slot.skill_id.trim().is_empty()))
            {
                bail!("invalid legacy assistant slot configuration");
            }
            // Preserve IDs, enabled flags, intervals and revision. Their explicit
            // v3 meaning is "legacy binding requiring reassignment". Start/save
            // validation rejects nonempty legacy IDs until the user selects a
            // quick key (or clears the slot); login and unrelated gameplay work.
            // Even a currently matching F key is not a safe inferred migration.
            profile.config.activities = activities;
            profile.schema_version = ASSISTANT_CONFIG_SCHEMA_VERSION;
            Ok(true)
        }
        other => bail!("unsupported assistant config version {other}"),
    }
}

#[cfg(test)]
mod escape_tests;
#[cfg(test)]
mod meditation_tests;
#[cfg(test)]
mod tests;
