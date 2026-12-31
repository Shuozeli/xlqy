//! The code itself: 16 characters, `XXXX-XXXX-XXXX-XXXX`, 80 random bits, so
//! guessing one is hopeless. Letters that look like digits are not used, and
//! are read as the digit when somebody types them.

use rand::Rng;
use sha2::{Digest, Sha256};

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const LENGTH: usize = 16;

/// What is stored of a code.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct CodeHash(pub(crate) String);

#[cfg(test)]
impl CodeHash {
    pub(crate) fn of(code: &str) -> Option<Self> {
        hash_typed(code)
    }
}

/// A new code, as its owner reads it.
pub(super) fn generate(rng: &mut impl Rng) -> String {
    let letters: Vec<u8> = (0..LENGTH)
        .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())])
        .collect();
    let groups: Vec<&str> = letters
        .chunks(4)
        .map(|group| std::str::from_utf8(group).expect("ASCII"))
        .collect();
    groups.join("-")
}

/// The hash of a code as typed: case, spaces and dashes do not matter.
/// `None` when it cannot be a code.
pub(super) fn hash_typed(typed: &str) -> Option<CodeHash> {
    // Nobody types a code this long; do not work through a flood.
    if typed.len() > 128 {
        return None;
    }
    let mut letters = String::with_capacity(LENGTH);
    for letter in typed.chars() {
        let letter = match letter.to_ascii_uppercase() {
            ' ' | '-' | '－' | '—' | '\u{3000}' | '\t' | '\r' | '\n' => continue,
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        };
        if !letter.is_ascii() || !ALPHABET.contains(&(letter as u8)) {
            return None;
        }
        letters.push(letter);
    }
    (letters.len() == LENGTH).then(|| hash_of(&letters))
}

/// What is stored when `account` gets a gift without a code: one row for the
/// two, and no typed code has its hash.
pub(super) fn hash_given(gift: &str, account: &str) -> CodeHash {
    hash_of(&format!("given\n{gift}\n{account}"))
}

fn hash_of(text: &str) -> CodeHash {
    let digest = Sha256::digest(text.as_bytes());
    CodeHash(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}
