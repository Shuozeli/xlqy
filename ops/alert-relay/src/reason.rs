//! A fixed set of reasons for warnings and errors, so that a label can never
//! grow without bound or carry what a player typed.

macro_rules! reasons {
    ($($variant:ident => $label:literal,)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Reason { $($variant),* }

        impl Reason {
            pub const ALL: &'static [Reason] = &[$(Reason::$variant),*];

            pub fn label(self) -> &'static str {
                match self { $(Reason::$variant => $label),* }
            }
        }
    };
}

reasons! {
    SaveFailed => "save_failed",
    ReleasedUnsaved => "released_unsaved",
    EventLog => "event_log",
    WorldStopped => "world_stopped",
    Panic => "panic",
    ProcessExit => "process_exit",
    GameThreadSilent => "game_thread_silent",
    GameThreadBack => "game_thread_back",
    GameThreadBlocked => "game_thread_blocked",
    SlowWork => "slow_work",
    FramesDropped => "frames_dropped",
    Worker => "worker",
    Timer => "timer",
    Navigation => "navigation",
    PositionRefused => "position_refused",
    BadFrame => "bad_frame",
    Storage => "storage",
    Script => "script",
    Connection => "connection",
    Other => "other",
}

/// The first phrase found in the message decides, so the more telling ones
/// stand first.
const PHRASES: &[(&str, Reason)] = &[
    ("SAVING FAILED", Reason::SaveFailed),
    ("saving failed: ", Reason::SaveFailed),
    ("saving every session before", Reason::SaveFailed),
    ("sessions still unsaved", Reason::SaveFailed),
    ("a save after the last one is lost", Reason::SaveFailed),
    ("without a save", Reason::ReleasedUnsaved),
    ("event_log", Reason::EventLog),
    ("event log writer stopped", Reason::EventLog),
    ("world tick has ended", Reason::WorldStopped),
    ("storage helper has ended", Reason::WorldStopped),
    ("nobody takes the workers' answers", Reason::WorldStopped),
    ("game thread ended with a panic", Reason::WorldStopped),
    ("a worker job panicked", Reason::Worker),
    ("panicked", Reason::Panic),
    ("Main process exited", Reason::ProcessExit),
    ("the game thread does not answer", Reason::GameThreadSilent),
    ("the game thread answers again", Reason::GameThreadBack),
    ("the game thread waits for", Reason::GameThreadBlocked),
    ("the game thread does heavy", Reason::GameThreadBlocked),
    ("a game handler waited", Reason::GameThreadBlocked),
    ("one piece of game work took too long", Reason::SlowWork),
    ("held its state too long", Reason::SlowWork),
    ("tick fell behind", Reason::FramesDropped),
    ("the worker queue is full", Reason::Worker),
    ("a worker did not answer", Reason::Worker),
    ("worker threads did not start", Reason::Worker),
    ("timer: ", Reason::Timer),
    ("timer failed", Reason::Timer),
    ("navigation plan rejected", Reason::Navigation),
    ("Refused a position", Reason::PositionRefused),
    ("malformed", Reason::BadFrame),
    ("[ws] decode", Reason::BadFrame),
    ("storage error", Reason::Storage),
    ("could not read storage", Reason::Storage),
    ("KsScript", Reason::Script),
    ("death script", Reason::Script),
    ("death-script", Reason::Script),
    ("source script", Reason::Script),
    ("RunTask", Reason::Script),
    ("source dialogue", Reason::Script),
    ("[ws] ", Reason::Connection),
];

impl Reason {
    pub fn of(message: &str) -> Reason {
        PHRASES
            .iter()
            .find(|(phrase, _)| message.contains(phrase))
            .map_or(Reason::Other, |&(_, reason)| reason)
    }

    pub(crate) fn index(self) -> usize {
        self as usize
    }
}
