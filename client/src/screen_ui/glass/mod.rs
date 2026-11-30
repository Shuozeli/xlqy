//! The 活动中心 (activity hub) glass style shared by every remake-only sheet:
//! the 活动中心 itself, 系统设置, 宝石镶嵌, 装备回收 and 自动强化. The
//! palette and surface painters stay in `activity_hub::{theme, fx}`; this
//! module owns the sheet frame and the controls built on them, so the sheets
//! look alike without copying each other. Source-art (DFM) windows keep their
//! original images and do not use it.

mod controls;
mod sheet;

pub(crate) use controls::{
    capsule_button, close_button, font, label, paint_capsule, paragraph, segmented, text,
    text_trace, toggle_row, Capsule, Place, Segment, SourceRect,
};
#[cfg(test)]
pub(crate) use sheet::close_rect;
pub(crate) use sheet::{header, paint_sheet, Header};
