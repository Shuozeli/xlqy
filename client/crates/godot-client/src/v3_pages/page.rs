//! What one of the 3.0 pages shows, as `V3Page.gd` draws it: lines, rows of
//! choices, a list to pick from and cards with keys. Every key names the
//! command it sends, so the script knows no rule of any page.

use serde_json::{json, Value};

/// How a text is coloured; the names are those of `V3Page.TONES`.
pub(super) type Tone = &'static str;

pub(super) const TIER_TONES: [Tone; 5] = ["tier0", "tier1", "tier2", "tier3", "tier4"];

pub(super) fn tier_tone(tier: u8) -> Tone {
    TIER_TONES[usize::from(tier.min(4))]
}

#[derive(Clone, Default)]
pub(super) struct Key {
    /// The place of the key for tests; `v3.` is put before it.
    id: String,
    label: String,
    verb: &'static str,
    arg: String,
    a: i32,
    style: &'static str,
    off: bool,
    /// The window to go to afterwards; `close` for none.
    sheet: &'static str,
}

/// The place of a key is its command: `verb.arg`, or `verb.a`.
pub(super) fn key(label: impl Into<String>, verb: &'static str, arg: impl Into<String>) -> Key {
    let arg = arg.into();
    Key {
        id: if arg.is_empty() { verb.into() } else { format!("{verb}.{arg}") },
        label: label.into(),
        verb,
        arg,
        style: "default",
        ..Key::default()
    }
}

impl Key {
    pub(super) fn number(mut self, a: i32) -> Self {
        self.id = format!("{}.{a}", self.id);
        self.a = a;
        self
    }

    pub(super) fn gold(self) -> Self {
        self.style("gold")
    }

    pub(super) fn style(mut self, style: &'static str) -> Self {
        self.style = style;
        self
    }

    /// The chosen one of a row of choices.
    pub(super) fn chosen(self, on: bool) -> Self {
        if on { self.style("active") } else { self }
    }

    pub(super) fn when(mut self, ready: bool) -> Self {
        self.off = !ready;
        self
    }

    pub(super) fn named(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub(super) fn then(mut self, sheet: &'static str) -> Self {
        self.sheet = sheet;
        self
    }

    fn json(&self) -> Value {
        json!({
            "id": format!("v3.{}", self.id),
            "label": self.label,
            "verb": self.verb,
            "arg": self.arg,
            "a": self.a,
            "style": self.style,
            "off": self.off,
            "sheet": self.sheet,
        })
    }
}

pub(super) fn key_to_json(k: &Key) -> Value {
    k.json()
}

fn keys_json(keys: &[Key]) -> Value {
    keys.iter().map(Key::json).collect()
}

type Line = (String, Tone);

fn lines_json(lines: &[Line]) -> Value {
    let line = |(text, tone): &Line| json!({ "text": text, "tone": tone });
    lines.iter().map(line).collect()
}

#[derive(Default)]
pub(super) struct Card {
    title: Line,
    badge: Line,
    icon: String,
    /// The light around the icon (`item_light.rs`).
    light: u8,
    lines: Vec<Line>,
    /// How full a bar is, in percent.
    bar: Option<u32>,
    keys: Vec<Key>,
}

impl Card {
    pub(super) fn new(title: impl Into<String>, tone: Tone) -> Self {
        Self { title: (title.into(), tone), ..Self::default() }
    }

    pub(super) fn icon(mut self, icon: &str) -> Self {
        self.icon = icon.to_owned();
        self
    }

    pub(super) fn light(mut self, light: u8) -> Self {
        self.light = light;
        self
    }

    pub(super) fn badge(mut self, text: impl Into<String>, tone: Tone) -> Self {
        self.badge = (text.into(), tone);
        self
    }

    pub(super) fn line(mut self, text: impl Into<String>, tone: Tone) -> Self {
        self.lines.push((text.into(), tone));
        self
    }

