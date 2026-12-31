//! Install-time block pictures (docs/design/pictures-made-on-install.md).
//!
//! The enlarged pictures of the world go to the graphics card as BC7 blocks
//! (`content/assets/bc/**.xbp`, format in
//! `client/src/platform/package_assets/blocks`). Those files are three times
//! the size of the WebP pictures they are made from, so a release carries only
//! the WebP and a recipe, and this step makes the blocks on the player's
//! computer, the same way as `tools/block_pictures.py`:
//!
//! ```text
//! content/assets/bc/recipe.txt   in the release (`tools/release_art.py`)
//! content/assets/bc/**.xbp       made here
//! content/assets/bc/index.txt    written last: what was made from what
//! ```
//!
//! **Recipe**: `xlqy-xbp 1 <bytes of all blocks>`, then one line for each
//! picture, tab separated: target, columns, rows, `cut` or `whole`, sources.
//! Paths are relative to `content/assets`. The sources are read one under
//! the other. `cut` keeps of a frame only what is drawn on; `whole` keeps all
//! of it with premultiplied colours (the pictures of a window).
//!
//! **Index**: `xlqy-xbp-index 1`, then target, key, size and SHA-256 of each
//! file. The key is the SHA-256 of the recipe line and its sources: a picture
//! that an installed version has under the same key is taken from there. At an
//! update the manifests show which pictures are the same (`xbp/unchanged.rs`).
//!
//! Unlike the packs of [`crate::xsf`] and [`crate::xsb`] the game cannot do
//! without these files. A picture that cannot be made fails the install, a
//! look at all files (`look.rs`) asks for every one, and a repair makes what is
//! missing or damaged again.

mod unchanged;

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Instant;

use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};
use xlqy_dist_core::model::Manifest;

use crate::error::{fail, kind_of, Classify, Kind};
use crate::fsutil::{free_space, remove_file, rename_retry, reuse_file};
use crate::launch::CONTENT_SUBDIR;
use crate::location::gb;
use crate::progress::{Phase, Progress};

/// The recipe in a manifest.
pub const RECIPE_ENTRY: &str = "assets/bc/recipe.txt";
const RECIPE: &str = "bc/recipe.txt";
const INDEX: &str = "bc/index.txt";
const RECIPE_HEADER: &str = "xlqy-xbp 1 ";
const INDEX_HEADER: &str = "xlqy-xbp-index 1";
/// Part of every key: another number makes all pictures anew.
const ENCODER: &str = "ispc-bc7 1";
const MAGIC: &[u8; 4] = b"XBP1";
/// Folders listed at once before a launch.
const CHECK_THREADS: usize = 4;
const BLOCK: usize = 4;
/// BC7 mode 6 with every colour, cover and index nought.
const EMPTY_BLOCK: [u8; 16] = [0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// BC7 bytes in one zstd frame (`MAX_CHUNK` of the client).
const CHUNK: usize = 256 * 1024;
const ZSTD_LEVEL: i32 = 9;
/// Memory of the pictures in work at once; a larger one is made alone.
const WORK_BYTES: u64 = 1536 * 1024 * 1024;
/// About what one picture takes while it is made, for each of its pixels.
const BYTES_PER_PIXEL: u64 = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Job {
    line: String,
    target: String,
    columns: usize,
    rows: usize,
    whole: bool,
    sources: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Made {
    key: String,
    size: u64,
    sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XbpReport {
    pub pictures: usize,
    pub made: usize,
    /// Taken from an installed version.
    pub reused: usize,
    pub bytes: u64,
}

fn assets(version_dir: &Path) -> PathBuf {
    version_dir.join(CONTENT_SUBDIR).join("assets")
}

/// A plain relative path below one of the picture folders.
fn safe(path: &str, folder: &str, extension: &str) -> bool {
    path.starts_with(folder)
        && path.ends_with(extension)
        && !path.contains(['\\', ':'])
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

fn parse_recipe(text: &str) -> Result<(u64, Vec<Job>)> {
    let mut lines = text.lines();
    let bytes = lines.next().and_then(|line| line.strip_prefix(RECIPE_HEADER)).context("unknown recipe")?.parse()?;
    let jobs = lines
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [target, columns, rows, cut, sources @ ..] = &fields[..] else {
                bail!("short recipe line {line:?}");
            };
            let job = Job {
                line: line.to_owned(),
                target: target.to_string(),
                columns: columns.parse()?,
                rows: rows.parse()?,
                whole: match *cut {
                    "whole" => true,
                    "cut" => false,
                    _ => bail!("unknown kind in {line:?}"),
                },
                sources: sources.iter().map(|source| source.to_string()).collect(),
            };
            ensure!(
                (1..=u16::MAX.into()).contains(&job.columns)
                    && (1..=u16::MAX.into()).contains(&job.rows)
                    && !job.sources.is_empty()
                    && safe(&job.target, "bc/", ".xbp")
                    && job.sources.iter().all(|source| safe(source, "hd/", ".webp")),
                "bad recipe line {line:?}"
            );
            Ok(job)
        })
        .collect::<Result<_>>()?;
    Ok((bytes, jobs))
}

/// The recipe of a version; `None` when it came with its block pictures.
fn read_recipe(assets: &Path) -> Result<Option<(u64, Vec<Job>)>> {
    match fs::read_to_string(assets.join(RECIPE)) {
        Ok(text) => parse_recipe(&text).kind(Kind::Integrity).map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("read the picture recipe"),
    }
}

/// What a version has made; empty when it never finished.
fn read_index(assets: &Path) -> HashMap<String, Made> {
    let text = fs::read_to_string(assets.join(INDEX)).unwrap_or_default();
    let mut lines = text.lines();
    if lines.next() != Some(INDEX_HEADER) {
        return HashMap::new();
    }
    lines
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let target = fields.next()?.to_owned();
            let key = fields.next()?.to_owned();
            let size = fields.next()?.parse().ok()?;
            Some((target, Made { key, size, sha256: fields.next()?.to_owned() }))
        })
        .collect()
}

