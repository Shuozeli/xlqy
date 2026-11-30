//! Cross-map routes through map transition portals (源 trap regions).
//!
//! A client knows the static portal table (`PortalLink`s). The planner finds
//! the fewest-hop chain of unconditional portals from the current map to a
//! destination map; the caller walks to each portal in turn with the normal
//! local navigator and continues after every authoritative map change.

mod graph;

pub use graph::{PortalGraph, PortalLink};

#[cfg(test)]
mod tests;
