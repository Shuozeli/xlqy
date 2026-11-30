//! Typed TopTen protocol boundary; no UI or platform state.
mod decode;
mod encode;
#[cfg(test)]
mod tests;

pub(crate) use decode::decode;
pub(crate) use encode::encode;
