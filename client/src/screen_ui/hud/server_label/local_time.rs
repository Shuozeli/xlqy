//! Local calendar time for the 时间 view (Menu.cpp GetSystemTime).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LocalClock {
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

/// Browser local time.
#[cfg(target_arch = "wasm32")]
pub(crate) fn now() -> LocalClock {
    let date = js_sys::Date::new_0();
    LocalClock {
        month: (date.get_month() + 1) as u8,
        day: date.get_date() as u8,
        hour: date.get_hours() as u8,
        minute: date.get_minutes() as u8,
    }
}

/// Operating-system local time (time zone included) via `localtime_r`.
#[cfg(all(unix, not(target_arch = "wasm32")))]
pub(crate) fn now() -> LocalClock {
    let seconds = unix_seconds() as libc::time_t;
    // SAFETY: `localtime_r` writes only into the zeroed `tm` we own and
    // reads only `seconds`; both outlive the call.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&seconds, &mut tm) }.is_null() {
        return utc(unix_seconds());
    }
    LocalClock {
        month: (tm.tm_mon + 1) as u8,
        day: tm.tm_mday as u8,
        hour: tm.tm_hour as u8,
        minute: tm.tm_min as u8,
    }
}

/// The Windows clock in the player's time zone.
#[cfg(windows)]
pub(crate) fn now() -> LocalClock {
    let (month, day, hour, minute) = xlqy_desktop_shell::local_time_of_day();
    LocalClock { month, day, hour, minute }
}

#[cfg(unix)]
fn unix_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0)
}

/// Civil date from Unix seconds (Howard Hinnant's days-from-civil inverse).
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) fn utc(seconds: i64) -> LocalClock {
    let days = seconds.div_euclid(86_400);
    let second_of_day = seconds.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    LocalClock {
        month: month as u8,
        day: day as u8,
        hour: (second_of_day / 3_600) as u8,
        minute: (second_of_day % 3_600 / 60) as u8,
    }
}
