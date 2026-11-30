//! Test-only 仙侣助手 configuration frames.

use flatbuffers::FlatBufferBuilder;
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::frames::finish;

/// An idle snapshot with a validated config (pickup on, combat off).
pub(crate) fn assistant_with_config(config_revision: u64) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let pickup = p::AssistantActivityConfig::create(
        &mut b,
        &p::AssistantActivityConfigArgs {
            kind: p::AssistantActivityKind::Pickup,
            enabled: true,
            ..Default::default()
        },
    );
    let activities = b.create_vector(&[pickup]);
    let config = p::AssistantConfig::create(
        &mut b,
        &p::AssistantConfigArgs {
            activities: Some(activities),
            show_life: true,
            ..Default::default()
        },
    );
    let msg = p::S2cAssistantSnapshot::create(
        &mut b,
        &p::S2cAssistantSnapshotArgs {
            run_id: 7,
            runtime_revision: 3,
            config_revision,
            config_version: xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            validated_config: Some(config),
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cAssistantSnapshot, msg.as_union_value())
}

pub(crate) fn assistant_control_result(request_id: u64, rejected: bool, reason: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let reason = b.create_string(reason);
    let msg = p::S2cAssistantControlResult::create(
        &mut b,
        &p::S2cAssistantControlResultArgs {
            client_request_id: request_id,
            kind: if rejected {
                p::AssistantControlResultKind::InvalidConfig
            } else {
                p::AssistantControlResultKind::Accepted
            },
            reason: Some(reason),
            ..Default::default()
        },
    );
    finish(
        b,
        p::AnyS2c::S2cAssistantControlResult,
        msg.as_union_value(),
    )
}

/// A synchronised configuration whose 打怪 filter has an old exclusion rule.
pub(crate) fn assistant_with_legacy_filter() -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let name = b.create_string("山贼");
    let excluded = b.create_vector(&[name]);
    let filter = p::AssistantTargetFilter::create(
        &mut b,
        &p::AssistantTargetFilterArgs {
            exclude_exact_names: Some(excluded),
            ..Default::default()
        },
    );
    let combat = p::AssistantActivityConfig::create(
        &mut b,
        &p::AssistantActivityConfigArgs {
            kind: p::AssistantActivityKind::Combat,
            enabled: true,
            filter: Some(filter),
        },
    );
    let activities = b.create_vector(&[combat]);
    let config = p::AssistantConfig::create(
        &mut b,
        &p::AssistantConfigArgs {
            activities: Some(activities),
            ..Default::default()
        },
    );
    let msg = p::S2cAssistantSnapshot::create(
        &mut b,
        &p::S2cAssistantSnapshotArgs {
            config_revision: 5,
            config_version: xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            validated_config: Some(config),
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cAssistantSnapshot, msg.as_union_value())
}
