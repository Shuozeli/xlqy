//! Equipment progression v2 (2026-11-19 / 2026-11-21):
//!
//! * [`classes`]: source item classes and the `SetItemAppe` roll table.
//! * [`inlay`]: uncapped single-attribute gem inlay with exponential cost.
//! * [`forge`]: 欧冶子 锻造神器 (仙器 → 神器, same template).
//! * [`refine`]: 欧冶子 洗练 lines with tiers, pity and locks.
//! * [`enhance_pity`]: 强化保底.
pub(crate) mod classes;
pub(crate) mod enhance_pity;
pub(crate) mod forge;
pub(crate) mod inlay;
pub(crate) mod inlay_declaration;
pub(crate) mod recycle;
pub(crate) mod recycle_decompose;
pub(crate) mod recycle_declaration;
pub(crate) mod refine;
pub(crate) mod refine_declaration;
