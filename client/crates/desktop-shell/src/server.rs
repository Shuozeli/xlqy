//! The bundled game server as a child process (desktop/electron/server_child.js).
//!
//! The server reads its standard input: `shutdown` makes it save and exit.
//! When this process dies in any way the system closes that pipe, and the
//! server saves and exits by itself, so it is never left running.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(15);
const KILL_GRACE: Duration = Duration::from_secs(3);
const READY_POLL: Duration = Duration::from_millis(20);

pub struct ServerSpec {
    pub program: PathBuf,
    pub data: PathBuf,
    pub save_file: PathBuf,
    pub port: u16,
}

type LineSink = Arc<dyn Fn(&str) + Send + Sync>;

struct Exit {
    status: Mutex<Option<String>>,
    changed: Condvar,
}

impl Exit {
    fn wait(&self, limit: Duration) -> Option<String> {
        let status = self.status.lock().unwrap();
        let (status, _) = self
            .changed
            .wait_timeout_while(status, limit, |status| status.is_none())
            .unwrap();
        status.clone()
    }
}

pub struct GameServer {
    child: Arc<Mutex<Child>>,
    input: Mutex<Option<ChildStdin>>,
    exit: Arc<Exit>,
    port: u16,
    shutdown_timeout: Duration,
}

/// A free loopback port. Nothing else on this machine should take it in the
/// short time until the server binds it.
pub fn free_port() -> std::io::Result<u16> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
        .local_addr()?
        .port())
}

impl GameServer {
    /// Start the server on `127.0.0.1:<port>`. Its output goes to `log`;
    /// `on_exit` runs once with the exit status when the process is gone.
    pub fn start(
        spec: &ServerSpec,
        log: LineSink,
        on_exit: impl FnOnce(&str) + Send + 'static,
    ) -> std::io::Result<Self> {
        let mut command = Command::new(&spec.program);
        command
            .args(["--desktop-local", "--strict-accounts", "--ws-plain-bind"])
            .arg(format!("127.0.0.1:{}", spec.port))
            .arg("--data")
            .arg(&spec.data)
            .env(
                "XLQY_STORAGE_URL",
                format!("sqlite:{}", spec.save_file.display()),
            )
            // No web page may connect: only a browser sends an Origin, and
            // none is allowed. This client sends none.
            .env("XLQY_WEB_ORIGINS", "");
        Self::spawn(command, spec.port, log, on_exit)
    }

    fn spawn(
        mut command: Command,
        port: u16,
        log: LineSink,
        on_exit: impl FnOnce(&str) + Send + 'static,
    ) -> std::io::Result<Self> {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        let input = Mutex::new(child.stdin.take());
        let output = read_lines(child.stdout.take(), Arc::clone(&log));
        let errors = read_lines(child.stderr.take(), log);
        let child = Arc::new(Mutex::new(child));
        let exit = Arc::new(Exit {
            status: Mutex::new(None),
            changed: Condvar::new(),
        });
        let (watched, reported) = (Arc::clone(&child), Arc::clone(&exit));
        std::thread::Builder::new()
            .name("xlqy-server-exit".into())
            .spawn(move || {
                // Both pipes close when the process ends.
                for reader in [output, errors].into_iter().flatten() {
                    let _ = reader.join();
                }
                let status = loop {
                    match watched.lock().unwrap().try_wait() {
                        Ok(Some(status)) => break status.to_string(),
                        Ok(None) => {}
                        Err(error) => break error.to_string(),
                    }
                    std::thread::sleep(READY_POLL);
                };
                *reported.status.lock().unwrap() = Some(status.clone());
                reported.changed.notify_all();
                on_exit(&status);
            })?;
        Ok(Self {
            child,
            input,
            exit,
            port,
            shutdown_timeout: SHUTDOWN_TIMEOUT,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn process_id(&self) -> u32 {
        self.child.lock().unwrap().id()
    }

    /// Wait until the server answers on its port. False when it exited or
    /// did not answer in time.
    pub fn wait_ready(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            if self.exit.status.lock().unwrap().is_some() {
                return false;
            }
            if answers(self.port) {
                return true;
            }
            std::thread::sleep(READY_POLL);
        }
        false
    }

    /// Save and stop: `shutdown`, then terminate, then kill. Returns the
    /// exit status, `None` when even killing did not end it.
    pub fn stop(&self) -> Option<String> {
        if let Some(mut input) = self.input.lock().unwrap().take() {
            let _ = input.write_all(b"shutdown\n");
        }
        if let Some(status) = self.exit.wait(self.shutdown_timeout) {
            return Some(status);
        }
        #[cfg(unix)]
        {
            // SAFETY: signals our own child, which has not been reaped.
            unsafe { libc::kill(self.process_id() as libc::pid_t, libc::SIGTERM) };
            if let Some(status) = self.exit.wait(KILL_GRACE) {
                return Some(status);
            }
        }
        let _ = self.child.lock().unwrap().kill();
        self.exit.wait(KILL_GRACE)
    }
}

fn read_lines(
    stream: Option<impl Read + Send + 'static>,
    log: LineSink,
) -> Option<std::thread::JoinHandle<()>> {
    let stream = stream?;
    std::thread::Builder::new()
        .name("xlqy-server-output".into())
        .spawn(move || {
            let mut reader = BufReader::new(stream);
            let mut line = Vec::new();
            while reader
                .read_until(b'\n', &mut line)
                .is_ok_and(|read| read > 0)
            {
                log(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']));
                line.clear();
            }
        })
        .ok()
}

/// Whether the server's index page answers 200.
fn answers(port: u16) -> bool {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_millis(500)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let request = format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    let mut status = [0u8; 12];
    stream.write_all(request.as_bytes()).is_ok()
        && stream.read_exact(&mut status).is_ok()
        && status.ends_with(b" 200")
}

#[cfg(all(test, unix))]
#[path = "server_tests.rs"]
mod tests;
