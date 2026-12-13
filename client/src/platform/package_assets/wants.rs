//! What the renderer wants from the asset reader, in its order of need.
//!
//! The renderer fills this on every target; only the browser reader queues
//! asset work by it (`stream::turns`).

use std::collections::HashMap;
use std::sync::Arc;

/// How much the renderer wants a URL that has not loaded yet, least first
/// (the classes of the same names in `stream::turns`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Want {
    Sheet,
    Clip,
    Nearby,
    Now,
}

/// The URLs of one rendered frame that are wanted but not loaded.
pub type Wanted = HashMap<Arc<str>, Want>;
