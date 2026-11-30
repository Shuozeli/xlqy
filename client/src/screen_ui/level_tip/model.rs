//! Pure visibility and close rules of the level-up tip.

use xlqy_core::map_presentation::LevelUpTip;

/// The tip text to paint, unless a server prompt holds the MessageTip.
pub(super) fn visible_message(tip: &LevelUpTip, server_prompt_visible: bool) -> Option<String> {
    (!server_prompt_visible).then(|| tip.message()).flatten()
}

/// `OnLevelOk` (接受) and the empty cancel handler (拒绝) both hide the tip.
pub(super) fn closes((accepted, rejected): (bool, bool)) -> bool {
    accepted || rejected
}
