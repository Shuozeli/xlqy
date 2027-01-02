//! Warehouse paging uses physical indices, including in compact search results.
mod projection;
mod selection;

pub(crate) use projection::project;
pub use projection::{StorageCell, StorageView};
pub use selection::{Edit, Selection};
