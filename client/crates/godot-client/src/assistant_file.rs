//! 保存设置 / 读取设置: the desktop's `config.cfg` through the phone's own file
//! page (`AssistantFile.gd`), which needs no permission.

use godot::prelude::*;

use crate::assistant::config_file::SOURCE_FILE_NAME;
use crate::assistant_window::file_text;
use crate::XlqyBridge;

/// A heading every assistant settings file has. The phone's file page lists
/// every file, and a missing setting reads as its default, so loading a wrong
/// file would silently reset everything.
const HEADING: &str = "[基本设置]";

/// The text of a settings file: UTF-8, else GB18030, as in the browser.
fn decode_text(bytes: &[u8]) -> Result<String, String> {
    let utf8 = encoding_rs::UTF_8.decode_with_bom_removal(bytes);
    let (text, broken) = if utf8.1 {
        encoding_rs::GB18030.decode_without_bom_handling(bytes)
    } else {
        utf8
    };
    if broken || !text.contains(HEADING) {
        return Err("这不是助手设置文件".into());
    }
    Ok(text.into_owned())
}

fn import(bytes: &[u8]) -> Result<(), String> {
    file_text::load(&decode_text(bytes)?)
}

#[godot_api(secondary)]
impl XlqyBridge {
    #[func]
    pub fn assistant_file_name(&self) -> GString {
        GString::from(SOURCE_FILE_NAME)
    }

    /// `{bytes, error}`: the last applied settings and the statistics.
    #[func]
    pub fn assistant_file_export(&self) -> VarDictionary {
        let mut out = VarDictionary::new();
        match file_text::saved_bytes() {
            Ok(bytes) => {
                out.set("bytes", &PackedByteArray::from(bytes.as_slice()));
                out.set("error", "");
            }
            Err(error) => out.set("error", error.as_str()),
        }
        out
    }

    /// Why the file could not be loaded; empty when it was.
    #[func]
    pub fn assistant_file_import(&self, bytes: PackedByteArray) -> GString {
        GString::from(&import(bytes.as_slice()).err().unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_as_utf8_or_gb18030() {
        // Arrange
        let source = "[基本设置]\r\n自动组队=0\r\n";
        let (gbk, _, _) = encoding_rs::GBK.encode(source);
        // Act
        let texts = [decode_text(source.as_bytes()), decode_text(&gbk)];
        // Assert
        assert!(texts.iter().all(|text| text.as_deref() == Ok(source)));
    }

    #[test]
    fn a_file_that_is_not_the_assistants_is_refused() {
        // Arrange
        let photo = [0xFFu8, 0xD8, 0xFF, 0xE0, 0x00];
        // Act
        let answers = [decode_text(&photo), decode_text("随便一段话".as_bytes())];
        // Assert
        assert!(answers.iter().all(Result::is_err));
    }
}
