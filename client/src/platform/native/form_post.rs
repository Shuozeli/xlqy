//! One form sent to the game server beside the game connection.

/// Send `form` on a thread of its own and give `done` the status and text of
/// the answer.
pub fn send(
    url: String,
    form: String,
    done: impl FnOnce(Result<(u16, String), String>) + Send + 'static,
) {
    std::thread::spawn(move || done(post(&url, &form).map_err(|error| error.to_string())));
}

fn post(url: &str, form: &str) -> Result<(u16, String), ureq::Error> {
    let mut response = ureq::post(url)
        .header(
            "Content-Type",
            "application/x-www-form-urlencoded;charset=UTF-8",
        )
        .config()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .build()
        .send(form.as_bytes())?;
    let status = response.status().as_u16();
    Ok((status, response.body_mut().read_to_string()?))
}
