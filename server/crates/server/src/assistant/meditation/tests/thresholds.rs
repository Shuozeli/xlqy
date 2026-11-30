use super::*;

#[test]
fn each_row_uses_strict_below_not_equal_or_above() {
    for resource in [
        Resource::Life,
        Resource::Thew,
        Resource::Mana,
        Resource::PetLife,
    ] {
        for current in [19, 20, 21] {
            // Arrange
            let mut observed = actor();
            let pool = match resource {
                Resource::Life => &mut observed.life,
                Resource::Thew => &mut observed.thew,
                Resource::Mana => &mut observed.mana,
                Resource::PetLife => &mut observed.pet_life,
            };
            pool.current = current;
            // Act
            let result = step(State::Normal, &config(), &observed);
            // Assert
            assert_eq!(result.triggered_by, (current < 20).then_some(resource));
            assert!(result.commands.is_empty());
        }
    }
}

#[test]
fn zero_life_and_pet_do_not_trigger_but_empty_thew_and_mana_do() {
    for (resource, expected) in [
        (Resource::Life, false),
        (Resource::Thew, true),
        (Resource::Mana, true),
        (Resource::PetLife, false),
    ] {
        // Arrange
        let mut observed = actor();
        match resource {
            Resource::Life => observed.life.current = 0,
            Resource::Thew => observed.thew.current = 0,
            Resource::Mana => observed.mana.current = 0,
            Resource::PetLife => observed.pet_life.current = 0,
        }
        // Act
        let result = step(State::Normal, &config(), &observed);
        // Assert
        assert_eq!(result.triggered_by, expected.then_some(resource));
    }
}

#[test]
fn simultaneous_deficits_use_source_row_order() {
    for (skip, expected) in [
        Resource::Life,
        Resource::Thew,
        Resource::Mana,
        Resource::PetLife,
    ]
    .into_iter()
    .enumerate()
    {
        // Arrange
        let mut observed = actor();
        for pool in [
            &mut observed.life,
            &mut observed.thew,
            &mut observed.mana,
            &mut observed.pet_life,
        ]
        .into_iter()
        .skip(skip)
        {
            pool.current = 1;
        }
        // Act
        let result = step(State::Normal, &config(), &observed);
        // Assert
        assert_eq!(result.triggered_by, Some(expected));
    }
}

#[test]
fn threshold_product_is_integer_truncated_and_does_not_overflow() {
    for (current, maximum, percent, triggers) in [
        (20, 101, 20, false),
        (19, 101, 20, true),
        (i32::MAX - 1, i32::MAX, 100, true),
        (100, 100, 137, true),
        (0, 100, -5, false),
    ] {
        // Arrange
        let mut configured = config();
        configured.thew.threshold_percent = percent;
        let mut observed = actor();
        observed.thew = Vitals { current, maximum };
        // Act
        let result = step(State::Normal, &configured, &observed);
        // Assert
        assert_eq!(result.triggered_by, triggers.then_some(Resource::Thew));
    }
}

#[test]
fn master_row_running_dead_exclusive_and_escape_gates_precede_trigger() {
    for gate in 0..7 {
        // Arrange
        let mut configured = config();
        let mut observed = actor();
        observed.life.current = 1;
        match gate {
            0 => configured.enabled = false,
            1 => configured.life.enabled = false,
            2 => observed.running = false,
            3 => observed.dead = true,
            4 => observed.casting_or_gathering = true,
            5 => observed.escape_selected = true,
            _ => configured = Config::default(),
        }
        // Act
        let result = step(State::Normal, &configured, &observed);
        // Assert
        assert_eq!(result.state, State::Normal);
        assert!(result.commands.is_empty() && result.triggered_by.is_none());
    }
}