fn write_index(assets: &Path, jobs: &[Job], made: &[Option<Made>]) -> Result<()> {
    let mut text = format!("{INDEX_HEADER}\n");
    for (job, made) in jobs.iter().zip(made) {
        let made = made.as_ref().context("a picture is missing")?;
        text += &format!("{}\t{}\t{}\t{}\n", job.target, made.key, made.size, made.sha256);
    }
    let temporary = assets.join(format!("{INDEX}.tmp"));
    fs::write(&temporary, text).with_context(|| format!("write {}", temporary.display()))?;
    rename_retry(&temporary, &assets.join(INDEX)).context("rename the picture index")?;
    Ok(())
}

/// RGBA pixels, row by row.
struct Picture {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

fn decode(bytes: &[u8]) -> Result<Picture> {
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes))?;
    let (width, height) = decoder.dimensions();
    let (width, height) = (width as usize, height as usize);
    let mut pixels = vec![0; decoder.output_buffer_size().context("picture too large")?];
    decoder.read_image(&mut pixels)?;
    if !decoder.has_alpha() {
        pixels = pixels.chunks_exact(3).flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255]).collect();
    }
    ensure!(pixels.len() == width * height * 4, "unexpected picture size");
    Ok(Picture { width, height, pixels })
}

/// Pictures one under the other.
fn stack(parts: Vec<Picture>) -> Result<Picture> {
    let mut parts = parts.into_iter();
    let mut all = parts.next().context("no picture")?;
    for part in parts {
        ensure!(part.width == all.width, "parts of different width");
        all.height += part.height;
        all.pixels.extend_from_slice(&part.pixels);
    }
    Ok(all)
}

/// Left, top, width and height in a frame; whole blocks, maybe past its edge.
type Kept = [usize; 4];

fn whole_blocks(length: usize) -> usize {
    length.div_ceil(BLOCK) * BLOCK
}

/// The frame at (`left`, `top`) of `sheet`.
struct Frame<'a> {
    sheet: &'a Picture,
    left: usize,
    top: usize,
    width: usize,
    height: usize,
}

