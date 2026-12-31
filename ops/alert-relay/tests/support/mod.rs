//! Lines shaped like the real ones, from `journalctl -o short-unix`.
#![allow(dead_code)]

use xlqy_alert_relay::line::parse;
use xlqy_alert_relay::state::{Metric, State};

/// The host's clock when a test begins.
pub const T0: u64 = 1_800_000_000;

pub fn journal(at: u64, pid: u32, message: &str) -> String {
    format!("{at}.250000 host server[{pid}]: 2027-01-15T08:00:00.249871Z {message}")
}

pub fn stats(at: u64, pid: u32, frames: u32, online: u32) -> String {
    journal(at, pid, &format!(
        " INFO xlqy3_server::world: game thread stats for the last period works=35755 frames={frames} \
         longest_work_us=9634 latest_frame_us=3893 maps=92 online={online} npcs=8909 floor_items=1 \
         instances=2 worker_jobs=3 npc_routes=4"
    ))
}

pub fn workers(at: u64, pid: u32) -> String {
    journal(at, pid,
        " INFO xlqy3_server::world::worker_report: worker jobs of the last minute; how long half, 99% and all \
         of them waited to start jobs=242 half=56.215µs most=1.5ms longest=2s failed=1 late=2 refused=3 clients_refused=4",
    )
}

pub fn probe(at: u64, pid: u32) -> String {
    format!(
        "XLQY-PROBE now={at} mem_total=2000 mem_available=500 swap_total=0 swap_free=0 load1=0.59 \
         save_written={} disk_size=40000 disk_free=10000 MainPID={pid} NRestarts=0 MemoryCurrent=456794112 \
         ActiveState=active  end=1", at - 7
    )
}

pub fn probe_down(at: u64) -> String {
    format!(
        "XLQY-PROBE now={at} mem_total=2000 mem_available=900 swap_total=0 swap_free=0 load1=0.10 \
         save_written={} disk_size=40000 disk_free=10000 MainPID=0 NRestarts=0 MemoryCurrent=[not set] \
         ActiveState=failed  end=1", at - 60
    )
}

/// The relay's clock in the tests runs an hour behind the host's.
pub fn relay(host: u64) -> f64 {
    host as f64 - 3600.0
}

pub fn feed(state: &mut State, lines: &[String], host: u64) {
    for line in lines {
        state.take(parse(line), relay(host));
    }
}

pub fn value_of(metrics: &[Metric], name: &str, labels: &[(&str, &str)]) -> Option<f64> {
    let metric = metrics.iter().find(|metric| metric.name == name).unwrap_or_else(|| panic!("no metric {name}"));
    let point = metric.points.iter().find(|point| point.labels == labels);
    point.unwrap_or_else(|| panic!("no point {labels:?} of {name}")).value
}

pub fn value(metrics: &[Metric], name: &str) -> Option<f64> {
    value_of(metrics, name, &[])
}
