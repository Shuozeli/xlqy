//! The commands. Each looks first, and only with `--apply` makes a backup,
//! starts a log entry and changes one character after the other.

use std::sync::Arc;

use anyhow::{bail, ensure, Context, Result};

use super::cli::{AdminCommand, Apply, DiagLogArgs, DiagLogCommand, Whom};
use super::edit::{give, remove, Gift, Outcome};
use super::engine::{Engine, Looked, Rules, Seen, Who, Work};
use super::places::Spot;
use super::report::{self, Report};
use crate::db::admin_log::{self, NewChange};
use crate::items::{ItemCatalogue, ItemDefinition};

/// More than anybody is given at once; a slip of the finger is caught.
const MAX_GIVE: u32 = 9_999;
/// Slots a gift may fill: a full bag still takes it, but nobody wants that.
const MAX_GIVE_SLOTS: u32 = 40;
/// Letters of a mail's title and text.
const MAX_TITLE: usize = 30;
const MAX_TEXT: usize = 500;
const SUGGESTIONS: usize = 5;

pub(super) struct Request {
    pub command: AdminCommand,
    /// As it was typed, for the log.
    pub typed: String,
    /// The system user who runs it.
    pub operator: String,
}

/// A character a command would change.
pub(super) struct Planned {
    pub name: String,
    pub online: bool,
    pub outcome: Outcome,
}

pub(super) async fn run(engine: &Engine, request: Request) -> Result<Report> {
    engine.take_longest();
    let mut text = match &request.command {
        AdminCommand::Find { item } => find(engine, item).await?,
        AdminCommand::Show { character } => show(engine, character).await?,
        AdminCommand::Remove {
            item,
            whom,
            count,
            apply,
        } => {
            known_item(&engine.data.items, item)?;
            let limit = count.map_or(u64::MAX, u64::from);
            let (of, wanted) = (item.clone(), item.clone());
            let work: Work = Arc::new(move |character, _| remove(character, &of, limit));
            let mut text =
                one_work(engine, &request, item, whom, apply, |_| Arc::clone(&work)).await?;
            if whom.all && apply.apply {
                let everybody = engine.everybody().await?;
                let left = holders(engine, &everybody, &wanted).await?;
                report::left_over(&mut text, &wanted, &left);
            }
            text
        }
        AdminCommand::Give {
            item,
            count,
            whom,
            title,
            text,
            apply,
        } => {
            let gift = gift(&engine.data.items, item, *count, title, text)?;
            one_work(engine, &request, item, whom, apply, |change| {
                let gift = Gift {
                    change,
                    ..gift.clone()
                };
                Arc::new(move |character, rules| {
                    let now_ms = i64::try_from(rules.now_ms).unwrap_or(i64::MAX);
                    give(character, &gift, now_ms)
                })
            })
            .await?
        }
        AdminCommand::RestartNotice { cancel: true, .. } => {
            let told = engine.on_game(|world| world.call_off_restart()).await?;
            Report::said(if told {
                xlqy3_shared::tr!("已经通知所有人：不停服了")
            } else {
                xlqy3_shared::tr!("本来就没有通知过停服")
            })
        }
        AdminCommand::RestartNotice { seconds, .. } => {
            let left_ms = u64::from(*seconds) * 1_000;
            let told = engine.on_game(move |world| world.announce_restart(left_ms));
            Report::said(&xlqy3_shared::tr!(
                "已经通知在线的 {} 个角色；请在 {} 秒后停服",
                told.await?,
                seconds
            ))
        }
        AdminCommand::History { id: None, limit } => {
            let limit = *limit;
            let changes = engine
                .storage(move |url| admin_log::changes(url, limit))
                .await?;
            report::history(&changes)
        }
        AdminCommand::History { id: Some(id), .. } => super::undo::describe(engine, *id).await?,
        AdminCommand::Ledger(asked) => super::ledger::run(engine, asked).await?,
        AdminCommand::Undo { id, apply } => super::undo::run(engine, &request, *id, apply).await?,
        AdminCommand::DiagLog(args) => diag_log_command(engine, &request, args).await?,
    };
    report::longest(&mut text, engine.take_longest());
    Ok(text)
}

