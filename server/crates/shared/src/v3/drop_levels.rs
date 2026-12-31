//! `drop_level_groups` of `map_policy.json`: up to which level the ordinary
//! monsters of a map leave equipment.
//!
//! Every public map belongs to one group. A map nobody has put into a group
//! has no limit, and the server says so when it starts. The private copies a
//! dungeon runs in belong to none.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::config::MapPolicyConfig;
use crate::map_key::is_instance_key;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DropLevelGroup {
    pub id: String,
    /// The highest level of equipment that falls here; `null`: no limit. It
    /// has to be written down either way.
    #[serde(deserialize_with = "Option::deserialize")]
    pub highest_level: Option<u16>,
    pub maps: Vec<String>,
}

impl MapPolicyConfig {
    fn drop_level_group(&self, map: &str) -> Option<&DropLevelGroup> {
        let mut groups = self.drop_level_groups.iter();
        groups.find(|group| group.maps.iter().any(|name| name == map))
    }

    /// The highest level of equipment that falls on the map with this key.
    pub fn highest_drop_level(&self, map_key: &str) -> Option<u16> {
        self.drop_level_group(map_key)?.highest_level
    }

    /// The public maps that are in no group, and the names in the groups that
    /// are no public map.
    pub fn compare_drop_level_groups<'a>(
        &'a self,
        public_maps: impl IntoIterator<Item = &'a str>,
    ) -> (Vec<&'a str>, Vec<&'a str>) {
        let public_maps: HashSet<&str> = public_maps
            .into_iter()
            .filter(|map| !is_instance_key(map))
            .collect();
        let grouped = self.drop_level_groups.iter().flat_map(|group| &group.maps);
        let grouped: HashSet<&str> = grouped.map(String::as_str).collect();
        let sorted = |left: &HashSet<&'a str>, right: &HashSet<&'a str>| {
            let mut names: Vec<&str> = left.difference(right).copied().collect();
            names.sort_unstable();
            names
        };
        (
            sorted(&public_maps, &grouped),
            sorted(&grouped, &public_maps),
        )
    }

    pub(super) fn validate_drop_level_groups(&self) -> Result<(), String> {
        if self.drop_level_groups.is_empty() {
            return Err("map_policy.drop_level_groups must not be empty".into());
        }
        let (mut ids, mut maps) = (HashSet::new(), HashSet::new());
        for group in &self.drop_level_groups {
            if group.id.trim().is_empty() || !ids.insert(&group.id) {
                return Err(format!(
                    "drop level group {:?} needs an id of its own",
                    group.id
                ));
            }
            if group.highest_level == Some(0) {
                return Err(format!("drop level group {} has the limit 0", group.id));
            }
            if let Some(twice) = group.maps.iter().find(|map| !maps.insert(*map)) {
                return Err(format!("{twice} is in the drop level groups twice"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::config::V3ConfigBundle;
    use super::*;

    fn policy() -> MapPolicyConfig {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3");
        V3ConfigBundle::load_from_dir(&dir).unwrap().map_policy
    }

    #[test]
    fn east_china_has_a_limit_and_central_china_has_none() {
        // Arrange
        let policy = policy();

        // Act
        let highest = |map| policy.highest_drop_level(map);

        // Assert
        for map in ["天目山", "泰山", "武陵源", "杭州城", "天乾", "竹林沼泽"] {
            assert_eq!(highest(map), Some(48), "{map}");
        }
        for map in ["桐柏山", "江陵府", "万邪岭", "武当山"] {
            assert_eq!(highest(map), None, "{map}");
        }
    }

    #[test]
    fn one_number_decides_about_all_secret_realms() {
        // Arrange
        let mut policy = policy();
        let realms = ["七星洞二层", "花雨洞二层", "试炼幻境"];
        let before = realms.map(|map| policy.highest_drop_level(map));

        // Act
        let mut groups = policy.drop_level_groups.iter_mut();
        let group = groups.find(|group| group.id == "secret_realm").unwrap();
        group.highest_level = Some(48);

        // Assert
        let after = realms.map(|map| policy.highest_drop_level(map));
        assert_eq!((before, after), ([None; 3], [Some(48); 3]));
        assert_eq!(policy.highest_drop_level("桐柏山"), None);
    }

    #[test]
    fn the_copies_a_dungeon_runs_in_have_no_limit() {
        // Arrange
        let policy = policy();
        assert_eq!(policy.highest_drop_level("小比武场"), Some(48));

        // Act
        let tower = policy.highest_drop_level("小比武场@tower:7");

        // Assert
        assert_eq!(tower, None);
    }

    #[test]
    fn a_map_nobody_listed_has_no_limit_and_is_named() {
        // Arrange
        let policy = policy();
        let listed = policy
            .drop_level_groups
            .iter()
            .flat_map(|group| &group.maps);
        let maps = listed
            .map(String::as_str)
            .filter(|map| *map != "太湖")
            .chain(["新地图", "小比武场@tower:7"]);

        // Act
        let (ungrouped, unknown) = policy.compare_drop_level_groups(maps);

        // Assert
        assert_eq!(ungrouped, ["新地图"]);
        assert_eq!(unknown, ["太湖"]);
        assert_eq!(policy.highest_drop_level("新地图"), None);
    }

    #[test]
    fn a_group_with_a_mistake_is_refused() {
        // Arrange
        let changed = |change: fn(&mut Vec<DropLevelGroup>)| {
            let mut policy = policy();
            change(&mut policy.drop_level_groups);
            policy.validate_drop_level_groups()
        };

        // Act
        let none = changed(Vec::clear);
        let zero = changed(|groups| groups[0].highest_level = Some(0));
        let twice = changed(|groups| groups[1].maps.push("太湖".into()));
        let same_id = changed(|groups| groups[1].id = groups[0].id.clone());

        // Assert
        for refused in [none, zero, twice, same_id] {
            assert!(refused.is_err());
        }
    }

    #[test]
    fn the_limit_has_to_be_written_down() {
        // Act
        let missing = serde_json::from_str::<DropLevelGroup>(r#"{"id": "a", "maps": []}"#);
        let none = serde_json::from_str::<DropLevelGroup>(
            r#"{"id": "a", "highest_level": null, "maps": []}"#,
        );

        // Assert
        assert!(missing.is_err());
        assert_eq!(none.unwrap().highest_level, None);
    }
}
