//! Sends everything this process prints (the engine's log, `eprintln!`) to
//! the log file. A packaged game has no console: on Windows its output goes
//! nowhere, on macOS to whoever started it.

use std::io::{BufRead, BufReader, PipeReader, PipeWriter, Write};
use std::sync::Arc;

use crate::RotatingLog;

/// Redirect standard output and error to `log`. With `echo` the lines still
/// also reach the original standard error (`XLQY_LOG_CONSOLE=1`).
pub(crate) fn install(log: Arc<RotatingLog>, echo: bool) -> std::io::Result<()> {
    let original = if echo { system::original_error() } else { None };
    let (reader, writer) = std::io::pipe()?;
    system::redirect(writer)?;
    std::thread::Builder::new()
        .name("xlqy-log".into())
        .spawn(move || copy(reader, &log, original))?;
    Ok(())
}

fn copy(reader: PipeReader, log: &RotatingLog, mut echo: Option<std::fs::File>) {
    let mut reader = BufReader::new(reader);
    let mut line = Vec::new();
    while reader
        .read_until(b'\n', &mut line)
        .is_ok_and(|read| read > 0)
    {
        let text = String::from_utf8_lossy(&line);
        log.write(text.trim_end_matches(['\r', '\n']));
        if let Some(echo) = echo.as_mut() {
            let _ = echo.write_all(&line);
        }
        line.clear();
    }
}

#[cfg(unix)]
mod system {
    use super::PipeWriter;
    use std::os::fd::{AsRawFd, FromRawFd};

    pub(super) fn original_error() -> Option<std::fs::File> {
        // SAFETY: duplicates a descriptor; the copy is owned by the `File`.
        let copy = unsafe { libc::fcntl(libc::STDERR_FILENO, libc::F_DUPFD_CLOEXEC, 3) };
        (copy >= 0).then(|| unsafe { std::fs::File::from_raw_fd(copy) })
    }

    pub(super) fn redirect(writer: PipeWriter) -> std::io::Result<()> {
        for target in [libc::STDOUT_FILENO, libc::STDERR_FILENO] {
            // SAFETY: both descriptors are valid; `dup2` replaces `target`.
            if unsafe { libc::dup2(writer.as_raw_fd(), target) } < 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
mod system {
    use super::PipeWriter;
    use std::os::windows::io::{FromRawHandle, IntoRawHandle};
    use windows_sys::Win32::System::Console::{
        GetStdHandle, SetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
    };

    pub(super) fn original_error() -> Option<std::fs::File> {
        // SAFETY: the process keeps its standard handles for its whole life.
        let handle = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
        let usable = !handle.is_null() && handle as isize != -1;
        usable.then(|| unsafe { std::fs::File::from_raw_handle(handle) })
    }

    pub(super) fn redirect(writer: PipeWriter) -> std::io::Result<()> {
        // Kept open for the whole process: both standard handles name it.
        let handle = writer.into_raw_handle();
        for target in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: `handle` is a valid pipe handle that is never closed.
            if unsafe { SetStdHandle(target, handle) } == 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        Ok(())
    }
}
#[cfg(not(any(unix, windows)))]
compile_error!("the desktop shell supports macOS, Linux and Windows");
