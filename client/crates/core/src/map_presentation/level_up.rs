//! `KmGame::RecvSpcLevel` (GameClient/Src/GameMain.cpp 1415-1426) shows
//! `恭喜升级！请查看 %d 级提示。` through `KmMessageTip::ShowTip`, which plays
//! `\Sound\效果\006.wav` (GameClient/Src/MessageTip.cpp 53-61). Either tip
//! button closes it; 接受 additionally runs the 系统提示 talk script.

/// Source sound of `KmMessageTip::ShowTip`.
pub const LEVEL_UP_TIP_SOUND_SOURCE: &str = "\\Sound\\效果\\006.wav";

/// The exact source tip text for `level`.
pub fn level_up_tip(level: u8) -> String {
    crate::tr!(fmt "恭喜升级！请查看 {level} 级提示。")
}

/// The one global MessageTip slot used by the level-up hint. A later
/// `ShowTip` replaces the visible text, as `GmStrLCopy(m_Hint, ...)` does.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LevelUpTip {
    level: Option<u8>,
}

impl LevelUpTip {
    pub fn show(&mut self, level: u8) {
        self.level = Some(level);
    }

    pub fn dismiss(&mut self) {
        self.level = None;
    }

    /// The visible tip text, if the tip is showing.
    pub fn message(&self) -> Option<String> {
        self.level.map(level_up_tip)
    }
}
