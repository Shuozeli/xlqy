//! Reading the ledger, for the admin tool. Only from the file, and only
//! reading.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::types::Value;
use rusqlite::{params_from_iter, Connection, OpenFlags, OptionalExtension, Row};
use xlqy3_shared::item_ledger::Kind;

use super::{diff, labels};

/// What to look for. Everything given has to fit.
#[derive(Debug, Clone, Default)]
pub(crate) struct Filter {
    pub character: Option<String>,
    /// An item, or money by its label.
    pub item: Option<String>,
    /// Seconds since 1970; `until` is not in it.
    pub since: Option<i64>,
    pub until: Option<i64>,
    /// Part of a source's text.
    pub source: Option<String>,
    /// The ledger's number of one piece.
    pub instance: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Line {
    pub at: i64,
    pub who: String,
    pub what: String,
    pub bound: bool,
    pub amount: i64,
    pub times: i64,
    /// Into the warehouse, or out of it.
    pub moved: i64,
    pub balance: i64,
    pub source: String,
    pub other: Option<String>,
    pub instance: Option<i64>,
    pub look: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Sum {
    pub what: String,
    pub source: String,
    pub gained: i64,
    pub lost: i64,
    pub times: i64,
}

#[derive(Debug, Default)]
pub(crate) struct Found {
    /// The newest ones, the oldest of them first.
    pub lines: Vec<Line>,
    /// How many there are in all.
    pub all: i64,
    pub sums: Vec<Sum>,
}

/// One piece: what it is called, how it looks, and who has it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Instance {
    pub name: String,
    pub look: String,
    pub owner: Option<String>,
}

/// What one character gained and lost of one thing.
#[derive(Debug, Default)]
pub(crate) struct Gainer {
    pub who: String,
    pub gained: i64,
    pub lost: i64,
    pub sums: Vec<Sum>,
}

pub(crate) struct Reader(Connection);

const FROM: &str = "FROM entry JOIN what ON what.id = entry.what JOIN why ON why.id = entry.why";
/// A deleted character may have had the name before.
const WHO: &str = "(SELECT CASE WHEN EXISTS
        (SELECT 1 FROM who AS later WHERE later.name = who.name AND later.id > who.id)
    THEN who.name || '#' || who.id ELSE who.name END FROM who WHERE who.id = ";

impl Reader {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(path, flags)
            .with_context(|| format!("read the item ledger {}", path.display()))?;
        conn.pragma_update(None, "busy_timeout", 5_000_i64)?;
        Ok(Self(conn))
    }

    /// Whether the ledger knows a thing or a character of this name.
    pub(crate) fn knows_item(&self, item: &str) -> Result<bool> {
        let (money, name) = what(item);
        let sql = "SELECT EXISTS (SELECT 1 FROM what WHERE money = ?1 AND name = ?2)";
        Ok(self.0.query_row(sql, (money, name), |row| row.get(0))?)
    }

    pub(crate) fn knows_character(&self, name: &str) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM who WHERE name = ?1)";
        Ok(self.0.query_row(sql, [name], |row| row.get(0))?)
    }

    pub(crate) fn instance(&self, id: i64) -> Result<Option<Instance>> {
        let sql = "SELECT what.name, piece.look, who.name FROM piece
             JOIN what ON what.id = piece.what LEFT JOIN who ON who.id = piece.who
             WHERE piece.id = ?1";
        let found = self.0.query_row(sql, [id], |row| {
            Ok(Instance {
                name: row.get(0)?,
                look: row.get(1)?,
                owner: row.get(2)?,
            })
        });
        Ok(found.optional()?)
    }

    pub(crate) fn find(&self, filter: &Filter, limit: u32) -> Result<Found> {
        let (fits, values) = conditions(filter);
        let values = || params_from_iter(values.iter());
        let all = format!("SELECT COUNT(*) {FROM} WHERE {fits}");
        let all = self.0.query_row(&all, values(), |row| row.get(0))?;
        let lines = format!(
            "SELECT entry.at, {WHO} entry.who), what.money, what.name, entry.bound, entry.amount,
                 entry.times, IFNULL(entry.moved, 0), entry.balance, why.kind, why.detail,
                 why.assistant, {WHO} entry.other), entry.piece, IFNULL(entry.look, '')
             {FROM} WHERE {fits} ORDER BY entry.at DESC, entry.id DESC LIMIT {limit}"
        );
        let mut lines = self.0.prepare(&lines)?;
        let lines = lines.query_map(values(), line)?;
        let mut lines: Vec<Line> = lines.collect::<rusqlite::Result<_>>()?;
        lines.reverse();
        // One source was asked for: tell its details apart.
        let detail = match filter.source {
            Some(_) => "why.detail",
            None => "CASE WHEN why.kind = 0 THEN why.detail ELSE '' END",
        };
        let sums = format!(
            "SELECT what.money, what.name, why.kind, {detail} AS detail, why.assistant, {SUMS}
             {FROM} WHERE {fits} AND entry.amount <> 0
             GROUP BY what.id, why.kind, detail, why.assistant"
        );
        let mut sums = self.0.prepare(&sums)?;
        let sums = sums.query_map(values(), |row| sum(row, 0))?;
        let mut sums: Vec<Sum> = sums.collect::<rusqlite::Result<_>>()?;
        sums.sort_by_key(|sum| (sum.what.clone(), sum.lost - sum.gained));
        Ok(Found { lines, all, sums })
    }

    /// Who gained most, with the sources. What somebody had when the ledger
    /// began is no gain.
    pub(crate) fn top(&self, filter: &Filter) -> Result<Vec<Gainer>> {
        let (fits, values) = conditions(filter);
        let sql = format!(
            "SELECT entry.who, {WHO} entry.who), what.money, what.name, why.kind,
                 CASE WHEN why.kind = 0 THEN why.detail ELSE '' END AS detail,
                 why.assistant, {SUMS}
             {FROM} WHERE {fits} AND entry.amount <> 0 AND why.kind <> {}
             GROUP BY entry.who, why.kind, detail, why.assistant",
            Kind::FirstSeen as u8
        );
        let mut found = self.0.prepare(&sql)?;
        let mut rows = found.query(params_from_iter(values.iter()))?;
        let mut gainers: BTreeMap<i64, Gainer> = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let gainer = gainers.entry(row.get(0)?).or_default();
            gainer.who = row.get(1)?;
            let sum = sum(row, 2)?;
            gainer.gained += sum.gained;
            gainer.lost += sum.lost;
            gainer.sums.push(sum);
        }
        let mut gainers: Vec<Gainer> = gainers.into_values().collect();
        gainers.retain(|gainer| gainer.gained > 0);
        gainers.sort_by_key(|gainer| std::cmp::Reverse(gainer.gained));
        for gainer in &mut gainers {
            gainer.sums.sort_by_key(|sum| sum.lost - sum.gained);
        }
        Ok(gainers)
    }
}

