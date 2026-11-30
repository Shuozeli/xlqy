//! The original client's assistant `config.cfg` (GBK INI). Reading and
//! writing the file goes through the browser file picker, so the codec is
//! compiled for the web target and its tests; native builds only carry the
//! decoded model.

#[cfg(any(target_arch = "wasm32", test))]
mod decode;
#[cfg(any(target_arch = "wasm32", test))]
mod encode;
mod model;
#[cfg(any(target_arch = "wasm32", test))]
mod parser;

#[cfg(test)]
mod tests;

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) const SOURCE_FILE_ACCEPT: &str = ".cfg,text/plain";
pub(crate) const SOURCE_FILE_NAME: &str = "config.cfg";

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) use decode::decode;
#[cfg(test)]
pub(crate) use encode::encode;
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) use encode::encode_file;
pub(crate) use model::ImportedFile;
