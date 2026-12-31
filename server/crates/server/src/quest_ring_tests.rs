use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use rand::{rngs::StdRng, SeedableRng};
use xlqy3_shared::models::Profession;

use super::*;

const SHIPPED: &str = include_str!("../../../../data/operations/quest_ring.json");
const MONDAY: i32 = 4;

fn items() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        ItemCatalogue::load(&data).unwrap()
    })
}

fn ring_for(level: u8, gender: Gender) -> ItemSlot {
    let player = PlayerState {
        level,
        gender,
        ..PlayerState::default()
    };
    let rules = QuestRingRules::default();
    rules
        .ring(items(), &player, &mut rand::thread_rng())
        .unwrap()
}

#[test]
fn a_hundred_thousand_rings_follow_the_odds() {
    // Arrange
    const RINGS: u32 = 100_000;
    let rules = QuestRingRules::default();
    let mut rng = StdRng::seed_from_u64(20_261_228);
    let mut lines: HashMap<u8, u32> = HashMap::new();
    let (mut free_lines, mut free_gold) = (0_u32, 0_u32);

    // Act
    for _ in 0..RINGS {
        let (roll, affixes) = rules.roll(&mut rng).unwrap();
        *lines.entry(roll.lines).or_default() += 1;
        let sure = usize::from(roll.lines >= 4);
        assert_eq!(affixes.len(), usize::from(roll.lines));
        assert!(affixes.iter().take(sure).all(|line| line.is_gold));
        free_lines += u32::from(roll.lines) - sure as u32;
        free_gold += affixes
            .iter()
            .skip(sure)
            .filter(|line| line.is_gold)
            .count() as u32;
    }

    // Assert: within half a percent.
    for (count, percent) in [(2, 45.0), (3, 35.0), (4, 15.0), (5, 5.0)] {
        let got = f64::from(lines[&count]) * 100.0 / f64::from(RINGS);
        assert!((got - percent).abs() < 0.5, "{count} lines: {got} %");
    }
    assert_eq!(lines.len(), 4);
    let gold = f64::from(free_gold) * 100.0 / f64::from(free_lines);
    assert!((gold - 10.0).abs() < 0.5, "{gold} % gold");
}

#[test]
fn no_ring_has_a_line_twice_or_a_value_out_of_the_table() {
    // Arrange
    let pool = &crate::v3_config::current().equipment_rules.affix_pool;
    let rules = QuestRingRules::default();
    let mut rng = StdRng::seed_from_u64(7);

    for _ in 0..2_000 {
        // Act
        let (_, affixes) = rules.roll(&mut rng).unwrap();

        // Assert
        let kinds: std::collections::HashSet<_> = affixes.iter().map(|line| &line.id).collect();
        assert_eq!(kinds.len(), affixes.len());
        for line in &affixes {
            let known = pool.iter().find(|known| known.id == line.id).unwrap();
            let [low, high] = if line.is_gold {
                known.gold_range
            } else {
                known.normal_range
            };
            assert!((low..=high).contains(&line.value), "{line:?}");
        }
    }
}

#[test]
fn the_ring_goes_by_level_and_by_gender() {
    // Arrange
    let cases = [
        (36, Gender::Male, "启缘之戒"),
        (57, Gender::Female, "缘启之戒"),
        (58, Gender::Male, "启缘银戒"),
        (120, Gender::Female, "缘启银戒"),
    ];

    for (level, gender, name) in cases {
        // Act
        let ring = ring_for(level, gender);

        // Assert
        assert_eq!(ring.name, name);
        assert_eq!((ring.bound, ring.enchant, ring.quality), (false, 0, 0));
        assert!((2..=4).contains(&ring.item_class));
        assert!(is_rolled(&ring));
    }
}

#[test]
fn every_class_can_wear_every_ring_of_its_gender() {
    // Arrange
    let classes = [
        Profession::Buddhist,
        Profession::Taoist,
        Profession::Scholar,
    ];
    for name in RINGS {
        let definition = items().definition(name).unwrap();

        // Act
        let required = definition.requirements.profession;

        // Assert
        assert_eq!(required, 0, "{name} is for all of {classes:?}");
    }
}

#[test]
fn only_a_ring_with_lines_changes_hands_and_nothing_recycles_it() {
    // Arrange
    let rolled = ring_for(60, Gender::Male);
    let old = ItemSlot {
        innate_affixes: Vec::new(),
        ..rolled.clone()
    };
    let definition = items().definition(&rolled.name).unwrap();
    let recyclable = crate::equipment_progression::recycle::is_recyclable;

    // Act
    let traded = [&rolled, &old].map(|ring| may_change_hands(ring, definition));
    let recycled = [&rolled, &old].map(|ring| recyclable(ring, 0));

    // Assert
    assert_eq!(traded, [true, false]);
    assert_eq!(recycled, [false, true], "the old one as before");
}

/// The clients that are out refuse to sell what the catalogue forbids to sell.
#[test]
fn the_catalogue_lets_every_ring_be_sold() {
    // Act
    let refused: Vec<&str> = (super::RINGS.into_iter())
        .filter(|name| !items().definition(name).unwrap().behavior.can_player_sell)
        .collect();

    // Assert
    assert!(refused.is_empty(), "{refused:?}");
}

#[test]
fn an_enhanced_ring_still_changes_hands() {
    // Arrange
    let mut ring = ring_for(60, Gender::Female);
    ring.enchant = 7;
    ring.wear -= 5;

    // Act
    let checked = crate::direct_trade::validate_offer_item(&ring, items(), 0);

    // Assert
    assert_eq!(checked, Ok(()));
}

#[test]
fn the_week_begins_on_monday() {
    // Arrange
    let mut player = PlayerState::default();
    note(&mut player, MONDAY).unwrap();

    // Act
    let had = [MONDAY, MONDAY + 6, MONDAY + 7].map(|day| had_this_week(&player, day));

    // Assert
    assert_eq!(had, [true, true, false]);
    assert_eq!(times(&player), 1);
}

#[test]
fn a_broken_file_is_refused() {
    // Arrange
    let broken = [
        ("\"percent\": 45", "\"percent\": 44"),
        ("\"percent\": 45", "\"percent\": 46"),
        ("\"version\": 1", "\"version\": 2"),
        ("\"weekly\"", "\"daily\""),
        ("\"lines\": 5", "\"lines\": 9"),
        ("\"lines\": 5", "\"lines\": 4"),
        ("\"gold_percent\": 10", "\"gold_percent\": 101"),
        ("\"treasure\"", "\"golden\""),
    ];
    assert!(QuestRingRules::parse(SHIPPED.as_bytes()).is_ok());

    for (good, bad) in broken {
        // Act
        let text = SHIPPED.replacen(good, bad, 1);
        let read = QuestRingRules::parse(text.as_bytes());

        // Assert
        assert_ne!(text, SHIPPED, "{good} is not in the file");
        assert!(read.is_err(), "{bad}");
    }
}
