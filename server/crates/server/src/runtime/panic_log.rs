//! Panics reach the server log (and the desktop shell's log file) through
//! tracing, with a backtrace, before the default hook runs.

use std::sync::Once;

static INSTALL: Once = Once::new();

pub(crate) fn install() {
    INSTALL.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let backtrace = std::backtrace::Backtrace::force_capture();
            let thread = std::thread::current();
            tracing::error!(
                thread = thread.name().unwrap_or("unnamed"),
                "panic: {info}\n{backtrace}"
            );
            previous(info);
        }));
    });
}
