//! Texts without their colour marks.

pub(crate) fn strip_color_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            let mut tag = String::new();
            let mut closed = false;
            while let Some(&nc) = chars.peek() {
                chars.next();
                if nc == '>' {
                    closed = true;
                    break;
                }
                tag.push(nc);
            }
            let lower = tag.to_ascii_lowercase();
            if closed && (lower.starts_with("color=") || lower == "/color") {
                continue;
            }
            out.push('<');
            out.push_str(&tag);
            if closed {
                out.push('>');
            }
        } else {
            out.push(c);
        }
    }
    out
}
