//! The one command that runs on the game host, for as long as the connection
//! lasts: it follows the server's journal and, every half minute, adds a
//! probe line about the host itself. It only reads. The save file is never
//! opened, only the time of its last write is looked at.

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{sync_channel, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use crate::line::{parse, Line, PROBE_MARK, REMOTE_GREP};
use crate::state::{State, SILENCE_SECS};

/// How far back a new connection looks: to find the last minute line, and at
/// most, after a long loss.
const FIRST_LOOK_BACK_SECS: u32 = 90;
const MOST_LOOK_BACK_SECS: u32 = 600;

const RETRY_FIRST: Duration = Duration::from_secs(5);
const RETRY_MOST: Duration = Duration::from_secs(120);

/// A POSIX shell script. A few tiny processes every half minute; the numbers
/// of `/proc` are read by the shell itself.
const SCRIPT: &str = r#"
probe() {
  mt= ma= st= sf= l1= ds= df= sw=
  while read -r k v _; do
    case $k in MemTotal:) mt=$v ;; MemAvailable:) ma=$v ;; SwapTotal:) st=$v ;; SwapFree:) sf=$v ;; esac
  done < /proc/meminfo
  read -r l1 _ < /proc/loadavg
  disk=$(df -Pk "$disk_path" 2>/dev/null | { read -r _; read -r _ size _ free _; echo "disk_size=$size disk_free=$free"; })
  for file in "$save_file" "$save_file-wal"; do
    t=$(stat -c %Y "$file" 2>/dev/null) && [ "$t" -gt "${sw:-0}" ] && sw=$t
  done
  service=$(systemctl show "$unit" -p ActiveState -p MainPID -p NRestarts -p MemoryCurrent | tr '\n' ' ')
  printf '%snow=%s mem_total=%s mem_available=%s swap_total=%s swap_free=%s load1=%s save_written=%s %s %s end=1\n' \
    "$mark" "$(date +%s)" "$mt" "$ma" "$st" "$sf" "$l1" "$sw" "$disk" "$service"
}
now=$(date +%s)
[ "${since%.*}" -gt $((now - most)) ] || since=$((now - most))
[ -n "$resumed" ] || since=$((now - first))
probe || exit 1
journalctl -u "$unit" -f --no-tail --since="@$since" -o short-unix --case-sensitive=yes --grep="$grep" &
journal=$!
trap 'kill $journal 2>/dev/null' EXIT
trap 'exit 1' HUP INT TERM PIPE
while sleep "$every"; do
  kill -0 $journal 2>/dev/null || exit 1
  probe || exit 1
done
"#;

pub struct Source {
    /// A command that runs its last argument in a shell on the game host,
    /// such as `ssh -o BatchMode=yes game.example.com`.
    pub prefix: Vec<String>,
    pub unit: String,
    pub disk_path: String,
    pub save_file: String,
    pub probe_secs: u32,
}

fn quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

impl Source {
    pub fn remote_command(&self, resume_at: Option<f64>) -> String {
        let since = resume_at.map_or("0".into(), |at| format!("{at:.6}"));
        let values = [
            ("unit", self.unit.clone()),
            ("disk_path", self.disk_path.clone()),
            ("save_file", self.save_file.clone()),
            ("every", self.probe_secs.to_string()),
            ("since", since),
            ("resumed", if resume_at.is_some() { "1".into() } else { String::new() }),
            ("first", FIRST_LOOK_BACK_SECS.to_string()),
            ("most", MOST_LOOK_BACK_SECS.to_string()),
            ("mark", PROBE_MARK.into()),
            ("grep", REMOTE_GREP.into()),
        ];
        let values: Vec<String> = values.iter().map(|(key, value)| format!("{key}={}", quote(value))).collect();
        format!("{}\n{}", values.join("\n"), SCRIPT)
    }

    fn start(&self, resume_at: Option<f64>) -> Result<Running> {
        let (program, args) = self.prefix.split_first().context("the command to the game host is empty")?;
        let child = Command::new(program)
            .args(args)
            .arg(self.remote_command(resume_at))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("the command to the game host did not start")?;
        Ok(Running(child))
    }

    /// Reads into `state` until the connection ends or falls silent, which it
    /// always does with a reason. The state has lost its numbers then.
    pub fn follow(&self, state: &Mutex<State>, clock: impl Fn() -> f64) -> Result<()> {
        let ended = self.read_all(state, clock);
        state.lock().unwrap().lost();
        ended
    }

    fn read_all(&self, state: &Mutex<State>, clock: impl Fn() -> f64) -> Result<()> {
        let resume_at = state.lock().unwrap().resume_at();
        let mut running = self.start(resume_at)?;
        let stdout = running.0.stdout.take().context("no output")?;
        let mut stderr = running.0.stderr.take().context("no error output")?;
        let complaint = std::thread::spawn(move || {
            let mut text = Vec::new();
            let _ = (&mut stderr).take(4096).read_to_end(&mut text);
            // Keep reading, or a full pipe stops the command.
            let _ = std::io::copy(&mut stderr, &mut std::io::sink());
            String::from_utf8_lossy(&text).into_owned()
        });
        // Bounded: a flood of lines waits in the pipe and not in memory.
        let (sender, lines) = sync_channel::<Vec<u8>>(1024);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = Vec::new();
                match reader.read_until(b'\n', &mut line) {
                    Ok(read) if read > 0 && sender.send(line).is_ok() => {}
                    _ => return,
                }
            }
        });
        let mut heard = Instant::now();
        let silence = Duration::from_secs_f64(SILENCE_SECS);
        loop {
            let left = silence.saturating_sub(heard.elapsed());
            match lines.recv_timeout(left) {
                Ok(line) => {
                    let line = parse(String::from_utf8_lossy(&line).trim_end());
                    if !matches!(line, Line::Ignored | Line::Unreadable) {
                        heard = Instant::now();
                    }
                    state.lock().unwrap().take(line, clock());
                }
                Err(RecvTimeoutError::Timeout) => bail!("the game host fell silent"),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        running.stop();
        bail!("the connection to the game host ended: {}", why(&complaint.join().unwrap_or_default()))
    }
}

/// The command to the game host; it does not outlive this.
struct Running(Child);

impl Running {
    fn stop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop();
    }
}

/// What ssh complained about, without the names and addresses it prints.
fn why(complaint: &str) -> &'static str {
    const KNOWN: &[(&str, &str)] = &[
        ("Permission denied", "the key was refused"),
        ("Host key verification failed", "the host key is not the known one"),
        ("Could not resolve", "the name was not found"),
        ("timed out", "timed out"),
        ("Connection refused", "refused"),
        ("not responding", "the host stopped answering"),
        ("unreachable", "no way to the host"),
    ];
    KNOWN.iter().find(|(text, _)| complaint.contains(text)).map_or("no known reason", |&(_, short)| short)
}

/// How long to wait before the next try, after `failures` in a row.
pub fn retry_after(failures: u32) -> Duration {
    RETRY_FIRST.saturating_mul(2_u32.saturating_pow(failures.saturating_sub(1))).min(RETRY_MOST)
}
