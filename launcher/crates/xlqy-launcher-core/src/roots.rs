//! Root public keys compiled into this build (see `build.rs`) and the
//! launcher build sequence used for `min_launcher_build_seq`.

use ed25519_dalek::VerifyingKey;
use xlqy_dist_core::envelope::TrustedKeys;

use crate::error::{fail, Kind};

mod generated {
    include!(concat!(env!("OUT_DIR"), "/root_keys.rs"));
}

pub use generated::LAUNCHER_BUILD_SEQ;

/// Trust set for `keys.xsg`. Fails closed if the build embeds no roots.
pub fn embedded_roots() -> anyhow::Result<TrustedKeys> {
    roots_from(generated::ROOT_KEYS, generated::ROOT_THRESHOLD)
}

pub fn roots_from(keys: &[[u8; 32]], threshold: usize) -> anyhow::Result<TrustedKeys> {
    if keys.is_empty() {
        return Err(fail(
            Kind::Config,
            "this launcher build embeds no root public keys (XLQY_LAUNCHER_ROOT_KEYS)",
        ));
    }
    let keys = keys
        .iter()
        .map(VerifyingKey::from_bytes)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| fail(Kind::Config, format!("invalid embedded root key: {e}")))?;
    Ok(TrustedKeys { keys, threshold })
}

/// Key ids (hex) of the embedded roots, for `status` output.
pub fn embedded_root_ids() -> Vec<String> {
    generated::ROOT_KEYS
        .iter()
        .filter_map(|k| VerifyingKey::from_bytes(k).ok())
        .map(|k| hex::encode(xlqy_dist_core::keys::key_id(&k)))
        .collect()
}
