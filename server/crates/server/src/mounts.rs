//! Source-backed mount identity and movement-speed catalogue.
//!
//! The Windows server starts every player at speed 4 and adds the equipped
//! mount item's `速度` only while the active-riding bit is set. The result is
//! clamped to 1..=10. Browser asset metadata lives in the same generated JSON,
//! but this module deliberately deserializes only authoritative gameplay data.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use xlqy3_shared::models::PlayerState;

use crate::items::ItemCatalogue;

pub const SOURCE_BASE_SPEED: u8 = 4;
pub const SOURCE_MIN_SPEED: i16 = 1;
pub const SOURCE_MAX_SPEED: i16 = 10;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MountDefinition {
    pub name: String,
    pub source_profession: u8,
    pub profession: String,
    pub render_profession: String,
    pub mount_id: u8,
    pub level: u8,
    pub speed_bonus: i8,
    pub item_image: String,
    pub description: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SourceContract {
    pub(crate) item_kind: u8,
    pub(crate) base_speed: u8,
    pub(crate) min_speed: i16,
    pub(crate) max_speed: i16,
    pub(crate) tick_ms: u16,
    pub(crate) mounted_z_offset: u8,
    pub(crate) item_list: String,
    pub(crate) item_list_sha256: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct MountFile {
    pub(crate) schema_version: u8,
    pub(crate) source_contract: SourceContract,
    pub(crate) mounts: Vec<MountDefinition>,
}

#[derive(Debug, Default)]
pub struct MountCatalogue {
    by_name: HashMap<String, MountDefinition>,
}

impl MountCatalogue {
    pub fn load(data_root: &Path) -> Result<Self> {
        let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read mount catalogue {}", path.display()))?;
        let source = crate::world_tables_fbs::pets_mounts::decode_mounts(&raw)
            .with_context(|| format!("decode mount catalogue {}", path.display()))?;
        validate_source_contract(&source)?;

        let mut by_name = HashMap::with_capacity(source.mounts.len());
        for mount in source.mounts {
            if mount.name.trim().is_empty() {
                bail!("mount catalogue contains an empty item name");
            }
            if !(1..=10).contains(&mount.mount_id) {
                bail!(
                    "mount '{}' has invalid source equipment id {}",
                    mount.name,
                    mount.mount_id
                );
            }
            if !(1..=3).contains(&mount.source_profession) {
                bail!(
                    "mount '{}' has invalid source profession {}",
                    mount.name,
                    mount.source_profession
                );
            }
            if by_name.insert(mount.name.clone(), mount).is_some() {
                bail!("mount catalogue contains duplicate item names");
            }
        }
        if by_name.len() != 30 {
            bail!(
                "mount catalogue contains {} records, expected 30",
                by_name.len()
            );
        }

        for mount_id in 1..=10 {
            let matches: Vec<_> = by_name
                .values()
                .filter(|mount| mount.mount_id == mount_id)
                .collect();
            if matches.len() != 3 {
                bail!(
                    "mount equipment id {mount_id} has {} profession records, expected 3",
                    matches.len()
                );
            }
            let speed = matches[0].speed_bonus;
            if matches.iter().any(|mount| mount.speed_bonus != speed) {
                bail!("mount equipment id {mount_id} has inconsistent speed bonuses");
            }
        }

        Ok(Self { by_name })
    }

    pub fn definition(&self, item_name: &str) -> Option<&MountDefinition> {
        self.by_name.get(item_name)
    }

    pub fn validate_against_items(&self, items: &ItemCatalogue) -> Result<()> {
        for mount in self.by_name.values() {
            let item = items
                .definition(&mount.name)
                .with_context(|| format!("mount '{}' is absent from ItemList", mount.name))?;
            if item.kind.source_id != 7
                || item.equip_id != i32::from(mount.mount_id)
                || item.requirements.profession != i32::from(mount.source_profession)
                || item.requirements.level != i32::from(mount.level)
                || item.stats.speed != i32::from(mount.speed_bonus)
                || item.image_base != mount.item_image
            {
                bail!(
                    "mount '{}' differs from the source item catalogue",
                    mount.name
                );
            }
        }
        Ok(())
    }

    pub fn equipped_definition(&self, player: &PlayerState) -> Option<&MountDefinition> {
        let item = player.inventory.equip.get(8)?.as_ref()?;
        if item.kind != 7 || item.quantity != 1 {
            return None;
        }
        self.definition(&item.name)
    }

    /// Rebuild source mount id and speed from trusted equipment plus active
    /// riding state. Returns whether slot 8 contains a known source mount.
    pub fn synchronize_player(&self, player: &mut PlayerState) -> bool {
        let definition = self.equipped_definition(player).cloned();
        let Some(mount) = definition else {
            player.mount_id = 0;
            player.mount_active = false;
            crate::effects::set_own_speed(player, SOURCE_BASE_SPEED);
            return false;
        };

        player.mount_id = if (1..=xlqy3_shared::v3::wardrobe::MAX_MOUNT_ID)
            .contains(&player.cosmetics.mount_override)
        {
            player.cosmetics.mount_override
        } else {
            mount.mount_id
        };
        if player.life <= 0 || player.on_sale || player.is_body_transformed() {
            player.mount_active = false;
        }
        let today = crate::inventory::source_local_day();
        let speed = own_speed(player, mount.speed_bonus, today);
        crate::effects::set_own_speed(player, speed);
        true
    }

    /// Check once a second that the character has the speed its mount or its
    /// feet give it. A difference is a fault of the code that changed it: it
    /// is written to the log and lasts a second, not until the player gets
    /// off the mount and on again.
    pub fn correct_speed(&self, player: &mut PlayerState) -> bool {
        let (speed, riding) = (player.speed, player.mount_active);
        self.synchronize_player(player);
        let wrong = player.speed != speed;
        if wrong {
            let (player, right) = (&player.name, player.speed);
            tracing::warn!(player, speed, right, riding, "corrected a wrong speed");
        }
        wrong
    }
}

/// The time between two changes of the mount; being knocked off is one.
const TOGGLE_PAUSE: std::time::Duration = std::time::Duration::from_secs(1);

/// Why the last change is too recent for another one. Who was knocked off did
/// not click too often: the text says what happened and how long to wait.
pub(crate) fn pause_refuses(player: &PlayerState, now: std::time::Instant) -> Option<String> {
    let passed = now.duration_since(player.last_mount_toggle?);
    let left = TOGGLE_PAUSE.checked_sub(passed).filter(|left| !left.is_zero())?;
    if !player.knocked_off_mount {
        return Some(xlqy3_shared::tr!("上下坐骑过于频繁").into());
    }
    let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    Some(xlqy3_shared::tr!("刚被打下坐骑，{} 秒后才能再上", seconds))
}

/// Selected client `RecvSpcLife` (GameClient GameMain.cpp:1259-1263): when
/// the rider loses life there is a `GmRandom(1, 5) == 1` chance to call
/// `GetDownMount`, whose own gates (GameMain.cpp:3694-3765) still apply: one
/// toggle per second, no PK flag, not on sale or transformed, passable ground,
/// standing, and no speed-change state. `roll` is the drawn `1..=5` value.
pub(crate) fn source_hit_knocks_off_mount(
    player: &PlayerState,
    life_before: i32,
    ground_passable: bool,
    now: std::time::Instant,
    roll: u8,
) -> bool {
    player.is_mounted()
        && player.life > 0
        && player.life < life_before
        && roll == 1
        && player
            .last_mount_toggle
            .is_none_or(|last| now.duration_since(last) >= TOGGLE_PAUSE)
        && player.pk == 0
        && !player.on_sale
        && !player.is_body_transformed()
        && ground_passable
        && player.entity_state == xlqy3_shared::models::EntityState::Stand
        && !player.move_running
        && player.effects.timers[crate::effects::TIMER_SPEED_TIME] <= 0
}

/// Why a 减速 or 加速 in force refuses to get on or off the mount. The source
/// refuses both ways for both (`GetDownMount`). A slowed rider may get off
/// here: monsters renew a slow, and a rider can do little but wait (owner
/// decision 2026-12-28).
pub(crate) fn speed_effect_refuses(player: &PlayerState, mounted: bool) -> Option<&'static str> {
    if player.effects.timers[crate::effects::TIMER_SPEED_TIME] <= 0 {
        return None;
    }
    if !crate::effects::slowed(player) {
        return Some(xlqy3_shared::tr!("加速时不能上下坐骑"));
    }
    mounted.then_some(xlqy3_shared::tr!("减速时不能上坐骑"))
}

/// The speed of the character without timed effects: that of the mount in
/// slot 8 while it is ridden and works, else the speed on foot.
///
/// [`MountCatalogue::synchronize_player`] and
/// [`crate::equipment::recalculate_player`] share this rule. The second one
/// once reset every rider to the speed on foot, and only the callers that
/// remembered to synchronize the mount afterwards gave the speed back.
pub(crate) fn own_speed(player: &PlayerState, speed_bonus: i8, today: i32) -> u8 {
    let rides = player.mount_active
        && player.life > 0
        && !player.on_sale
        && !player.is_body_transformed();
    let works = player.inventory.equip.get(8).is_some_and(|slot| {
        slot.as_ref().is_some_and(|item| {
            !(item.wear_max > 0 && item.wear == 0) && !crate::inventory::is_expired(item, today)
        })
    });
    if rides && works {
        effective_speed(speed_bonus)
    } else {
        SOURCE_BASE_SPEED
    }
}

pub fn effective_speed(speed_bonus: i8) -> u8 {
    (i16::from(SOURCE_BASE_SPEED) + i16::from(speed_bonus))
        .clamp(SOURCE_MIN_SPEED, SOURCE_MAX_SPEED) as u8
}

fn validate_source_contract(source: &MountFile) -> Result<()> {
    let contract = &source.source_contract;
    // Schema 2 adds browser-only mounted clothes/weapon layer projections.
    // The authoritative movement and equipment fields consumed here are
    // unchanged from schema 1, and serde deliberately ignores those visuals.
    if !(1..=2).contains(&source.schema_version) {
        bail!(
            "unsupported mount catalogue schema version {}",
            source.schema_version
        );
    }
    if contract.item_kind != 7
        || contract.base_speed != SOURCE_BASE_SPEED
        || contract.min_speed != SOURCE_MIN_SPEED
        || contract.max_speed != SOURCE_MAX_SPEED
        || contract.tick_ms != 40
        || contract.mounted_z_offset != 60
    {
        bail!("mount catalogue source contract does not match the selected Windows build");
    }
    if contract.item_list.is_empty() || contract.item_list_sha256.len() != 64 {
        bail!("mount catalogue lacks source ItemList provenance");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlqy3_shared::models::ItemSlot;

    fn source_data() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
    }

    fn equipped(name: &str) -> PlayerState {
        let mut player = PlayerState::default();
        player.inventory.equip[8] = Some(ItemSlot {
            name: name.into(),
            quantity: 1,
            enchant: 0,
            bound: false,
            kind: 7,
            ..ItemSlot::default()
        });
        player
    }

    #[test]
    fn loads_the_complete_source_mount_identity_matrix() {
        let catalogue = MountCatalogue::load(&source_data()).expect("source mounts");
        let items = ItemCatalogue::load(&source_data()).expect("source items");
        catalogue
            .validate_against_items(&items)
            .expect("mount/item source agreement");
        assert_eq!(catalogue.by_name.len(), 30);
        let cloud = catalogue.definition("浮云").expect("浮云");
        assert_eq!(cloud.mount_id, 1);
        assert_eq!(cloud.speed_bonus, 1);
        assert_eq!(cloud.profession, "释家");
        let lotus = catalogue.definition("七彩玉莲").expect("七彩玉莲");
        assert_eq!(lotus.mount_id, 10);
        assert_eq!(lotus.speed_bonus, 5);
    }

    #[test]
    fn active_source_mount_changes_speed_and_unknown_items_fail_closed() {
        let catalogue = MountCatalogue::load(&source_data()).expect("source mounts");
        let mut player = equipped("浮云");
        assert!(catalogue.synchronize_player(&mut player));
        assert_eq!(player.mount_id, 1);
        assert_eq!(player.speed, SOURCE_BASE_SPEED);

        player.mount_active = true;
        assert!(catalogue.synchronize_player(&mut player));
        assert_eq!(player.speed, 5);
        assert!(player.is_mounted());

        player.inventory.equip[8].as_mut().unwrap().wear_max = 100;
        assert!(catalogue.synchronize_player(&mut player));
        assert_eq!(player.speed, SOURCE_BASE_SPEED);
        assert!(player.is_mounted());

        player.inventory.equip[8].as_mut().unwrap().name = "伪造坐骑".into();
        assert!(!catalogue.synchronize_player(&mut player));
        assert_eq!(player.mount_id, 0);
        assert_eq!(player.speed, SOURCE_BASE_SPEED);
        assert!(!player.is_mounted());
    }

    #[test]
    fn source_speed_formula_clamps_to_the_original_limits() {
        assert_eq!(effective_speed(1), 5);
        assert_eq!(effective_speed(5), 9);
        assert_eq!(effective_speed(-20), 1);
        assert_eq!(effective_speed(20), 10);
    }
}
