//! Every frame of the stage as a video, and the sound beside it. The game
//! only hands a finished picture over; a thread of its own feeds the encoder.
//!
//! `rec <name>` writes `<name>.mp4` (picture) and `<name>.f32` (sound: 48 kHz,
//! two channels, 32-bit floats). Both start together.

use std::collections::VecDeque;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{sync_channel, Receiver, Sender, SyncSender, TrySendError};

use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};

use super::{picture, size, sound, RATE, TICK};

/// Pictures that may wait for the encoder; more are left out.
const WAITING: usize = 24;

pub(super) enum Message {
    Picture { tick: u64, pixels: Vec<u8> },
    End(Sender<String>),
}

#[derive(Resource)]
pub(super) struct Recording {
    camera: Entity,
    start: u64,
    /// The tick of every frame whose picture has not arrived yet.
    frames: VecDeque<u64>,
    lost: u32,
    writer: SyncSender<Message>,
}

pub(super) fn start(commands: &mut Commands, picture: Handle<Image>, path: String) {
    let (writer, pictures) = sync_channel(WAITING);
    let camera = commands.spawn(Readback::texture(picture)).observe(arrived).id();
    let start = TICK.load(Ordering::Relaxed);
    if let Err(error) = sound::record(&format!("{path}.f32")) {
        eprintln!("[stage] sound: {error}");
    }
    std::thread::spawn(move || encode(&path, &pictures));
    commands.insert_resource(Recording { camera, start, frames: VecDeque::new(), lost: 0, writer });
}

pub(super) fn note_frame(recording: Option<ResMut<Recording>>) {
    if let Some(mut recording) = recording {
        let tick = TICK.load(Ordering::Relaxed).saturating_sub(recording.start);
        recording.frames.push_back(tick);
    }
}

fn arrived(mut done: On<ReadbackComplete>, recording: Option<ResMut<Recording>>) {
    let Some(mut recording) = recording else {
        return;
    };
    let Some(tick) = recording.frames.pop_front() else {
        return;
    };
    let pixels = std::mem::take(&mut done.event_mut().data);
    if let Err(TrySendError::Full(_)) = recording.writer.try_send(Message::Picture { tick, pixels }) {
        recording.lost += 1;
    }
}

pub(super) fn stop(commands: &mut Commands, answer: Sender<String>) {
    let _ = sound::stop();
    commands.queue(move |world: &mut World| {
        let Some(recording) = world.remove_resource::<Recording>() else {
            let _ = answer.send("error: nothing is recorded".into());
            return;
        };
        world.despawn(recording.camera);
        eprintln!("[stage] {} pictures left out", recording.lost);
        // The encoder may be behind; the game must not wait for it.
        std::thread::spawn(move || recording.writer.send(Message::End(answer)));
    });
}

fn encode(path: &str, pictures: &Receiver<Message>) {
    let (width, height) = size().expect("the stage is on");
    let (size, rate) = (format!("{width}x{height}"), RATE.to_string());
    let encoder: &[&str] = if cfg!(target_os = "macos") {
        &["-c:v", "h264_videotoolbox", "-b:v", "60M", "-maxrate", "90M"]
    } else {
        &["-c:v", "libx264", "-preset", "veryfast", "-crf", "16"]
    };
    let child = Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "nv12", "-s", &size, "-r", &rate])
        .args(["-color_range", "tv", "-i", "-"])
        .args(encoder)
        .args(["-pix_fmt", "nv12", "-color_range", "tv", "-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709"])
        .args(["-movflags", "+faststart", &format!("{path}.mp4")])
        .stdin(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => return eprintln!("[stage] ffmpeg: {error}"),
    };
    let mut input = child.stdin.take().expect("a pipe");
    let mut frame = Vec::new();
    let (mut next, mut arrived, mut again) = (0_u64, 0_u64, 0_u64);
    while let Ok(message) = pictures.recv() {
        match message {
            Message::Picture { tick, pixels } => {
                arrived += 1;
                // A slow frame stays on the screen until the next one.
                let times = (tick + 1).saturating_sub(next);
                again += times.saturating_sub(1);
                if times > 0 {
                    picture::to_nv12(&pixels, width as usize, &mut frame);
                }
                for _ in 0..times {
                    if let Err(error) = input.write_all(&frame) {
                        return eprintln!("[stage] ffmpeg: {error}");
                    }
                }
                next += times;
            }
            Message::End(answer) => {
                drop(input);
                let ended = child.wait().is_ok_and(|status| status.success());
                let _ = answer.send(format!(
                    "{{\"ok\":{ended},\"frames\":{next},\"pictures\":{arrived},\"again\":{again}}}"
                ));
                return;
            }
        }
    }
}
