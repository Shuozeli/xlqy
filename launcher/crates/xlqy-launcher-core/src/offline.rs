//! Offline payload ("完整版", `docs/offline-bundle.md`).
//!
//! A full bundle is the Setup program plus an `xlqy-payload/` directory:
//! the published site's `keys.xsg`, one channel pointer, the game and
//! launcher manifests it names for this platform, and all their blobs,
//! byte-exact ([`xlqy_dist_core::offline`]). Setup finds it next to itself
//! (Windows: `<exe dir>/xlqy-payload`) or inside its bundle (macOS:
//! `Contents/Resources/xlqy-payload`; a quarantined app may be translocated
//! to a random read-only path, and the bundle's contents travel with it).
//!
//! Trust is unchanged: the payload's chain is read through
//! [`DirTransport`] and goes through the same [`crate::remote`] checks as
//! the CDN (compiled-in root keys, release-key signatures, manifest digest,
//! replay/rollback state). Its blobs only *seed* the download cache
//! ([`crate::download`]): a blob is used when its stored length and SHA-256
//! equal the signed manifest's, otherwise it is ignored and fetched from
//! the network mirrors like any missing blob.
//!
//! A bundle over 4 GiB comes as several archives. All have the same top
//! folder; the first holds everything but some blobs, the others only blobs
//! ([`other_parts`]).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use xlqy_dist_core::offline::{read_marker, Marker, MARKER_FILE, PAYLOAD_DIR};

use crate::error::{fail, Kind};
use crate::transport::Transport;

/// `XLQY_OFFLINE_PAYLOAD=<dir>` uses that payload; `=off` disables the
/// automatic lookup next to / inside the Setup.
pub const ENV: &str = "XLQY_OFFLINE_PAYLOAD";

/// Present in every launcher build that understands payloads (printed by
/// `cli roots`); the bundle tool refuses a Setup without it.
pub const SUPPORT_TAG: &str = "xlqy-offline-payload-support-1";

/// Pseudo base URL of the payload in [`crate::remote::Fetch`] calls.
pub const PAYLOAD_BASE: &str = "xlqy-payload://local/";

/// A recognised payload directory (the marker is valid and for this
/// platform; nothing in it is trusted yet).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Payload {
    pub dir: PathBuf,
    pub marker: Marker,
}

/// Recognise `dir` as a payload for this platform.
pub fn open(dir: &Path) -> Result<Payload> {
    let marker = read_marker(dir).map_err(|e| fail(Kind::Config, format!("{e:#}")))?;
    if marker.platform != crate::current_platform() {
        return Err(fail(
            Kind::Config,
            format!(
                "payload {} is for {}, this is {}",
                dir.display(),
                marker.platform.as_str(),
                crate::current_platform().as_str()
            ),
        ));
    }
    if !dir.join("v1").join("keys.xsg").is_file() {
        return Err(fail(
            Kind::Config,
            format!("payload {} has no v1/keys.xsg", dir.display()),
        ));
    }
    Ok(Payload {
        dir: dir.to_path_buf(),
        marker,
    })
}

/// Where a Setup at `exe` looks for its payload, in order.
pub fn candidates(exe: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Some(dir) = exe.parent() else {
        return out;
    };
    // Windows zip: `XLQY-Setup.exe` + `xlqy-payload/`.
    out.push(dir.join(PAYLOAD_DIR));
    // macOS: `<App>.app/Contents/MacOS/<exe>` -> `Contents/Resources/xlqy-payload`,
    // then next to the `.app`.
    if dir.file_name().is_some_and(|n| n == "MacOS") {
        if let Some(contents) = dir.parent() {
            out.push(contents.join("Resources").join(PAYLOAD_DIR));
            if let Some(bundle_parent) = contents.parent().and_then(Path::parent) {
                out.push(bundle_parent.join(PAYLOAD_DIR));
            }
        }
    }
    out
}

/// The payload this process should install from, if any: [`ENV`], else the
/// first valid [`candidates`] entry of the running executable. Problems are
/// logged; they never stop a normal (network) Setup.
pub fn locate() -> Option<Payload> {
    match std::env::var_os(ENV).filter(|v| !v.is_empty()) {
        Some(v) if v == "off" => None,
        Some(v) => log_open(Path::new(&v)),
        None => {
            let exe = std::env::current_exe().ok()?;
            candidates(&exe)
                .into_iter()
                .find(|c| c.join(MARKER_FILE).is_file())
                .and_then(|c| log_open(&c))
        }
    }
}

