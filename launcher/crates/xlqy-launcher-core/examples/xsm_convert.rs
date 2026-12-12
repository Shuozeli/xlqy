//! Run the install-time map image packing on a content tree and print the
//! report (measurements for docs/desktop-smoothness.md):
//!
//!   cargo run --release --example xsm_convert -- <content dir> [threads]
//!
//! Writes `<content dir>/assets/xsm`, replacing it.

use std::path::PathBuf;
use std::time::Instant;

use xlqy_launcher_core::xsf::{convert_maps, MAPS_DIR};

fn main() {
    let mut args = std::env::args().skip(1);
    let content = PathBuf::from(args.next().expect("usage: xsm_convert <content dir> [threads]"));
    let threads = args.next().map_or(8, |t| t.parse().expect("threads"));
    let started = Instant::now();
    let log = |line: &str| eprintln!("{line}");
    let report = convert_maps(&content, &content.join(MAPS_DIR), threads, None, &log).expect("conversion");
    println!(
        "threads {threads}: {} packs, {} images, {} bytes written from {} image bytes, {} failed, {:.1} s",
        report.packs,
        report.images,
        report.bytes_written,
        report.source_bytes,
        report.failed.len(),
        started.elapsed().as_secs_f64()
    );
}