/// The definition of `item`, or what it may have been meant to be.
pub(super) fn known_item<'a>(items: &'a ItemCatalogue, item: &str) -> Result<&'a ItemDefinition> {
    if let Some(definition) = items.definition(item) {
        return Ok(definition);
    }
    let near = similar(items, item);
    if near.is_empty() {
        bail!(xlqy3_shared::tr!("没有叫“{}”的物品", item));
    }
    bail!(xlqy3_shared::tr!(
        "没有叫“{}”的物品。你要找的是不是：{}",
        item,
        near.join("、")
    ))
}

/// The item names most like `wrong`, the nearest first.
pub(super) fn similar(items: &ItemCatalogue, wrong: &str) -> Vec<String> {
    let mut near: Vec<(usize, &str)> = items
        .definitions()
        .map(|definition| definition.name.as_str())
        .filter_map(|name| {
            let far = letters_apart(wrong, name);
            let length = wrong.chars().count();
            let part = !wrong.is_empty() && (name.contains(wrong) || wrong.contains(name));
            (part || far * 2 <= length).then_some((far, name))
        })
        .collect();
    near.sort_unstable();
    near.dedup();
    let near = near.into_iter().take(SUGGESTIONS);
    near.map(|(_, name)| name.to_owned()).collect()
}

/// How many letters have to be added, left out or replaced.
fn letters_apart(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (at, letter) in left.chars().enumerate() {
        let mut before = row[0];
        row[0] = at + 1;
        for (index, other) in right.iter().enumerate() {
            let replaced = before + usize::from(letter != *other);
            before = row[index + 1];
            row[index + 1] = replaced.min(before + 1).min(row[index] + 1);
        }
    }
    row[right.len()]
}

fn gift(
    items: &ItemCatalogue,
    item: &str,
    count: u32,
    title: &Option<String>,
    text: &Option<String>,
) -> Result<Gift> {
    let stack = u32::from(known_item(items, item)?.behavior.stack.limit).max(1);
    let most = MAX_GIVE.min(stack.saturating_mul(MAX_GIVE_SLOTS));
    ensure!(
        count <= most,
        xlqy3_shared::tr!("“{}”一次最多发 {} 个", item, most)
    );
    let title = title
        .clone()
        .unwrap_or(xlqy3_shared::tr!("系统补发").into());
    let text = text
        .clone()
        .unwrap_or(xlqy3_shared::tr!("附件里的物品请及时领取。").into());
    ensure!(
        (1..=MAX_TITLE).contains(&title.trim().chars().count()) && text.chars().count() <= MAX_TEXT,
        xlqy3_shared::tr!(
            "邮件标题要有 1 到 {} 个字，正文最多 {} 个字",
            MAX_TITLE,
            MAX_TEXT
        )
    );
    Ok(Gift {
        change: 0,
        item: item.to_owned(),
        count,
        title,
        text,
    })
}

/// The characters `whom` means.
async fn whom_it_means(engine: &Engine, whom: &Whom) -> Result<Vec<Who>> {
    match &whom.character {
        Some(name) => Ok(vec![one(engine, name).await?]),
        None => engine.everybody().await,
    }
}

async fn one(engine: &Engine, name: &str) -> Result<Who> {
    engine
        .named(name)
        .await?
        .with_context(|| xlqy3_shared::tr!("没有叫“{}”的角色", name))
}

