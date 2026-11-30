//! Source assistant statistics: names are display names, never positional IDs.
mod model;
pub use model::{AssistantNamedCount, StoredAssistantStatistics, SCHEMA_VERSION};
pub(crate) mod codec;
