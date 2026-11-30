//! Test-only readable form of a package frame URI.
//!
//! Prefetch tests assert frame *identity* (source base, direction, frame,
//! action, equipment). Package URIs encode that identity positionally; this
//! renders it as `base?d=..&f=..[&fw=..&fh=..&cols=..&rows=..][&a=..][&cloth=..&weapon=..]`
//! so a test reads like the source descriptor instead of a path layout.

pub(crate) fn describe(uri: &str) -> String {
    if let Some(sheet) = uri.strip_prefix("xlqy://sheet/") {
        return format!("sheet/{}", sheet.strip_suffix(".png").unwrap_or(sheet));
    }
    let path = uri
        .strip_prefix("xlqy://generated/")
        .and_then(|path| path.strip_suffix(".png"))
        .unwrap_or_else(|| panic!("not a generated package frame: {uri}"));
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["sprite", category, id, d, f, w, h, cols, rows] => {
            format!("sprite/{category}/{id}?d={d}&f={f}&fw={w}&fh={h}&cols={cols}&rows={rows}")
        }
        ["player", variant, action, d, f, cloth, weapon] => {
            let action = player_action(action)
                .map(|name| format!("&a={name}"))
                .unwrap_or_default();
            format!("player/{variant}?d={d}&f={f}{action}&cloth={cloth}&weapon={weapon}")
        }
        ["mount", profession, id, gender, action, d, f, cloth, weapon] => {
            let profession = match *profession {
                "warrior" => "武士",
                "taoist" => "道士",
                _ => "法师",
            };
            let gender = if *gender == "male" { "男" } else { "女" };
            let action = if *action == "run" { "骑行" } else { "骑站" };
            format!(
                "mount/{profession}-{id}-{gender}?d={d}&f={f}&a={action}&cloth={cloth}&weapon={weapon}"
            )
        }
        _ => panic!("unrecognized package frame: {uri}"),
    }
}

fn player_action(raw: &str) -> Option<String> {
    let hex = raw.strip_prefix('1')?;
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
        .collect();
    Some(String::from_utf8(bytes).unwrap())
}

/// `describe` for every URI, preserving order.
pub(crate) fn describe_all<S: AsRef<str>>(uris: &[S]) -> Vec<String> {
    uris.iter().map(|uri| describe(uri.as_ref())).collect()
}
