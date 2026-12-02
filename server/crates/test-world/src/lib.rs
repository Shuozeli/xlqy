//! Strict, declarative preconditions for XLQY tests.
//!
//! This crate owns only the Arrange model. It does not write storage, start a
//! server, expose a network endpoint, or execute scenario actions.

mod catalogue;
mod error;
mod model;
mod report;
mod validate;

pub use catalogue::{ItemReference, ReferenceCatalogue, SkillReference, StaticReferenceCatalogue};
pub use error::{ParseError, ValidationErrors, ValidationIssue};
pub use model::*;
pub use report::{RedactedAccountReport, ResolvedWorldReport};
pub use validate::{
    source_account_id_problem, source_password_problem, SOURCE_ACCOUNT_MAX_BYTES,
    SOURCE_PASSWORD_MAX_CHARS,
};

/// Parse a strict test-world declaration. Unknown fields are rejected by every
/// model type rather than being silently ignored.
pub fn parse(source: &str) -> Result<TestWorld, ParseError> {
    serde_json::from_str(source).map_err(ParseError::from)
}
