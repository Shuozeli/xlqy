//! The admin tool: look at and mend what characters have while the server
//! runs (docs/admin-tool.md, docs/design/admin-tool.md).
//!
//! `server admin …` sends its arguments over a private Unix socket to the
//! running server, which does the work and answers with text. The socket
//! exists only with `--admin-socket`.

#![cfg_attr(not(unix), allow(dead_code))]

mod cli;
#[cfg(unix)]
mod client;
mod commands;
pub(crate) mod edit;
mod engine;
mod ledger;
pub(crate) mod places;
mod report;
#[cfg(unix)]
mod socket;
mod undo;
#[cfg(unix)]
mod wire;

pub use cli::AdminArgs;
#[cfg(unix)]
pub use client::run as run_client;
#[cfg(unix)]
pub(crate) use socket::AdminSocket;
#[cfg(all(test, unix))]
pub(crate) use {client::ask, wire::Answer};

#[cfg(all(test, unix))]
mod command_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod engine_tests;
#[cfg(test)]
mod race_tests;
#[cfg(test)]
mod rig_tests;
#[cfg(all(test, unix))]
mod wire_tests;
