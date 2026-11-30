//! Regenerate the server's actor sprite declaration from the extracted assets:
//!
//! ```text
//! cargo run --release -p xlqy3-server --example export_actor_sprites [assets] [out]
//! ```
//!
//! Defaults: `<repo>/assets` → `<repo>/data/sprites/actor_sprites.json`.

use std::path::{Path, PathBuf};

fn main() -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let assets = args.next().unwrap_or_else(|| root.join("assets"));
    let out = args
        .next()
        .unwrap_or_else(|| root.join("data/sprites/actor_sprites.json"));
    let bytes = xlqy3_server::export_actor_sprites(&assets, &out)?;
    println!("wrote {} ({bytes} bytes)", out.display());
    Ok(())
}
