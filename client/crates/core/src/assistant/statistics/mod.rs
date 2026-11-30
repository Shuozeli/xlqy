mod model;
mod projection;
#[cfg(test)]
mod tests;
mod update;

pub use model::{Action, NamedCount, Snapshot};
pub use projection::{project, Line, View};
pub use update::apply_snapshot;
