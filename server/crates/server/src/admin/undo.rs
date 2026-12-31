//! Undo one change, and nothing else: what it took comes back, what it gave
//! goes, each exactly once.

use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::{ensure, Context, Result};

use super::cli::Apply;
use super::commands::{finish, plan, start, Request};
use super::edit::undo;
use super::engine::{Engine, Who, Work};
use super::report::{self, Report};
use crate::db::admin_log::{self, Change, OpenPart};

pub(super) async fn run(
    engine: &Engine,
    request: &Request,
    id: i64,
    apply: &Apply,
) -> Result<Report> {
    let (change, open) = read(engine, id).await?;
    ensure!(
        change.new.undoes.is_none(),
        xlqy3_shared::tr!(
            "第 {} 号本身就是一次撤销，不能再撤销；要改回去请重新删或发",
            id
        )
    );
    let mut text = Report::default();
    if open.is_empty() {
        report::already_undone(&mut text, id);
        return Ok(text);
    }
    let item = change.new.item;
    let mut parts: BTreeMap<Who, Vec<OpenPart>> = BTreeMap::new();
    for part in open {
        let who = (part.account.clone(), part.character.clone());
        parts.entry(who).or_default().push(part);
    }
    let everybody: std::collections::HashSet<Who> = engine.everybody().await?.into_iter().collect();
    let (there, gone): (Vec<_>, Vec<_>) = parts
        .into_iter()
        .partition(|(who, _)| everybody.contains(who));
    report::gone(&mut text, gone.iter().map(|((_, name), _)| name.as_str()));

    let works = |undo_id: i64| {
        let works = there.iter().map(|(who, open)| {
            let work = undo_work(engine, item.clone(), open.clone(), undo_id);
            (who.clone(), work)
        });
        works.collect::<Vec<(Who, Work)>>()
    };
    let who: Vec<Who> = there.iter().map(|(who, _)| who.clone()).collect();
    let trial: BTreeMap<String, Work> = works(0)
        .into_iter()
        .map(|((_, name), work)| (name, work))
        .collect();
    let planned = plan(engine, &who, move |name| trial.get(name).cloned()).await?;
    report::unreadable(&mut text, &planned.unreadable);
    let (would, cannot): (Vec<_>, Vec<_>) = planned
        .found
        .into_iter()
        .partition(|planned| planned.outcome.changed());
    if would.is_empty() {
        report::no_undo_now(&mut text, &item, &cannot);
        return Ok(text);
    }
    if !apply.apply {
        report::preview(&mut text, &item, &would, &cannot);
        return Ok(text);
    }
    let started = start(engine, request, &item, apply, Some(id)).await?;
    let targets = works(started.id);
    finish(engine, &mut text, &item, started, &would, targets).await?;
    Ok(text)
}

fn undo_work(engine: &Engine, item: String, open: Vec<OpenPart>, undo_id: i64) -> Work {
    let data = Arc::clone(&engine.data);
    Arc::new(move |character, rules| {
        let now_ms = i64::try_from(rules.now_ms).unwrap_or(i64::MAX);
        undo(character, &item, &open, &data.items, undo_id, now_ms)
    })
}

async fn read(engine: &Engine, id: i64) -> Result<(Change, Vec<OpenPart>)> {
    let read = engine.storage(move |url| {
        let change = admin_log::change(url, id)?;
        change
            .map(|change| Ok((change, admin_log::open_parts(url, id)?)))
            .transpose()
    });
    read.await?
        .with_context(|| xlqy3_shared::tr!("没有第 {} 号改动", id))
}

/// `history ID`.
pub(super) async fn describe(engine: &Engine, id: i64) -> Result<Report> {
    let (change, open) = read(engine, id).await?;
    let characters = engine
        .storage(move |url| admin_log::changed_characters(url, id))
        .await?;
    Ok(report::change(&change, &characters, &open))
}
