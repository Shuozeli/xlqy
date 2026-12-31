//! The child's life cycle with small shell scripts as servers. The real
//! server was checked with the packaged trial: clean exit, killed client.

use super::*;
use std::sync::mpsc;

fn script(body: &str) -> Command {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", body]);
    command
}

fn start(body: &str) -> (GameServer, mpsc::Receiver<String>, mpsc::Receiver<String>) {
    let (lines, seen) = mpsc::channel();
    let (exits, exited) = mpsc::channel();
    let server = GameServer::spawn(
        script(body),
        free_port().unwrap(),
        Arc::new(move |line: &str| {
            let _ = lines.send(line.to_owned());
        }),
        move |status| {
            let _ = exits.send(status.to_owned());
        },
    )
    .unwrap();
    (server, seen, exited)
}

const LIMIT: Duration = Duration::from_secs(20);

#[test]
fn stopping_asks_the_server_to_save_and_waits_for_it() {
    // Arrange
    let (server, lines, _) = start("read line; echo \"got $line\"; echo saved; exit 0");

    // Act
    let status = server.stop();

    // Assert
    assert_eq!(status.as_deref(), Some("exit status: 0"));
    assert_eq!(
        lines.iter().take(2).collect::<Vec<_>>(),
        ["got shutdown", "saved"]
    );
}

#[test]
fn a_closed_input_pipe_ends_the_server() {
    // Arrange: what the system does when the game is killed.
    let (server, _, exited) = start("while read line; do :; done; exit 7");

    // Act
    drop(server.input.lock().unwrap().take());

    // Assert
    assert_eq!(exited.recv_timeout(LIMIT).unwrap(), "exit status: 7");
}

#[test]
fn an_unexpected_exit_is_reported_and_never_becomes_ready() {
    // Arrange
    let (server, _, exited) = start("echo broken >&2; exit 3");

    // Act
    let status = exited.recv_timeout(LIMIT).unwrap();
    let ready = server.wait_ready(LIMIT);

    // Assert
    assert_eq!(status, "exit status: 3");
    assert!(!ready);
}

#[test]
fn a_server_that_ignores_shutdown_is_terminated() {
    // Arrange
    let (mut server, _, _) = start("exec sleep 60");
    server.shutdown_timeout = Duration::from_millis(50);

    // Act
    let status = server.stop();

    // Assert
    assert!(status.unwrap().contains("signal"));
}

#[test]
fn the_server_is_ready_once_its_page_answers() {
    // Arrange
    let (server, _, _) = start("read line; exit 0");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, server.port())).unwrap();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0u8; 16];
        stream.read_exact(&mut request).unwrap();
        stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
    });

    // Act
    let ready = server.wait_ready(LIMIT);

    // Assert
    assert!(ready);
    server.stop();
}
