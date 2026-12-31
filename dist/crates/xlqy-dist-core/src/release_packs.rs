//! The packs of a release ([`crate::filepack`]) out of an assembled site:
//! one asset pack for every platform and, for each platform, a program pack
//! and, when an older build is named, an update pack.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};

use crate::envelope::{TrustedKeys, MANIFEST_TYPE};
use crate::filepack::{write_pack, FilePack, PackInfo, PackKind, Source, EXTENSION};
use crate::manifest_codec::decode_manifest;
use crate::model::{Manifest, Platform, Product};
use crate::offline::{read_chain, Chain, Selected};
use crate::store::{blob_rel_path, manifest_rel_path};
use crate::Hash;

const NAME: &str = "仙侣奇缘3";
const ASSETS: &str = "content/assets/";
/// Pictures and sound. The lists beside them (`catalogue/`, manifests, maps)
/// change with every release and belong to the program.
const MEDIA: [&str; 5] = ["jpg", "mp3", "png", "wav", "webp"];
/// Files of 4 GiB do not fit on every disk and are refused by some services.
const MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024 - 1;

/// Which art the program packs may leave out.
pub enum Art<'a> {
    /// Make a new asset pack; the word goes into its name (`2026-12`).
    New(&'a str),
    /// Players have this one: what it lacks goes into the program packs.
    Existing(&'a Path),
}

pub struct Request<'a> {
    pub site: &'a Path,
    pub roots: &'a TrustedKeys,
    /// All must name the same game builds; players of each can use the packs.
    pub channels: &'a [String],
    pub platforms: &'a [Platform],
    pub art: Art<'a>,
    /// Update packs: what is new since this build.
    pub since_build: Option<u64>,
    pub out: &'a Path,
}

fn platform_word(platform: Platform) -> &'static str {
    match platform {
        Platform::MacosArm64 => "Mac",
        Platform::WindowsX64 => "Windows",
        _ => "any",
    }
}

/// Blobs that hold art and nothing else.
fn art_blobs(m: &Manifest) -> BTreeSet<Hash> {
    let (mut art, mut other) = (BTreeSet::new(), BTreeSet::new());
    for entry in &m.entries {
        let media = entry.path.rsplit_once('.').is_some_and(|(_, extension)| MEDIA.contains(&extension));
        let set = if media && entry.path.starts_with(ASSETS) { &mut art } else { &mut other };
        set.extend(entry.segments.iter().map(|s| m.blobs[s.blob_index as usize].sha256));
    }
    &art - &other
}

/// The signed manifest of an older build that the site still serves.
fn older_manifest(site: &Path, chain: &Chain, platform: Platform, build: u64) -> Result<Manifest> {
    for file in fs::read_dir(site.join("v1/manifests"))? {
        let bytes = fs::read(file?.path())?;
        let Ok(payload) = chain.open(&bytes, MANIFEST_TYPE) else {
            continue;
        };
        let m = decode_manifest(&payload)?;
        if (m.product, m.platform, m.build_seq) == (Product::Game, platform, build) {
            return Ok(m);
        }
    }
    anyhow::bail!("the site has no game build {build} for {}", platform.as_str())
}

struct Release<'a> {
    request: &'a Request<'a>,
    chains: Vec<Chain>,
    platform: Platform,
    game: Selected,
}

