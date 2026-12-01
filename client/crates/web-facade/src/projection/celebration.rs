//! 过关特效 view: the last stage clear for the page's fireworks overlay.
//! The page plays once per new `seq` (0 = nothing received yet), for
//! `duration_ms`; the banner shows `title` as the server wrote it.

use crate::game::CelebrationState;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct CelebrationView {
    /// Stage clears received; changes once per clear, 0 until the first.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub seq: u32,
    /// Wire `StageActivity`: 0 通天塔, 1 灵兽谷, 2 御风台.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub activity: u8,
    /// The cleared stage, 1-based (通天塔: the floor).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub stage: u32,
    /// Stages of the run; 0 when open-ended.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub stages: u32,
    /// The whole run was cleared (finale fireworks).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub finished: bool,
    /// Banner text, e.g. 通过第2个检查点（2/4）.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub title: String,
    /// How long the fireworks play (ms); 0 when nothing was received.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub duration_ms: u32,
}

pub fn project_celebration(state: &CelebrationState) -> CelebrationView {
    let Some(cleared) = state.last() else {
        return CelebrationView::default();
    };
    CelebrationView {
        seq: state.seq(),
        activity: cleared.activity,
        stage: u32::from(cleared.stage),
        stages: u32::from(cleared.stages),
        finished: cleared.finished,
        title: cleared.title.clone(),
        duration_ms: cleared.duration_ms(),
    }
}

#[cfg(test)]
mod tests;
