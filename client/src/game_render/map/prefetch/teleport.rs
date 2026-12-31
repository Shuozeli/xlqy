//! Warm the destination of a teleport item during its 4 s 准备使用 wait.
//!
//! Using 七星符 and its kind starts the source item timer
//! (`SOURCE_ITEM_PREPARATION_MS`); only when it runs out does the server
//! move the character. The item scripts (the declarations in `data/tasks`,
//! `Task/物品/*.txt`) name one fixed map each (`LoadMap`), so the client
//! starts loading that map, as it already does near a portal
//! (`crate::net::prefetch_map`): the typed map frame, the minimap and, on
//! the desktop, the map's image packs.

/// Teleport item -> the one map its script loads. Items whose script picks
/// among several maps (土遁符) are left out. `teleport_table_matches_the_item_scripts`
/// checks this against the scripts.
const DESTINATIONS: &[(&str, &str)] = &[
    ("七宝卷轴", "花雨洞二层"),
    ("七宝神仙图", "花雨洞二层"),
    ("七星符", "七星洞二层"),
    ("五行卷轴", "五行山山洞三"),
    ("五行诀", "五行山山洞三"),
    ("原界珠", "七星洞"),
    ("英雄帖", "比武场"),
    ("试炼卷轴", "试炼幻境"),
    ("试炼诀", "试炼幻境"),
    ("霸王帖", "小比武场"),
];

/// The map a teleport item takes the character to, if it is one.
pub(crate) fn destination(item_name: &str) -> Option<&'static str> {
    DESTINATIONS
        .iter()
        .find(|(item, _)| *item == item_name)
        .map(|(_, map)| *map)
}

/// The 准备使用 timer of `item_name` started: warm its destination.
pub(crate) fn warm(item_name: &str) {
    if let Some(map) = destination(item_name) {
        crate::net::prefetch_map(map);
    }
}

#[cfg(test)]
#[path = "teleport_tests.rs"]
mod tests;
