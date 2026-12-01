//! 过关特效 (`stage_clear.fbs`): the `S2cStageCleared` message clients turn
//! into fireworks when a 通天塔 floor, a 灵兽谷 wave or a 御风台 checkpoint
//! is cleared. Presentation only.

use crate::models::S2cMsg;
use crate::proto::wrapper::xlqy3::proto as p;
use anyhow::{anyhow, Result};
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

/// `StageActivity` wire values.
pub const TOWER: u8 = 0;
pub const BEAST_VALLEY: u8 = 1;
pub const WIND_TERRACE: u8 = 2;

pub(crate) fn encode_s2c<'a>(
    b: &mut FlatBufferBuilder<'a>,
    activity: u8,
    stage: u16,
    stages: u16,
    finished: bool,
    title: &str,
) -> (p::AnyS2c, WIPOffset<UnionWIPOffset>) {
    let title = b.create_string(title);
    let body = p::S2cStageCleared::create(
        b,
        &p::S2cStageClearedArgs {
            activity: p::StageActivity(activity),
            stage,
            stages,
            finished,
            title: Some(title),
        },
    );
    (p::AnyS2c::S2cStageCleared, body.as_union_value())
}

pub(crate) fn decode_s2c(wrapper: p::S2cWrapper<'_>) -> Result<S2cMsg> {
    let body = wrapper
        .msg_as_s2c_stage_cleared()
        .ok_or_else(|| anyhow!("missing S2cStageCleared"))?;
    Ok(S2cMsg::StageCleared {
        activity: body.activity().0,
        stage: body.stage(),
        stages: body.stages(),
        finished: body.finished(),
        title: body.title().unwrap_or_default().to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::{decode_s2c, encode_s2c};

    #[test]
    fn a_cleared_stage_round_trips_through_the_s2c_wrapper() {
        // Arrange
        let msg = S2cMsg::StageCleared {
            activity: WIND_TERRACE,
            stage: 2,
            stages: 4,
            finished: false,
            title: "通过第2个检查点（2/4）".into(),
        };

        // Act
        let back = decode_s2c(&encode_s2c(&msg)).expect("decoded");

        // Assert
        assert!(matches!(
            back,
            S2cMsg::StageCleared { activity: WIND_TERRACE, stage: 2, stages: 4, finished: false, ref title }
                if title == "通过第2个检查点（2/4）"
        ));
    }
}