/// The further archives of the bundle whose first one was unpacked to
/// `payload` (`<place>/<top>/xlqy-payload`). Unpacked to the same place they
/// are one folder with it, and there is nothing to find. The Windows Explorer
/// gives each archive a folder of its own: `<places>/<archive>/<top>/...`.
pub fn other_parts(payload: &Path) -> Vec<PathBuf> {
    let Some(top) = payload.parent() else {
        return Vec::new();
    };
    let (Some(name), Some(place)) = (top.file_name(), top.parent()) else {
        return Vec::new();
    };
    // Next to the first one, or each in the folder of its archive.
    let mut parts: Vec<PathBuf> = [Some(place), place.parent()]
        .into_iter()
        .flatten()
        .filter_map(|places| fs::read_dir(places).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path().join(name).join(PAYLOAD_DIR))
        .filter(|part| part != payload && part.join("v1").join("blobs").is_dir())
        .collect();
    parts.sort();
    parts.dedup();
    for part in &parts {
        crate::logfile::write(&format!("offline payload: further part {}", part.display()));
    }
    parts
}

fn log_open(dir: &Path) -> Option<Payload> {
    match open(dir) {
        Ok(p) => {
            crate::logfile::write(&format!(
                "offline payload {}: channel {}, game build {} ({}), launcher build {}",
                dir.display(),
                p.marker.channel,
                p.marker.game_build_seq,
                p.marker.game_version,
                p.marker.launcher_build_seq
            ));
            Some(p)
        }
        Err(e) => {
            crate::logfile::write(&format!("offline payload {} ignored: {e:#}", dir.display()));
            None
        }
    }
}

/// Serves `PAYLOAD_BASE<rel>` from a payload directory (site layout).
/// Only plain `v1/...` names are accepted.
pub struct DirTransport {
    root: PathBuf,
}

impl DirTransport {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }

    fn path(&self, url: &str) -> Result<PathBuf> {
        Ok(local_name(url)?.split('/').fold(self.root.clone(), |p, c| p.join(c)))
    }
}

/// The plain `v1/...` name in a [`PAYLOAD_BASE`] URL.
pub(crate) fn local_name(url: &str) -> Result<&str> {
    let rel = url
        .strip_prefix(PAYLOAD_BASE)
        .ok_or_else(|| fail(Kind::Config, format!("not a payload URL: {url}")))?;
    let rel = rel.split('?').next().unwrap_or(rel);
    if !xlqy_dist_core::filepack::plain_name(rel) {
        return Err(fail(Kind::Config, format!("bad payload path: {rel}")));
    }
    Ok(rel)
}

impl Transport for DirTransport {
    fn fetch(
        &self,
        url: &str,
        limit: u64,
        sink: &mut dyn FnMut(&[u8]) -> Result<()>,
    ) -> Result<u64> {
        let path = self.path(url)?;
        let file = fs::File::open(&path)
            .map_err(|e| fail(Kind::Network, format!("payload {}: {e}", path.display())))?;
        crate::transport::pump(url, file, limit, sink)
    }
}

