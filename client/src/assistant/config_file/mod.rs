//! The original client's assistant `config.cfg` (GBK INI). Reading and
//! writing the file goes through the browser's file picker or the phone's, so
//! the codec is compiled for those and the tests; other native builds only
//! carry the decoded model.

#[cfg(any(target_arch = "wasm32", test, feature = "godot_host"))]
mod decode;
#[cfg(any(target_arch = "wasm32", test, feature = "godot_host"))]
mod encode;
mod model;
#[cfg(any(target_arch = "wasm32", test, feature = "godot_host"))]
mod parser;

#[cfg(test)]
mod tests;

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) const SOURCE_FILE_ACCEPT: &str = ".cfg,text/plain";
pub(crate) const SOURCE_FILE_NAME: &str = "config.cfg";

#[cfg(any(target_arch = "wasm32", test, feature = "godot_host"))]
pub(crate) use decode::decode;
#[cfg(test)]
pub(crate) use encode::encode;
#[cfg(any(target_arch = "wasm32", test, feature = "godot_host"))]
pub(crate) use encode::encode_file;
pub(crate) use model::ImportedFile;
