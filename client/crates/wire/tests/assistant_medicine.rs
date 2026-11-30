use xlqy_core::assistant::{
    medicine::{Config, Rule},
    CONFIG_SCHEMA_VERSION,
};
use xlqy_wire::{proto::wrapper::xlqy3::proto as p, *};

#[test]
fn assistant_medicine_outbound_preserves_all_four_rows_and_numeric_input() {
    // Arrange
    let mut expected = Config::default();
    expected.enabled = true;
    for (index, rule) in [
        &mut expected.life,
        &mut expected.thew,
        &mut expected.mana,
        &mut expected.pet_life,
    ]
    .into_iter()
    .enumerate()
    {
        *rule = Rule {
            enabled: index != 1,
            threshold_percent: 41 + index as i32,
            interval_seconds: index as i32 - 1,
            item_name: format!(" 药物-{index} "),
        };
    }
    let config = AssistantConfigState {
        medicine: expected.clone(),
        ..Default::default()
    };
    // Act
    let bytes = encode_assistant_config(17, 2, 3, 4, CONFIG_SCHEMA_VERSION, &config);
    // Assert: independent generated accessors, not the same encoder's model.
    let root = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let update = root.msg_as_c2s_assistant_update_config().unwrap();
    assert_eq!(update.config_version(), CONFIG_SCHEMA_VERSION);
    let medicine = update.config().unwrap().medicine().unwrap();
    assert!(medicine.enabled());
    for (actual, expected) in [
        (medicine.life().unwrap(), &expected.life),
        (medicine.thew().unwrap(), &expected.thew),
        (medicine.mana().unwrap(), &expected.mana),
        (medicine.pet_life().unwrap(), &expected.pet_life),
    ] {
        assert_eq!(actual.enabled(), expected.enabled);
        assert_eq!(actual.threshold_percent(), expected.threshold_percent);
        assert_eq!(actual.interval_seconds(), expected.interval_seconds);
        assert_eq!(actual.item_name(), Some(expected.item_name.as_str()));
    }
}

#[test]
fn assistant_medicine_inbound_defaults_missing_rows_but_preserves_present_disabled_rule() {
    // Arrange: generated builder deliberately omits three rows.
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let name = builder.create_string("小还丹");
    let life = p::AssistantMedicineRule::create(
        &mut builder,
        &p::AssistantMedicineRuleArgs {
            enabled: false,
            threshold_percent: i32::MAX,
            interval_seconds: i32::MIN,
            item_name: Some(name),
        },
    );
    let medicine = p::AssistantMedicineConfig::create(
        &mut builder,
        &p::AssistantMedicineConfigArgs {
            enabled: true,
            life: Some(life),
            ..Default::default()
        },
    );
    let config = p::AssistantConfig::create(
        &mut builder,
        &p::AssistantConfigArgs {
            medicine: Some(medicine),
            ..Default::default()
        },
    );
    let changed = p::S2cAssistantConfigChanged::create(
        &mut builder,
        &p::S2cAssistantConfigChangedArgs {
            config_version: 4,
            config_revision: 13,
            validated_config: Some(config),
            ..Default::default()
        },
    );
    let root = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cAssistantConfigChanged,
            msg: Some(changed.as_union_value()),
        },
    );
    builder.finish_size_prefixed(root, None);
    // Act
    let decoded = decode_s2c(builder.finished_data());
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
    assert_eq!((config_version, config_revision), (4, 13));
    assert_eq!(
        validated_config.medicine,
        Config {
            enabled: true,
            life: Rule {
                enabled: false,
                threshold_percent: i32::MAX,
                interval_seconds: i32::MIN,
                item_name: "小还丹".into()
            },
            ..Default::default()
        }
    );
}

#[test]
fn assistant_medicine_inbound_keeps_four_distinct_source_rows_in_their_named_fields() {
    // Arrange: independent schema fixture; do not reuse the outbound codec.
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let mut row = |index: i32| {
        let name = builder.create_string(&format!("source-{index}"));
        p::AssistantMedicineRule::create(
            &mut builder,
            &p::AssistantMedicineRuleArgs {
                enabled: index % 2 == 0,
                threshold_percent: 20 + index,
                interval_seconds: index - 1,
                item_name: Some(name),
            },
        )
    };
    let (life, thew, mana, pet_life) = (row(0), row(1), row(2), row(3));
    let medicine = p::AssistantMedicineConfig::create(
        &mut builder,
        &p::AssistantMedicineConfigArgs {
            enabled: false,
            life: Some(life),
            thew: Some(thew),
            mana: Some(mana),
            pet_life: Some(pet_life),
        },
    );
    let config = p::AssistantConfig::create(
        &mut builder,
        &p::AssistantConfigArgs {
            medicine: Some(medicine),
            ..Default::default()
        },
    );
    let changed = p::S2cAssistantConfigChanged::create(
        &mut builder,
        &p::S2cAssistantConfigChangedArgs {
            config_version: 4,
            validated_config: Some(config),
            ..Default::default()
        },
    );
    let root = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cAssistantConfigChanged,
            msg: Some(changed.as_union_value()),
        },
    );
    builder.finish_size_prefixed(root, None);
    // Act
    let decoded = decode_s2c(builder.finished_data());
    // Assert
    let S2cKind::AssistantConfigChanged {
        validated_config, ..
    } = decoded
    else {
        panic!("config change")
    };
    let medicine = validated_config.medicine;
    assert!(!medicine.enabled);
    for (index, actual) in [
        &medicine.life,
        &medicine.thew,
        &medicine.mana,
        &medicine.pet_life,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            actual,
            &Rule {
                enabled: index % 2 == 0,
                threshold_percent: 20 + index as i32,
                interval_seconds: index as i32 - 1,
                item_name: format!("source-{index}"),
            }
        );
    }
}