/// The command that does the same to every character. `work` is made with
/// the number of the change, 0 for the preview.
async fn one_work(
    engine: &Engine,
    request: &Request,
    item: &str,
    whom: &Whom,
    apply: &Apply,
    work: impl Fn(i64) -> Work,
) -> Result<Report> {
    let who = whom_it_means(engine, whom).await?;
    let trial = work(0);
    let planned = plan(engine, &who, move |_| Some(Arc::clone(&trial))).await?;
    let mut text = Report::default();
    report::unreadable(&mut text, &planned.unreadable);
    // Those that would not change are named only when they were asked for.
    let (would, refused): (Vec<_>, Vec<_>) = planned
        .found
        .into_iter()
        .partition(|planned| planned.outcome.changed());
    if would.is_empty() {
        report::nothing_to_do(&mut text, item, &refused);
        return Ok(text);
    }
    if !apply.apply {
        report::preview(&mut text, item, &would, &refused);
        return Ok(text);
    }
    let names: std::collections::HashSet<&String> = would.iter().map(|w| &w.name).collect();
    let targets: Vec<Who> = who
        .into_iter()
        .filter(|(_, name)| names.contains(name))
        .collect();
    let change = start(engine, request, item, apply, None).await?;
    let work = work(change.id);
    let targets = targets
        .into_iter()
        .map(|who| (who, Arc::clone(&work)))
        .collect();
    finish(engine, &mut text, item, change, &would, targets).await?;
    report::refused(&mut text, &refused);
    Ok(text)
}

/// Do the work on copies.
pub(super) async fn plan(
    engine: &Engine,
    who: &[Who],
    work: impl Fn(&str) -> Option<Work> + Send + Sync + 'static,
) -> Result<Looked<Planned>> {
    let planned = move |mut seen: Seen, rules: &Rules| {
        let outcome = work(&seen.name)?(&mut seen.character, rules);
        (outcome.changed() || outcome.refused.is_some() || outcome.no_room > 0).then_some(Planned {
            name: seen.name,
            online: seen.online,
            outcome,
        })
    };
    engine.look(who, planned).await
}

/// A change that is under way.
pub(super) struct Started {
    pub id: i64,
    pub backup: String,
    /// It cannot be taken back itself.
    pub is_undo: bool,
}

/// Make the backup, then start the log entry. If either fails, nothing is
/// changed.
pub(super) async fn start(
    engine: &Engine,
    request: &Request,
    item: &str,
    apply: &Apply,
    undoes: Option<i64>,
) -> Result<Started> {
    let reason = apply.reason.as_deref().unwrap_or_default().trim();
    ensure!(
        !reason.is_empty(),
        xlqy3_shared::tr!("真的改之前，要用 --reason 写明原因")
    );
    engine.saves_written().await?;
    let at_ms = chrono::Utc::now().timestamp_millis();
    let backup = engine
        .storage(move |url| crate::db::backup::make(url, at_ms))
        .await
        .context(xlqy3_shared::tr!("备份没有做成，所以什么都没改"))?;
    let new = NewChange {
        operator: request.operator.clone(),
        command: request.typed.clone(),
        reason: reason.to_owned(),
        item: item.to_owned(),
        backup: backup
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        undoes,
    };
    let id = engine
        .storage(move |url| admin_log::begin(url, at_ms, &new))
        .await?;
    Ok(Started {
        id,
        backup: backup.display().to_string(),
        is_undo: undoes.is_some(),
    })
}

/// Change the characters, close the log entry, and report what was really
/// done.
pub(super) async fn finish(
    engine: &Engine,
    text: &mut Report,
    item: &str,
    change: Started,
    planned: &[Planned],
    targets: Vec<(Who, Work)>,
) -> Result<()> {
    let results = engine.change_all(change.id, targets).await;
    let whole = results.iter().all(|(_, result)| result.is_ok());
    if whole {
        let (id, at_ms) = (change.id, chrono::Utc::now().timestamp_millis());
        engine
            .storage(move |url| admin_log::finish(url, id, at_ms))
            .await?;
    }
    report::applied(text, item, &change, planned, results);
    Ok(())
}

/// A character that has an item.
pub(super) struct Holder {
    pub name: String,
    pub online: bool,
    pub spots: Vec<Spot>,
}

impl Holder {
    pub(super) fn count(&self) -> u64 {
        self.spots.iter().map(|spot| spot.quantity).sum()
    }
}

