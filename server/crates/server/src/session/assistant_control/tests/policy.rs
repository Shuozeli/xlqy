use super::super::policy::{accepted, is_toggle};
use crate::session::{Out, Outgoing};
use xlqy3_shared::{encode::encode_s2c, models::*};

/// What a handler queued: these encoded bytes as one write.
fn queued(bytes: &[u8]) -> Out {
    let mut out = Out::new();
    out.push(Outgoing::Encoded(bytes.to_vec()));
    out
}

fn receipt(request_id: u64, kind: AssistantControlResultKind) -> Vec<u8> {
    encode_s2c(&S2cMsg::AssistantControlResult {
        client_request_id: request_id,
        run_id: 1,
        runtime_revision: 1,
        config_revision: 1,
        kind,
        reason: String::new(),
    })
}

#[test]
fn only_a_complete_single_matching_accepted_receipt_drives_pose_actions() {
    // Arrange
    let valid = receipt(42, AssistantControlResultKind::Accepted);
    let mut malformed = valid.clone();
    malformed.extend([0, 1]);
    let mut duplicate = valid.clone();
    duplicate.extend(&valid);
    let rejected = receipt(42, AssistantControlResultKind::NotRunning);
    let unrelated = receipt(43, AssistantControlResultKind::Accepted);
    for (bytes, expected) in [
        (&valid, true),
        (&malformed, false),
        (&duplicate, false),
        (&rejected, false),
        (&unrelated, false),
        (&Vec::new(), false),
    ] {
        // Act
        let result = accepted(&queued(bytes), 42);
        // Assert
        assert_eq!(result, expected);
    }
}

#[test]
fn all_truncated_receipts_fail_closed() {
    // Arrange
    let bytes = receipt(42, AssistantControlResultKind::Accepted);
    for end in 0..bytes.len() {
        // Act
        let result = accepted(&queued(&bytes[..end]), 42);
        // Assert
        assert!(!result, "truncated at {end}");
    }
}

#[test]
fn updates_and_snapshot_reads_are_not_pose_toggles() {
    // Arrange
    let message = C2sMsg::AssistantUpdateConfig {
        client_request_id: 1,
        run_id: 0,
        expected_runtime_revision: 0,
        expected_config_revision: 1,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        config: Default::default(),
    };
    // Act
    let result = is_toggle(&message);
    // Assert
    assert!(!result);
}
