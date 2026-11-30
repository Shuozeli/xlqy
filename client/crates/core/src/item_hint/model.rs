//! Renderer-neutral hint line model.

/// The colour role of one hint line; renderers map it to concrete colours.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HintTone {
    White,
    Red,
    Yellow,
    Cyan,
    Blue,
    Green,
    Purple,
    /// Item class colour, an index `0..=6` into the source `CLASS_COLORS`.
    Class(u8),
    /// The light-green item description text.
    Description,
}

impl HintTone {
    /// The class tone for a raw (possibly out-of-range) class value.
    pub(crate) fn class(value: i64) -> Self {
        Self::Class(value.clamp(0, 6) as u8)
    }
}

/// One rendered line of the item hint.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HintLine {
    pub text: String,
    pub tone: HintTone,
}

impl HintLine {
    pub(crate) fn new(text: impl Into<String>, tone: HintTone) -> Self {
        Self {
            text: text.into(),
            tone,
        }
    }
}
