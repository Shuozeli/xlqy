//! wu_xing.rs — Five Elements (五行) damage and healing modifiers.
//!
//! Reference: originalxlqy2/GameServerMySQL/Src/GameMain.cpp
//!
//! Conquest cycle  (相克): Metal→Wood→Earth→Water→Fire→Metal
//! Generation cycle(相生): Metal→Water→Wood→Fire→Earth→Metal

/// Five-element identifier.
/// Matches the `WuXing` enum in `schema/protocol/common.fbs`.
///
/// `Unspecified` (0) = protocol sentinel, field not set — do not use in game logic.
/// `None` (1) = genuine "no element" state (e.g. physical attack, neutral entity).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum WuXing {
    Unspecified = 0, // protocol sentinel — field absent, not a game state
    #[default]
    None = 1, // 无 — no elemental affinity
    Metal = 2,       // 金
    Wood = 3,        // 木
    Water = 4,       // 水
    Fire = 5,        // 火
    Earth = 6,       // 土
}

impl WuXing {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::None,
            2 => Self::Metal,
            3 => Self::Wood,
            4 => Self::Water,
            5 => Self::Fire,
            6 => Self::Earth,
            _ => Self::Unspecified,
        }
    }

    /// Return the element this element **conquers** (相克).
    /// `Metal.conquers() == Wood`, etc.
    pub fn conquers(self) -> Self {
        match self {
            Self::Unspecified | Self::None => Self::None,
            Self::Metal => Self::Wood,  // 金克木
            Self::Wood => Self::Earth,  // 木克土
            Self::Earth => Self::Water, // 土克水
            Self::Water => Self::Fire,  // 水克火
            Self::Fire => Self::Metal,  // 火克金
        }
    }

    /// Return the element this element **generates** (相生).
    /// `Metal.generates() == Water`, etc.
    pub fn generates(self) -> Self {
        match self {
            Self::Unspecified | Self::None => Self::None,
            Self::Metal => Self::Water, // 金生水
            Self::Water => Self::Wood,  // 水生木
            Self::Wood => Self::Fire,   // 木生火
            Self::Fire => Self::Earth,  // 火生土
            Self::Earth => Self::Metal, // 土生金
        }
    }
}

/// Original-game damage multiplier (×1000 integer) for `attacker` against
/// `defender`.
///
/// - attacker conquers defender → ×2.00
/// - defender conquers attacker → ×0.50
/// - attacker generates defender → ×0.75
/// - defender generates attacker → ×1.50
/// - same, neutral, or unrelated → ×1.00
pub fn damage_multiplier(attacker: WuXing, defender: WuXing) -> i32 {
    if matches!(attacker, WuXing::Unspecified | WuXing::None)
        || matches!(defender, WuXing::Unspecified | WuXing::None)
    {
        return 1000;
    }
    if attacker.conquers() == defender {
        2000
    } else if defender.conquers() == attacker {
        500
    } else if attacker.generates() == defender {
        750
    } else if defender.generates() == attacker {
        1500
    } else {
        1000
    }
}

/// Healing multiplier (×1000 integer) for `healer` element healing `target` element.
///
/// - Healer generates target → 1100 (×1.10)
/// - Otherwise              → 1000 (×1.00)
pub fn heal_multiplier(healer: WuXing, target: WuXing) -> i32 {
    if matches!(healer, WuXing::Unspecified | WuXing::None)
        || matches!(target, WuXing::Unspecified | WuXing::None)
    {
        return 1000;
    }
    if healer.generates() == target {
        1100
    } else {
        1000
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conquest_cycle_complete() {
        let cycle = [
            (WuXing::Metal, WuXing::Wood),
            (WuXing::Wood, WuXing::Earth),
            (WuXing::Earth, WuXing::Water),
            (WuXing::Water, WuXing::Fire),
            (WuXing::Fire, WuXing::Metal),
        ];
        for (atk, def) in cycle {
            assert_eq!(
                damage_multiplier(atk, def),
                2000,
                "{:?} should conquer {:?}",
                atk,
                def
            );
            assert_eq!(
                damage_multiplier(def, atk),
                500,
                "reverse {:?}→{:?} should be penalized",
                def,
                atk
            );
        }
    }

    #[test]
    fn generation_cycle_complete() {
        let cycle = [
            (WuXing::Metal, WuXing::Water),
            (WuXing::Water, WuXing::Wood),
            (WuXing::Wood, WuXing::Fire),
            (WuXing::Fire, WuXing::Earth),
            (WuXing::Earth, WuXing::Metal),
        ];
        for (healer, target) in cycle {
            assert_eq!(
                damage_multiplier(healer, target),
                750,
                "{:?} generating {:?} should reduce damage",
                healer,
                target
            );
            assert_eq!(
                damage_multiplier(target, healer),
                1500,
                "reverse generation {:?}→{:?} should boost damage",
                target,
                healer
            );
            assert_eq!(
                heal_multiplier(healer, target),
                1100,
                "{:?} should generate for {:?}",
                healer,
                target
            );
        }
    }

    #[test]
    fn none_element_is_neutral() {
        assert_eq!(damage_multiplier(WuXing::None, WuXing::Fire), 1000);
        assert_eq!(damage_multiplier(WuXing::Metal, WuXing::None), 1000);
        assert_eq!(heal_multiplier(WuXing::None, WuXing::Wood), 1000);
    }

    #[test]
    fn same_element_is_neutral() {
        assert_eq!(damage_multiplier(WuXing::Fire, WuXing::Fire), 1000);
    }
}