    pub(super) fn bar(mut self, part: u64, whole: u64) -> Self {
        self.bar = Some((part.min(whole) * 100 / whole.max(1)) as u32);
        self
    }

    pub(super) fn key(mut self, key: Key) -> Self {
        self.keys.push(key);
        self
    }

    fn json(&self) -> Value {
        json!({
            "title": self.title.0,
            "tone": self.title.1,
            "badge": self.badge.0,
            "badgeTone": self.badge.1,
            "icon": self.icon,
            "light": self.light,
            "lines": lines_json(&self.lines),
            "bar": self.bar,
            "keys": keys_json(&self.keys),
        })
    }
}

/// A title as `TitleStage.gd` shows it, with what is said beside it.
pub(super) struct Stage {
    pub title: String,
    pub tier: u8,
    pub lines: Vec<Line>,
}

impl Stage {
    fn json(&self) -> Value {
        json!({ "title": self.title, "tier": self.tier, "lines": lines_json(&self.lines) })
    }
}

/// One entry of the list on the left.
pub(super) struct Pick {
    pub key: Key,
    pub icon: String,
    /// The light around the icon (`item_light.rs`).
    pub light: u8,
    pub tone: Tone,
    pub note: String,
}

#[derive(Default)]
pub(super) struct Page {
    pub title: String,
    /// Id and label.
    pub tabs: Vec<(&'static str, &'static str)>,
    pub tab: &'static str,
    pub lines: Vec<Line>,
    /// Stands over everything else and does not scroll.
    pub stage: Option<Stage>,
    /// Live animated sprite preview stage for 「外观衣橱」 (`WardrobeStage.gd`).
    pub wardrobe_stage: Option<Value>,
    /// The ring of 万兽仙坛 (`wheel.rs`); it takes the place of the cards.
    pub wheel: Option<Value>,
    /// Rows of choices, each with its name before it.
    pub choices: Vec<(String, Vec<Key>)>,
    /// What is typed into the search box, if the page has one.
    pub search: Option<String>,
    /// `None` without a list on the left.
    pub picks: Option<Vec<Pick>>,
    pub cards: Vec<Card>,
    /// Cards beside each other.
    pub columns: u8,
    /// Shown when there are no cards.
    pub empty: String,
    pub foot: Vec<Key>,
    /// A bar that fills by itself: its text and seconds.
    pub cast: Option<(String, f64)>,
}

impl Page {
    pub(super) fn line(&mut self, text: impl Into<String>, tone: Tone) {
        self.lines.push((text.into(), tone));
    }

    pub(super) fn json(&self, sheet: &str) -> Value {
        let tab = |(id, label): &(&str, &str)| json!({ "id": id, "label": label });
        let choice = |(label, keys): &(String, Vec<Key>)| {
            json!({ "label": label, "keys": keys_json(keys) })
        };
        let pick = |pick: &Pick| {
            json!({
                "key": pick.key.json(),
                "icon": pick.icon,
                "light": pick.light,
                "tone": pick.tone,
                "note": pick.note,
            })
        };
        json!({
            "sheet": sheet,
            "title": self.title,
            "tabs": self.tabs.iter().map(tab).collect::<Vec<_>>(),
            "tab": self.tab,
            "lines": lines_json(&self.lines),
            "stage": self.stage.as_ref().map(Stage::json),
            "wardrobeStage": self.wardrobe_stage,
            "wheel": self.wheel,
            "choices": self.choices.iter().map(choice).collect::<Vec<_>>(),
            "search": self.search,
            "picks": self.picks.as_ref().map(|picks| picks.iter().map(pick).collect::<Vec<_>>()),
            "cards": self.cards.iter().map(Card::json).collect::<Vec<_>>(),
            "columns": self.columns.max(1),
            "empty": self.empty,
            "foot": keys_json(&self.foot),
            "castText": self.cast.as_ref().map(|cast| &cast.0),
            "castSecs": self.cast.as_ref().map(|cast| cast.1),
        })
    }
}
