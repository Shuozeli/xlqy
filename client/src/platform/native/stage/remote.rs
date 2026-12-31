//! One command in a line, one answer in a line. The threads here only read,
//! wait and hand over; the game takes the commands at the start of a frame.
//!
//! - `cmd <text>`, `ui <text>`: the browser build's `xlqy_cmd`, `xlqy_ui`
//! - `render`, `session`: the reports, built from the next frames
//! - `pace`: how even the frames were since the last `pace`
//! - `move <x> <y>`, `down <button>`, `up <button>`
//! - `keydown <code> [text]`, `keyup <code> [text]`, `insert <text>`
//! - `shot <file.png>`, `rec <file without ending>`, `stoprec`, `quit`

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use crate::{RENDER, SESSION_STATE, UI_INBOX, CMDS};

use super::FRAMES;

/// A command that is carried out within a frame, and where its answer goes.
pub(super) struct Request {
    pub command: String,
    pub answer: Sender<String>,
}

pub(super) fn listen() -> Result<Receiver<Request>, String> {
    let port: u16 = std::env::var("XLQY_STAGE_PORT")
        .ok()
        .and_then(|port| port.parse().ok())
        .ok_or("XLQY_STAGE needs XLQY_STAGE_PORT")?;
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|error| format!("the stage's port {port}: {error}"))?;
    let (requests, received) = channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let requests = requests.clone();
            std::thread::spawn(move || {
                if let Err(error) = serve(stream, &requests) {
                    eprintln!("[stage] {error}");
                }
            });
        }
    });
    Ok(received)
}

fn serve(stream: TcpStream, requests: &Sender<Request>) -> std::io::Result<()> {
    stream.set_nodelay(true)?;
    let mut answers = stream.try_clone()?;
    for line in BufReader::new(stream).lines() {
        let answer = carry_out(&line?, requests);
        writeln!(answers, "{}", answer.replace('\n', " "))?;
    }
    Ok(())
}

fn carry_out(line: &str, requests: &Sender<Request>) -> String {
    let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
    match verb {
        "cmd" => CMDS.lock().unwrap().push(rest.to_owned()),
        "ui" => UI_INBOX.lock().unwrap().push(rest.to_owned()),
        "render" => {
            crate::runtime::inbox::request_render_report();
            wait_for_frames(3);
            let report = RENDER.lock().unwrap().clone();
            // Building it slows the frames down, so only while it is read.
            crate::runtime::inbox::stop_render_report();
            return report;
        }
        "pace" => return super::pace::take(),
        "session" => {
            crate::request_export(crate::TestExport::SessionState);
            wait_for_frames(2);
            return SESSION_STATE.lock().unwrap().clone();
        }
        _ => {
            let (answer, answered) = channel();
            let request = Request { command: line.to_owned(), answer };
            if requests.send(request).is_err() {
                return "error: the game has ended".into();
            }
            return answered.recv().unwrap_or_else(|_| "error: no answer".into());
        }
    }
    "ok".into()
}

fn wait_for_frames(count: u64) {
    let (until, end) = (FRAMES.load(Ordering::Acquire) + count, Instant::now() + Duration::from_secs(10));
    while FRAMES.load(Ordering::Acquire) < until && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(1));
    }
}
