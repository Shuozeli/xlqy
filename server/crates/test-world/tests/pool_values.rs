use xlqy3_test_world::{parse, PoolSeed};
const WORLD: &str = include_str!("fixtures/assistant-hud.world.json");

#[test]
fn old_fixtures_omit_pool_overrides_and_new_values_remain_explicit() {
    // Arrange
    let mut value: serde_json::Value = serde_json::from_str(WORLD).unwrap();
    let old = parse(WORLD).unwrap();
    value["accounts"][0]["characters"][0]["pools"] =
        serde_json::json!({"life":1,"thew":0,"mana":2,"pet_life":3});
    // Act
    let new = parse(&serde_json::to_string(&value).unwrap()).unwrap();
    // Assert
    assert_eq!(old.accounts[0].characters[0].pools, PoolSeed::default());
    assert_eq!(
        new.accounts[0].characters[0].pools,
        PoolSeed {
            life: Some(1),
            thew: Some(0),
            mana: Some(2),
            pet_life: Some(3)
        }
    );
}

#[test]
fn malformed_pool_declarations_are_not_silently_clamped_or_ignored() {
    for pools in [
        serde_json::json!({"life":-1}),
        serde_json::json!({"mana":4294967296_u64}),
        serde_json::json!({"thew":1.5}),
        serde_json::json!({"pet_life":"1"}),
        serde_json::json!({"hp":1}),
    ] {
        // Arrange
        let mut value: serde_json::Value = serde_json::from_str(WORLD).unwrap();
        value["accounts"][0]["characters"][0]["pools"] = pools;
        // Act
        let result = parse(&serde_json::to_string(&value).unwrap());
        // Assert
        assert!(result.is_err());
    }
}