impl Frame<'_> {
    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let start = ((self.top + y) * self.sheet.width + self.left + x) * 4;
        self.sheet.pixels[start..start + 4].try_into().expect("four bytes")
    }

    /// What is drawn on, with a border of one pixel; no width when empty.
    fn kept(&self) -> Kept {
        let (mut left, mut top, mut right, mut bottom) = (self.width, self.height, 0, 0);
        for y in 0..self.height {
            for x in 0..self.width {
                if self.at(x, y)[3] != 0 {
                    (left, right) = (left.min(x), right.max(x + 1));
                    (top, bottom) = (top.min(y), bottom.max(y + 1));
                }
            }
        }
        if right == 0 {
            return [0; 4];
        }
        let (left, top) = (left.saturating_sub(1), top.saturating_sub(1));
        let (right, bottom) = ((right + 1).min(self.width), (bottom + 1).min(self.height));
        [left, top, whole_blocks(right - left), whole_blocks(bottom - top)]
    }

    /// The pixels of `kept`; outside the frame its edge goes on.
    fn cut(&self, [left, top, width, height]: Kept) -> Vec<[u8; 4]> {
        let mut out = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                out.push(self.at((left + x).min(self.width - 1), (top + y).min(self.height - 1)));
            }
        }
        out
    }
}

/// Clear pixels take the colour of what is drawn beside them: the card mixes
/// neighbours, and a black one would leave a dark edge.
fn spread_colour(pixels: &mut [[u8; 4]], width: usize) {
    let height = pixels.len() / width;
    let mut known: Vec<bool> = pixels.iter().map(|pixel| pixel[3] != 0).collect();
    for (pixel, known) in pixels.iter_mut().zip(&known) {
        if !known {
            *pixel = [0; 4];
        }
    }
    for _ in 0..BLOCK {
        let mut found = Vec::new();
        for y in 0..height {
            for x in 0..width {
                if known[y * width + x] {
                    continue;
                }
                let (mut total, mut count) = ([0u32; 3], 0u32);
                for near_y in y.saturating_sub(1)..(y + 2).min(height) {
                    for near_x in x.saturating_sub(1)..(x + 2).min(width) {
                        let near = near_y * width + near_x;
                        if known[near] {
                            count += 1;
                            for (sum, colour) in total.iter_mut().zip(pixels[near]) {
                                *sum += u32::from(colour);
                            }
                        }
                    }
                }
                if count > 0 {
                    found.push((y * width + x, total.map(|sum| (sum / count) as u8)));
                }
            }
        }
        if found.is_empty() {
            return;
        }
        for (at, [red, green, blue]) in found {
            pixels[at] = [red, green, blue, 0];
            known[at] = true;
        }
    }
}

fn premultiply(pixels: &mut [[u8; 4]]) {
    for [red, green, blue, cover] in pixels {
        for colour in [red, green, blue] {
            *colour = ((u32::from(*colour) * u32::from(*cover) + 127) / 255) as u8;
        }
    }
}

/// The BC7 blocks of a picture. Blocks with nothing in them are the same
/// sixteen bytes every time, so only the others go through the encoder.
fn compress(pixels: &[[u8; 4]], width: usize) -> Vec<u8> {
    let (across, down) = (width / BLOCK, pixels.len() / width / BLOCK);
    let row = |block: usize, y: usize| {
        let start = (block / across * BLOCK + y) * width + block % across * BLOCK;
        &pixels[start..start + BLOCK]
    };
    let drawn: Vec<usize> = (0..across * down)
        .filter(|&block| (0..BLOCK).any(|y| row(block, y).iter().any(|pixel| *pixel != [0; 4])))
        .collect();
    let mut strip = Vec::with_capacity(drawn.len() * BLOCK * BLOCK);
    for y in 0..BLOCK {
        for &block in &drawn {
            strip.extend_from_slice(row(block, y));
        }
    }
    let mut blocks = EMPTY_BLOCK.repeat(across * down);
    if drawn.is_empty() {
        return blocks;
    }
    let packed = encode(&strip, drawn.len());
    for (block, bytes) in drawn.into_iter().zip(packed.chunks_exact(16)) {
        blocks[block * 16..][..16].copy_from_slice(bytes);
    }
    blocks
}

