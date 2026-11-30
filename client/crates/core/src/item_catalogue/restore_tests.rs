use super::*;
use crate::world::ItemStats;

fn potion(life: i64, thew: i64, mana: i64, pct: [u16; 3]) -> ItemDef {
    ItemDef {
        name: "金创药".into(),
        stats: ItemStats {
            life,
            thew,
            mana,
            ..ItemStats::default()
        },
        restore_pct_bp: pct,
        ..ItemDef::default()
    }
}

fn character(life_max: i64, thew_max: i64, mana_max: i64) -> CharSnap {
    CharSnap {
        life: [1, life_max],
        thew: [1, thew_max],
        mana: [1, mana_max],
        ..CharSnap::default()
    }
}

#[test]
fn flat_wins_below_the_breakpoint() {
    // Arrange
    let def = potion(60, 0, 0, [400, 0, 0]);
    // Act
    let [life, _, _] = scaled_restores(&def, &character(685, 656, 747));
    // Assert
    assert_eq!(
        life,
        ScaledRestore {
            flat: 60,
            pct_bp: 400,
            amount: 60
        }
    );
}

#[test]
fn percentage_wins_above_the_breakpoint() {
    // Arrange
    let def = potion(60, 0, 0, [400, 0, 0]);
    // Act
    let [life, thew, mana] = scaled_restores(&def, &character(8_616, 6_488, 7_717));
    // Assert
    assert_eq!(life.amount, 344);
    assert_eq!((thew.amount, mana.amount), (0, 0));
}

#[test]
fn unscaled_item_keeps_its_flat_value() {
    // Arrange
    let def = potion(5_000, 0, 0, [0; 3]);
    // Act
    let [life, _, _] = scaled_restores(&def, &character(1_000_000, 1, 1));
    // Assert
    assert_eq!(life.amount, 5_000);
}

#[test]
fn formula_floors_and_ignores_negative_pools() {
    // Arrange
    let cases = [(60, 1_525, 400, 61), (60, -5, 400, 60), (0, 9_000, 400, 0)];
    for (flat, pool, pct, expected) in cases {
        // Act
        let amount = scaled_amount(flat, pool, pct);
        // Assert
        assert_eq!(amount, expected, "{flat} {pool} {pct}");
    }
}
