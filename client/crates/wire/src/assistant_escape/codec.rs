use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::{FlatBufferBuilder, WIPOffset};
use xlqy_core::assistant::escape::Config;
pub(crate) fn decode(config: Option<p::AssistantEscapeConfig<'_>>) -> Config {
    config
        .map(|v| Config {
            enabled: v.enabled(),
            green: v.green(),
            blue: v.blue(),
            purple: v.purple(),
            gold: v.gold(),
        })
        .unwrap_or_default()
}
pub(crate) fn encode<'a>(
    b: &mut FlatBufferBuilder<'a>,
    v: &Config,
) -> WIPOffset<p::AssistantEscapeConfig<'a>> {
    p::AssistantEscapeConfig::create(
        b,
        &p::AssistantEscapeConfigArgs {
            enabled: v.enabled,
            green: v.green,
            blue: v.blue,
            purple: v.purple,
            gold: v.gold,
        },
    )
}
