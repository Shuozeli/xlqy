//! `server admin ledger`: reads the item ledger's file. The game thread has
//! nothing to do with it.

use std::time::Duration;

use anyhow::{bail, ensure, Context, Result};
use chrono::{Days, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};

use super::cli::{LedgerArgs, LedgerCommand};
use super::commands::known_item;
use super::engine::Engine;
use super::report::{self, Report};
use crate::item_ledger::query::{Filter, Reader};

/// How long to wait for the newest entries.
const PATIENCE: Duration = Duration::from_secs(5);

pub(super) async fn run(engine: &Engine, asked: &LedgerArgs) -> Result<Report> {
    let now = Local::now().naive_local();
    engine.saves_written().await?;
    let mut report = Report::default();
    match &asked.command {
        Some(LedgerCommand::Top { item, day, limit }) => {
            let day = parse_day(day, now.date())?;
            let filter = Filter {
                item: Some(item.clone()),
                since: Some(seconds(day.and_time(NaiveTime::MIN))),
                until: Some(seconds(after(day))),
                ..Filter::default()
            };
            let (found, lost) = read(engine, &filter, |reader, filter| reader.top(filter)).await?;
            report::ledger::top(&mut report, item, day, &found, *limit);
            report::ledger::lost(&mut report, lost);
        }
        None => {
            let filter = filter(asked, now)?;
            let limit = asked.limit;
            let ((instance, found), lost) = read(engine, &filter, move |reader, filter| {
                let instance = filter.instance.map(|id| reader.instance(id)).transpose()?;
                Ok((instance.flatten(), reader.find(filter, limit)?))
            })
            .await?;
            report::ledger::found(&mut report, &filter, instance.as_ref(), &found);
            report::ledger::lost(&mut report, lost);
        }
    }
    Ok(report)
}

/// Read the file on a thread that may wait. Also: how many saves the ledger
/// could not take since the server started.
async fn read<T: Send + 'static>(
    engine: &Engine,
    filter: &Filter,
    work: impl FnOnce(&Reader, &Filter) -> Result<T> + Send + 'static,
) -> Result<(T, u64)> {
    let filter = filter.clone();
    let data = std::sync::Arc::clone(&engine.data);
    let found = engine.storage(move |storage_url| {
        let ledger = crate::item_ledger::of(storage_url).context(xlqy3_shared::tr!(
            "这个服务器没有在记物品账本，原因见服务器日志"
        ))?;
        ledger.written(PATIENCE);
        let reader = Reader::open(ledger.path())?;
        if let Some(name) = &filter.character {
            ensure!(
                reader.knows_character(name)?,
                xlqy3_shared::tr!(
                    "账本里没有叫“{}”的角色（账本开始以后没有上过线，或者已经超过保留天数）",
                    name
                )
            );
        }
        if let Some(item) = &filter.item {
            // Also what is not in the game any more.
            if !reader.knows_item(item)? {
                known_item(&data.items, item)?;
            }
        }
        Ok((work(&reader, &filter)?, ledger.lost()))
    });
    found.await
}

fn filter(asked: &LedgerArgs, now: NaiveDateTime) -> Result<Filter> {
    ensure!(
        asked.character.is_some() || asked.item.is_some() || asked.instance.is_some(),
        xlqy3_shared::tr!("要写明查谁或查什么：--character、--item、--instance 至少一个")
    );
    let since = asked.since.as_deref();
    let until = asked.until.as_deref();
    Ok(Filter {
        character: asked.character.clone(),
        item: asked.item.clone(),
        since: since.map(|time| parse_time(time, now, false)).transpose()?,
        until: until.map(|time| parse_time(time, now, true)).transpose()?,
        source: asked.source.clone(),
        instance: asked.instance,
    })
}

fn after(day: NaiveDate) -> NaiveDateTime {
    let next = day.checked_add_days(Days::new(1)).unwrap_or(day);
    next.and_time(NaiveTime::MIN)
}

/// Seconds since 1970 of a time on the server's clock.
fn seconds(time: NaiveDateTime) -> i64 {
    let local = Local.from_local_datetime(&time).earliest();
    local.map_or_else(|| time.and_utc().timestamp(), |local| local.timestamp())
}

fn parse_day(text: &str, today: NaiveDate) -> Result<NaiveDate> {
    match text {
        "today" => Ok(today),
        "yesterday" => Ok(today.pred_opt().unwrap_or(today)),
        _ => match NaiveDate::parse_from_str(text, "%Y-%m-%d") {
            Ok(day) => Ok(day),
            Err(_) => bail!(xlqy3_shared::tr!("看不懂日期“{}”，请写成 2026-01-02", text)),
        },
    }
}

/// `whole_day`: a day alone means its end.
fn parse_time(text: &str, now: NaiveDateTime, whole_day: bool) -> Result<i64> {
    let ago = text.char_indices().last().and_then(|(at, unit)| {
        let number: u32 = text[..at].parse().ok()?;
        let minutes = match unit {
            'd' => 24 * 60,
            'h' => 60,
            'm' => 1,
            _ => return None,
        };
        now.checked_sub_signed(chrono::Duration::minutes(i64::from(number) * minutes))
    });
    if let Some(time) = ago {
        return Ok(seconds(time));
    }
    for format in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M", "%Y-%m-%dT%H:%M"] {
        if let Ok(time) = NaiveDateTime::parse_from_str(text, format) {
            return Ok(seconds(time));
        }
    }
    let day = parse_day(text, now.date())?;
    Ok(seconds(if whole_day {
        after(day)
    } else {
        day.and_time(NaiveTime::MIN)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> NaiveDateTime {
        let day = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
        day.and_hms_opt(12, 0, 0).unwrap()
    }

    #[test]
    fn times_are_read_in_every_way_the_help_names() {
        // Arrange
        let noon = seconds(now());
        let texts = [
            "3d",
            "12h",
            "30m",
            "2026-01-05 11:00",
            "2026-01-05",
            "yesterday",
        ];

        // Act
        let read = texts.map(|text| noon - parse_time(text, now(), false).unwrap());

        // Assert
        let hour = 3_600;
        assert_eq!(
            read,
            [72 * hour, 12 * hour, 1_800, hour, 12 * hour, 36 * hour]
        );
    }

    #[test]
    fn until_a_day_means_until_its_end() {
        // Act
        let until = parse_time("2026-01-05", now(), true).unwrap();

        // Assert
        assert_eq!(until - seconds(now()), 12 * 3_600);
    }

    #[test]
    fn nonsense_is_refused() {
        // Act
        let read = ["", "d", "3x", "05.01.2026"].map(|text| parse_time(text, now(), false).is_ok());

        // Assert
        assert_eq!(read, [false; 4]);
    }
}
