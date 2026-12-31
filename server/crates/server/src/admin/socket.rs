//! The server's side of the admin socket.
//!
//! Commands run one after the other: two of them never change the same
//! things, and an undo sees all that came before it.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Parser;
use tokio::net::{UnixListener, UnixStream};

use super::cli::{as_typed, AdminArgs};
use super::commands::{self, Request};
use super::engine::Engine;
use super::wire::{read_command, send_answer, Answer, Command};
use crate::game_thread::GameHandle;
use crate::world::SharedWorld;
use crate::ws::{private_unix_listener, remove_dead_unix_socket, UnixSocketGuard};

/// How long the client may take to send its command or to read the answer:
/// the next client waits behind it.
const PATIENCE: Duration = Duration::from_secs(10);
/// A name longer than this is not a system user.
const MAX_USER: usize = 64;

/// The open socket. It is there before players are, so a server whose
/// socket cannot be made does not start.
pub(crate) struct AdminSocket {
    listener: UnixListener,
    guard: UnixSocketGuard,
}

impl AdminSocket {
    pub(crate) fn open(path: &Path, storage_url: &str) -> Result<Self> {
        remove_dead_unix_socket(path)?;
        let (listener, guard) = private_unix_listener(path)
            .with_context(|| format!("open the admin socket {}", path.display()))?;
        crate::db::admin_log::prepare(storage_url)?;
        tracing::info!(path = %path.display(), "the admin tool is on");
        Ok(Self { listener, guard })
    }

    /// Answer commands until the task is stopped.
    pub(crate) async fn serve(self, world: SharedWorld, game: GameHandle, storage_url: String) {
        let engine = match Engine::new(world, game, storage_url).await {
            Ok(engine) => engine,
            Err(error) => {
                tracing::error!(error = %format!("{error:#}"), "the admin tool is off");
                return;
            }
        };
        loop {
            let stream = match self.listener.accept().await {
                Ok((stream, _)) => stream,
                Err(error) => {
                    tracing::warn!(%error, "admin socket");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
            };
            if let Err(error) = self.answer(stream, &engine).await {
                tracing::warn!(error = %format!("{error:#}"), "admin command broke off");
            }
        }
    }

    async fn answer(&self, mut stream: UnixStream, engine: &Engine) -> Result<()> {
        let user = stream.peer_cred()?.uid();
        let answer = if user == 0 || user == self.guard.owner {
            let command = tokio::time::timeout(PATIENCE, read_command(&mut stream))
                .await
                .context("no command came")?;
            match command {
                Ok(command) => self.run(user, command, engine).await,
                Err(error) => Answer {
                    worked: false,
                    text: format!("{error:#}\n"),
                },
            }
        } else {
            tracing::warn!(user, "admin command refused");
            Answer {
                worked: false,
                text: format!(
                    "{}\n",
                    xlqy3_shared::tr!("只有 root 和运行服务器的用户可以用管理命令")
                ),
            }
        };
        tokio::time::timeout(PATIENCE, send_answer(&mut stream, &answer))
            .await
            .context("the client does not read the answer")?
    }

    async fn run(&self, user: u32, command: Command, engine: &Engine) -> Answer {
        let words = std::iter::once("admin").chain(command.words.iter().map(String::as_str));
        let args = match AdminArgs::try_parse_from(words) {
            Ok(args) => args,
            Err(error) => {
                return Answer {
                    worked: false,
                    text: error.to_string(),
                }
            }
        };
        let request = Request {
            command: args.command,
            typed: as_typed(&command.words),
            operator: operator(user, &command.sudo_user).await,
        };
        tracing::info!(operator = %request.operator, command = %request.typed, "admin command");
        // In a task of its own: a bug in a command ends the command only,
        // and a client that hangs up does not stop one halfway.
        let engine = engine.clone();
        let done = tokio::spawn(async move { commands::run(&engine, request).await }).await;
        match done {
            Ok(Ok(report)) => Answer {
                worked: !report.failed,
                text: report.text,
            },
            Ok(Err(error)) => Answer {
                worked: false,
                text: format!(
                    "{}\n",
                    xlqy3_shared::tr!("没有完成：{}", format!("{error:#}"))
                ),
            },
            Err(_) => Answer {
                worked: false,
                text: format!(
                    "{}\n",
                    xlqy3_shared::tr!("管理命令内部出错，请看服务器日志；用 history 看看改了没有")
                ),
            },
        }
    }
}

/// The system user a change is logged for.
async fn operator(user: u32, sudo_user: &str) -> String {
    let users = tokio::fs::read_to_string("/etc/passwd").await;
    let name = users.ok().and_then(|users| user_name(&users, user));
    let name = name.unwrap_or_else(|| format!("uid {user}"));
    // Only root can say on whose behalf it acts; it could do anything else,
    // too.
    let asked_by = Some(sudo_user).filter(|asked_by| {
        user == 0
            && (1..=MAX_USER).contains(&asked_by.len())
            && !asked_by.contains(|letter: char| letter.is_control() || letter.is_whitespace())
    });
    match asked_by {
        Some(asked_by) => format!("{name} (sudo: {asked_by})"),
        None => name,
    }
}

fn user_name(users: &str, user: u32) -> Option<String> {
    users.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let number = fields.nth(1)?;
        (number.parse() == Ok(user)).then(|| name.to_owned())
    })
}