/// The BC7 blocks of a strip one block high.
#[cfg(not(target_os = "android"))]
fn encode(strip: &[[u8; 4]], blocks: usize) -> Vec<u8> {
    let opaque = strip.iter().all(|pixel| pixel[3] == 255);
    // A quarter of the time of the `basic` settings, and still nearer to the
    // painting than the blocks made for 3.0.0 (docs/design/pictures-made-on-install.md).
    let settings = if opaque {
        intel_tex_2::bc7::opaque_very_fast_settings()
    } else {
        intel_tex_2::bc7::alpha_very_fast_settings()
    };
    let surface = intel_tex_2::RgbaSurface {
        width: (blocks * BLOCK) as u32,
        height: BLOCK as u32,
        stride: (blocks * BLOCK * 4) as u32,
        data: strip.as_flattened(),
    };
    intel_tex_2::bc7::compress_blocks(&settings, &surface)
}

/// A phone installs no block pictures (`Cargo.toml`).
#[cfg(target_os = "android")]
fn encode(_: &[[u8; 4]], _: usize) -> Vec<u8> {
    unreachable!("block pictures are made on a computer")
}

/// The `.xbp` file of a grid of frames.
fn pack(sheet: &Picture, columns: usize, rows: usize, whole: bool) -> Result<Vec<u8>> {
    ensure!(sheet.width >= columns && sheet.height >= rows, "smaller than its grid");
    let (width, height) = (sheet.width / columns, sheet.height / rows);
    ensure!(width <= u16::MAX.into() && height <= u16::MAX.into(), "frames too large");
    let mut compressor = zstd::bulk::Compressor::new(ZSTD_LEVEL)?;
    let mut table = MAGIC.to_vec();
    for side in [columns, rows, width, height] {
        table.extend_from_slice(&(side as u16).to_le_bytes());
    }
    let mut body = Vec::new();
    for row in 0..rows {
        for column in 0..columns {
            let frame = Frame { sheet, left: column * width, top: row * height, width, height };
            let kept = if whole { [0, 0, whole_blocks(width), whole_blocks(height)] } else { frame.kept() };
            let start = body.len();
            if kept[2] != 0 {
                let mut pixels = frame.cut(kept);
                if whole {
                    premultiply(&mut pixels);
                } else {
                    spread_colour(&mut pixels, kept[2]);
                }
                for chunk in compress(&pixels, kept[2]).chunks(CHUNK) {
                    let packed = compressor.compress(chunk)?;
                    body.extend_from_slice(&u32::try_from(packed.len())?.to_le_bytes());
                    body.extend_from_slice(&packed);
                }
            }
            for side in kept {
                table.extend_from_slice(&(side as u16).to_le_bytes());
            }
            for number in [start, body.len() - start] {
                table.extend_from_slice(&u32::try_from(number)?.to_le_bytes());
            }
        }
    }
    table.append(&mut body);
    Ok(table)
}

/// Lets pictures in while there is room for them.
#[derive(Default)]
struct Room {
    taken: Mutex<u64>,
    freed: Condvar,
}

impl Room {
    fn with<T>(&self, bytes: u64, work: impl FnOnce() -> T) -> T {
        let mut taken = self.taken.lock().unwrap_or_else(|poison| poison.into_inner());
        while *taken != 0 && *taken + bytes > WORK_BYTES {
            taken = self.freed.wait(taken).unwrap_or_else(|poison| poison.into_inner());
        }
        *taken += bytes;
        drop(taken);
        let result = work();
        *self.taken.lock().unwrap_or_else(|poison| poison.into_inner()) -= bytes;
        self.freed.notify_all();
        result
    }
}

fn hex_sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// What a picture is made from.
fn key(job: &Job, sources: &[Vec<u8>]) -> String {
    let mut hash = Sha256::new();
    for part in [ENCODER, &job.line] {
        hash.update(part.as_bytes());
        hash.update([0]);
    }
    for source in sources {
        hash.update((source.len() as u64).to_le_bytes());
        hash.update(source);
    }
    hex::encode(hash.finalize())
}

/// Whether `file` still is what was made.
fn intact(file: &Path, made: &Made) -> bool {
    fs::metadata(file).is_ok_and(|data| data.len() == made.size)
        && fs::read(file).is_ok_and(|bytes| hex_sha256(&bytes) == made.sha256)
}

/// Another version's folder and what it has made.
struct Older {
    assets: PathBuf,
    index: HashMap<String, Made>,
}

