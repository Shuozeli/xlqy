//! Pure-std text helpers shared by the i18n catalog compiler (build scripts)
//! and the runtime lookups of the server (`xlqy3-shared`) and the client core
//! (`xlqy-core`). Included with `#[path]`, so it must stay dependency-free.
//!
//! Placeholders are the protected tokens of docs/design/i18n-english.md §3.3:
//! Rust format arguments (`{}`, `{0}`, `{name}`, `{name:>4}`), TS template
//! arguments (`${x}`), printf arguments (`%s`, `%d`, `%5.1f`) and the
//! presentation tags `<color=r,g,b>`, `</color>` and `<BR>`. A translation
//! must carry the same multiset of tokens as its source.

#![allow(dead_code)]

/// One protected token found in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    /// Byte range in the text.
    pub start: usize,
    pub end: usize,
    /// True for value placeholders (they capture an argument); false for
    /// markup tags, which appear verbatim in the formatted output.
    pub captures: bool,
}

impl Token {
    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        &source[self.start..self.end]
    }
}

/// Every protected token of `text`, in order. `{{` and `}}` are escapes.
pub fn tokens(text: &str) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'{' {
            if bytes.get(i + 1) == Some(&b'{') {
                i += 2;
                continue;
            }
            if let Some(len) = rust_argument_len(&bytes[i..]) {
                out.push(Token { start: i, end: i + len, captures: true });
                i += len;
                continue;
            }
        } else if b == b'}' && bytes.get(i + 1) == Some(&b'}') {
            i += 2;
            continue;
        } else if b == b'$' && bytes.get(i + 1) == Some(&b'{') {
            if let Some(close) = text[i + 2..].find('}') {
                let end = i + 2 + close + 1;
                out.push(Token { start: i, end, captures: true });
                i = end;
                continue;
            }
        } else if b == b'%' {
            if let Some(len) = printf_len(&bytes[i..]) {
                out.push(Token { start: i, end: i + len, captures: true });
                i += len;
                continue;
            }
        } else if b == b'<' {
            if let Some(len) = tag_len(&text[i..]) {
                out.push(Token { start: i, end: i + len, captures: false });
                i += len;
                continue;
            }
        }
        i += char_len(b);
    }
    out
}

fn char_len(lead: u8) -> usize {
    match lead {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

fn rust_argument_len(bytes: &[u8]) -> Option<usize> {
    // `{` [ident|digits] [':' spec] `}`
    let mut i = 1;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }
    if bytes.get(i) == Some(&b':') {
        i += 1;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || b"<>^+-#.?$_ ".contains(&bytes[i]))
        {
            i += 1;
        }
    }
    (bytes.get(i) == Some(&b'}')).then_some(i + 1)
}

fn printf_len(bytes: &[u8]) -> Option<usize> {
    let mut i = 1;
    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.' || bytes[i] == b'-') {
        i += 1;
    }
    let conversion = *bytes.get(i)?;
    b"sdufxXc".contains(&conversion).then_some(i + 1)
}

fn tag_len(text: &str) -> Option<usize> {
    // A 16-byte window, cut back to a char boundary: a hanzi right after a
    // short tag (`</color>和`) must not hide the tag.
    let mut end = text.len().min(16);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let lower = text[..end].to_ascii_lowercase();
    if lower.starts_with("<br>") {
        return Some(4);
    }
    if lower.starts_with("</color>") {
        return Some(8);
    }
    if lower.starts_with("<color=") {
        let close = text.find('>')?;
        let body = &text[7..close];
        return body
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b',' || b == b' ')
            .then_some(close + 1);
    }
    None
}

/// Sorted token texts: two texts have placeholder parity when these match.
pub fn token_multiset(text: &str) -> Vec<String> {
    let mut all: Vec<String> = tokens(text)
        .iter()
        .map(|token| token.text(text).to_owned())
        .collect();
    all.sort();
    all
}

/// True when two capturing placeholders touch, so a formatted text cannot
/// be split back into arguments unambiguously.
pub fn has_adjacent_captures(text: &str) -> bool {
    let captures: Vec<Token> = tokens(text).into_iter().filter(|t| t.captures).collect();
    captures.windows(2).any(|pair| pair[0].end == pair[1].start)
}

/// Characters a translation may use: printable ASCII and `\n`
/// (`song12.fon` draws ASCII in 6 px cells; anything else is a CJK glyph or
/// missing, see design §1.6).
pub fn first_disallowed_char(text: &str) -> Option<char> {
    text.chars()
        .find(|&c| !(c == '\n' || (' '..='~').contains(&c)))
}

