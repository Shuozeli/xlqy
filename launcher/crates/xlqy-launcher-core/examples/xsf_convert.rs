//! Run the install-time XSF conversion on a content tree and print the
//! report (measurements for docs/desktop-smoothness.md):
//!
//!   cargo run --release --example xsf_convert -- <content dir> [threads]
//!
//! Writes `<content dir>/assets/xsf`, replacing it.

use std::path::PathBuf;
use std::time::Instant;

use xlqy_launcher_core::xsf::{convert_sheets, XSF_DIR};

fn main() {
    let mut args = std::env::args().skip(1);
    let content = PathBuf::from(args.next().expect("usage: xsf_convert <content dir> [threads]"));
    let threads = args.next().map_or(8, |t| t.parse().expect("threads"));
    let started = Instant::now();
    let log = |line: &str| eprintln!("{line}");
    let report = convert_sheets(&content, &content.join(XSF_DIR), threads, None, &log).expect("conversion");
    println!(
        "threads {threads}: {} of {} sheets, {} frames, {} unique, {} bytes written from {} PNG bytes, {} failed, {:.1} s",
        report.sheets_converted,
        report.sheets_declared,
        report.frames,
        report.unique_frames,
        report.bytes_written,
        report.source_bytes,
        report.failed.len(),
        started.elapsed().as_secs_f64()
    );
}
