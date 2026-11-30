use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::{FlatBufferBuilder, WIPOffset};
use xlqy_core::assistant::chat::Config;

pub(crate) fn decode(value: Option<p::AssistantChatConfig<'_>>) -> Config {
    value
        .map(|v| Config {
            enabled: v.enabled(),
            channel: v.channel(),
            interval_seconds: v.interval_seconds(),
            lines: v
                .lines()
                .map(|lines| lines.iter().map(str::to_owned).collect())
                .unwrap_or_default(),
        })
        .unwrap_or_default()
}

pub(crate) fn encode<'a>(
    b: &mut FlatBufferBuilder<'a>,
    v: &Config,
) -> WIPOffset<p::AssistantChatConfig<'a>> {
    let strings: Vec<_> = v.lines.iter().map(|line| b.create_string(line)).collect();
    let lines = b.create_vector(&strings);
    p::AssistantChatConfig::create(
        b,
        &p::AssistantChatConfigArgs {
            enabled: v.enabled,
            channel: v.channel,
            interval_seconds: v.interval_seconds,
            lines: Some(lines),
        },
    )
}
