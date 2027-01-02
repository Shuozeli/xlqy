//! Source snapshot appearance fields shared by player and mount composites.

/// The equipment projection carried in a player/mount sprite's `extra`:
/// source `m_Cloth`/`m_Weapon` low bytes and the item classes
/// `m_ClothClass`/`m_WeaponClass` (1 法 .. 4 神) that select the source
/// equipment effects. An absent class key means 0 (凡, no effect).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Appearance {
    pub cloth: u32,
    pub weapon: u32,
    pub cloth_class: u8,
    pub weapon_class: u8,
    pub aura_tint: u8,
}

/// Parse the exact typed snapshot extension emitted by `server/snapshot.rs`.
/// Unknown, duplicate and non-canonical fields fail closed rather than
/// silently choosing an incorrect paper-doll or mounted appearance. The
/// `cloth_class`/`weapon_class` keys are written only when nonzero and must
/// name a source class 1..=4; `aura_tint` is written only when nonzero (1..=13).
pub fn parse_equipment_appearance(extra: &str) -> Option<Appearance> {
    let mut cloth = None;
    let mut weapon = None;
    let mut cloth_class = None;
    let mut weapon_class = None;
    let mut aura_tint = None;
    for field in extra.split('&') {
        let (name, value) = field.split_once('=')?;
        let parsed = decimal(value)?;
        let class = || u8::try_from(parsed).ok().filter(|class| (1..=4).contains(class));
        let tint = || u8::try_from(parsed).ok().filter(|t| (1..=13).contains(t));
        match name {
            "cloth" if cloth.is_none() => cloth = Some(parsed),
            "weapon" if weapon.is_none() => weapon = Some(parsed),
            "cloth_class" if cloth_class.is_none() => cloth_class = Some(class()?),
            "weapon_class" if weapon_class.is_none() => weapon_class = Some(class()?),
            "aura_tint" if aura_tint.is_none() => aura_tint = Some(tint()?),
            _ => return None,
        }
    }
    Some(Appearance {
        cloth: cloth?,
        weapon: weapon?,
        cloth_class: cloth_class.unwrap_or(0),
        weapon_class: weapon_class.unwrap_or(0),
        aura_tint: aura_tint.unwrap_or(0),
    })
}

fn decimal(raw: &str) -> Option<u32> {
    if raw.is_empty()
        || (raw.len() > 1 && raw.starts_with('0'))
        || !raw.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    raw.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::{parse_equipment_appearance, Appearance};

    fn parse_appearance(extra: &str) -> Option<(u32, u32)> {
        parse_equipment_appearance(extra).map(|look| (look.cloth, look.weapon))
    }

    #[test]
    fn source_player_and_mount_appearance_round_trip() {
        // Arrange
        let source = "cloth=2&weapon=4";

        // Act
        let result = parse_appearance(source);

        // Assert
        assert_eq!(result, Some((2, 4)));
    }

    #[test]
    fn malformed_or_ambiguous_appearance_fails_closed() {
        // Arrange
        let malformed = [
            "",
            "cloth=2",
            "weapon=4",
            "cloth=02&weapon=4",
            "cloth=-1&weapon=4",
            "cloth=2&weapon=4&weapon=8",
            "cloth=2&weapon=4&debug=1",
        ];

        // Act
        let results: Vec<_> = malformed.map(parse_appearance).into();

        // Assert
        assert!(results.iter().all(Option::is_none));
    }

    #[test]
    fn equipment_classes_are_optional_and_bounded_to_the_source_classes() {
        // Arrange
        let divine = "cloth=3&weapon=7&cloth_class=2&weapon_class=4";
        let invalid = [
            "cloth=3&weapon=7&weapon_class=0",
            "cloth=3&weapon=7&weapon_class=5",
            "cloth=3&weapon=7&cloth_class=1&cloth_class=1",
        ];

        // Act
        let parsed = parse_equipment_appearance(divine);
        let plain = parse_equipment_appearance("cloth=3&weapon=7");
        let rejected: Vec<_> = invalid.map(parse_equipment_appearance).into();

        // Assert
        assert_eq!(
            parsed,
            Some(Appearance {
                cloth: 3,
                weapon: 7,
                cloth_class: 2,
                weapon_class: 4,
                aura_tint: 0,
            })
        );
        assert_eq!(
            parse_equipment_appearance("cloth=3&weapon=7&cloth_class=4&aura_tint=11"),
            Some(Appearance {
                cloth: 3,
                weapon: 7,
                cloth_class: 4,
                weapon_class: 0,
                aura_tint: 11,
            })
        );
        assert!(parse_equipment_appearance("cloth=3&weapon=7&aura_tint=0").is_none());
        assert!(parse_equipment_appearance("cloth=3&weapon=7&aura_tint=14").is_none());
        assert_eq!(plain.map(|appearance| appearance.weapon_class), Some(0));
        assert_eq!(parse_appearance(divine), Some((3, 7)));
        assert!(rejected.iter().all(Option::is_none));
    }
}
