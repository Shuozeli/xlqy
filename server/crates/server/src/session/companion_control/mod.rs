mod dispatch;
#[cfg(test)]
use dispatch::{handle, select_combat_object};
pub(super) use dispatch::{handle_in, select_combat_object_in};

#[cfg(test)]
mod tests;
