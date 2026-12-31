//! Coordinates typed in chat.

// ---------------------------------------------------------------------------
// 3. Clickable Chat Coordinates (Same-Map Walk-Only, Never Direct Teleport)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiChatCoord {
    pub map_name: String,
    pub x: i32,
    pub y: i32,
}

impl UiChatCoord {
    /// Whether it is on `map`. A line shown in English names the map in English.
    pub fn is_on(&self, map: &str) -> bool {
        self.map_name == map || self.map_name == crate::i18n::display_name(map)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiChatCoordClickResult {
    WalkTo { x: i32, y: i32 },
    UseLandScrollHint(String),
}

pub fn parse_chat_coords(line: &str) -> Vec<UiChatCoord> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find(']') else { break };
        let inside = &rest[..close];
        if let (Some(lp), Some(rp)) = (inside.find('('), inside.rfind(')')) {
            if rp > lp {
                let map_name = inside[..lp].trim();
                let mut parts = inside[lp + 1..rp].split(',').map(|s| s.trim());
                if let (Some(xs), Some(ys)) = (parts.next(), parts.next()) {
                    if let (Ok(x), Ok(y)) = (xs.parse::<i32>(), ys.parse::<i32>()) {
                        if !map_name.is_empty() {
                            out.push(UiChatCoord {
                                map_name: map_name.to_string(),
                                x,
                                y,
                            });
                        }
                    }
                }
            }
        }
        rest = &rest[close + 1..];
    }
    out
}

pub fn click_chat_coord(current_map: &str, coord: &UiChatCoord) -> UiChatCoordClickResult {
    if coord.is_on(current_map) {
        UiChatCoordClickResult::WalkTo {
            x: coord.x,
            y: coord.y,
        }
    } else {
        UiChatCoordClickResult::UseLandScrollHint(crate::tr!(
            "请先用土地卷轴传至「{}」门口，再点击坐标自动寻路",
            crate::i18n::display_name(&coord.map_name)
        ))
    }
}
