//! Preserve completion counters independently of visible/active quest rows.
mod decode;
pub(crate) use decode::completion_counts;
#[cfg(test)]
mod tests;
