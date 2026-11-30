use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::{FlatBufferBuilder, WIPOffset};
use xlqy_core::assistant::medicine::{Config, Rule};

fn decode_rule(rule: Option<p::AssistantMedicineRule<'_>>) -> Rule {
    rule.map(|rule| Rule {
        enabled: rule.enabled(),
        threshold_percent: rule.threshold_percent(),
        interval_seconds: rule.interval_seconds(),
        item_name: rule.item_name().unwrap_or("").to_owned(),
    })
    .unwrap_or_default()
}

pub(crate) fn decode(config: Option<p::AssistantMedicineConfig<'_>>) -> Config {
    config
        .map(|config| Config {
            enabled: config.enabled(),
            life: decode_rule(config.life()),
            thew: decode_rule(config.thew()),
            mana: decode_rule(config.mana()),
            pet_life: decode_rule(config.pet_life()),
        })
        .unwrap_or_default()
}

fn encode_rule<'a>(
    builder: &mut FlatBufferBuilder<'a>,
    rule: &Rule,
) -> WIPOffset<p::AssistantMedicineRule<'a>> {
    let item_name = builder.create_string(&rule.item_name);
    p::AssistantMedicineRule::create(
        builder,
        &p::AssistantMedicineRuleArgs {
            enabled: rule.enabled,
            threshold_percent: rule.threshold_percent,
            interval_seconds: rule.interval_seconds,
            item_name: Some(item_name),
        },
    )
}

pub(crate) fn encode<'a>(
    builder: &mut FlatBufferBuilder<'a>,
    config: &Config,
) -> WIPOffset<p::AssistantMedicineConfig<'a>> {
    let life = encode_rule(builder, &config.life);
    let thew = encode_rule(builder, &config.thew);
    let mana = encode_rule(builder, &config.mana);
    let pet_life = encode_rule(builder, &config.pet_life);
    p::AssistantMedicineConfig::create(
        builder,
        &p::AssistantMedicineConfigArgs {
            enabled: config.enabled,
            life: Some(life),
            thew: Some(thew),
            mana: Some(mana),
            pet_life: Some(pet_life),
        },
    )
}