/// `<seed>/v1/blobs/<aa>/<sha>.xblob` (OS separators).
pub fn seed_blob_path(seed: &Path, sha: &xlqy_dist_core::Hash) -> PathBuf {
    xlqy_dist_core::store::blob_rel_path(sha)
        .split('/')
        .fold(seed.to_path_buf(), |p, c| p.join(c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlqy_dist_core::offline::encode_marker;

    fn write_payload(dir: &Path, platform: xlqy_dist_core::model::Platform) {
        fs::create_dir_all(dir.join("v1")).unwrap();
        fs::write(dir.join("v1/keys.xsg"), b"k").unwrap();
        let m = Marker {
            channel: "stable".into(),
            platform,
            game_build_seq: 9,
            game_version: "0.7.0".into(),
            launcher_build_seq: 3,
            launcher_version: "0.3.0".into(),
        };
        fs::write(dir.join(MARKER_FILE), encode_marker(&m)).unwrap();
    }

    #[test]
    fn mac_setup_looks_inside_its_bundle_then_next_to_it() {
        // Arrange
        let exe = Path::new("/T/XLQY 安装程序.app/Contents/MacOS/xlqy-launcher");

        // Act
        let c = candidates(exe);

        // Assert
        assert_eq!(
            c,
            vec![
                PathBuf::from("/T/XLQY 安装程序.app/Contents/MacOS/xlqy-payload"),
                PathBuf::from("/T/XLQY 安装程序.app/Contents/Resources/xlqy-payload"),
                PathBuf::from("/T/xlqy-payload"),
            ]
        );
    }

    #[test]
    fn windows_setup_looks_next_to_the_exe() {
        // Arrange
        let exe = Path::new("/D/XLQY-0.7.0-Windows/XLQY-Setup.exe");

        // Act
        let c = candidates(exe);

        // Assert
        assert_eq!(c, vec![PathBuf::from("/D/XLQY-0.7.0-Windows/xlqy-payload")]);
    }

    #[test]
    fn the_second_archive_is_found_in_the_folder_the_explorer_gave_it() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let unpacked = |archive: &str, top: &str| {
            let payload = dir.path().join(archive).join(top).join(PAYLOAD_DIR);
            fs::create_dir_all(payload.join("v1/blobs")).unwrap();
            payload
        };
        let first = unpacked("XLQY-3.0.0-完整版-Windows-1", "XLQY-3.0.0-Windows");
        let second = unpacked("XLQY-3.0.0-完整版-Windows-2", "XLQY-3.0.0-Windows");
        unpacked("XLQY-2.0.0-完整版-Windows", "XLQY-2.0.0-Windows");
        fs::create_dir_all(dir.path().join("photos")).unwrap();

        // Act
        let parts = other_parts(&first);

        // Assert
        assert_eq!(parts, vec![second]);
    }

    #[test]
    fn archives_unpacked_to_one_folder_have_no_further_part() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let payload = dir
            .path()
            .join("games/XLQY-3.0.0-Windows")
            .join(PAYLOAD_DIR);
        fs::create_dir_all(payload.join("v1/blobs")).unwrap();

        // Act
        let parts = other_parts(&payload);

        // Assert
        assert_eq!(parts, Vec::<PathBuf>::new());
    }

    #[test]
    fn payload_for_this_platform_opens() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        write_payload(dir.path(), crate::current_platform());

        // Act
        let p = open(dir.path()).unwrap();

        // Assert
        assert_eq!(p.marker.channel, "stable");
    }

    #[test]
    fn payload_for_another_platform_is_ignored() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let other = if cfg!(windows) {
            xlqy_dist_core::model::Platform::MacosArm64
        } else {
            xlqy_dist_core::model::Platform::WindowsX64
        };
        write_payload(dir.path(), other);

        // Act
        let result = open(dir.path());

        // Assert
        assert_eq!(crate::error::kind_of(&result.unwrap_err()), Kind::Config);
    }

    #[test]
    fn dir_transport_refuses_paths_outside_v1() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let t = DirTransport::new(dir.path());
        let urls = [
            format!("{PAYLOAD_BASE}../secret"),
            format!("{PAYLOAD_BASE}v1/../XLQY-PAYLOAD.txt"),
            format!("{PAYLOAD_BASE}XLQY-PAYLOAD.txt"),
            "file:///etc/passwd".to_string(),
        ];

        // Act
        let kinds: Vec<Kind> = urls
            .iter()
            .map(|u| crate::error::kind_of(&t.get(u, 100).unwrap_err()))
            .collect();

        // Assert
        assert!(kinds.iter().all(|k| *k == Kind::Config), "{kinds:?}");
    }

    #[test]
    fn dir_transport_serves_v1_files_ignoring_the_nonce() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        write_payload(dir.path(), crate::current_platform());
        let t = DirTransport::new(dir.path());

        // Act
        let body = t
            .get(&format!("{PAYLOAD_BASE}v1/keys.xsg?n=0123abcd"), 100)
            .unwrap();

        // Assert
        assert_eq!(body, b"k");
    }
}
