//! Reading a quest text: its shown characters with their colours, and the
//! names and `[x,y]` among them.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

use super::links::{LinkTarget, TextRun};
use super::places;
use crate::i18n;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WordKind {
    Person,
    Monster,
    Map,
    Thing,
    Cell,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Word {
    pub(super) kind: WordKind,
    pub(super) name: &'static str,
}

impl Word {
    pub(super) fn is_somebody(&self) -> bool {
        matches!(self.kind, WordKind::Person | WordKind::Monster)
    }
}

/// A character of the shown text and its markup colour.
type Glyph = (char, Option<[u8; 3]>);

#[derive(Clone, Copy, Debug)]
pub(super) struct Hit {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) word: Word,
    pub(super) coloured: bool,
    /// Long enough to be nothing but the name.
    pub(super) long: bool,
    pub(super) cell: Option<(i32, i32)>,
}

/// Every name, by its first character, the longest first.
pub(super) struct Index {
    words: HashMap<char, Vec<(Vec<char>, Word)>>,
}

impl Index {
    fn new(shown: impl Fn(&str) -> String, chinese: bool) -> Self {
        let mut words: HashMap<char, Vec<(Vec<char>, Word)>> = HashMap::new();
        let mut kinds: HashMap<&'static str, WordKind> = HashMap::new();
        let mut add = |text: &str, kind, name| {
            let text: Vec<char> = text.chars().collect();
            if let Some(first) = text.first() {
                words.entry(*first).or_default().push((text, Word { kind, name }));
            }
        };
        for name in places::MAP_NAMES {
            kinds.entry(name).or_insert(WordKind::Map);
        }
        for (table, kind) in
            [(places::NPC_PLACES, WordKind::Person), (places::MONSTER_PLACES, WordKind::Monster)]
        {
            for (name, ..) in table {
                kinds.entry(name).or_insert(kind);
            }
        }
        for (&name, &kind) in &kinds {
            let text = shown(name);
            // Names nobody translated appear in Chinese in the texts too.
            if text != name || chinese {
                add(&text, kind, name);
            }
            if !chinese {
                add(name, kind, name);
            }
        }
        for &(text, name) in places::OTHER_NAMES {
            add(text, kinds[name], name);
        }
        for &thing in places::THINGS {
            add(thing, WordKind::Thing, thing);
            if !chinese {
                add(&shown(thing), WordKind::Thing, thing);
            }
        }
        for row in words.values_mut() {
            row.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.1.name.cmp(b.1.name)));
        }
        Self { words }
    }

    /// The names as this session shows them.
    pub(super) fn active() -> Arc<Self> {
        static CHINESE: OnceLock<Arc<Index>> = OnceLock::new();
        static SHOWN: RwLock<Option<(u64, Arc<Index>)>> = RwLock::new(None);
        let version = i18n::display_names_version();
        let Some(version) = version else {
            return CHINESE.get_or_init(|| Arc::new(Self::new(str::to_owned, true))).clone();
        };
        let known = SHOWN.read().unwrap_or_else(|poison| poison.into_inner());
        if let Some((_, index)) = known.as_ref().filter(|(at, _)| *at == version) {
            return index.clone();
        }
        drop(known);
        let index = Arc::new(Self::new(i18n::display_name, false));
        *SHOWN.write().unwrap_or_else(|poison| poison.into_inner()) =
            Some((version, index.clone()));
        index
    }

    /// The word this is, whole.
    pub(super) fn exact(&self, text: &str) -> Option<Word> {
        let chars: Vec<char> = text.chars().collect();
        let row = self.words.get(chars.first()?)?;
        row.iter().find(|(name, _)| *name == chars).map(|(_, word)| *word)
    }

    /// The longest word that starts at `at`.
    fn at(&self, glyphs: &[Glyph], at: usize) -> Option<(usize, Word)> {
        let letter = |at: usize| glyphs.get(at).is_some_and(|glyph| glyph.0.is_ascii_alphanumeric());
        // English: whole words only.
        if letter(at) && at > 0 && letter(at - 1) {
            return None;
        }
        let row = self.words.get(&glyphs[at].0)?;
        row.iter()
            .find(|(name, _)| {
                name.len() <= glyphs.len() - at
                    && name.iter().zip(&glyphs[at..]).all(|(a, b)| *a == b.0)
                    && !(letter(at + name.len() - 1) && letter(at + name.len()))
            })
            .map(|(name, word)| (name.len(), *word))
    }
}

