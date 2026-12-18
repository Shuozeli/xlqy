//! The minute-script `Main` dispatcher, gated by the event calendar
//! (`operations::calendar`) and the GM start/stop overrides.
//!
//! Each ported procedure runs in source `Main` order. A procedure runs at the
//! real local time when the calendar enables it for today. A GM "start now"
//! replays the procedure's own window from its start time (`virtual time =
//! start + elapsed`, on the most recent Sunday for the Sunday events) instead
//! of the real time, then runs its closing branch once when the window has
//! passed. A GM "stop now" runs the closing branch immediately and suppresses
//! the procedure until its natural window today is over.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveTime, TimeZone};

use super::World;
use crate::operations::calendar::{MinuteEvent, MultiplierKind, EVENTS};
use crate::operations::EventOverride;

/// `date` at `time` in the server's local zone (the earliest instant when a
/// DST gap makes it ambiguous; the original instant when it does not exist).
fn local_at(date: NaiveDate, time: NaiveTime, fallback: DateTime<Local>) -> DateTime<Local> {
    Local
        .from_local_datetime(&date.and_time(time))
        .earliest()
        .unwrap_or(fallback)
}

/// The most recent Sunday on or before `date`.
fn last_sunday(date: NaiveDate) -> NaiveDate {
    date - Duration::days(i64::from(date.weekday().num_days_from_sunday()))
}

/// Virtual local datetime of `event` at `time`.
fn virtual_at(event: MinuteEvent, now: DateTime<Local>, time: NaiveTime) -> DateTime<Local> {
    let date = if event.info().sunday {
        last_sunday(now.date_naive())
    } else {
        now.date_naive()
    };
    local_at(date, time, now)
}

impl World {
    /// Run every calendar-enabled minute event. Returns the 全服经验 value to
    /// apply (after the calendar's `global_exp` multiplier).
    pub(crate) fn run_source_minute_events(&mut self, now: DateTime<Local>) -> Option<i32> {
        let now_ms = self.simulation_clock.unix_time_ms();
        let mut global_experience = None;
        for info in &EVENTS {
            // Remake rule: a permanently open activity keeps its roster
            // (`always_open`) instead of running its timed procedure.
            if self
                .data
                .event_calendar
                .event_always_open(info.event, now.date_naive())
            {
                continue;
            }
            let Some(at) = self.minute_event_time(info.event, now, now_ms) else {
                continue;
            };
            if let Some(value) = self.run_source_minute_event(info.event, at) {
                global_experience = Some(value);
            }
        }
        self.maintain_always_open_activities(now.date_naive(), &mut rand::thread_rng());
        global_experience.map(|value| {
            self.data
                .event_calendar
                .scale(
                    MultiplierKind::GlobalExp,
                    now.date_naive(),
                    i64::from(value),
                )
                .clamp(0, i64::from(i32::MAX)) as i32
        })
    }

    /// When `event` runs this minute: real time, a GM replay time, or never.
    fn minute_event_time(
        &mut self,
        event: MinuteEvent,
        now: DateTime<Local>,
        now_ms: u64,
    ) -> Option<DateTime<Local>> {
        match self.event_overrides.get(&event).copied() {
            Some(EventOverride::Started { at_ms }) => {
                let info = event.info();
                let elapsed_ms = now_ms.saturating_sub(at_ms);
                if elapsed_ms < u64::from(info.minutes) * 60_000 {
                    let time = info.start_time()
                        + Duration::milliseconds(i64::try_from(elapsed_ms).unwrap_or(0));
                    return Some(virtual_at(event, now, time));
                }
                self.event_overrides.remove(&event);
                Some(virtual_at(event, now, info.close_time()))
            }
            Some(EventOverride::Stopped { until_ms }) if now_ms < until_ms => None,
            Some(EventOverride::Stopped { .. }) => {
                self.event_overrides.remove(&event);
                self.data
                    .event_calendar
                    .event_enabled(event, now.date_naive())
                    .then_some(now)
            }
            None => self
                .data
                .event_calendar
                .event_enabled(event, now.date_naive())
                .then_some(now),
        }
    }

