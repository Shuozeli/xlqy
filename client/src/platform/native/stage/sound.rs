//! The mixed sound of the game without a sound card: it is taken as fast as
//! a card would take it, and written down while a recording runs.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::num::NonZero;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rodio::mixer::{mixer, Mixer, MixerSource};

pub(super) const RATE: u32 = 48_000;
pub(super) const CHANNELS: u16 = 2;

static WRITTEN: Mutex<Option<BufWriter<File>>> = Mutex::new(None);

/// Start taking the sound that is put into the returned mixer.
pub(in crate::net) fn open() -> Mixer {
    let (input, output) = mixer(NonZero::new(CHANNELS).unwrap(), NonZero::new(RATE).unwrap());
    std::thread::spawn(move || take(output));
    input
}

fn take(mut output: MixerSource) {
    let (start, mut taken) = (Instant::now(), 0_u64);
    let mut block = Vec::new();
    loop {
        std::thread::sleep(Duration::from_millis(5));
        let due = (start.elapsed().as_secs_f64() * f64::from(RATE)) as u64;
        block.clear();
        for _ in 0..(due - taken) * u64::from(CHANNELS) {
            block.extend(output.next().unwrap_or(0.0).to_le_bytes());
        }
        taken = due;
        if let Some(file) = WRITTEN.lock().unwrap().as_mut() {
            if let Err(error) = file.write_all(&block) {
                eprintln!("[stage] sound: {error}");
            }
        }
    }
}

/// Write from now on, as 32-bit floats.
pub(super) fn record(path: &str) -> std::io::Result<()> {
    *WRITTEN.lock().unwrap() = Some(BufWriter::new(File::create(path)?));
    Ok(())
}

pub(super) fn stop() -> std::io::Result<()> {
    WRITTEN.lock().unwrap().take().map_or(Ok(()), |mut file| file.flush())
}
