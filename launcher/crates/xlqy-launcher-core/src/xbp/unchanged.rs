//! Block pictures that an update need not look at: the recipe line and, by
//! the two signed manifests, every source are the same as in an installed
//! version. Finding that out by reading would take 6 GB of blocks and all of
//! their sources from the disk at each update.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use xlqy_dist_core::model::{EntryKind, Manifest};
use xlqy_dist_core::Hash;

use super::{assets, key, read_index, read_recipe, Job, Made};
use crate::launch::CONTENT_SUBDIR;

/// Pictures by `/`-separated path below `assets`.
fn pictures(m: &Manifest) -> HashMap<&str, Hash> {
    m.entries
        .iter()
        .filter(|entry| entry.kind == EntryKind::File)
        .filter_map(|entry| Some((entry.path.strip_prefix(CONTENT_SUBDIR)?.strip_prefix("/assets/")?, entry.sha256?)))
        .filter(|(path, _)| path.starts_with("hd/"))
        .collect()
}

/// By target: the installed file and what its index says about it.
pub(super) fn unchanged(jobs: &[Job], here: &std::path::Path, m: &Manifest, older: &[(PathBuf, Manifest)]) -> HashMap<String, (PathBuf, Made)> {
    let now = pictures(m);
    let mut found = HashMap::new();
    for (dir, old) in older {
        let folder = assets(dir);
        let Ok(Some((_, old_jobs))) = read_recipe(&folder) else {
            continue;
        };
        let (index, before) = (read_index(&folder), pictures(old));
        let lines: HashSet<&str> = old_jobs.iter().map(|job| job.line.as_str()).collect();
        let same = |source: &String| before.get(source.as_str()).is_some_and(|sha| now.get(source.as_str()) == Some(sha));
        let mut candidates = jobs
            .iter()
            .filter(|job| lines.contains(job.line.as_str()) && job.sources.iter().all(same))
            .filter_map(|job| Some((job, index.get(&job.target)?)))
            .peekable();
        // An index is the work of one encoder: a single key shows whether it was this one.
        let ours = candidates.peek().is_some_and(|(job, made)| {
            let sources = job.sources.iter().map(|source| std::fs::read(here.join(source))).collect::<Result<Vec<_>, _>>();
            sources.is_ok_and(|sources| key(job, &sources) == made.key)
        });
        if ours {
            for (job, made) in candidates {
                found.entry(job.target.clone()).or_insert_with(|| (folder.join(&job.target), made.clone()));
            }
        }
    }
    found
}
