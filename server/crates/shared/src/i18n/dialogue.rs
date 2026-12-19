//! Phase 2 (design §4, P2.2-P2.4): dialogue nodes, quest log records and
//! quest results, localized per recipient at the send boundary.
//!
//! The task VM, the assistant quest mode and every comparison keep working
//! on the Chinese source: only the outbound frame of an English session is
//! rewritten. Ids never change (`node_id`, choice `id`, task `id`), and
//! identity names stay Chinese (`speaker`, task `title`, `npc_names`,
//! objective targets); clients show those through the login name table.
//!
//! Display text is looked up by its exact Chinese source in the script
//! domains (`dialogue`, `dialogue.choices`, `script.choice_tables`), then
//! in the server message domains, then as a glossary name, then as the
//! formatted output of a server/script message template. A text without a
//! translation stays Chinese and is counted (`missing_total`).
//!
//! English dialogue pages are laid out again with the song12 metrics the
//! Chinese layout uses (`task_ir.rs::source_dialogue_pages`): 6 px ASCII
//! cells, the same 310/422 px line widths, 4 lines per page, colour tags
//! and `<BR>` honoured, but wrapped at word boundaries instead of after any
//! character.

use crate::models::{DialogueGlyph, DialogueNodeKind, DialoguePage, S2cMsg};

use super::{display_name, lookup, record_missing, system_text_match, text, Locale};

/// Domains of a dialogue line (`Talk`, `ChoiceTitle`, `InputValue`, menus
/// built by server code).
const LINE_DOMAINS: &[&str] = &[
    "dialogue",
    "script.choice_tables",
    "dialogue.choices",
    "server.messages",
    "script.messages",
];
/// Domains of a choice label (`Select` options, `AddChoice` rows, code menus).
const CHOICE_DOMAINS: &[&str] = &[
    "dialogue.choices",
    "script.choice_tables",
    "dialogue",
    "server.messages",
];
/// Domains of an `AddChoice` column.
const COLUMN_DOMAINS: &[&str] = &[
    "script.choice_tables",
    "dialogue.choices",
    "server.messages",
];
/// Domains of quest log texts.
const TASK_DOMAINS: &[&str] = &["tasks.text", "server.messages"];
/// Domains of quest result lines.
const RESULT_DOMAINS: &[&str] = &["dialogue", "script.messages", "server.messages"];

/// Default dialogue colour (`KmRichText` white).
const WHITE: u32 = 0x00ff_ffff;
/// song12 ASCII cell width in pixels.
const CELL_PX: u16 = 6;
/// Lines per dialogue page.
const PAGE_LINES: u8 = 4;
/// Font index of ASCII byte 0 in song12 (`font_index = byte + 719`).
const ASCII_FONT_BASE: u16 = 719;

/// The exact translation of `source` in the first of `domains` that has one.
/// Whitespace around the text is kept from the source (alignment spaces of
/// `AddChoice` columns, indentation of dialogue lines).
pub fn translate_exact(locale: Locale, domains: &[&str], source: &str) -> Option<String> {
    locale.catalog()?;
    if !text::contains_cjk(source) {
        return None;
    }
    for domain in domains {
        if let Some(entry) = lookup(locale, domain, source).filter(|entry| entry.source == source) {
            return Some(entry.target.to_owned());
        }
    }
    let core = source.trim();
    if core.len() == source.len() || core.is_empty() {
        return None;
    }
    let lead = &source[..source.len() - source.trim_start().len()];
    let trail = &source[source.trim_end().len()..];
    domains.iter().find_map(|domain| {
        lookup(locale, domain, core)
            .filter(|entry| entry.source == core)
            .map(|entry| format!("{lead}{}{trail}", entry.target.trim()))
    })
}