struct Workshop<'a> {
    assets: &'a Path,
    here: HashMap<String, Made>,
    older: Vec<Older>,
    /// By target: an installed file that can be taken without reading it.
    unchanged: HashMap<String, (PathBuf, Made)>,
    room: Room,
}

impl Workshop<'_> {
    /// Make sure of one picture, and where it came from.
    fn picture(&self, job: &Job) -> Result<(Made, Source)> {
        let target = self.assets.join(&job.target);
        fs::create_dir_all(target.parent().context("no folder")?)?;
        let temporary = target.with_extension("xbp.tmp");
        remove_file(&temporary)?;
        if let Some((file, made)) = self.unchanged.get(&job.target) {
            let there = fs::metadata(file).is_ok_and(|data| data.len() == made.size);
            if there && reuse_file(file, &temporary, true).is_ok() {
                rename_retry(&temporary, &target)?;
                return Ok((made.clone(), Source::Older));
            }
        }
        let sources = job
            .sources
            .iter()
            .map(|source| fs::read(self.assets.join(source)).with_context(|| format!("read {source}")))
            .collect::<Result<Vec<_>>>()?;
        let key = key(job, &sources);
        if let Some(made) = self.here.get(&job.target).filter(|made| made.key == key) {
            if intact(&target, made) {
                return Ok((made.clone(), Source::Kept));
            }
        }
        for older in &self.older {
            let Some(made) = older.index.get(&job.target).filter(|made| made.key == key) else {
                continue;
            };
            let file = older.assets.join(&job.target);
            if intact(&file, made) && reuse_file(&file, &temporary, true).is_ok() {
                rename_retry(&temporary, &target)?;
                return Ok((made.clone(), Source::Older));
            }
        }
        let mut pixels = 0;
        for source in &sources {
            let (width, height) = image_webp::WebPDecoder::new(Cursor::new(source))?.dimensions();
            pixels += u64::from(width) * u64::from(height);
        }
        let file = self.room.with(pixels * BYTES_PER_PIXEL, || {
            let parts = sources.iter().map(|source| decode(source)).collect::<Result<Vec<_>>>()?;
            pack(&stack(parts)?, job.columns, job.rows, job.whole)
        })?;
        fs::write(&temporary, &file).with_context(|| format!("write {}", temporary.display()))?;
        rename_retry(&temporary, &target)?;
        Ok((Made { key, size: file.len() as u64, sha256: hex_sha256(&file) }, Source::Made))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Kept,
    Older,
    Made,
}

/// Make every block picture that `version_dir` lacks. `older`: installed
/// versions that may have some already. Does nothing for a version that came
/// with its block pictures.
pub fn make_pictures(
    version_dir: &Path,
    older: &[PathBuf],
    threads: usize,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
) -> Result<XbpReport> {
    make(version_dir, older, |_, _| HashMap::new(), threads, progress, log)
}

/// [`make_pictures`] for an update to `m` from the installed versions `older`.
pub(crate) fn make_for_update(
    version_dir: &Path,
    m: &Manifest,
    older: &[(PathBuf, Manifest)],
    threads: usize,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
) -> Result<XbpReport> {
    let dirs: Vec<PathBuf> = older.iter().map(|(dir, _)| dir.clone()).collect();
    make(version_dir, &dirs, |jobs, assets| unchanged::unchanged(jobs, assets, m, older), threads, progress, log)
}

