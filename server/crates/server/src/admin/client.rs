//! `server admin …`: send the command to the running server, print its
//! answer.

use std::path::Path;

use anyhow::{Context, Result};
use tokio::net::UnixStream;

use super::cli::AdminArgs;
use super::wire::{read_answer, send_command, Answer, Command};

/// `words` are the arguments after `admin`. Returns whether it worked; the
/// text is printed.
pub async fn run(args: &AdminArgs, words: Vec<String>) -> Result<bool> {
    let socket = args.socket.as_ref().context(xlqy3_shared::tr!(
        "不知道服务器的管理 socket 在哪里：请加 --socket 或设置 XLQY_ADMIN_SOCKET"
    ))?;
    let answer = ask(socket, words).await?;
    if answer.worked {
        print!("{}", answer.text);
    } else {
        eprint!("{}", answer.text);
    }
    Ok(answer.worked)
}

pub(crate) async fn ask(socket: &Path, words: Vec<String>) -> Result<Answer> {
    let mut stream = UnixStream::connect(socket).await.with_context(|| {
        xlqy3_shared::tr!(
            "连不上 {}：服务器没在运行、没有用 --admin-socket 打开管理命令，或者没有权限",
            socket.display()
        )
    })?;
    let command = Command {
        sudo_user: std::env::var("SUDO_USER").unwrap_or_default(),
        words,
    };
    if let Err(error) = send_command(&mut stream, &command).await {
        // A server that refuses this user answers without reading the
        // command: its reason may be there although the sending broke off.
        if !error.is::<std::io::Error>() {
            return Err(error);
        }
    }
    read_answer(&mut stream).await.context(xlqy3_shared::tr!(
        "服务器没有答完就断开了；用 history 看看改了没有"
    ))
}
