//! What the registration form sends to `/api/auth/register` of the game
//! server and how its answer is read; every client sends it its own way.

/// The path below the address of the game server.
pub const REGISTER_PATH: &str = "/api/auth/register";

/// The body: `application/x-www-form-urlencoded`.
pub fn register_request(account: &str, qq: &str, password: &str) -> String {
    form_urlencoded::Serializer::new(String::new())
        .append_pair("account", account)
        .append_pair("password", password)
        .append_pair("qq", qq)
        .finish()
}

/// The server answers with a form too: `ok=1` and a `message`.
pub fn register_answer(outcome: Result<(u16, String), String>) -> Result<String, String> {
    let (status, body) =
        outcome.map_err(|error| xlqy_core::tr!("连接账号服务器失败：{}", error))?;
    let mut ok = false;
    let mut message = String::new();
    for (key, value) in form_urlencoded::parse(body.as_bytes()) {
        match &*key {
            "ok" => ok = value == "1",
            "message" => message = value.into_owned(),
            _ => {}
        }
    }
    match (ok, message.is_empty()) {
        (true, _) => Ok(message),
        (false, false) => Err(message),
        (false, true) => Err(xlqy_core::tr!("注册失败（HTTP {}）", status)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_of_the_server_is_read_from_its_form() {
        for (outcome, expected) in [
            (Ok((200, "ok=1&message=%E5%A5%BD+a")), Ok("好 a")),
            (Ok((400, "ok=0&message=%E9%87%8D%E5%A4%8D")), Err("重复")),
            (Ok((502, "<html>")), Err("502")),
            (Err("refused"), Err("refused")),
        ] {
            // Act
            let read = register_answer(
                outcome
                    .map(|(status, body)| (status, body.to_owned()))
                    .map_err(str::to_owned),
            );

            // Assert
            match (read, expected) {
                (Ok(text), Ok(expected)) => assert_eq!(text, expected),
                (Err(text), Err(expected)) => assert!(text.contains(expected), "{text}"),
                (read, expected) => panic!("{read:?} instead of {expected:?}"),
            }
        }
    }
}
