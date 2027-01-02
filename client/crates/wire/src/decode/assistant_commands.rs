//! Messages the 仙侣助手 window sends.

use super::*;

/// Test and UI control-plane command using the same production FlatBuffers
/// boundary as every other assistant client. The server remains authoritative
/// for validation and revision arbitration.
pub fn encode_assistant_combat_config(
    client_request_id: u64,
    expected_runtime_revision: u64,
    expected_config_revision: u64,
) -> Vec<u8> {
    let config = AssistantConfigState {
        medicine: Default::default(),
        meditation: Default::default(),
        escape: Default::default(),
        auto_mount: false,
        chat: Default::default(),
        auto_team: false,
        auto_repair: false,
        auto_open_package: false,
        efficiency: Default::default(),
        show_life: true,
        auto_capture: false,
        auto_open_treasure: false,
        activities: vec![AssistantActivityConfigState {
            kind: p::AssistantActivityKind::Combat.0,
            enabled: true,
            filter: AssistantTargetFilterState {
                name_filter_enabled: Some(true),
                include_exact_names: vec!["七彩锦鸡".to_string()],
                ..Default::default()
            },
        }],
        attack_skills: vec![AssistantSkillSlotState {
            quick_slot: Some(0),
            min_interval_ms: 3_000,
            ..Default::default()
        }],
        support_skills: vec![AssistantSkillSlotState {
            quick_slot: Some(6),
            min_interval_ms: 30_000,
            ..Default::default()
        }],
    };
    encode_assistant_config(
        client_request_id,
        0,
        expected_runtime_revision,
        expected_config_revision,
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        &config,
    )
}

pub fn encode_assistant_config(
    client_request_id: u64,
    run_id: u64,
    expected_runtime_revision: u64,
    expected_config_revision: u64,
    config_version: u32,
    config_state: &AssistantConfigState,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let config = build_assistant_config(&mut b, config_state);
    let message = p::C2sAssistantUpdateConfig::create(
        &mut b,
        &p::C2sAssistantUpdateConfigArgs {
            client_request_id,
            run_id,
            expected_runtime_revision,
            expected_config_revision,
            config_version,
            config: Some(config),
        },
    );
    finish_c2s(
        b,
        p::AnyC2s::C2sAssistantUpdateConfig,
        message.as_union_value(),
    )
}

pub fn encode_assistant_snapshot_request(client_request_id: u64) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sAssistantSnapshotRequest::create(
        &mut b,
        &p::C2sAssistantSnapshotRequestArgs { client_request_id },
    );
    finish_c2s(
        b,
        p::AnyC2s::C2sAssistantSnapshotRequest,
        message.as_union_value(),
    )
}

pub fn encode_assistant_start(
    client_request_id: u64,
    expected_runtime_revision: u64,
    expected_config_revision: u64,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sAssistantStart::create(
        &mut b,
        &p::C2sAssistantStartArgs {
            client_request_id,
            expected_runtime_revision,
            expected_config_revision,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sAssistantStart, message.as_union_value())
}

pub fn encode_assistant_stop(
    client_request_id: u64,
    run_id: u64,
    expected_runtime_revision: u64,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sAssistantStop::create(
        &mut b,
        &p::C2sAssistantStopArgs {
            client_request_id,
            run_id,
            expected_runtime_revision,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sAssistantStop, message.as_union_value())
}

pub fn encode_assistant_exchange(command: xlqy_core::assistant::basic::ExchangeCommand) -> Vec<u8> {
    use xlqy_core::assistant::basic::{ExchangeCommand, ExchangeKind};
    let (kind, running) = match command {
        ExchangeCommand::Start(kind) => (kind, true),
        ExchangeCommand::Stop => (ExchangeKind::ImmortalDew, false),
    };
    let kind = match kind {
        ExchangeKind::ImmortalDew => p::AssistantExchangeKind::ImmortalDew,
        ExchangeKind::DemonSoul => p::AssistantExchangeKind::DemonSoul,
        ExchangeKind::TrialStone => p::AssistantExchangeKind::TrialStone,
    };
    let mut b = FlatBufferBuilder::new();
    let message =
        p::C2sAssistantExchange::create(&mut b, &p::C2sAssistantExchangeArgs { kind, running });
    finish_c2s(b, p::AnyC2s::C2sAssistantExchange, message.as_union_value())
}