fn make(
    version_dir: &Path,
    older: &[PathBuf],
    unchanged: impl FnOnce(&[Job], &Path) -> HashMap<String, (PathBuf, Made)>,
    threads: usize,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
) -> Result<XbpReport> {
    let assets = assets(version_dir);
    let Some((bytes, jobs)) = read_recipe(&assets)? else {
        return Ok(XbpReport::default());
    };
    let started = Instant::now();
    let here = read_index(&assets);
    if here.is_empty() {
        let need = bytes + bytes / 5;
        if let Some(free) = free_space(version_dir).filter(|free| *free < need) {
            return Err(fail(Kind::DiskFull, format!("生成高清图片需要 {} GB，只剩 {} GB", gb(need), gb(free))));
        }
    }
    progress.set_phase(Phase::Pictures);
    let source_bytes = |job: &Job| -> u64 {
        job.sources.iter().filter_map(|source| fs::metadata(assets.join(source)).ok()).map(|data| data.len()).sum()
    };
    progress.reset(jobs.iter().map(source_bytes).sum(), jobs.len() as u64);
    let older = older
        .iter()
        .map(|dir| self::assets(dir))
        .map(|assets| Older { index: read_index(&assets), assets })
        .filter(|older| !older.index.is_empty())
        .collect();
    let unchanged = unchanged(&jobs, &assets);
    let workshop = Workshop { assets: &assets, here, older, unchanged, room: Room::default() };
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let done: Mutex<Vec<Option<(Made, Source)>>> = Mutex::new(vec![None; jobs.len()]);
    let failure: Mutex<Option<anyhow::Error>> = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, 16) {
            scope.spawn(|| loop {
                if stop.load(Ordering::Relaxed) || progress.cancelled() {
                    return;
                }
                let at = next.fetch_add(1, Ordering::Relaxed);
                let Some(job) = jobs.get(at) else {
                    return;
                };
                match workshop.picture(job).with_context(|| job.target.clone()) {
                    Ok(made) => {
                        done.lock().unwrap_or_else(|poison| poison.into_inner())[at] = Some(made);
                        progress.add_bytes(source_bytes(job));
                        progress.blobs_done.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(error) => {
                        stop.store(true, Ordering::Relaxed);
                        failure.lock().unwrap_or_else(|poison| poison.into_inner()).get_or_insert(error);
                    }
                }
            });
        }
    });
    if let Some(error) = failure.into_inner().unwrap_or_else(|poison| poison.into_inner()) {
        return if kind_of(&error) == Kind::Internal { Err(error).kind(Kind::Integrity) } else { Err(error) };
    }
    if progress.cancelled() {
        return Err(fail(Kind::Cancelled, "making the pictures was cancelled"));
    }
    let done = done.into_inner().unwrap_or_else(|poison| poison.into_inner());
    let count = |source: Source| done.iter().flatten().filter(|made| made.1 == source).count();
    let report = XbpReport {
        pictures: jobs.len(),
        made: count(Source::Made),
        reused: count(Source::Older),
        bytes: done.iter().flatten().map(|made| made.0.size).sum(),
    };
    let made: Vec<Option<Made>> = done.into_iter().map(|made| made.map(|made| made.0)).collect();
    write_index(&assets, &jobs, &made)?;
    log(&format!(
        "xbp: {} pictures, {} made, {} from an older version, {} bytes in {:.1} s",
        report.pictures,
        report.made,
        report.reused,
        report.bytes,
        started.elapsed().as_secs_f64()
    ));
    Ok(report)
}

/// The folders of the block pictures, below the version.
pub(crate) fn folders(version_dir: &Path) -> Result<BTreeSet<String>> {
    let Some((_, jobs)) = read_recipe(&assets(version_dir))? else {
        return Ok(BTreeSet::new());
    };
    Ok(jobs
        .iter()
        .filter_map(|job| job.target.rsplit_once('/'))
        .map(|(folder, _)| format!("{CONTENT_SUBDIR}/assets/{folder}"))
        .collect())
}

/// In a look at all files: the first block picture that is missing or has another
/// size than the one made; `None` when all are there.
pub fn first_missing(version_dir: &Path) -> Result<Option<String>> {
    let assets = assets(version_dir);
    let Some((_, jobs)) = read_recipe(&assets)? else {
        return Ok(None);
    };
    let index = read_index(&assets);
    let Some(wanted) = jobs
        .iter()
        .map(|job| index.get(&job.target).map(|made| (job.target.as_str(), made.size)))
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(jobs.into_iter().map(|job| job.target).find(|target| !index.contains_key(target)));
    };
    Ok(crate::sizes::unconfirmed(&assets, &wanted, CHECK_THREADS, None)
        .into_iter()
        .map(|at| wanted[at])
        .find(|(target, size)| !fs::metadata(assets.join(target)).is_ok_and(|data| data.len() == *size))
        .map(|(target, _)| target.to_owned()))
}

#[cfg(test)]
mod tests;
