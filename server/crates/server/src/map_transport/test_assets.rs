//! Select the exact asset package under test without concealing missing files.
//!
//! By default these regressions check the repository assets, including failures
//! for unmaterialized LFS pointers. Set `XLQY_TEST_ASSETS` to an absolute candidate
//! package directory to run the same contracts against that package instead.

use anyhow::{bail, Context, Result};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

fn default_assets_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets")
}

fn resolve_assets(explicit: Option<&OsStr>) -> Result<PathBuf> {
    let requested = match explicit {
        Some(value) => {
            let path = PathBuf::from(value);
            if !path.is_absolute() {
                bail!("XLQY_TEST_ASSETS must be a nonempty absolute assets directory");
            }
            path
        }
        None => default_assets_dir(),
    };
    let assets = requested.canonicalize().with_context(|| {
        format!(
            "resolve test assets {}; no fallback is allowed",
            requested.display()
        )
    })?;
    if !assets.is_dir() || !assets.join("maps").is_dir() {
        bail!(
            "test assets {} must contain a maps directory; no fallback is allowed",
            assets.display()
        );
    }
    Ok(assets)
}

/// Resolve the asset package when available.
///
/// - If `XLQY_TEST_ASSETS` is explicitly set, it must be valid (panics if invalid).
/// - If `XLQY_TEST_ASSETS` is unset and the optional repository `assets/`
///   directory is absent (e.g., an open-source checkout without copyrighted
///   game art), returns `None` so asset-content tests can skip cleanly.
/// - If repository `assets/` is present, validates it strictly without fallback.
pub(crate) fn optional_assets() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("XLQY_TEST_ASSETS") {
        return Some(
            resolve_assets(Some(&explicit))
                .unwrap_or_else(|error| panic!("invalid map test asset package: {error:#}")),
        );
    }
    if !default_assets_dir().exists() {
        return None;
    }
    Some(
        resolve_assets(None)
            .unwrap_or_else(|error| panic!("invalid map test asset package: {error:#}")),
    )
}

#[test]
fn default_assets_remain_the_repository_package() {
    let default_dir = default_assets_dir();
    if !default_dir.exists() {
        return;
    }
    // Arrange
    let expected = default_dir.canonicalize().unwrap();

    // Act
    let actual = resolve_assets(None).unwrap();

    // Assert
    assert_eq!(actual, expected);
}

#[test]
fn explicit_package_is_selected_without_falling_back_to_repository_assets() {
    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            // This guard owns only the unique empty directory created below.
            let _ = std::fs::remove_dir(self.0.join("maps"));
            let _ = std::fs::remove_dir(&self.0);
        }
    }

    // Arrange
    let fixture = Fixture(
        std::env::temp_dir().join(format!("xlqy-map-test-assets-{}", uuid::Uuid::new_v4())),
    );
    std::fs::create_dir(&fixture.0).unwrap();
    std::fs::create_dir(fixture.0.join("maps")).unwrap();

    // Act
    let selected = resolve_assets(Some(fixture.0.as_os_str())).unwrap();

    // Assert
    assert_eq!(selected, fixture.0.canonicalize().unwrap());
    if default_assets_dir().exists() {
        assert_ne!(selected, resolve_assets(None).unwrap());
    }
    assert!(
        super::MapCatalogue::load(&selected).is_err(),
        "an empty selected package must fail instead of using repository maps"
    );
}

#[test]
fn invalid_explicit_packages_fail_closed() {
    // Arrange
    let missing =
        std::env::temp_dir().join(format!("xlqy-missing-test-assets-{}", uuid::Uuid::new_v4()));
    let server = Path::new(env!("CARGO_MANIFEST_DIR"));
    let invalid = [
        PathBuf::new(),
        PathBuf::from("assets"),
        missing,
        server.join("Cargo.toml"),
        server.to_path_buf(),
    ];

    for requested in invalid {
        // Act
        let result = resolve_assets(Some(requested.as_os_str()));

        // Assert
        assert!(
            result.is_err(),
            "invalid override {} must not silently use repository assets",
            requested.display()
        );
    }
}
