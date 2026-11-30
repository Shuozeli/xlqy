//! Per-slot cooling sweep for the quick-skill bar, as `KmSkill::DrawQuick`
//! (blade2/src/KmSkill.cpp:207-236).
//!
//! The original counts `m_CoolSpeed` down once per 40 ms draw (25 fps) and
//! shows frame `31 - 31 / (m_Interval * 25) * m_CoolSpeed` of
//! `face/间隔进度.Img`, so the grey sweep moves smoothly instead of once per
//! server second. `m_CoolSpeed` is never allowed above the server timer
//! (`m_Timer * 25`). When the server timer reaches 0 it plays the strip's
//! remaining frames (31.. the last) one per draw as the "ready" flash, then
//! stops drawing the overlay.
//!
//! The same flash also plays whenever a fresh `NM_EQUIP_SKILL` arrives for a
//! skill that is not cooling: `KmSkill::GetNetMsg` stores `m_Timer = 0`
//! (KmSkill.cpp:31), `KmSkill::LoadFile` resets `m_CoolTime = 31`
//! (KmSkill.cpp:76) and `DrawQuick`'s `else if (m_Timer == 0)` branch
//! (KmSkill.cpp:223-233) runs frames 31.. even when the skill has no
//! interval. The server sends that message after a successful 剥取/采集/挖矿
//! (GameServer GameMain.cpp:13861-13864 `AddLiveExp`), which is the source
//! skill-bar animation on the life-skill slot.

/// Draw ticks per second in the original client.
const SOURCE_FPS: f64 = 25.0;
/// Last frame of the cooling sweep; later frames are the ready flash.
const SWEEP_END: usize = 31;

/// Smooth cooling state of one quick-skill slot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CooldownClock {
    /// Local time (seconds) at which the sweep reaches frame 31.
    ends_at: Option<f64>,
    /// Local time the server timer reached 0 and the ready flash began.
    flash_from: Option<f64>,
    /// Last observed learned (level, 熟练度); `None` until first drawn.
    progress: Option<(i64, i64)>,
}

impl CooldownClock {
    /// Observe the slot's learned (level, 熟练度). A change after the first
    /// observation is a fresh source skill update and starts the ready flash.
    pub fn observe_progress(&mut self, progress: (i64, i64), now: f64) {
        let previous = self.progress.replace(progress);
        if previous.is_some_and(|previous| previous != progress) {
            self.ends_at = None;
            self.flash_from = Some(now);
        }
    }

    /// Like `observe_progress`, but the first observation also flashes: a
    /// skill-window `KmSkill` keeps `m_CoolTime = 31` from its login-time
    /// `NM_EQUIP_SKILL` until the window first draws it (KmSkill.cpp:76,
    /// 185-195), so every ready learned skill flashes on the first open.
    pub fn observe_fresh_progress(&mut self, progress: (i64, i64), now: f64) {
        if self.progress.replace(progress) != Some(progress) {
            self.ends_at = None;
            self.flash_from = Some(now);
        }
    }

    fn stop(&mut self) {
        self.ends_at = None;
        self.flash_from = None;
    }

    /// Advance with the server's whole-second `remaining` of a `total`
    /// interval and return the strip frame to draw, if any.
    pub fn frame(&mut self, remaining: i64, total: i64, now: f64, frames: usize) -> Option<usize> {
        if remaining > 0 && total > 0 {
            let server = remaining.min(total) as f64;
            let local = self.ends_at.map(|end| end - now);
            // A fresh cast (no clock, flashing, or the server is now ahead
            // by more than one second) restarts the sweep; otherwise keep
            // the local 25 fps countdown, never above the server timer.
            let restart = self.flash_from.is_some()
                || local.is_none_or(|local| server > local.max(0.0) + 1.0);
            if restart || local.is_some_and(|local| local > server) {
                self.ends_at = Some(now + server);
            }
            self.flash_from = None;
            let left = (self.ends_at.unwrap_or(now) - now).max(0.0);
            let ticks = (left * SOURCE_FPS).ceil();
            let frame = SWEEP_END as f64 - SWEEP_END as f64 / (total as f64 * SOURCE_FPS) * ticks;
            return Some((frame.max(0.0) as usize).min(SWEEP_END));
        }
        // Server timer is 0: play the ready flash once, then stop.
        if self.ends_at.is_none() && self.flash_from.is_none() {
            return None;
        }
        let from = *self.flash_from.get_or_insert(now);
        // The epsilon keeps 0.4 s * 25 from flooring to 9 on f64 rounding.
        let frame = SWEEP_END + ((now - from).max(0.0) * SOURCE_FPS + 1e-6) as usize;
        if frame >= frames {
            self.stop();
            return None;
        }
        Some(frame)
    }
}

#[cfg(test)]
mod tests;
