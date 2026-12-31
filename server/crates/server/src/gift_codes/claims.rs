//! The players of 2.0 fetch their own code on the website: with the account and
//! the password they had there.
//!
//! [`super::issue`] writes one private file next to the table of codes: every
//! account of 2.0, the hash of its password, and its code when it has one. The
//! server reads the file when it starts (`XLQY_OLD_PLAYER_CLAIMS`) and never
//! writes it. It is worth as much as the codes in it: keep it out of the
//! repository and readable by the server only.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{ensure, Context, Result};

const HEAD: &str = "xlqy-old-player-claims 1";

/// One line of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Claim {
    pub account: String,
    /// The hash of the password, never the password.
    pub password: String,
    /// The code and what it brings; `None` for who did not play long enough.
    pub code: Option<(String, String)>,
}

/// What somebody who asked for his code is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    /// No such account, or not its password: which one is not said.
    WrongLogin,
    NoGift,
    Code {
        code: String,
        gift: String,
    },
}

#[derive(Debug, Default)]
pub(crate) struct Claims {
    by_account: HashMap<String, Claim>,
}

impl Claims {
    pub(crate) fn load(path: &Path) -> Result<Self> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("load {}", path.display()))
    }

    fn parse(text: &str) -> Result<Self> {
        let mut lines = text.lines();
        ensure!(lines.next() == Some(HEAD), "this is no list of old players");
        let mut by_account = HashMap::new();
        for (number, line) in lines.enumerate() {
            // The errors name the line, never what is in it.
            let fields: Vec<&str> = line.split('\t').collect();
            let [account, password, code, gift] = fields[..] else {
                anyhow::bail!("line {}: four fields are expected", number + 2);
            };
            ensure!(
                engine_persist::password::is_hash(password),
                "line {}: the password is not hashed",
                number + 2
            );
            let claim = Claim {
                account: account.to_owned(),
                password: password.to_owned(),
                code: (!code.is_empty()).then(|| (code.to_owned(), gift.to_owned())),
            };
            ensure!(
                by_account.insert(account.to_owned(), claim).is_none(),
                "line {}: this account is there twice",
                number + 2
            );
        }
        Ok(Self { by_account })
    }

    pub(crate) fn len(&self) -> usize {
        self.by_account.len()
    }

    /// Checking a password takes a while on purpose: not for the game thread.
    pub(crate) fn ask(&self, account: &str, password: &str) -> Answer {
        let Some(claim) = self.by_account.get(account) else {
            return Answer::WrongLogin;
        };
        if !engine_persist::password::verify(&claim.password, password) {
            return Answer::WrongLogin;
        }
        match &claim.code {
            Some((code, gift)) => Answer::Code {
                code: code.clone(),
                gift: gift.clone(),
            },
            None => Answer::NoGift,
        }
    }
}

/// The file, for [`Claims::load`].
pub(super) fn write(claims: &[Claim]) -> Result<String> {
    let mut text = format!("{HEAD}\n");
    for claim in claims {
        let (code, gift) = claim
            .code
            .as_ref()
            .map_or(("", ""), |(code, gift)| (code, gift));
        let fields = [&claim.account, &claim.password, code, gift];
        ensure!(
            fields
                .iter()
                .all(|field| !field.contains(['\t', '\n', '\r'])),
            "an account name holds a tab or a line break"
        );
        text += &fields.join("\t");
        text.push('\n');
    }
    Ok(text)
}