/// True when `text` contains a CJK ideograph (U+3400..U+9FFF, U+F900..U+FAFF).
pub fn contains_cjk(text: &str) -> bool {
    text.chars()
        .any(|c| ('\u{3400}'..='\u{9fff}').contains(&c) || ('\u{f900}'..='\u{faff}').contains(&c))
}

/// Split `formatted` (the Chinese output of `template`) back into the values
/// of the template's capturing placeholders. Markup tags must appear
/// verbatim. Returns `None` when the text does not come from the template.
pub fn match_template<'a>(template: &str, formatted: &'a str) -> Option<Vec<&'a str>> {
    let captures: Vec<Token> = tokens(template).into_iter().filter(|t| t.captures).collect();
    // Literal pieces between capturing placeholders, with `{{`/`}}` unescaped.
    let mut literals = Vec::with_capacity(captures.len() + 1);
    let mut cursor = 0;
    for token in &captures {
        literals.push(unescape(&template[cursor..token.start]));
        cursor = token.end;
    }
    literals.push(unescape(&template[cursor..]));
    let rest = formatted.strip_prefix(literals[0].as_str())?;
    let mut values = Vec::with_capacity(captures.len());
    if split(rest, &literals[1..], &mut values) {
        Some(values)
    } else {
        None
    }
}

fn split<'a>(text: &'a str, literals: &[String], values: &mut Vec<&'a str>) -> bool {
    let Some((literal, later)) = literals.split_first() else {
        return text.is_empty();
    };
    if later.is_empty() {
        // Last placeholder: the remainder must end with the final literal.
        return match text.strip_suffix(literal.as_str()) {
            Some(value) => {
                values.push(value);
                true
            }
            None => false,
        };
    }
    // Lazy: try every occurrence of the next literal, shortest value first.
    let mut from = 0;
    while let Some(found) = text[from..].find(literal.as_str()) {
        let at = from + found;
        values.push(&text[..at]);
        if split(&text[at + literal.len()..], later, values) {
            return true;
        }
        values.pop();
        from = at + text[at..].chars().next().map_or(1, char::len_utf8);
        if literal.is_empty() {
            // An empty literal only occurs between adjacent placeholders,
            // which the catalog compiler rejects; stop instead of looping.
            return false;
        }
    }
    false
}

fn unescape(text: &str) -> String {
    text.replace("{{", "{").replace("}}", "}")
}

/// Render `target` with the values captured from the source. Each capturing
/// token of the target takes the value of the first unused source token with
/// the same text, so named arguments may be reordered and positional ones
/// keep their order. Returns `None` when a target token has no source value.
pub fn render_template(source: &str, target: &str, values: &[&str]) -> Option<String> {
    let source_tokens: Vec<String> = tokens(source)
        .into_iter()
        .filter(|t| t.captures)
        .map(|t| t.text(source).to_owned())
        .collect();
    if source_tokens.len() != values.len() {
        return None;
    }
    let mut used = vec![false; values.len()];
    let mut out = String::with_capacity(target.len() + 16);
    let mut cursor = 0;
    for token in tokens(target).into_iter().filter(|t| t.captures) {
        out.push_str(&unescape(&target[cursor..token.start]));
        let text = token.text(target);
        let index = (0..values.len()).find(|&i| !used[i] && source_tokens[i] == text)?;
        used[index] = true;
        out.push_str(values[index]);
        cursor = token.end;
    }
    out.push_str(&unescape(&target[cursor..]));
    Some(out)
}

/// Lowercase hex SHA-256 of `text` (the `source_sha256` of catalog entries;
/// `tools/i18n` computes the same with `hashlib.sha256`).
pub fn sha256_hex(text: &str) -> String {
    sha256_hex_bytes(text.as_bytes())
}

/// Lowercase hex SHA-256 of raw bytes (image files of
/// `data/i18n/images/*.json`).
pub fn sha256_hex_bytes(bytes: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut message = bytes.to_vec();
    let bit_len = (message.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in message.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v[7] = v[6];
            v[6] = v[5];
            v[5] = v[4];
            v[4] = v[3].wrapping_add(t1);
            v[3] = v[2];
            v[2] = v[1];
            v[1] = v[0];
            v[0] = t1.wrapping_add(t2);
        }
        for (state, value) in h.iter_mut().zip(v) {
            *state = state.wrapping_add(value);
        }
    }
    h.iter().map(|word| format!("{word:08x}")).collect()
}
