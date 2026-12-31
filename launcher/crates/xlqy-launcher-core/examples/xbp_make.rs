//! Make the block pictures of a content tree, as an install does:
//! `xbp_make <version folder> [threads]` (the folder that has `content/`).

use std::path::PathBuf;

use xlqy_launcher_core::progress::Progress;
use xlqy_launcher_core::xbp::make_pictures;

fn main() -> anyhow::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let folder = PathBuf::from(arguments.next().expect("a version folder"));
    let threads = arguments.next().map_or(Ok(8), |count| count.parse())?;
    make_pictures(&folder, &[], threads, &Progress::default(), &|line| println!("{line}"))?;
    Ok(())
}
