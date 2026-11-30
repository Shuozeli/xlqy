//! CHR-keyed entity visual hydration from the one-shot catalogue registry.
//!
//! The registry is keyed by the template's kind plus its CHR. A script can
//! move an actor to another kind at runtime (`NpcAttack` turns a talk NPC
//! into an enemy), so a miss on the exact kind falls back to the same CHR
//! under another NPC-family kind, preferring the entity's previous kind.

use xlqy_core::world::{entity_visual_key, normalized_chr_file, Entity, Sprite};

pub fn hydrate_entity_visuals(
    entities: &mut [Entity],
    registry: &std::collections::HashMap<String, Sprite>,
) {
    for entity in entities {
        hydrate_entity_visual(entity, registry, None);
    }
}

/// NPC-family kinds that share one CHR-keyed presentation. A script can move
/// an actor between them at runtime (`NpcAttack` turns a talk NPC into an
/// enemy) while the one-shot registry is keyed by the template's kind.
const CROSS_KIND_VISUAL_FALLBACK: [&str; 5] = ["npc", "task", "enemy", "summon", "pet"];

thread_local! {
    static REPORTED_VISUAL_FALLBACKS: std::cell::RefCell<std::collections::BTreeSet<String>> =
        const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
    static PENDING_VISUAL_FALLBACK_NOTICES: std::cell::RefCell<Vec<String>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Drain the once-per-CHR notices recorded when an entity's visual resolved
/// only through another kind's registry entry. The platform layer logs them.
pub fn take_entity_visual_fallback_notices() -> Vec<String> {
    PENDING_VISUAL_FALLBACK_NOTICES.with(|pending| std::mem::take(&mut *pending.borrow_mut()))
}

fn note_entity_visual_fallback(entity: &Entity, resolved_kind: &str) {
    let chr = normalized_chr_file(&entity.chr_file);
    let first =
        REPORTED_VISUAL_FALLBACKS.with(|reported| reported.borrow_mut().insert(chr.clone()));
    if first {
        let notice = format!(
            "entity visual fallback: no {}:{chr} entry; using the {resolved_kind} visual for {}",
            entity.kind, entity.name
        );
        PENDING_VISUAL_FALLBACK_NOTICES.with(|pending| pending.borrow_mut().push(notice));
    }
}

/// Hydrate one entity's sprite. `previous_kind` is the kind this entity had
/// before the packet being applied (an upsert of an existing entity), and is
/// preferred when the new kind has no registry entry for its CHR.
pub(super) fn hydrate_entity_visual(
    entity: &mut Entity,
    registry: &std::collections::HashMap<String, Sprite>,
    previous_kind: Option<&str>,
) {
    if entity.sprite.is_some() {
        return;
    }
    entity.sprite = registry
        .get(&entity_visual_key(&entity.kind, &entity.chr_file))
        // A corpse is the presentation state of an enemy, not a
        // separate source catalogue kind. Incremental dead-enemy
        // packets therefore reuse the original enemy CHR visual.
        .or_else(|| {
            (entity.kind == "corpse")
                .then(|| registry.get(&entity_visual_key("enemy", &entity.chr_file)))
                .flatten()
        })
        .cloned();
    if entity.sprite.is_some()
        || entity.chr_file.trim().is_empty()
        || !CROSS_KIND_VISUAL_FALLBACK.contains(&entity.kind.as_str())
    {
        return;
    }
    let candidates = previous_kind
        .filter(|kind| CROSS_KIND_VISUAL_FALLBACK.contains(kind))
        .into_iter()
        .chain(CROSS_KIND_VISUAL_FALLBACK)
        .filter(|kind| *kind != entity.kind);
    for kind in candidates {
        if let Some(sprite) = registry.get(&entity_visual_key(kind, &entity.chr_file)) {
            entity.sprite = Some(sprite.clone());
            note_entity_visual_fallback(entity, kind);
            return;
        }
    }
}