/// The shown characters of a source text: `<color=r,g,b>`, `</color>` and
/// `<BR>` are markup, any other tag is text.
pub(super) fn glyphs(text: &str) -> Vec<Glyph> {
    let mut out = Vec::new();
    let mut color = None;
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.extend(rest[..start].chars().map(|glyph| (glyph, color)));
        let Some(end) = rest[start..].find('>') else {
            rest = &rest[start..];
            break;
        };
        let tag = &rest[start + 1..start + end];
        if let Some(rgb) = tag.strip_prefix("color=") {
            let parts: Vec<u8> = rgb.split(',').filter_map(|part| part.trim().parse().ok()).collect();
            color = <[u8; 3]>::try_from(parts).ok().or(color);
        } else if tag == "/color" {
            color = None;
        } else if tag.eq_ignore_ascii_case("br") {
            out.push(('\n', color));
        } else {
            out.extend(rest[start..=start + end].chars().map(|glyph| (glyph, color)));
        }
        rest = &rest[start + end + 1..];
    }
    out.extend(rest.chars().filter(|glyph| *glyph != '\r').map(|glyph| (glyph, color)));
    out
}

/// `[x,y]`, `(x,y)` or a bare `x,y` at `at`: its length and the cell.
pub(super) fn cell_at(glyphs: &[Glyph], at: usize, bare: bool) -> Option<(usize, (i32, i32))> {
    let is = |at: usize, wanted: &str| {
        glyphs.get(at).is_some_and(|glyph| wanted.contains(glyph.0))
    };
    let number = |start: usize| {
        let digits = glyphs[start.min(glyphs.len())..]
            .iter()
            .map_while(|glyph| glyph.0.to_digit(10))
            .take(4)
            .collect::<Vec<_>>();
        let value = digits.iter().fold(0, |value, digit| value * 10 + *digit as i32);
        (1..=3).contains(&digits.len()).then_some((start + digits.len(), value))
    };
    let bracket = is(at, "[［(（");
    if !bracket && !bare {
        return None;
    }
    let (comma, x) = number(at + usize::from(bracket))?;
    if !is(comma, ",，") {
        return None;
    }
    let (end, y) = number(comma + 1)?;
    Some((end + usize::from(is(end, "]］)）")) - at, (x, y)))
}

pub(super) fn scan(index: &Index, glyphs: &[Glyph]) -> Vec<Hit> {
    const CELL_WORD: Word = Word { kind: WordKind::Cell, name: "" };
    let mut hits: Vec<Hit> = Vec::new();
    let mut at = 0;
    while at < glyphs.len() {
        // A name directly before owns the cell.
        let owner = hits
            .last()
            .is_some_and(|hit| hit.end == at && hit.cell.is_none() && hit.word.kind != WordKind::Thing);
        if let Some((length, cell)) = cell_at(glyphs, at, owner) {
            if let (true, Some(hit)) = (owner, hits.last_mut()) {
                hit.end = at + length;
                hit.cell = Some(cell);
            } else {
                hits.push(Hit {
                    start: at,
                    end: at + length,
                    word: CELL_WORD,
                    coloured: false,
                    long: true,
                    cell: Some(cell),
                });
            }
            at += length;
        } else if let Some((length, word)) = index.at(glyphs, at) {
            hits.push(Hit {
                start: at,
                end: at + length,
                word,
                coloured: glyphs[at].1.is_some(),
                long: length >= 3,
                cell: None,
            });
            at += length;
        } else {
            at += 1;
        }
    }
    hits
}

/// The lines of the text, cut where the colour or the link changes. Empty
/// lines are left out, as the task window always did.
pub(super) fn runs(glyphs: &[Glyph], links: &[(usize, usize, LinkTarget)]) -> Vec<Vec<TextRun>> {
    let mut lines: Vec<Vec<TextRun>> = vec![Vec::new()];
    // The link of the run being written: two links side by side stay two.
    let mut last = None;
    for (at, &(glyph, color)) in glyphs.iter().enumerate() {
        if glyph == '\n' {
            lines.push(Vec::new());
            last = None;
            continue;
        }
        let link = links.iter().position(|(start, end, _)| (*start..*end).contains(&at));
        let Some(line) = lines.last_mut() else {
            continue;
        };
        match line.last_mut() {
            Some(run) if run.color == color && last == Some(link) => run.text.push(glyph),
            _ => line.push(TextRun {
                text: glyph.to_string(),
                color,
                link: link.map(|link| links[link].2.clone()),
            }),
        }
        last = Some(link);
    }
    lines.retain(|line| !line.is_empty());
    lines
}
