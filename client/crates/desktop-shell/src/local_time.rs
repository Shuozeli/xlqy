//! The Windows local clock for the HUD's 时间 view.

/// `(month, day, hour, minute)` in the player's time zone.
pub fn local_time_of_day() -> (u8, u8, u8, u8) {
    use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
    let mut now: SYSTEMTIME = unsafe { std::mem::zeroed() };
    // SAFETY: `GetLocalTime` only writes into the struct we own.
    unsafe { GetLocalTime(&mut now) };
    (
        now.wMonth as u8,
        now.wDay as u8,
        now.wHour as u8,
        now.wMinute as u8,
    )
}
