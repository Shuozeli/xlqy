//! xlqy3-e2e — in-process end-to-end test framework.
//!
//! Re-exports the framework so test modules can just write:
//!
//!   use xlqy3_e2e::*;

pub mod framework;
pub use framework::{TestClient, TestServer};