    /// One procedure at `at`. Only `GlobalExp` returns a value.
    fn run_source_minute_event(&mut self, event: MinuteEvent, at: DateTime<Local>) -> Option<i32> {
        let time = at.time();
        match event {
            MinuteEvent::ChuXie => self.run_source_chu_xie_minute(time),
            MinuteEvent::QiXingDong => self.run_source_qixingdong_minute(time),
            MinuteEvent::ChuCao => self.run_source_chu_cao_minute(time),
            MinuteEvent::FangHuo => self.run_source_fang_huo_minute(time),
            MinuteEvent::GuaiRen => self.run_source_guai_ren_minute(time),
            MinuteEvent::SongLi => self.run_source_song_li_minute(time),
            MinuteEvent::JinZhu => self.run_source_jin_zhu_minute(time),
            MinuteEvent::NianShou => self.run_source_nian_shou_minute(time),
            MinuteEvent::WuXing => self.run_source_wu_xing_minute(time),
            MinuteEvent::KaoYan => {
                if super::between(time, super::at(20, 0), super::at(22, 30)) {
                    self.run_source_kao_yan_minute(time);
                }
            }
            MinuteEvent::MonsterSiege => self.run_source_monster_siege_minute(at),
            MinuteEvent::Maze => self.run_source_maze_minute(at),
            MinuteEvent::Trial => self.run_source_trial_minute(time),
            MinuteEvent::HuaYuEvening => self.run_source_hua_yu_evening_minute(time),
            MinuteEvent::HuaYuNoon => self.run_source_hua_yu_noon_minute(time),
            MinuteEvent::WuDu => self.run_source_wu_du_minute(time),
            MinuteEvent::WuYi => self.run_source_wu_yi_minute(time),
            MinuteEvent::GlobalExp => return crate::world::source_global_experience_at(time),
        }
        None
    }

    /// GM "start now": replay the event's window from its start time. The
    /// first minute runs immediately.
    pub(crate) fn start_minute_event(&mut self, event: MinuteEvent) {
        let now_ms = self.simulation_clock.unix_time_ms();
        let today = crate::inventory::source_local_datetime_at(now_ms).date_naive();
        if self.data.event_calendar.event_always_open(event, today) {
            // Already permanently open; a timed replay would only reset it.
            return;
        }
        self.event_overrides
            .insert(event, EventOverride::Started { at_ms: now_ms });
        let now = crate::inventory::source_local_datetime_at(now_ms);
        let at = virtual_at(event, now, event.info().start_time());
        // A GM start of 全服经验 is applied by the next minute pass.
        let _ = self.run_source_minute_event(event, at);
    }

