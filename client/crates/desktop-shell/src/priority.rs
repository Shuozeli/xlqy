//! The thread that plays and draws the game goes before the background work
//! of other programs, as a browser does it for its pages.

/// Raise the calling thread. A system that refuses leaves it as it was.
pub fn raise_this_thread() {
    #[cfg(target_os = "macos")]
    macos::raise();
    #[cfg(windows)]
    // SAFETY: the pseudo handle of the calling thread is always valid.
    unsafe {
        use windows_sys::Win32::System::Threading as threading;
        let thread = threading::GetCurrentThread();
        threading::SetThreadPriority(thread, threading::THREAD_PRIORITY_ABOVE_NORMAL);
    }
}

#[cfg(target_os = "macos")]
mod macos {
    /// `QOS_CLASS_USER_INTERACTIVE` of `<sys/qos.h>`.
    pub(super) const USER_INTERACTIVE: u32 = 0x21;

    extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative_priority: i32) -> i32;
        #[cfg(test)]
        pub(super) fn qos_class_self() -> u32;
    }

    pub(super) fn raise() {
        // SAFETY: changes nothing but the calling thread's class.
        unsafe { pthread_set_qos_class_self_np(USER_INTERACTIVE, 0) };
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn the_thread_is_raised_and_no_other() {
        // Arrange
        // SAFETY: only reads the calling thread's class.
        let class = || unsafe { macos::qos_class_self() };

        // Act
        let raised = std::thread::spawn(move || {
            raise_this_thread();
            class()
        });

        // Assert
        assert_eq!(raised.join().unwrap(), macos::USER_INTERACTIVE);
        assert_ne!(std::thread::spawn(class).join().unwrap(), macos::USER_INTERACTIVE);
    }
}
