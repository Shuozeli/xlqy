mod model;
mod pointer;

pub use model::CompanionCommand;
pub use pointer::{combat_object_command, has_living_companion, pointer_command};

#[cfg(test)]
mod tests;
