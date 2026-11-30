use xlqy_core::assistant::{
    meditation::{Config, Rule},
    CONFIG_SCHEMA_VERSION,
};
use xlqy_wire::{proto::wrapper::xlqy3::proto as p, *};

#[test]
fn outbound_meditation_has_four_independent_named_rows_and_signed_thresholds() {
    // Arrange
    let expected = Config {
        enabled: true,
        life: Rule {
            enabled: true,
            threshold_percent: i32::MIN,
        },
        thew: Rule {
            enabled: false,
            threshold_percent: 137,
        },
        mana: Rule {
            enabled: true,
            threshold_percent: -5,
        },
        pet_life: Rule {
            enabled: false,
            threshold_percent: i32::MAX,
        },
    };
    let config = AssistantConfigState {
        meditation: expected.clone(),
        ..Default::default()
    };
    // Act
    let bytes = encode_assistant_config(17, 2, 3, 4, CONFIG_SCHEMA_VERSION, &config);
    // Assert: generated accessors, not the model decoder.
    let root = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let update = root.msg_as_c2s_assistant_update_config().unwrap();
    assert_eq!(update.config_version(), CONFIG_SCHEMA_VERSION);
    let actual = update.config().unwrap().meditation().unwrap();
    assert!(actual.enabled());
    for (actual, expected) in [
        (actual.life().unwrap(), &expected.life),
        (actual.thew().unwrap(), &expected.thew),
        (actual.mana().unwrap(), &expected.mana),
        (actual.pet_life().unwrap(), &expected.pet_life),
    ] {
        assert_eq!(actual.enabled(), expected.enabled);
        assert_eq!(actual.threshold_percent(), expected.threshold_percent);
    }
}

#[test]
fn inbound_meditation_distinguishes_all_rows_and_defaults_only_absent_fields() {
    for absent in [0, 1, 2] {
        // Arrange: independent generated source; 1 omits a row, 2 the whole config.
        let mut b = flatbuffers::FlatBufferBuilder::new();
        let mut row = |percent| {
            p::AssistantMeditationRule::create(
                &mut b,
                &p::AssistantMeditationRuleArgs {
                    enabled: percent != 22,
                    threshold_percent: percent,
                },
            )
        };
        let (life, thew, mana, pet_life) = (row(21), row(22), row(23), row(24));
        let meditation = p::AssistantMeditationConfig::create(
            &mut b,
            &p::AssistantMeditationConfigArgs {
                enabled: true,
                life: Some(life),
                thew: Some(thew),
                mana: Some(mana),
                pet_life: (absent == 0).then_some(pet_life),
            },
        );
        let config = p::AssistantConfig::create(
            &mut b,
            &p::AssistantConfigArgs {
                meditation: (absent != 2).then_some(meditation),
                ..Default::default()
            },
        );
        let changed = p::S2cAssistantConfigChanged::create(
            &mut b,
            &p::S2cAssistantConfigChangedArgs {
                config_version: CONFIG_SCHEMA_VERSION,
                config_revision: 13,
                validated_config: Some(config),
                ..Default::default()
            },
        );
        let root = p::S2cWrapper::create(
            &mut b,
            &p::S2cWrapperArgs {
                msg_type: p::AnyS2c::S2cAssistantConfigChanged,
                msg: Some(changed.as_union_value()),
            },
        );
        b.finish_size_prefixed(root, None);
        // Act
        let decoded = decode_s2c(b.finished_data());
        // Assert
        let S2cKind::AssistantConfigChanged {
            config_version,
            config_revision,
            validated_config,
            ..
        } = decoded
        else {
            panic!("config change")
        };
        assert_eq!(
            (config_version, config_revision),
            (CONFIG_SCHEMA_VERSION, 13)
        );
        assert_eq!(validated_config.medicine, Default::default());
        let actual = validated_config.meditation;
        if absent == 2 {
            assert_eq!(actual, Config::default());
        } else {
            assert!(actual.enabled);
            assert_eq!(
                actual.life,
                Rule {
                    enabled: true,
                    threshold_percent: 21
                }
            );
            assert_eq!(
                actual.thew,
                Rule {
                    enabled: false,
                    threshold_percent: 22
                }
            );
            assert_eq!(
                actual.mana,
                Rule {
                    enabled: true,
                    threshold_percent: 23
                }
            );
            assert_eq!(
                actual.pet_life,
                if absent == 1 {
                    Rule::default()
                } else {
                    Rule {
                        enabled: true,
                        threshold_percent: 24,
                    }
                }
            );
        }
    }
}
