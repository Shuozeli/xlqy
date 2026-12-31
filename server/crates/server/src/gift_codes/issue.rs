//! Making the codes, once, from a copy of the 2.0 save.
//!
//! The old save is only read. The codes go into a new file for whoever hands
//! them out, their hashes into the save of 3.0, and who may see which code
//! into the file of the website ([`super::claims`]). The summary names nobody.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

use anyhow::{ensure, Context, Result};
use xlqy3_shared::models::PlayerState;

use super::claims::{self, Claim};
use super::{code, GiftRules, Past};
use crate::items::ItemCatalogue;
use crate::reward_grant::RewardEntry;

/// The new files a run writes.
#[derive(Clone, Copy)]
pub(crate) struct Files<'a> {
    /// The table of codes, for people.
    pub codes: &'a Path,
    /// The list of the website.
    pub claims: &'a Path,
}

/// What an account gets.
struct Gift {
    account: String,
    /// Its best character, by which its owner is known in the game.
    character: String,
    past: Past,
}

pub(crate) fn run(
    storage_url: &str,
    data: &Path,
    old_save: &Path,
    out: Files<'_>,
    dry_run: bool,
) -> Result<String> {
    crate::v3_config::init_global(data.join("v3")).map_err(anyhow::Error::msg)?;
    let items = ItemCatalogue::load(data)?;
    let rules = GiftRules::load(data, &items)?;
    make(storage_url, &rules, old_save, out, dry_run)
}

pub(super) fn make(
    storage_url: &str,
    rules: &GiftRules,
    old_save: &Path,
    out: Files<'_>,
    dry_run: bool,
) -> Result<String> {
    // Read before anything is written: a dry run finds what is wrong with it.
    let mut claims = old_logins(old_save)?;
    let mut accounts: BTreeMap<String, Vec<PlayerState>> = BTreeMap::new();
    for (account, player) in crate::db::gift_codes::characters_of(old_save)? {
        accounts.entry(account).or_default().push(player);
    }
    let total = accounts.len();
    let gifts: Vec<Gift> = accounts
        .into_iter()
        .filter_map(|(account, characters)| {
            let past = Past::of(&characters, rules.free_money_per_character);
            if !rules.deserves(&past) {
                return None;
            }
            let best = characters
                .iter()
                .max_by_key(|player| (player.asc_class as u8, player.level, player.exp))?;
            Some(Gift {
                account,
                character: best.name.clone(),
                past,
            })
        })
        .collect();
    let summary = summary(rules, total, &gifts, dry_run);
    if dry_run {
        return Ok(summary);
    }
    ensure!(!gifts.is_empty(), "nobody gets a code");
    ensure!(
        !crate::db::gift_codes::has_batch(storage_url, &rules.batch)?,
        "the codes of batch '{}' have been made already",
        rules.batch
    );

    let mut rng = rand::rngs::OsRng;
    let mut hashes = Vec::with_capacity(gifts.len());
    let mut table =
        String::from("\u{feff}account,character,code,hours,floor,stars,aptitude,saved_wan,gift\n");
    for gift in &gifts {
        let code = code::generate(&mut rng);
        let hash = code::hash_typed(&code).context("a new code cannot be read back")?;
        hashes.push((hash, gift.past));
        let (account, character) = (cell(&gift.account), cell(&gift.character));
        let past = &gift.past;
        let holds = contents(&rules.gift(past));
        writeln!(
            table,
            "{account},{character},{code},{},{},{},{},{},{}",
            past.online_hours,
            past.tower_floor,
            past.enhance_stars,
            past.pet_aptitude,
            past.saved_wan,
            cell(&holds)
        )?;
        // Without a password to ask for, the code is in the table only.
        if let Some(claim) = claims.get_mut(&crate::db::normalize_account(&gift.account)) {
            claim.code = Some((code, holds));
        }
    }
    let claims = claims::write(&claims.into_values().collect::<Vec<_>>())?;
    // The files are complete before the codes count: codes nobody can read
    // could not be made a second time.
    crate::db::gift_codes::add_batch(storage_url, &rules.batch, &hashes, || {
        write_new(out.codes, table.as_bytes())?;
        write_new(out.claims, claims.as_bytes()).inspect_err(|_| {
            // These codes will never count: nobody shall hand them out.
            let _ = std::fs::remove_file(out.codes);
        })
    })?;
    Ok(summary)
}

/// Every account of the old save, without a code yet.
fn old_logins(old_save: &Path) -> Result<BTreeMap<String, Claim>> {
    let mut logins = BTreeMap::new();
    for (account, stored) in crate::db::gift_codes::passwords_of(old_save)? {
        let account = crate::db::normalize_account(&account);
        // The oldest accounts of 2.0 were stored before passwords were hashed.
        let password = if engine_persist::password::is_hash(&stored) {
            stored
        } else {
            engine_persist::password::hash(&stored)?
        };
        let claim = Claim {
            account: account.clone(),
            password,
            code: None,
        };
        ensure!(
            logins.insert(account, claim).is_none(),
            "two old accounts have one name"
        );
    }
    Ok(logins)
}

/// Text in a table that a spreadsheet opens: quoted, and never a formula.
fn cell(text: &str) -> String {
    let guard = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        "'"
    } else {
        ""
    };
    format!("\"{guard}{}\"", text.replace('"', "\"\""))
}

/// Write a file that must not be there yet, readable by its owner only.
fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options
        .open(path)
        .with_context(|| format!("create {}", path.display()))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

/// `钱×200000、天兽令×1`.
fn contents(gift: &[RewardEntry]) -> String {
    let parts: Vec<String> = gift
        .iter()
        .filter_map(|reward| match reward {
            RewardEntry::Gold { amount } => Some(format!("{MONEY}×{amount}")),
            RewardEntry::Item { name, count } => Some(format!("{name}×{count}")),
            _ => None,
        })
        .collect();
    parts.join("、")
}

const MONEY: &str = xlqy3_shared::tr!("钱");

fn summary(rules: &GiftRules, accounts: usize, gifts: &[Gift], dry_run: bool) -> String {
    let mode = if dry_run {
        "DRY RUN (nothing written)"
    } else {
        "APPLIED"
    };
    let mut out = format!(
        "old player codes, batch {}: {mode}\naccounts={accounts} codes={} without a code={}\n",
        rules.batch,
        gifts.len(),
        accounts - gifts.len()
    );
    let mut pasts: Vec<Past> = gifts.iter().map(|gift| gift.past).collect();
    pasts.sort_by_key(|past| std::cmp::Reverse(past.online_hours));
    for past in pasts {
        let _ = writeln!(
            out,
            "  {} h, floor {}, {} stars, aptitude {}, {} wan: {}",
            past.online_hours,
            past.tower_floor,
            past.enhance_stars,
            past.pet_aptitude,
            past.saved_wan,
            contents(&rules.gift(&past))
        );
    }
    out
}
