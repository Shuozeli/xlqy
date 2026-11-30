use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::{FlatBufferBuilder, WIPOffset};
use xlqy_core::assistant::meditation::{Config, Rule};

fn decode_rule(rule: Option<p::AssistantMeditationRule<'_>>) -> Rule {
    rule.map(|rule| Rule {
        enabled: rule.enabled(),
        threshold_percent: rule.threshold_percent(),
    })
    .unwrap_or_default()
}

pub(crate) fn decode(config: Option<p::AssistantMeditationConfig<'_>>) -> Config {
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
) -> WIPOffset<p::AssistantMeditationRule<'a>> {
    p::AssistantMeditationRule::create(
        builder,
        &p::AssistantMeditationRuleArgs {
            enabled: rule.enabled,
            threshold_percent: rule.threshold_percent,
        },
    )
}

pub(crate) fn encode<'a>(
    builder: &mut FlatBufferBuilder<'a>,
    config: &Config,
) -> WIPOffset<p::AssistantMeditationConfig<'a>> {
    let life = encode_rule(builder, &config.life);
    let thew = encode_rule(builder, &config.thew);
    let mana = encode_rule(builder, &config.mana);
    let pet_life = encode_rule(builder, &config.pet_life);
    p::AssistantMeditationConfig::create(
        builder,
        &p::AssistantMeditationConfigArgs {
            enabled: config.enabled,
            life: Some(life),
            thew: Some(thew),
            mana: Some(mana),
            pet_life: Some(pet_life),
        },
    )
}
