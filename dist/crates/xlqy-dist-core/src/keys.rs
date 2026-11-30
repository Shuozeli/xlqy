//! Ed25519 key files (design §3.5).
//!
//! Secret keys are read only from explicit paths or the default
//! `~/.config/xlqy-release/release-ed25519.key`. A secret key file must be a
//! regular file with mode 0600-or-stricter inside a 0700-or-stricter
//! directory, and must not live inside a git work tree. Keys are never
//! committed; tests generate throwaway keys in memory or temp dirs.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};
use ed25519_dalek::{SigningKey, VerifyingKey};

const SECRET_HEADER: &str = "XLQY-DIST-ED25519-SECRET-V1";
const PUBLIC_HEADER: &str = "XLQY-DIST-ED25519-PUBLIC-V1";

/// Key id: first 8 bytes of SHA-256 of the public key.
pub fn key_id(key: &VerifyingKey) -> [u8; 8] {
    let digest = crate::sha256(key.as_bytes());
    digest[..8].try_into().expect("8 bytes")
}

/// Fresh random signing key (OS randomness).
pub fn generate_signing_key() -> Result<SigningKey> {
    let mut seed = [0u8; 32];
    getrandom::getrandom(&mut seed).map_err(|e| anyhow::anyhow!("os randomness: {e}"))?;
    Ok(SigningKey::from_bytes(&seed))
}

/// `~/.config/xlqy-release/release-ed25519.key`.
pub fn default_release_key_path() -> Result<PathBuf> {
    let home = std::env::var_os("HOME").context("HOME is not set")?;
    Ok(PathBuf::from(home).join(".config/xlqy-release/release-ed25519.key"))
}

/// Write a new key pair: `<path>` (secret, 0600) and `<path>.pub`.
/// Refuses to overwrite and refuses locations inside a git work tree.
pub fn write_new_keypair(secret_path: &Path) -> Result<VerifyingKey> {
    let parent = parent_dir(secret_path)?;
    if !parent.exists() {
        fs::create_dir_all(&parent)?;
        set_mode(&parent, 0o700)?;
    }
    check_private_dir(&parent)?;
    refuse_git_tree(&parent)?;
    let key = generate_signing_key()?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(secret_path)
        .with_context(|| format!("create {}", secret_path.display()))?;
    writeln!(file, "{SECRET_HEADER}\n{}", hex::encode(key.to_bytes()))?;
    file.sync_all()?;
    let public = key.verifying_key();
    fs::write(public_path_for(secret_path), encode_public(&public))?;
    Ok(public)
}

pub fn public_path_for(secret_path: &Path) -> PathBuf {
    let mut name = secret_path.as_os_str().to_owned();
    name.push(".pub");
    PathBuf::from(name)
}

pub fn encode_public(key: &VerifyingKey) -> String {
    format!("{PUBLIC_HEADER}\n{}\n", hex::encode(key.as_bytes()))
}

/// Load a secret key after the file-mode and location checks.
pub fn load_signing_key(path: &Path) -> Result<SigningKey> {
    let meta = fs::symlink_metadata(path).with_context(|| format!("stat {}", path.display()))?;
    ensure!(
        meta.file_type().is_file(),
        "{} is not a regular file",
        path.display()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode() & 0o777;
        ensure!(
            mode & 0o077 == 0,
            "{} has mode {mode:o}; secret keys must be 0600",
            path.display()
        );
    }
    let parent = parent_dir(path)?;
    check_private_dir(&parent)?;
    refuse_git_tree(&parent)?;
    let text = fs::read_to_string(path)?;
    let seed: [u8; 32] = decode_body(&text, SECRET_HEADER)?;
    Ok(SigningKey::from_bytes(&seed))
}

/// Load a public key file written by [`write_new_keypair`].
pub fn load_public_key(path: &Path) -> Result<VerifyingKey> {
    let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let bytes: [u8; 32] = decode_body(&text, PUBLIC_HEADER)?;
    VerifyingKey::from_bytes(&bytes).context("invalid Ed25519 public key")
}

fn decode_body(text: &str, header: &str) -> Result<[u8; 32]> {
    let mut lines = text.lines();
    ensure!(
        lines.next() == Some(header),
        "key file must start with {header}"
    );
    let body = lines.next().context("key file has no key line")?.trim();
    ensure!(
        lines.all(|l| l.trim().is_empty()),
        "trailing data in key file"
    );
    let bytes = hex::decode(body).context("key is not hex")?;
    bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("key must be 32 bytes"))
}

fn parent_dir(path: &Path) -> Result<PathBuf> {
    let parent = path.parent().context("key path has no parent")?;
    Ok(if parent.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        parent.to_path_buf()
    })
}

fn check_private_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(dir)?.permissions().mode() & 0o777;
        ensure!(
            mode & 0o077 == 0,
            "key directory {} has mode {mode:o}; it must be 0700",
            dir.display()
        );
    }
    let _ = dir;
    Ok(())
}

fn refuse_git_tree(dir: &Path) -> Result<()> {
    let absolute = fs::canonicalize(dir)?;
    for ancestor in absolute.ancestors() {
        if ancestor.join(".git").exists() {
            bail!(
                "refusing secret key inside git work tree {}",
                ancestor.display()
            );
        }
    }
    Ok(())
}

fn set_mode(path: &Path, mode: u32) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    }
    let _ = (path, mode);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_keypair_round_trips() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("keys/release.key");

        // Act
        let public = write_new_keypair(&secret).unwrap();
        let loaded = load_signing_key(&secret).unwrap();
        let loaded_public = load_public_key(&public_path_for(&secret)).unwrap();

        // Assert
        assert_eq!(loaded.verifying_key(), public);
        assert_eq!(loaded_public, public);
    }

    #[cfg(unix)]
    #[test]
    fn group_readable_secret_key_is_rejected() {
        // Arrange
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("keys/release.key");
        write_new_keypair(&secret).unwrap();
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o640)).unwrap();

        // Act
        let result = load_signing_key(&secret);

        // Assert
        assert!(result.unwrap_err().to_string().contains("0600"));
    }

    #[test]
    fn existing_key_is_never_overwritten() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("keys/release.key");
        write_new_keypair(&secret).unwrap();

        // Act
        let result = write_new_keypair(&secret);

        // Assert
        assert!(result.is_err());
    }
}
