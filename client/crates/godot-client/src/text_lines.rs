//! Shaped world labels, kept between frames: the same names stand over the same
//! heads for minutes, and each one is painted five times (four outlines).

use std::collections::HashMap;

use godot::classes::{Font, TextLine};
use godot::obj::{Gd, NewGd};
use godot::prelude::Vector2;

/// More labels than any view shows; past it the cache starts over.
const MAX_LINES: usize = 1_024;

#[derive(Default)]
pub struct TextLines {
    /// By font size, then text: a hit needs no new string.
    lines: HashMap<i32, HashMap<String, (Gd<TextLine>, Vector2)>>,
    count: usize,
}

impl TextLines {
    /// The shaped line and half its size.
    pub fn get(
        &mut self,
        font: &Gd<Font>,
        text: &str,
        size: i32,
    ) -> Option<&mut (Gd<TextLine>, Vector2)> {
        let known = self
            .lines
            .get(&size)
            .is_some_and(|lines| lines.contains_key(text));
        if !known {
            if self.count >= MAX_LINES {
                self.lines.clear();
                self.count = 0;
            }
            let mut line = TextLine::new_gd();
            line.add_string(text, font, size);
            let half = line.get_size() * 0.5;
            self.lines
                .entry(size)
                .or_default()
                .insert(text.to_owned(), (line, half));
            self.count += 1;
        }
        self.lines.get_mut(&size)?.get_mut(text)
    }
}