/// Display text of `source` for `locale`: an exact entry of `domains`, a
/// glossary name, or the formatted output of a message template. `None`
/// means "keep the Chinese" (counted against `count_domain` when the text
/// has Chinese in it).
pub fn localize_display(
    locale: Locale,
    domains: &[&str],
    count_domain: &str,
    source: &str,
) -> Option<String> {
    locale.catalog()?;
    if !text::contains_cjk(source) {
        return None;
    }
    let localized = translate_exact(locale, domains, source)
        .or_else(|| {
            let core = source.trim();
            display_name(locale, core).map(|name| {
                let lead = &source[..source.len() - source.trim_start().len()];
                let trail = &source[source.trim_end().len()..];
                format!("{lead}{name}{trail}")
            })
        })
        .or_else(|| system_text_match(locale, source));
    if localized.is_none() {
        record_missing(count_domain);
    }
    localized
}

/// Localize one decoded outbound message in place. Returns whether anything
/// changed (an unchanged frame is sent as it was, byte for byte).
pub fn localize_message(locale: Locale, msg: &mut S2cMsg) -> bool {
    if locale.catalog().is_none() {
        return false;
    }
    match msg {
        S2cMsg::DialogueNode { .. } => localize_dialogue_node(locale, msg),
        S2cMsg::TaskSnapshot { records, .. } => {
            let mut changed = false;
            for record in records.iter_mut() {
                for field in [
                    &mut record.task_type,
                    &mut record.requirement_text,
                    &mut record.description,
                    &mut record.reward_text,
                ] {
                    let value = localize_display(locale, TASK_DOMAINS, "tasks.text", field);
                    changed |= replace(field, value);
                }
                let reason = super::localize_system_text(locale, &record.failure_reason)
                    .filter(|_| text::contains_cjk(&record.failure_reason));
                changed |= replace(&mut record.failure_reason, reason);
                if record.activity {
                    changed |= localize_activity_record(locale, record);
                }
            }
            changed
        }
        S2cMsg::StateUpdate { status_effects, .. } => {
            // `KmSkill::DrawUseHint` lines of the buff icons: the skill name,
            // then `等级 L/Max` and the effect rows. `effect_id` stays.
            let mut changed = false;
            for effect in status_effects.iter_mut() {
                for line in effect.hint.iter_mut() {
                    let value = hint_line(locale, line);
                    changed |= replace(line, value);
                }
            }
            changed
        }
        S2cMsg::QuestResult {
            npc_name, messages, ..
        } => {
            // `npc_name` is display only (no client sends it back); item
            // names stay identities and are shown through the name table.
            let name = display_name(locale, npc_name).map(str::to_owned);
            let mut changed = replace(npc_name, name);
            for line in messages.iter_mut() {
                let value = localize_display(locale, RESULT_DOMAINS, "dialogue", line);
                changed |= replace(line, value);
            }
            changed
        }
        _ => false,
    }
}

/// A 活动任务 row is generated server text: its title is a message template
/// (not a source task name), and its reward text is a `、`-joined list of
/// reward templates (`元神×30、仙币×10000`) localized part by part.
fn localize_activity_record(locale: Locale, record: &mut crate::models::TaskLifecycleRecord) -> bool {
    let title = localize_display(locale, TASK_DOMAINS, "tasks.text", &record.title);
    let mut changed = replace(&mut record.title, title);
    if text::contains_cjk(&record.reward_text) {
        let parts: Vec<String> = record
            .reward_text
            .split('、')
            .map(|part| {
                if let Some((name, count)) = part.rsplit_once('×') {
                    if name.trim() == "钱"
                        && !count.is_empty()
                        && count.bytes().all(|b| b.is_ascii_digit())
                    {
                        return format!("Coins x{count}");
                    }
                }
                localize_display(locale, TASK_DOMAINS, "tasks.text", part)
                    .unwrap_or_else(|| part.to_owned())
            })
            .collect();
        changed |= replace(&mut record.reward_text, Some(parts.join(", ")));
    }
    changed
}

/// One buff hint line: an exact entry, a skill name, a template, or a
/// `增加命中 5` row (a translated label and its number).
fn hint_line(locale: Locale, line: &str) -> Option<String> {
    if !text::contains_cjk(line) {
        return None;
    }
    if let Some((label, number)) = line.rsplit_once(' ') {
        if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) {
            if let Some(label) = translate_exact(locale, HINT_DOMAINS, label) {
                return Some(format!("{label} {number}"));
            }
        }
    }
    localize_display(locale, HINT_DOMAINS, "server.messages", line)
}

