mod event;
mod model;
mod projection;
pub use event::Edit;
pub use model::{Config, Resource, Rule};
pub use projection::append_item_choices;
#[cfg(test)]
mod tests;
