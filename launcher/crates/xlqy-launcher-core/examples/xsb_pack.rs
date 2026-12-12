//! Run the install-time XSB small-file packing on a content tree and print
//! the report (measurements for docs/design/local-first-precompute.md):
//!
//!   cargo run --release --example xsb_pack -- <content dir>
//!
//! Writes `<content dir>/assets/xsb`, replacing it.

use std::path::PathBuf;
use std::time::Instant;

use xlqy_launcher_core::xsb::{pack_families, FAMILIES, XSB_DIR};

fn main() {
    let content = PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("usage: xsb_pack <content dir>"),
    );
    let started = Instant::now();
    let log = |line: &str| eprintln!("{line}");
    let report =
        pack_families(&content, &content.join(XSB_DIR), FAMILIES, None, &log).expect("packing");
    println!(
        "{} files in {} packs, {} bytes, {} failed, {:.2} s",
        report.files,
        report.packs,
        report.bytes,
        report.failed.len(),
        started.elapsed().as_secs_f64()
    );
}
