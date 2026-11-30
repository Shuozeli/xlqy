mod model;
#[cfg(test)]
mod tests;
mod update;
pub use model::{AssistantWindow, WindowCommand, WindowEvent};
pub(crate) use update::reduce;
