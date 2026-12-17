//! The world map (`WorldMap.cpp`): where the hero's map lies on it.

/// Size of `panel-world-map`, the picture the positions are in.
pub const WORLD_MAP_SIZE: (f32, f32) = (800.0, 600.0);

/// Top-left corner of the 14x14 position mark, from the source `WorldMap.ini`.
#[must_use]
pub fn world_map_position(map_name: &str) -> (f32, f32) {
    match map_name {
        "杭州城" => (617.0, 324.0),
        "太湖" | "太湖湖底" => (617.0, 302.0),
        "天目山" | "花雨洞" | "花雨洞二层" => (588.0, 323.0),
        "仙霞岭" | "仙霞岭秘道" => (572.0, 359.0),
        "天台山" | "七星洞" | "七星洞二层" => (650.0, 341.0),
        "雁荡山" | "奇石洞" => (631.0, 370.0),
        "武夷山" | "武夷山秘道" => (585.0, 400.0),
        "江陵府" => (503.0, 344.0),
        "武陵源" => (446.0, 369.0),
        "桐柏山" | "桐柏山秘道" => (519.0, 307.0),
        "巫山" | "巫山秘道" => (454.0, 325.0),
        "洞庭湖" | "洞庭湖底" => (522.0, 367.0),
        "武当山" | "武当山洞" => (440.0, 292.0),
        "衡山" | "衡山山洞" => (501.0, 414.0),
        "泰山" | "泰山山洞" => (559.0, 207.0),
        "万邪岭" => (531.0, 117.0),
        "苗疆竹林" | "竹林沼泽" => (398.0, 445.0),
        "滇池" | "滇池池底" => (342.0, 476.0),
        // WorldMap.cpp:28-36 GetInteger(Map, "X"/"Y", 0): an unlisted map
        // falls back to (0, 0); the [Init] section is never read.
        _ => (0.0, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::world_map_position;

    #[test]
    fn a_cave_is_marked_where_its_mountain_lies() {
        // Arrange
        let mountain = world_map_position("天目山");

        // Act
        let cave = world_map_position("花雨洞二层");

        // Assert
        assert_eq!(cave, mountain);
    }
}
