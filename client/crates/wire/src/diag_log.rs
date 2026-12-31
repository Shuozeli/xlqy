//! 3.0.8 on-demand client diagnostic log upload command (`S2cDiagnosticLogRequest`).
//!
//! Kept outside the size-pinned `decode.rs` (it decodes as `S2cKind::Other`,
//! like `resume_link`, `mailbox`, `feedback`, and `stage_clear`).

use crate::proto::wrapper::xlqy3::proto as p;

/// Decoded `S2cDiagnosticLogRequest` fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagLogRequest {
    pub request_id: String,
    pub upload_url: String,
    pub token: String,
    pub expires_unix_ms: u64,
    pub max_bytes: u32,
    pub include: String,
}

/// Whether an `S2cKind::Other` discriminant is `S2cDiagnosticLogRequest`.
pub fn is_diag_log_kind(kind: u8) -> bool {
    kind == p::AnyS2c::S2cDiagnosticLogRequest.0
}

/// Decode a size-prefixed `S2cDiagnosticLogRequest` frame, returning `None`
/// for any other frame or malformed buffer.
pub fn decode_diag_log_frame(frame: &[u8]) -> Option<DiagLogRequest> {
    let req = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame)
        .ok()?
        .msg_as_s2c_diagnostic_log_request()?;
    Some(DiagLogRequest {
        request_id: req.request_id().unwrap_or_default().to_owned(),
        upload_url: req.upload_url().unwrap_or_default().to_owned(),
        token: req.token().unwrap_or_default().to_owned(),
        expires_unix_ms: req.expires_unix_ms(),
        max_bytes: req.max_bytes(),
        include: req.include().unwrap_or_default().to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::{decode_s2c, S2cKind};

    #[test]
    fn diagnostic_log_request_decodes_via_other_kind() {
        let mut fbb = flatbuffers::FlatBufferBuilder::new();
        let request_id = fbb.create_string("diag-1700000000000-aabbcc");
        let upload_url = fbb.create_string("https://diag.example.com/v1/diag-log");
        let token = fbb.create_string("deadbeef");
        let include = fbb.create_string("game,launcher");
        let req = p::S2cDiagnosticLogRequest::create(
            &mut fbb,
            &p::S2cDiagnosticLogRequestArgs {
                request_id: Some(request_id),
                upload_url: Some(upload_url),
                token: Some(token),
                expires_unix_ms: 1_700_000_600_000,
                max_bytes: 524_288,
                include: Some(include),
            },
        );
        let wrapper = p::S2cWrapper::create(
            &mut fbb,
            &p::S2cWrapperArgs {
                msg_type: p::AnyS2c::S2cDiagnosticLogRequest,
                msg: Some(req.as_union_value()),
            },
        );
        fbb.finish_size_prefixed(wrapper, None);
        let bytes = fbb.finished_data();

        assert!(matches!(decode_s2c(bytes), S2cKind::Other(k) if is_diag_log_kind(k)));
        assert_eq!(
            decode_diag_log_frame(bytes),
            Some(DiagLogRequest {
                request_id: "diag-1700000000000-aabbcc".into(),
                upload_url: "https://diag.example.com/v1/diag-log".into(),
                token: "deadbeef".into(),
                expires_unix_ms: 1_700_000_600_000,
                max_bytes: 524_288,
                include: "game,launcher".into(),
            })
        );
    }
}