const SUMS: &str = "SUM(MAX(entry.amount, 0)), SUM(MAX(-entry.amount, 0)), SUM(entry.times)";

/// How `item` is stored: which money, or an item's name.
fn what(item: &str) -> (i64, &str) {
    let money = labels::money().iter().position(|label| *label == item);
    match money {
        Some(index) => (i64::try_from(index).unwrap_or(-1), diff::MONEY[index]),
        None => (-1, item),
    }
}

fn label(money: i64, name: String) -> String {
    let label = usize::try_from(money).ok();
    let label = label.and_then(|index| labels::money().get(index).copied());
    label.map_or(name, str::to_owned)
}

fn line(row: &Row<'_>) -> rusqlite::Result<Line> {
    let detail: String = row.get(10)?;
    Ok(Line {
        at: row.get(0)?,
        who: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
        what: label(row.get(2)?, row.get(3)?),
        bound: row.get(4)?,
        amount: row.get(5)?,
        times: row.get(6)?,
        moved: row.get(7)?,
        balance: row.get(8)?,
        source: labels::source(row.get(9)?, &detail, row.get(11)?),
        other: row.get(12)?,
        instance: row.get(13)?,
        look: row.get(14)?,
    })
}

/// A row of sums whose first column is number `at`.
fn sum(row: &Row<'_>, at: usize) -> rusqlite::Result<Sum> {
    let detail: String = row.get(at + 3)?;
    Ok(Sum {
        what: label(row.get(at)?, row.get(at + 1)?),
        source: labels::source(row.get(at + 2)?, &detail, row.get(at + 4)?),
        gained: row.get(at + 5)?,
        lost: row.get(at + 6)?,
        times: row.get(at + 7)?,
    })
}

fn conditions(filter: &Filter) -> (String, Vec<Value>) {
    let mut fits = vec!["1".to_owned()];
    let mut values: Vec<Value> = Vec::new();
    let mut value = |value: Value| {
        values.push(value);
        format!("?{}", values.len())
    };
    if let Some(name) = &filter.character {
        let name = value(name.clone().into());
        fits.push(format!(
            "entry.who IN (SELECT id FROM who WHERE name = {name})"
        ));
    }
    if let Some(item) = &filter.item {
        let (money, name) = what(item);
        let (money, name) = (value(money.into()), value(name.to_owned().into()));
        fits.push(format!(
            "entry.what = (SELECT id FROM what WHERE money = {money} AND name = {name})"
        ));
    }
    if let Some(since) = filter.since {
        fits.push(format!("entry.at >= {}", value(since.into())));
    }
    if let Some(until) = filter.until {
        fits.push(format!("entry.at < {}", value(until.into())));
    }
    if let Some(instance) = filter.instance {
        fits.push(format!("entry.piece = {}", value(instance.into())));
    }
    if let Some(source) = &filter.source {
        let named = Kind::ALL.into_iter();
        let named = named.filter(|kind| labels::kind(*kind).contains(source.as_str()));
        let named: Vec<String> = named.map(|kind| (kind as u8).to_string()).collect();
        fits.push(format!(
            "(why.kind IN ({}) OR INSTR(why.detail, {}) > 0)",
            named.join(","),
            value(source.clone().into())
        ));
    }
    (fits.join(" AND "), values)
}