    /// GM "stop now": run the closing branch and suppress the event until its
    /// natural window today has passed.
    pub(crate) fn stop_minute_event(&mut self, event: MinuteEvent) {
        let now_ms = self.simulation_clock.unix_time_ms();
        let now = crate::inventory::source_local_datetime_at(now_ms);
        if self
            .data
            .event_calendar
            .event_always_open(event, now.date_naive())
        {
            // Permanently open by data; turn the calendar flag off to close it.
            return;
        }
        let info = event.info();
        let _ = self.run_source_minute_event(event, virtual_at(event, now, info.close_time()));
        let close_today = local_at(now.date_naive(), info.close_time(), now);
        let until_ms = u64::try_from(close_today.timestamp_millis()).unwrap_or(0);
        if until_ms > now_ms {
            self.event_overrides
                .insert(event, EventOverride::Stopped { until_ms });
        } else {
            self.event_overrides.remove(&event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operations::calendar::EventCalendar;
    use crate::passability::PassabilityMap;
    use std::collections::HashMap;

    fn world_at(unix_ms: u64) -> World {
        let mut world = World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            PassabilityMap::new(),
            crate::mounts::MountCatalogue::default(),
        );
        world.set_simulation_clock(engine_clock::controlled_clock_start_paused(
            Some(unix_ms),
        ));
        world
    }

    fn local_ms(date: (i32, u32, u32), time: (u32, u32)) -> u64 {
        let date = NaiveDate::from_ymd_opt(date.0, date.1, date.2).unwrap();
        let time = NaiveTime::from_hms_opt(time.0, time.1, 0).unwrap();
        let fallback = Local::now();
        local_at(date, time, fallback).timestamp_millis() as u64
    }

    fn var(world: &World, name: &str) -> i32 {
        world.source_script_var(name)
    }

    #[test]
    fn a_calendar_disabled_event_is_skipped_at_its_real_time() {
        // Arrange
        let now_ms = local_ms((2026, 11, 19), (13, 1));
        let mut world = world_at(now_ms);
        let mut calendar = EventCalendar::default();
        let index = EVENTS
            .iter()
            .position(|info| info.event == MinuteEvent::QiXingDong)
            .unwrap();
        calendar.events[index].enabled = false;
        world.data_mut().event_calendar = calendar;

        // Act
        world.run_source_minute_events(crate::inventory::source_local_datetime_at(now_ms));

        // Assert
        assert_eq!(var(&world, "七星洞活动"), 0);
    }

    #[test]
    fn an_enabled_event_runs_at_its_real_time() {
        // Arrange
        let now_ms = local_ms((2026, 11, 19), (13, 1));
        let mut world = world_at(now_ms);

        // Act
        world.run_source_minute_events(crate::inventory::source_local_datetime_at(now_ms));

        // Assert
        assert_eq!(var(&world, "七星洞活动"), 1);
    }

    #[test]
    fn a_gm_start_replays_the_window_outside_its_hours() {
        // Arrange
        let now_ms = local_ms((2026, 11, 19), (9, 30));
        let mut world = world_at(now_ms);

        // Act
        world.start_minute_event(MinuteEvent::QiXingDong);

        // Assert
        assert_eq!(var(&world, "七星洞活动"), 1);
        assert!(world.event_overrides.contains_key(&MinuteEvent::QiXingDong));
    }

    #[test]
    fn a_gm_stop_closes_the_running_event_and_suppresses_it() {
        // Arrange
        let now_ms = local_ms((2026, 11, 19), (13, 2));
        let mut world = world_at(now_ms);
        world.run_source_minute_events(crate::inventory::source_local_datetime_at(now_ms));
        assert_eq!(var(&world, "七星洞活动"), 1);

        // Act
        world.stop_minute_event(MinuteEvent::QiXingDong);
        world.run_source_minute_events(crate::inventory::source_local_datetime_at(now_ms));

        // Assert
        assert_eq!(var(&world, "七星洞活动"), 0);
        assert!(matches!(
            world.event_overrides.get(&MinuteEvent::QiXingDong),
            Some(EventOverride::Stopped { .. })
        ));
    }

    #[test]
    fn a_global_exp_multiplier_scales_the_add_exp_to_all_value() {
        // Arrange
        let now_ms = local_ms((2026, 11, 19), (20, 30));
        let mut world = world_at(now_ms);
        world
            .data_mut()
            .event_calendar
            .multipliers
            .push(crate::operations::calendar::Multiplier {
                id: "x".into(),
                name: "双倍全服经验".into(),
                enabled: true,
                kind: MultiplierKind::GlobalExp,
                percent: 200,
                range: Default::default(),
                weekdays: Vec::new(),
            });

        // Act
        let value =
            world.run_source_minute_events(crate::inventory::source_local_datetime_at(now_ms));

        // Assert
        assert_eq!(value, Some(200));
    }

    #[test]
    fn no_quiz_contest_fires_at_its_former_noon_and_evening_windows() {
        // Arrange
        let first_ms = local_ms((2026, 11, 19), (12, 30));
        let second_ms = local_ms((2026, 11, 19), (19, 30));
        let mut world = world_at(first_ms);
        let player = xlqy3_shared::models::PlayerState {
            name: "答题玩家".into(),
            ..Default::default()
        };
        let (sender, mut receiver) = tokio::sync::mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
        world.mailboxes.messages.attach(player.name.clone(), sender);
        world.online.insert(player.name.clone(), player);

        // Act
        world.run_source_minute_events(crate::inventory::source_local_datetime_at(first_ms));
        world.run_source_minute_events(crate::inventory::source_local_datetime_at(second_ms));

        // Assert
        let mut delivered = Vec::new();
        while let Ok(message) = receiver.try_recv() {
            delivered.push(format!("{message:?}"));
        }
        assert!(
            delivered.iter().all(|text| !text.contains("知识")),
            "{delivered:?}"
        );
        assert!(EVENTS.iter().all(|info| info.name != "知识竞赛"));
        assert_eq!(MinuteEvent::from_id("question"), None);
        assert_eq!(MinuteEvent::from_id("知识竞赛"), None);
    }

    #[test]
    fn sunday_events_replay_on_the_last_sunday() {
        // Arrange
        let thursday = NaiveDate::from_ymd_opt(2026, 11, 19).unwrap();

        // Act
        let sunday = last_sunday(thursday);

        // Assert
        assert_eq!(sunday, NaiveDate::from_ymd_opt(2026, 11, 15).unwrap());
        assert_eq!(last_sunday(sunday), sunday);
    }
}
