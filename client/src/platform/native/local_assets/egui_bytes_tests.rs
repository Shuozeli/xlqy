use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_ROOT: AtomicUsize = AtomicUsize::new(0);

#[test]
fn mime_sniffing_supports_registry_ids_without_file_extensions() {
    // Arrange
    let png = b"\x89PNG\r\n\x1a\nrest";
    let jpeg = b"\xff\xd8\xffrest";

    // Act
    let png_mime = guess_mime(png);
    let jpeg_mime = guess_mime(jpeg);
    let unknown = guess_mime(b"not an image");

    // Assert
    assert_eq!(png_mime, Some("image/png"));
    assert_eq!(jpeg_mime, Some("image/jpeg"));
    assert_eq!(unknown, None);
}

#[test]
fn package_loader_delivers_real_file_bytes_without_a_ui_thread_read() {
    // Arrange
    let sequence = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "xlqy-egui-loader-{}-{sequence}",
        std::process::id()
    ));
    std::fs::create_dir(&root).unwrap();
    let png = b"\x89PNG\r\n\x1a\nsource-art";
    std::fs::write(root.join("icon.png"), png).unwrap();
    let package = Arc::new(PackageAssets::from_entries(&root, &[("icon", "icon.png")]).unwrap());
    let loader = PackageBytesLoader::new(package).unwrap();
    let context = egui::Context::default();

    // Act
    let first = loader.load(&context, "xlqy://asset/icon").unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let loaded = loop {
        match loader.load(&context, "xlqy://asset/icon") {
            Ok(BytesPoll::Ready { bytes, mime, .. }) => break (bytes, mime),
            Ok(BytesPoll::Pending { .. }) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => panic!("package image did not load before deadline"),
        }
    };

    // Assert
    assert!(matches!(first, BytesPoll::Pending { .. }));
    assert!(matches!(loaded.0, Bytes::Shared(ref bytes) if &**bytes == png));
    assert_eq!(loaded.1.as_deref(), Some("image/png"));
    std::fs::remove_dir_all(root).unwrap();
}
