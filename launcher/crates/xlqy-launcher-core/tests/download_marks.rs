//! The mark that a browser puts on a downloaded file belongs to the system
//! and the player: the launcher takes it away from no file.
#![cfg(any(windows, target_os = "macos"))]

mod common;

use std::fs;
use std::path::Path;

use common::packs::*;
use xlqy_launcher_core::paths::{InstallPaths, LAUNCHER_EXE_REL};
use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::setup::run_setup_from;

#[cfg(windows)]
mod mark {
    use super::*;
    const TEXT: &str = "[ZoneTransfer]\r\nZoneId=3\r\n";
    fn stream(file: &Path) -> std::path::PathBuf {
        let mut name = file.as_os_str().to_owned();
        name.push(":Zone.Identifier");
        name.into()
    }
    pub fn put(file: &Path) {
        fs::write(stream(file), TEXT).unwrap();
    }
    pub fn is_whole(file: &Path) -> bool {
        fs::read_to_string(stream(file)).is_ok_and(|text| text == TEXT)
    }
}

#[cfg(target_os = "macos")]
mod mark {
    use super::*;
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    const NAME: &std::ffi::CStr = c"com.apple.quarantine";
    const TEXT: &[u8] = b"0081;00000000;Test;";
    pub fn put(file: &Path) {
        let file = CString::new(file.as_os_str().as_bytes()).unwrap();
        let done = unsafe { libc::setxattr(file.as_ptr(), NAME.as_ptr(), TEXT.as_ptr().cast(), TEXT.len(), 0, 0) };
        assert_eq!(done, 0, "{}", std::io::Error::last_os_error());
    }
    pub fn is_whole(file: &Path) -> bool {
        let (file, mut text) = (CString::new(file.as_os_str().as_bytes()).unwrap(), [0u8; 64]);
        let size = unsafe { libc::getxattr(file.as_ptr(), NAME.as_ptr(), text.as_mut_ptr().cast(), text.len(), 0, 0) };
        size > 0 && text.starts_with(TEXT)
    }
}

#[test]
fn a_setup_that_installs_itself_keeps_the_mark_of_the_download() {
    // Arrange
    let f = Fixture::new();
    let program = f.work.join(if cfg!(windows) { "XLQY-Setup.exe" } else { "XLQY 安装程序.app" });
    let exe = if cfg!(windows) { program.clone() } else { program.join("Contents/MacOS/xlqy-launcher") };
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, "this launcher").unwrap();
    mark::put(&program);
    mark::put(&exe);
    let paths = InstallPaths::under(&f.work.join("home"));

    // Act: twice, the second time over the first
    for _ in 0..2 {
        run_setup_from(&paths, &f.config("unused", NOWHERE), None, Some(&program), &Network::default(), &Progress::default())
            .unwrap();
    }

    // Assert
    assert!(mark::is_whole(&paths.app_dir.join(LAUNCHER_EXE_REL)));
    assert!(mark::is_whole(&paths.installed_launcher()));
    assert!(mark::is_whole(&program) && mark::is_whole(&exe));
}

/// No code of the launcher names such a mark at all.
#[test]
fn no_program_source_names_the_mark_of_a_download() {
    // Arrange
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut folders = vec![crates.join("xlqy-launcher-core/src"), crates.join("xlqy-launcher/src")];
    let (mut seen, mut named) = (0, Vec::new());

    // Act
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                seen += 1;
                let text = fs::read_to_string(&path).unwrap().to_lowercase();
                if ["zone.identifier", "com.apple.quarantine", "removexattr", "unblock-file"].iter().any(|word| text.contains(word)) {
                    named.push(path);
                }
            }
        }
    }

    // Assert
    assert!(seen > 30, "{seen}");
    assert!(named.is_empty(), "{named:?}");
}
