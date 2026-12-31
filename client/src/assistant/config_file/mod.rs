//! The original client's assistant `config.cfg` (GBK INI). Reading and
//! writing the file goes through each client's own file picker.

mod decode;
mod encode;
mod model;
mod parser;

#[cfg(test)]
mod tests;

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) const SOURCE_FILE_ACCEPT: &str = ".cfg,text/plain";
pub(crate) const SOURCE_FILE_NAME: &str = "config.cfg";

pub(crate) use decode::decode;
#[cfg(test)]
pub(crate) use encode::encode;
pub(crate) use encode::encode_file;
pub(crate) use model::ImportedFile;
