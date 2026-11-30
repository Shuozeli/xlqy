mod loading;
mod retention;

pub(super) use loading::{advance, advance_serial};
pub(super) use retention::{PreparedImages, MAX_LOCAL_IMAGES};

#[cfg(test)]
mod admission_tests;
#[cfg(test)]
mod tests;
