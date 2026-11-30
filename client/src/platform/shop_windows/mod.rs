mod queue;
pub(crate) use queue::drain;
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) use queue::receive;
#[cfg(test)]
mod tests;
