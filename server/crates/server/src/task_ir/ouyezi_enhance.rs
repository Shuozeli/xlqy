//! 欧冶子 强化装备 host-call constants.
//!
//! `talk/杭州城/欧冶子.xlqy` directly calls `PromptEnhanceItem()`, and
//! `talk/主角/强化.xlqy` runs `RunTask("\task\活动\装备强化.txt")` without the
//! original `Sleep(75)` cast bar (owner decisions 2026-11-23).

pub(super) const PROMPT_HOST: &str = "PromptEnhanceItem";
/// `RealEnhanceItem`'s `GpScript->Load("\\Talk\\主角\\强化.txt")`.
pub(crate) const CONFIRM_SCRIPT: &str = xlqy3_shared::tr!(r"talk\主角\强化.txt");
