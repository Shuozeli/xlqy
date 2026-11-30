use super::{compile_manifest, compile_manifest_with_paths};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_ROOT: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    root: PathBuf,
    source: serde_json::Value,
}

impl Fixture {
    fn new() -> Self {
        let client = Path::new(option_env!("CARGO_MANIFEST_DIR").unwrap_or("client"));
        let source = std::fs::read(client.join("../data/items/mounts.json")).unwrap();
        let mut source: serde_json::Value = serde_json::from_slice(&source).unwrap();
        simplify_layers(&mut source);
        let sequence = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "xlqy-mount-declaration-{}-{sequence}",
            std::process::id()
        ));
        std::fs::create_dir_all(root.join("mounts/sheets")).unwrap();
        std::fs::copy(
            client.join("../assets/ui/items/vending-sign_f000.png"),
            root.join("mounts/sheets/fixture.png"),
        )
        .unwrap();
        Self { root, source }
    }

    fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec(&self.source).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}

fn simplify_layers(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(object) => {
            // Packed rider glows have their own validator and real-data test.
            object.remove("weapon_effect");
            if object.contains_key("sheet") {
                object.insert(
                    "sheet".into(),
                    serde_json::json!("/static/mounts/sheets/fixture.png"),
                );
                object.insert("frame_width".into(), serde_json::json!(2));
                object.insert("frame_height".into(), serde_json::json!(1));
                object.insert("center_x".into(), serde_json::json!(0));
                object.insert("center_y".into(), serde_json::json!(0));
            }
            for child in object.values_mut() {
                simplify_layers(child);
            }
        }
        serde_json::Value::Array(entries) => {
            for child in entries {
                simplify_layers(child);
            }
        }
        _ => {}
    }
}

#[test]
fn source_v2_compiles_all_mount_and_rider_visuals() {
    // Arrange
    let fixture = Fixture::new();

    // Act
    let rust = compile_manifest(&fixture.bytes(), &fixture.root).unwrap();

    // Assert
    assert_eq!(rust.matches("MountVisual { key:").count(), 30);
    assert_eq!(rust.matches("RiderVisual { key:").count(), 6);
    assert!(rust.contains("武士/001"));
    assert!(rust.contains("法师/女"));
    assert!(rust.contains("mounts/sheets/fixture.png"));
}

#[test]
fn rerun_sheets_follow_only_validated_mount_layers() {
    // Arrange
    let fixture = Fixture::new();

    // Act
    let (_, sheets) = compile_manifest_with_paths(&fixture.bytes(), &fixture.root).unwrap();

    // Assert
    assert_eq!(
        sheets.into_iter().collect::<Vec<_>>(),
        vec!["mounts/sheets/fixture.png"]
    );
}

#[test]
fn changed_schema_is_rejected_before_emission() {
    // Arrange
    let fixture = Fixture::new();
    let mut source = fixture.source.clone();
    source["schema_version"] = serde_json::json!(3);

    // Act
    let result = compile_manifest(&serde_json::to_vec(&source).unwrap(), &fixture.root);

    // Assert
    assert!(result.is_err());
}

#[test]
fn missing_sheet_is_rejected_at_build_time() {
    // Arrange
    let fixture = Fixture::new();
    let mut source = fixture.source.clone();
    source["visuals"]["武士/001"]["actions"]["骑站"]["sheet"] =
        serde_json::json!("/static/mounts/sheets/absent.png");

    // Act
    let result = compile_manifest(&serde_json::to_vec(&source).unwrap(), &fixture.root);

    // Assert
    assert!(result.is_err());
}

#[test]
fn lfs_pointer_is_not_accepted_as_a_mount_image() {
    // Arrange
    let fixture = Fixture::new();
    std::fs::write(
        fixture.root.join("mounts/sheets/fixture.png"),
        b"version https://git-lfs.github.com/spec/v1\noid sha256:1234\nsize 9000\n",
    )
    .unwrap();

    // Act
    let result = compile_manifest(&fixture.bytes(), &fixture.root);

    // Assert
    assert!(result.unwrap_err().contains("unhydrated Git LFS pointer"));
}

#[test]
fn real_rider_glows_compile_for_every_class_rider_and_action() {
    // Arrange
    let client = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = std::fs::read(client.join("../data/items/mounts.json")).unwrap();

    // Act
    let (rust, sheets) = compile_manifest_with_paths(&source, &client.join("../assets")).unwrap();

    // Assert
    assert_eq!(rust.matches("GlowLayer { class:").count(), 6 * 2 * 4);
    assert!(sheets.contains("player/mage-female/ride-run-weapon-effect-4.png"));
}
