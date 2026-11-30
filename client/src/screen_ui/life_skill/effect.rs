//! The Combined window's one-shot `m_Image` operation effect.

/// The `m_Image` frame (`m_Speed = 3`, `m_Once = TRUE`, Combined.cpp:101-104)
/// `elapsed_seconds` after the start. While the operation is still pending the
/// last frame holds; once it has finished the animation still plays through
/// once and then hides, so an instant 强化 (no 读条) keeps its effect.
pub(crate) fn effect_frame(
    pending: bool,
    elapsed_seconds: f64,
    frame_count: usize,
) -> Option<usize> {
    if frame_count == 0 {
        return None;
    }
    let index = (elapsed_seconds.max(0.0) * 25.0) as usize / 3;
    if pending {
        Some(index.min(frame_count - 1))
    } else {
        (index < frame_count).then_some(index)
    }
}

/// The Combined `m_Image` animation for the pending operation. BeginItem
/// picks it from the selected operation; RealEnhanceItem (强化) picks one of
/// `合成/分解/精炼/镶嵌/制器/制药` at random, which this derives from the
/// pending result so it stays fixed for the whole attempt.
pub(crate) fn effect_key(
    selected_operation: u8,
    result: Option<&xlqy_core::CraftResult>,
) -> &'static str {
    const ENHANCE_EFFECTS: [&str; 6] = [
        "effect-combine",
        "effect-decompose",
        "effect-refine",
        "effect-enchase",
        "effect-make",
        "effect-medicine",
    ];
    if let Some(result) =
        result.filter(|result| result.action == xlqy_core::craft_start::ENHANCE_ACTION)
    {
        let seed = result.gold ^ u64::from(result.numen.unsigned_abs());
        return ENHANCE_EFFECTS[(seed % ENHANCE_EFFECTS.len() as u64) as usize];
    }
    match selected_operation {
        0..=4 => "effect-make",
        5..=8 => "effect-medicine",
        9 => "effect-combine",
        10 => "effect-decompose",
        11 | 14 | 15 => "effect-refine",
        12 => "effect-enchase",
        _ => "effect-combine",
    }
}
