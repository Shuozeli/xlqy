//! The thread that owns the output device. Without one (no sound card, a
//! remote desktop) the game is silent and the device is tried again later;
//! the same happens when it is unplugged.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rodio::{DeviceSinkBuilder, MixerDeviceSink};

use super::board::Board;
use super::{Command, ENDED};

/// How often the end of the track and a lost device are noticed.
const POLL: Duration = Duration::from_millis(100);
const RETRY: Duration = Duration::from_secs(3);

pub(super) fn start() -> Option<Sender<Command>> {
    let (commands, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("xlqy-audio".into())
        .spawn(move || run(&receiver))
        .map_err(|error| eprintln!("[audio] no sound: {error}"))
        .ok()?;
    Some(commands)
}

struct Output {
    sink: Option<MixerDeviceSink>,
    failed: Arc<AtomicBool>,
    next_try: Instant,
    /// Say "no device" once, not every three seconds.
    reported: bool,
}

impl Output {
    fn refresh(&mut self, board: &mut Board) {
        if self.failed.swap(false, Ordering::AcqRel) && self.sink.take().is_some() {
            board.disconnect();
            self.next_try = Instant::now() + Duration::from_millis(500);
        }
        if self.sink.is_some() || Instant::now() < self.next_try {
            return;
        }
        #[cfg(feature = "stage")]
        if super::super::stage::size().is_some() {
            if !self.reported {
                board.connect(super::super::stage::sound::open());
                self.reported = true;
            }
            return;
        }
        match open(Arc::clone(&self.failed)) {
            Ok(mut sink) => {
                sink.log_on_drop(false);
                eprintln!(
                    "[audio] output: {} Hz, {} channels",
                    sink.config().sample_rate(),
                    sink.config().channel_count()
                );
                board.connect(sink.mixer().clone());
                self.sink = Some(sink);
                self.reported = false;
            }
            Err(error) => {
                if !self.reported {
                    eprintln!("[audio] no output device: {error}");
                }
                self.reported = true;
                self.next_try = Instant::now() + RETRY;
            }
        }
    }
}

fn open(failed: Arc<AtomicBool>) -> Result<MixerDeviceSink, rodio::DeviceSinkError> {
    DeviceSinkBuilder::from_default_device()?
        .with_error_callback(move |error| {
            eprintln!("[audio] output error: {error}");
            failed.store(true, Ordering::Release);
        })
        .open_stream()
}

fn run(commands: &Receiver<Command>) {
    let muted = std::env::var("XLQY_MUTE").is_ok_and(|value| value == "1");
    let mut board = Board::new(
        Box::new(super::super::read_package_uri),
        if muted { 0.0 } else { 1.0 },
    );
    let mut output = Output {
        sink: None,
        failed: Arc::new(AtomicBool::new(false)),
        next_try: Instant::now(),
        reported: false,
    };
    loop {
        let command = match commands.recv_timeout(POLL) {
            Ok(command) => Some(command),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        output.refresh(&mut board);
        match command {
            Some(Command::Music(track)) => {
                eprintln!("[audio] music {track}");
                board.play_music(track);
            }
            Some(Command::StopMusic) => board.stop_music(),
            Some(Command::Hold) => board.hold(),
            Some(Command::Resume) => board.resume(),
            Some(Command::Effect { reference, gain }) => board.play_effect(&reference, gain),
            Some(Command::Preload(reference)) => board.preload(&reference),
            // Only while no command waits, so an old track's end is never
            // reported for a new one.
            None => ENDED.store(board.music_ended(), Ordering::Release),
        }
    }
}
