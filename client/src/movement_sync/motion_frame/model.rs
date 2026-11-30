use xlqy_core::{ActorMotionEvent, WorldSnapshot};

pub(crate) struct MotionFrame<'a> {
    pub world: &'a WorldSnapshot,
    pub placement_revision: u64,
    pub now_ms: u64,
    pub events: Vec<ActorMotionEvent>,
}