/// Domains of a buff hint line.
const HINT_DOMAINS: &[&str] = &["server.messages"];

fn replace(field: &mut String, value: Option<String>) -> bool {
    match value {
        Some(value) if value != *field => {
            *field = value;
            true
        }
        _ => false,
    }
}

fn localize_dialogue_node(locale: Locale, msg: &mut S2cMsg) -> bool {
    let S2cMsg::DialogueNode {
        kind,
        speaker,
        text: line,
        choices,
        presentation,
        ..
    } = msg
    else {
        return false;
    };
    let mut changed = false;
    let value = localize_display(locale, LINE_DOMAINS, "dialogue", line);
    let text_changed = replace(line, value);
    changed |= text_changed;
    for choice in choices.iter_mut() {
        let label = localize_display(locale, CHOICE_DOMAINS, "dialogue.choices", &choice.label);
        changed |= replace(&mut choice.label, label);
        for column in choice.columns.iter_mut() {
            let value = localize_display(locale, COLUMN_DOMAINS, "script.choice_tables", column);
            changed |= replace(column, value);
        }
    }
    if let Some(name) = presentation.speaker_text.strip_suffix('：') {
        // The player (主角) keeps their own name; NPC names go through the
        // glossary. The full-width colon becomes a Latin one.
        let shown = if speaker.starts_with("主角") {
            name.to_owned()
        } else {
            display_name(locale, name).map_or_else(|| name.to_owned(), str::to_owned)
        };
        changed |= replace(&mut presentation.speaker_text, Some(format!("{shown}:")));
    }
    if text_changed && *kind == DialogueNodeKind::Line && !presentation.pages.is_empty() {
        let width = if presentation.portrait_loaded {
            310
        } else {
            422
        };
        presentation.pages = english_dialogue_pages(line, width);
    }
    changed
}

#[derive(Debug, Clone, Copy)]
enum Atom {
    Glyph { offset: usize, byte: u8, color: u32 },
    Break { offset: usize },
}

impl Atom {
    fn offset(self) -> usize {
        match self {
            Self::Glyph { offset, .. } | Self::Break { offset } => offset,
        }
    }

    fn is_word(self) -> bool {
        matches!(self, Self::Glyph { byte, .. } if byte != b' ')
    }
}

/// Lay out an English dialogue line into source-style pages: song12 6 px
/// ASCII cells, `line_width` px lines (310 with a portrait, 422 without),
/// 4 lines per page, word wrap at spaces (a word longer than a line is
/// broken), `<BR>` and `\n` as line breaks, `<color=r,g,b>`/`</color>` as
/// glyph colours. Offsets are byte offsets into `text`.
pub fn english_dialogue_pages(text: &str, line_width: u16) -> Vec<DialoguePage> {
    let atoms = atoms(text);
    if atoms.is_empty() {
        return vec![DialoguePage {
            source_start: 0,
            source_end: offset16(text.len()),
            plain_text: String::new(),
            glyphs: Vec::new(),
        }];
    }
    // `x + 6 > line_width` breaks in the Chinese layout, so a line holds
    // (width - 6) / 6 + 1 cells (51 at 310 px, 70 at 422 px).
    let capacity = usize::from(line_width.saturating_sub(CELL_PX) / CELL_PX) + 1;
    let mut pages = Vec::new();
    let mut index = 0usize;
    let mut page_start = 0usize;
    while index < atoms.len() {
        let first = index;
        let mut line = 0u8;
        let mut column = 0usize;
        let mut plain_text = String::new();
        let mut glyphs = Vec::new();
        'page: while index < atoms.len() {
            match atoms[index] {
                Atom::Break { .. } => {
                    index += 1;
                    plain_text.push('\n');
                    line += 1;
                    column = 0;
                    if line >= PAGE_LINES {
                        break 'page;
                    }
                }
                Atom::Glyph { byte: b' ', .. } => {
                    index += 1;
                    if column == 0 {
                        continue;
                    }
                    let word = atoms[index..]
                        .iter()
                        .take_while(|atom| atom.is_word())
                        .count();
                    plain_text.push(' ');
                    if column + 1 + word <= capacity {
                        let atom = atoms[index - 1];
                        glyphs.push(glyph(atom, column, line));
                        column += 1;
                    } else {
                        line += 1;
                        column = 0;
                        if line >= PAGE_LINES {
                            break 'page;
                        }
                    }
                }
                atom @ Atom::Glyph { byte, .. } => {
                    if column >= capacity {
                        line += 1;
                        column = 0;
                        if line >= PAGE_LINES {
                            break 'page;
                        }
                    }
                    glyphs.push(glyph(atom, column, line));
                    plain_text.push(char::from(byte));
                    column += 1;
                    index += 1;
                }
            }
        }
        if index == first {
            break;
        }
        let end = atoms.get(index).map_or(text.len(), |atom| atom.offset());
        pages.push(DialoguePage {
            source_start: offset16(page_start),
            source_end: offset16(end),
            plain_text,
            glyphs,
        });
        page_start = end;
    }
    pages
}

