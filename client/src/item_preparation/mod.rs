//! Source 准备时间 bar for a delayed item use (`准备使用`).
//!
//! `KmEquip::UseItem` (GameClient Equip.cpp:653-666) shows the same
//! `KmStatus` 准备时间/准备进度 bar as a skill preparation
//! (`SetSpeed(4, m_DispName)`, Status.cpp:349-364, 744-768) for the 100
//! activation `m_Delay`. The bar hides when `m_Delay` reaches zero or
//! `KmNpc::DoRun/DoStand` zero it (blade2 KmNpc.cpp:203-211, 276-289); the
//! authoritative server reports that interruption as a typed `Cancelled`
//! presentation.

mod model;
mod state;

pub use model::{feedback_from_action, owns_cancellation};
pub use state::{advance_item_preparation, enqueue};