async fn holders(engine: &Engine, who: &[Who], item: &str) -> Result<Looked<Holder>> {
    let item = item.to_owned();
    engine
        .look(who, move |seen, _| {
            let spots = seen.character.spots(&item);
            (!spots.is_empty()).then_some(Holder {
                name: seen.name,
                online: seen.online,
                spots,
            })
        })
        .await
}

async fn find(engine: &Engine, item: &str) -> Result<Report> {
    known_item(&engine.data.items, item)?;
    let everybody = engine.everybody().await?;
    let found = holders(engine, &everybody, item).await?;
    Ok(report::found(item, everybody.len(), found))
}

async fn show(engine: &Engine, name: &str) -> Result<Report> {
    let who = one(engine, name).await?;
    let mut looked = engine
        .look(&[who], |seen, rules| Some(report::character(seen, rules)))
        .await?;
    if let Some(text) = looked.found.pop() {
        return Ok(text);
    }
    let mut text = Report::default();
    report::unreadable(&mut text, &looked.unreadable);
    Ok(text)
}

async fn diag_log_command(
    engine: &Engine,
    request: &Request,
    args: &DiagLogArgs,
) -> Result<Report> {
    let now_ms = u64::try_from(chrono::Utc::now().timestamp_millis()).unwrap_or(0);
    match &args.command {
        DiagLogCommand::Request {
            character,
            ttl,
            max_kb,
            include,
            upload_url,
        } => {
            let url = upload_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| {
                    std::env::var("XLQY_DIAG_UPLOAD_URL")
                        .ok()
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                })
                .with_context(|| {
                    xlqy3_shared::tr!("请通过 --upload-url 或 XLQY_DIAG_UPLOAD_URL 指定日志上传地址")
                })?;
            let target = character.clone();
            let ttl_secs = *ttl;
            let max_bytes = max_kb.saturating_mul(1024);
            let include_str = include.clone();
            let operator = request.operator.clone();
            let entry = engine
                .on_game(move |world| -> Result<crate::diag_log::DiagLogEntry> {
                    ensure!(
                        world.mailboxes.messages.is_open(&target),
                        xlqy3_shared::tr!("角色“{}”当前不在线", target)
                    );
                    let (entry, msg) = world.diag_logs.issue_request(
                        &target,
                        &url,
                        ttl_secs,
                        max_bytes,
                        &include_str,
                        now_ms,
                    )?;
                    ensure!(
                        world.mailboxes.messages.post(&target, msg),
                        xlqy3_shared::tr!("向角色“{}”发送日志指令失败（连接队列已满或已断开）", target)
                    );
                    tracing::info!(
                        target: "xlqy_audit",
                        event = "diag_log_requested",
                        operator = %operator,
                        character = %entry.character,
                        request_id = %entry.request_id,
                        max_bytes = entry.max_bytes,
                        expires_unix_ms = entry.expires_unix_ms,
                        "issued on-demand diagnostic log request"
                    );
                    Ok(entry)
                })
                .await??;
            Ok(Report::said(&xlqy3_shared::tr!(
                "已向在线角色“{}”发出诊断日志请求 {}（上限 {} KB，{} 秒内有效）",
                entry.character,
                entry.request_id,
                entry.max_bytes / 1024,
                ttl_secs
            )))
        }
        DiagLogCommand::List { limit } => {
            let take = usize::try_from(*limit).unwrap_or(20);
            let entries = engine
                .on_game(move |world| world.diag_logs.list_recent(take, now_ms))
                .await?;
            if entries.is_empty() {
                return Ok(Report::said(xlqy3_shared::tr!("暂无诊断日志请求记录")));
            }
            let mut lines = Vec::with_capacity(entries.len());
            for entry in entries {
                lines.push(format!(
                    "{}  {}  {}  {}B  expires={}",
                    entry.request_id,
                    entry.character,
                    entry.status.label(),
                    entry.uploaded_bytes,
                    entry.expires_unix_ms
                ));
            }
            Ok(Report::said(&lines.join("\n")))
        }
    }
}