fn glyph(atom: Atom, column: usize, line: u8) -> DialogueGlyph {
    let Atom::Glyph {
        offset,
        byte,
        color,
    } = atom
    else {
        unreachable!("only glyph atoms are placed");
    };
    DialogueGlyph {
        source_offset: offset16(offset),
        x: u16::try_from(column).unwrap_or(u16::MAX / CELL_PX) * CELL_PX,
        line,
        advance: 6,
        font_index: u16::from(byte) + ASCII_FONT_BASE,
        color_rgb: color,
    }
}

fn offset16(offset: usize) -> u16 {
    u16::try_from(offset).unwrap_or(u16::MAX)
}

fn atoms(text: &str) -> Vec<Atom> {
    let bytes = text.as_bytes();
    let mut atoms = Vec::with_capacity(bytes.len());
    let mut color = WHITE;
    let mut position = 0usize;
    while position < bytes.len() {
        let rest = &bytes[position..];
        if rest.starts_with(b"<BR>") {
            atoms.push(Atom::Break { offset: position });
            position += 4;
            continue;
        }
        if rest.starts_with(b"<color=") {
            if let Some((next, rgb)) = color_tag(bytes, position) {
                color = rgb;
                position = next;
                continue;
            }
        }
        if rest.starts_with(b"</color>") {
            color = WHITE;
            position += 8;
            continue;
        }
        let byte = bytes[position];
        if byte == b'\n' {
            atoms.push(Atom::Break { offset: position });
        } else if (32..=126).contains(&byte) {
            atoms.push(Atom::Glyph {
                offset: position,
                byte,
                color,
            });
        }
        // Other bytes (control characters; non-ASCII never passes the
        // catalog compiler) take no cell.
        position += 1;
    }
    atoms
}

/// `<color=r,g,b>` at `start`: (position after the tag, 0xRRGGBB), with the
/// source parser's tolerance (`task_ir.rs::source_color_tag`).
fn color_tag(bytes: &[u8], start: usize) -> Option<(usize, u32)> {
    let mut position = start.checked_add(7)?;
    let mut channels = [0u8; 3];
    for (index, channel) in channels.iter_mut().enumerate() {
        let delimiter = if index == 2 { b'>' } else { b',' };
        let field_start = position;
        while position < bytes.len()
            && bytes[position] != b','
            && bytes[position] != b'>'
            && position - field_start <= 5
        {
            position += 1;
        }
        if position >= bytes.len() || bytes[position] != delimiter {
            return None;
        }
        *channel = std::str::from_utf8(&bytes[field_start..position])
            .ok()?
            .trim()
            .parse::<i32>()
            .unwrap_or(0)
            .clamp(0, 255) as u8;
        position += 1;
    }
    Some((
        position,
        (u32::from(channels[0]) << 16) | (u32::from(channels[1]) << 8) | u32::from(channels[2]),
    ))
}
