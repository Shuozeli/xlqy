//! What goes over the admin socket: the command's words one way, text and
//! whether it worked the other. Lengths are little-endian `u32`.

use anyhow::{ensure, Context, Result};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Changes when the two sides would not understand each other any more.
const HELLO: &[u8; 8] = b"XLQYADM1";
/// All words of a command together.
const MAX_COMMAND: usize = 16 * 1024;
const MAX_WORDS: usize = 64;
const MAX_ANSWER: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Command {
    /// Who asked root for it (`SUDO_USER`), or empty.
    pub sudo_user: String,
    pub words: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Answer {
    pub worked: bool,
    pub text: String,
}

pub(super) async fn send_command(
    to: &mut (impl AsyncWrite + Unpin),
    command: &Command,
) -> Result<()> {
    let mut body = Vec::new();
    for word in std::iter::once(&command.sudo_user).chain(&command.words) {
        body.extend(length(word.len())?);
        body.extend(word.as_bytes());
    }
    ensure!(
        body.len() <= MAX_COMMAND && command.words.len() <= MAX_WORDS,
        "the command is too long"
    );
    to.write_all(HELLO).await?;
    to.write_all(&length(body.len())?).await?;
    to.write_all(&body).await?;
    to.flush().await?;
    Ok(())
}

pub(super) async fn read_command(from: &mut (impl AsyncRead + Unpin)) -> Result<Command> {
    let mut hello = [0; HELLO.len()];
    from.read_exact(&mut hello).await?;
    ensure!(&hello == HELLO, "not an admin command of this version");
    let body = read_block(from, MAX_COMMAND).await?;
    let mut words = Vec::new();
    let mut rest = body.as_slice();
    while !rest.is_empty() {
        ensure!(words.len() <= MAX_WORDS, "too many words");
        let (size, after) = rest.split_first_chunk::<4>().context("a cut word")?;
        let size = u32::from_le_bytes(*size) as usize;
        let (word, after) = after.split_at_checked(size).context("a cut word")?;
        words.push(
            std::str::from_utf8(word)
                .context("a word is not UTF-8")?
                .to_owned(),
        );
        rest = after;
    }
    ensure!(!words.is_empty(), "an empty command");
    let sudo_user = words.remove(0);
    Ok(Command { sudo_user, words })
}

pub(super) async fn send_answer(to: &mut (impl AsyncWrite + Unpin), answer: &Answer) -> Result<()> {
    to.write_all(&[u8::from(answer.worked)]).await?;
    to.write_all(&length(answer.text.len())?).await?;
    to.write_all(answer.text.as_bytes()).await?;
    to.flush().await?;
    Ok(())
}

pub(super) async fn read_answer(from: &mut (impl AsyncRead + Unpin)) -> Result<Answer> {
    let worked = from.read_u8().await? == 1;
    let text = read_block(from, MAX_ANSWER).await?;
    let text = String::from_utf8(text).context("the answer is not UTF-8")?;
    Ok(Answer { worked, text })
}

fn length(bytes: usize) -> Result<[u8; 4]> {
    Ok(u32::try_from(bytes).context("too long")?.to_le_bytes())
}

async fn read_block(from: &mut (impl AsyncRead + Unpin), limit: usize) -> Result<Vec<u8>> {
    let size = from.read_u32_le().await? as usize;
    ensure!(size <= limit, "{size} bytes are too many");
    let mut block = vec![0; size];
    from.read_exact(&mut block).await?;
    Ok(block)
}
