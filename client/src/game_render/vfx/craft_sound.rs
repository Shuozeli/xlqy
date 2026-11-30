//! The 生活技能 operation start sound.
//!
//! `KmCombined::BeginItem` (GameClient/Src/Combined.cpp:520) and
//! `KmCombined::RealEnhanceItem` (Combined.cpp:1326) call
//! `GpWavList->Play("\Sound\物件\鉴定.wav", 0, 0)` in the same step that
//! starts the window's one-shot `m_Image` effect. Here that step is an
//! accepted `Pending` craft result (`WorldSnapshot::craft_effect_start`),
//! which also starts the life-skill window's effect clock.

/// Exported copy of `\Sound\物件\鉴定.wav`: the items UI manifest's
/// `identify` sound (same SHA-256 as the source wav).
pub(crate) const CRAFT_START_SOUND: &str = "assets/ui/items/identify.wav";

/// Whether the started-operation serial `current` is a new operation start
/// since `last`; updates `last`. A cleared world (no start yet) resets the
/// tracker, so the first start after a reconnect still sounds.
pub(crate) fn craft_start_sounds(last: &mut Option<u32>, current: Option<u32>) -> bool {
    let started = current.is_some() && current != *last;
    *last = current;
    started
}
