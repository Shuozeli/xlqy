//! Is the player in mainland China? Decides how fast an unstable primary
//! (Cloudflare) gives way to the backup mirror ([`crate::mirrors`]):
//! in China an unstable Cloudflare is left at once, elsewhere it is
//! retried (only a *slow* Cloudflare moves work to the backup there).
//!
//! Cheap, asynchronous and private: nothing leaves the machine except
//! requests to our own hosts.
//!
//! 1. `XLQY_LAUNCHER_REGION=cn|abroad` (tests, support) wins.
//! 2. `GET <primary origin>/cdn-cgi/trace` (Cloudflare's own edge answer,
//!    also served on the Pages domain): `loc=CN` means China, any other
//!    `loc=` means abroad.
//! 3. The trace cannot be fetched (often exactly the Unicom case): the
//!    system time zone or locale says China (`Asia/Shanghai`,
//!    `China Standard Time`, `zh-CN`, ...) **and** the backup mirror
//!    answers `v1/keys.xsg` quickly -> China; otherwise abroad.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::transport::{join_url, DefaultTransport, Transport};

pub const ENV: &str = "XLQY_LAUNCHER_REGION";
/// Longest a caller waits for a pending detection before treating the
/// region as unknown (= abroad: the backup is never preferred on a guess).
pub const WAIT: Duration = Duration::from_secs(15);
/// Limits of each detection request.
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    China,
    Abroad,
}

impl Region {
    pub fn as_str(self) -> &'static str {
        match self {
            Region::China => "cn",
            Region::Abroad => "abroad",
        }
    }
}

/// How an operation learns the region.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RegionPolicy {
    /// [`ENV`], else detect (module docs).
    #[default]
    Detect,
    Fixed(Region),
}

#[derive(Debug, Default)]
struct Slot {
    value: Option<Region>,
    pending: bool,
}

/// The region of one operation, filled in by a background detection.
#[derive(Clone, Debug, Default)]
pub struct RegionCell {
    inner: Arc<(Mutex<Slot>, Condvar)>,
}

impl RegionCell {
    pub fn fixed(region: Region) -> Self {
        let cell = Self::default();
        cell.set(region, "fixed by configuration");
        cell
    }

    /// The region if known now (never waits).
    pub fn now(&self) -> Option<Region> {
        self.inner.0.lock().unwrap_or_else(|p| p.into_inner()).value
    }

    /// The region, waiting up to `max` for a pending detection.
    pub fn wait(&self, max: Duration) -> Option<Region> {
        let (lock, cv) = &*self.inner;
        let end = Instant::now() + max;
        let mut slot = lock.lock().unwrap_or_else(|p| p.into_inner());
        while slot.value.is_none() && slot.pending {
            let now = Instant::now();
            if now >= end {
                break;
            }
            slot = cv.wait_timeout(slot, end - now).unwrap_or_else(|p| p.into_inner()).0;
        }
        slot.value
    }

    pub fn set(&self, region: Region, why: &str) {
        let (lock, cv) = &*self.inner;
        let mut slot = lock.lock().unwrap_or_else(|p| p.into_inner());
        if slot.value.is_none() {
            crate::logfile::write(&format!("download source: region {} ({why})", region.as_str()));
        }
        slot.value = Some(region);
        slot.pending = false;
        cv.notify_all();
    }

    /// Start detecting in the background (module docs). `primary` is the
    /// first primary base, `backup` the first backup base.
    pub fn detect(&self, policy: RegionPolicy, primary: Option<&str>, backup: Option<&str>) {
        if let RegionPolicy::Fixed(r) = policy {
            self.set(r, "fixed by configuration");
            return;
        }
        match std::env::var(ENV).ok().as_deref() {
            Some("cn") => return self.set(Region::China, &format!("{ENV}=cn")),
            Some("abroad") => return self.set(Region::Abroad, &format!("{ENV}=abroad")),
            _ => {}
        }
        {
            let mut slot = self.inner.0.lock().unwrap_or_else(|p| p.into_inner());
            if slot.value.is_some() || slot.pending {
                return;
            }
            slot.pending = true;
        }
        let (cell, primary, backup) = (self.clone(), primary.map(str::to_string), backup.map(str::to_string));
        std::thread::spawn(move || {
            let t = DefaultTransport::with_timeouts(PROBE_TIMEOUT, PROBE_TIMEOUT, PROBE_TIMEOUT);
            let (region, why) = decide(&t, primary.as_deref(), backup.as_deref(), &system_hint());
            cell.set(region, &why);
        });
    }
}

/// `loc=` of a Cloudflare trace body.
pub fn trace_loc(body: &str) -> Option<&str> {
    body.lines().find_map(|l| l.strip_prefix("loc=")).map(str::trim).filter(|l| !l.is_empty())
}

/// `https://host/any/path/` -> `https://host/`.
fn origin(base: &str) -> Option<String> {
    let (scheme, rest) = base.split_once("://")?;
    let host = rest.split('/').next()?;
    (!host.is_empty() && (scheme == "https" || scheme == "http")).then(|| format!("{scheme}://{host}/"))
}

