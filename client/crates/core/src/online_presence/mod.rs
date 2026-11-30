//! Which client a character is online with: 客户端在线 / 网页端在线.
//!
//! The server projects the client kind of each connected character to the
//! character itself, its friends, guild and team. The text web client and the
//! graphical client render the same indicator text from this model.

mod model;

pub use model::OnlineClient;

#[cfg(test)]
mod tests;
