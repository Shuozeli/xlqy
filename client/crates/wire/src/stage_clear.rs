//! `stage_clear.fbs` → `xlqy_core::stage_clear`: the 过关特效 frame. It is
//! outside `S2cKind` (`decode_s2c` reports it as `Other`), so clients
//! without fireworks ignore it.

use xlqy_core::stage_clear::StageCleared;

use crate::proto::wrapper::xlqy3::proto as p;

/// Whether an `S2cKind::Other` discriminant is a 过关特效 frame.
pub fn is_stage_clear_kind(kind: u8) -> bool {
    kind == p::AnyS2c::S2cStageCleared.0
}

/// Decode a size-prefixed `S2cStageCleared`; `None` for anything else or a
/// frame that fails verification.
pub fn decode_stage_clear_frame(frame: &[u8]) -> Option<StageCleared> {
    let w = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    let s = w.msg_as_s2c_stage_cleared()?;
    Some(StageCleared {
        activity: s.activity().0,
        stage: s.stage(),
        stages: s.stages(),
        finished: s.finished(),
        title: s.title().unwrap_or_default().to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(finished: bool) -> Vec<u8> {
        let mut b = flatbuffers::FlatBufferBuilder::new();
        let title = b.create_string("御风台通关！评分S");
        let body = p::S2cStageCleared::create(
            &mut b,
            &p::S2cStageClearedArgs { activity: p::StageActivity(2), stage: 4, stages: 4, finished, title: Some(title) },
        );
        let wrapper = p::S2cWrapper::create(&mut b, &p::S2cWrapperArgs { msg_type: p::AnyS2c::S2cStageCleared, msg: Some(body.as_union_value()) });
        b.finish_size_prefixed(wrapper, None);
        b.finished_data().to_vec()
    }

    #[test]
    fn a_stage_clear_frame_decodes_into_the_client_model() {
        // Arrange
        let bytes = frame(true);

        // Act
        let cleared = decode_stage_clear_frame(&bytes).expect("decoded");

        // Assert
        assert_eq!(
            cleared,
            StageCleared { activity: 2, stage: 4, stages: 4, finished: true, title: "御风台通关！评分S".into() }
        );
        let kind = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes).unwrap().msg_type().0;
        assert!(is_stage_clear_kind(kind));
    }

    #[test]
    fn a_truncated_frame_is_ignored() {
        // Arrange
        let bytes = frame(false);

        // Act
        let cleared = decode_stage_clear_frame(&bytes[..bytes.len() / 2]);

        // Assert
        assert!(cleared.is_none());
    }
}