/// The detection itself (blocking), with the system hint passed in.
pub fn decide(t: &dyn Transport, primary: Option<&str>, backup: Option<&str>, hint: &Option<String>) -> (Region, String) {
    let started = Instant::now();
    let trace = primary.and_then(origin).map(|o| join_url(&o, "cdn-cgi/trace"));
    let mut trace_err = String::from("no primary");
    if let Some(url) = &trace {
        match t.get(url, 4096) {
            Ok(body) => {
                let body = String::from_utf8_lossy(&body);
                if let Some(loc) = trace_loc(&body) {
                    let region = if loc.eq_ignore_ascii_case("CN") { Region::China } else { Region::Abroad };
                    return (region, format!("cdn-cgi/trace loc={loc}, {} ms", started.elapsed().as_millis()));
                }
                trace_err = "no loc= in the trace".into();
            }
            Err(e) => trace_err = format!("{e:#}"),
        }
    }
    let Some(hint) = hint else {
        return (Region::Abroad, format!("trace unavailable ({trace_err}); system time zone / locale not Chinese"));
    };
    let Some(backup) = backup else {
        return (Region::Abroad, format!("trace unavailable ({trace_err}); {hint}, but no backup mirror to probe"));
    };
    let probe = Instant::now();
    match t.get(&join_url(backup, &format!("v1/keys.xsg{}", crate::transport::nonce_query())), 1 << 20) {
        Ok(_) => (
            Region::China,
            format!("trace unavailable ({trace_err}); {hint}; backup mirror answered in {} ms", probe.elapsed().as_millis()),
        ),
        Err(e) => (Region::Abroad, format!("trace unavailable ({trace_err}); {hint}; backup mirror unreachable: {e:#}")),
    }
}

/// China time zone names (IANA and Windows).
pub fn china_time_zone(tz: &str) -> bool {
    let tz = tz.trim();
    ["Asia/Shanghai", "Asia/Chongqing", "Asia/Chungking", "Asia/Harbin", "Asia/Urumqi", "Asia/Kashgar", "PRC", "China Standard Time"]
        .iter()
        .any(|z| tz.eq_ignore_ascii_case(z) || tz.ends_with(&format!("/{z}")))
}

/// `zh-CN`, `zh_CN.UTF-8`, `zh-Hans-CN`.
pub fn china_locale(locale: &str) -> bool {
    let l = locale.trim().to_ascii_lowercase().replace('_', "-");
    let l = l.split('.').next().unwrap_or_default();
    l.starts_with("zh") && (l.ends_with("-cn") || l == "zh-hans-cn")
}

/// "system time zone Asia/Shanghai" etc. when the system looks Chinese.
pub fn system_hint() -> Option<String> {
    let tz = system_time_zone();
    if let Some(tz) = tz.as_deref().filter(|t| china_time_zone(t)) {
        return Some(format!("system time zone {tz}"));
    }
    let locale = system_locale_name();
    locale.filter(|l| china_locale(l)).map(|l| format!("system locale {l}"))
}

#[cfg(windows)]
fn system_time_zone() -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let key: Vec<u16> = "SYSTEM\\CurrentControlSet\\Control\\TimeZoneInformation\0".encode_utf16().collect();
    let name: Vec<u16> = "TimeZoneKeyName\0".encode_utf16().collect();
    let mut buf = [0u16; 128];
    let mut len = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len)
    };
    (rc == 0).then(|| String::from_utf16_lossy(&buf[..(len as usize / 2)]).trim_end_matches('\0').to_string())
}

#[cfg(not(windows))]
fn system_time_zone() -> Option<String> {
    if let Ok(tz) = std::env::var("TZ") {
        if !tz.is_empty() {
            return Some(tz.trim_start_matches(':').to_string());
        }
    }
    std::fs::read_link("/etc/localtime").ok().map(|p| p.display().to_string())
}

#[cfg(windows)]
fn system_locale_name() -> Option<String> {
    let mut buf = [0u16; 85];
    let n = unsafe { windows_sys::Win32::Globalization::GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    (n > 1).then(|| String::from_utf16_lossy(&buf[..(n as usize - 1)]))
}

#[cfg(not(windows))]
fn system_locale_name() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_loc_reads_the_country() {
        // Arrange
        let body = "fl=1\nh=dl.example.com\nip=192.0.2.1\nloc=CN\ncolo=HKG\n";

        // Act
        let loc = trace_loc(body);

        // Assert
        assert_eq!(loc, Some("CN"));
    }

    #[test]
    fn chinese_time_zones_and_locales_are_recognised() {
        // Arrange
        let zones = ["Asia/Shanghai", "/var/db/timezone/zoneinfo/Asia/Shanghai", "China Standard Time", "Asia/Tokyo", "America/Los_Angeles"];
        let locales = ["zh-CN", "zh_CN.UTF-8", "zh-Hans-CN", "zh-TW", "en-US"];

        // Act
        let z: Vec<bool> = zones.iter().map(|z| china_time_zone(z)).collect();
        let l: Vec<bool> = locales.iter().map(|l| china_locale(l)).collect();

        // Assert
        assert_eq!(z, vec![true, true, true, false, false]);
        assert_eq!(l, vec![true, true, true, false, false]);
    }

    #[test]
    fn a_pending_detection_is_waited_for_and_a_fixed_region_is_known_at_once() {
        // Arrange
        let pending = RegionCell::default();
        pending.inner.0.lock().unwrap().pending = true;
        let setter = pending.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            setter.set(Region::China, "test");
        });

        // Act
        let waited = pending.wait(Duration::from_secs(5));
        let fixed = RegionCell::fixed(Region::Abroad).now();
        let unknown = RegionCell::default().wait(Duration::from_secs(5));

        // Assert
        assert_eq!((waited, fixed, unknown), (Some(Region::China), Some(Region::Abroad), None));
    }
}