impl Release<'_> {
    fn blobs(&self, wanted: impl Fn(&Hash) -> bool) -> Vec<(String, Source)> {
        let mut blobs: Vec<_> = self.game.manifest.blobs.iter().filter(|b| wanted(&b.sha256)).collect();
        blobs.sort_by_key(|b| b.sha256);
        blobs
            .into_iter()
            .map(|b| {
                let name = blob_rel_path(&b.sha256);
                let path = self.request.site.join(&name);
                (name, Source::Blob { path, length: b.stored_length, sha256: b.sha256 })
            })
            .collect()
    }

    fn write(&self, kind: PackKind, wanted: impl Fn(&Hash) -> bool) -> Result<FilePack> {
        let entry = &self.game.entry;
        let mut files = vec![("v1/keys.xsg".to_owned(), Source::Bytes(self.chains[0].keyset_bytes.clone()))];
        for chain in &self.chains {
            files.push((format!("v1/channels/{}.xsg", chain.pointer.channel), Source::Bytes(chain.pointer_bytes.clone())));
        }
        files.push((manifest_rel_path(&entry.manifest_sha256), Source::Bytes(self.game.manifest_bytes.clone())));
        files.extend(self.blobs(wanted));
        let word = if kind == PackKind::Update { "更新" } else { "程序" };
        let name = format!("{NAME}-{word}-{}-{}.{EXTENSION}", entry.version, platform_word(self.platform));
        let info = PackInfo { kind, platform: self.platform, version: entry.version.clone() };
        write_checked(&self.request.out.join(name), &info, &files)
    }
}

fn write_checked(out: &Path, info: &PackInfo, files: &[(String, Source)]) -> Result<FilePack> {
    let pack = write_pack(out, info, files)?;
    let size = fs::metadata(out)?.len();
    ensure!(size <= MAX_BYTES, "{} has {size} bytes, 4 GiB or more", out.display());
    Ok(pack)
}

/// Make the packs; the inputs are verified like a payload.
pub fn make_packs(request: &Request) -> Result<Vec<FilePack>> {
    fs::create_dir_all(request.out)?;
    ensure!(!request.channels.is_empty() && !request.platforms.is_empty(), "no channel or platform");
    let mut releases = Vec::new();
    for &platform in request.platforms {
        let chains = request
            .channels
            .iter()
            .map(|channel| read_chain(request.site, request.roots, channel))
            .collect::<Result<Vec<_>>>()?;
        let game = chains[0].select(request.site, Product::Game, platform)?;
        for chain in &chains {
            let other = chain.select(request.site, Product::Game, platform)?;
            ensure!(
                other.entry.manifest_sha256 == game.entry.manifest_sha256,
                "channel {} offers another build for {}",
                chain.pointer.channel,
                platform.as_str()
            );
        }
        releases.push(Release { request, chains, platform, game });
    }
    let mut packs = Vec::new();
    let art = match request.art {
        Art::Existing(path) => {
            let pack = FilePack::open(path).with_context(|| path.display().to_string())?;
            ensure!(pack.info.kind == PackKind::Assets, "{} is no asset pack", path.display());
            pack
        }
        Art::New(word) => {
            ensure!(!word.is_empty() && !word.contains(['/', '\\', '\n']), "bad name for the asset pack");
            let pack = new_art(&releases, word, request.out)?;
            packs.push(pack.clone());
            pack
        }
    };
    for release in &releases {
        packs.push(release.write(PackKind::Program, |sha| art.blob(sha).is_none())?);
        if let Some(build) = request.since_build {
            let old = older_manifest(request.site, &release.chains[0], release.platform, build)?;
            let known: BTreeSet<Hash> = old.blobs.iter().map(|b| b.sha256).collect();
            packs.push(release.write(PackKind::Update, |sha| !known.contains(sha))?);
        }
    }
    Ok(packs)
}

fn new_art(releases: &[Release], word: &str, out: &Path) -> Result<FilePack> {
    let mut files: Vec<(String, Source)> = Vec::new();
    for release in releases {
        let art = art_blobs(&release.game.manifest);
        for file in release.blobs(|sha| art.contains(sha)) {
            if !files.iter().any(|(name, _)| *name == file.0) {
                files.push(file);
            }
        }
    }
    ensure!(!files.is_empty(), "the release has no art");
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let path: PathBuf = out.join(format!("{NAME}-素材包-{word}.{EXTENSION}"));
    write_checked(&path, &PackInfo { kind: PackKind::Assets, platform: Platform::Any, version: word.to_owned() }, &files)
}
