use super::{Config, Decision, Observation, Resource};
use xlqy3_shared::models::Inventory;

/// `timer` is MainLoop's callback counter, NOT Unix seconds, a run timer, or
/// elapsed time since the previous successful use. The caller advances it even
/// while protection is disabled, the actor is dead, or the assistant is stopped.
pub(crate) fn select(
    config: &Config,
    timer: u64,
    actor: &Observation,
    inventory: &Inventory,
) -> Decision {
    if actor.dead {
        return Decision::Dead;
    }
    if !config.enabled {
        return Decision::Disabled;
    }
    for (resource, rule, vitals, requires_alive) in [
        (Resource::Life, &config.life, actor.life, true),
        (Resource::Thew, &config.thew, actor.thew, false),
        (Resource::Mana, &config.mana, actor.mana, false),
        (Resource::PetLife, &config.pet_life, actor.pet_life, true),
    ] {
        if !rule.enabled {
            continue;
        }
        // Source returns false here BEFORE checking this row's resource level.
        // Replacing this return with continue changes the later rows' behavior.
        if rule.interval_seconds > 0 && timer % rule.interval_seconds as u64 != 0 {
            return Decision::WaitingForInterval(resource);
        }
        let threshold = i64::from(vitals.maximum) * i64::from(rule.threshold_percent) / 100;
        if (requires_alive && vitals.current <= 0) || i64::from(vitals.current) >= threshold {
            continue;
        }
        // Source FindItemName(name, 1): exact name, bag first, then quick slots.
        // Do not prefilter unusable/expired items or substitute another potion:
        // the ordinary UseItem path remains responsible for accepting/rejecting.
        if let Some(selection) =
            crate::assistant::item_use::select_exact(inventory, &rule.item_name)
        {
            return Decision::Use(resource, selection);
        }
        // AutoUseItem returns false immediately for this row's missing item;
        // source does not proceed to a different resource as a fallback.
        return Decision::MissingItem(resource);
    }
    Decision::Healthy
}
