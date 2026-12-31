//! Lexer for `.xlqy` script DSL files.

use anyhow::{bail, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    Ident(String),
    Var(String),
    Str(String),
    Int(i64),
    LineTag(u32), // @123
    RawTag,       // @raw
    Hash,         // #
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Colon,
    Semicolon,
    Eq,           // =
    FatArrow,     // =>
    Op(String),   // == != <= >= < >
    Underscore,   // _
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub line: u32,
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || (!c.is_ascii() && !c.is_whitespace())
}

fn is_ident_continue(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || (!c.is_ascii() && !c.is_whitespace())
}

pub fn tokenize(src: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    let mut line = 1u32;
    let mut tokens = Vec::new();

    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        // Line comment
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        // Block comment
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            let mut closed = false;
            while i + 1 < chars.len() {
                if chars[i] == '\n' {
                    line += 1;
                }
                if chars[i] == '*' && chars[i + 1] == '/' {
                    i += 2;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                bail!("line {line}: unterminated block comment");
            }
            continue;
        }

        // String literal
        if c == '"' {
            let start_line = line;
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch == '"' {
                    i += 1;
                    closed = true;
                    break;
                }
                if ch == '\\' {
                    i += 1;
                    if i >= chars.len() {
                        bail!("line {start_line}: unterminated escape sequence");
                    }
                    match chars[i] {
                        '"' => s.push('"'),
                        '\\' => s.push('\\'),
                        'n' => s.push('\n'),
                        'r' => s.push('\r'),
                        't' => s.push('\t'),
                        '0' => s.push('\0'),
                        other => {
                            s.push('\\');
                            s.push(other);
                        }
                    }
                    i += 1;
                } else {
                    if ch == '\n' {
                        line += 1;
                    }
                    s.push(ch);
                    i += 1;
                }
            }
            if !closed {
                bail!("line {start_line}: unterminated string literal");
            }
            tokens.push(Token {
                kind: TokenKind::Str(s),
                line: start_line,
            });
            continue;
        }

        // Variable: $name
        if c == '$' {
            i += 1;
            let start = i;
            while i < chars.len() && is_ident_continue(chars[i]) {
                i += 1;
            }
            if i == start {
                bail!("line {line}: empty variable name after '$'");
            }
            let name: String = chars[start..i].iter().collect();
            tokens.push(Token {
                kind: TokenKind::Var(name),
                line,
            });
            continue;
        }

        // @line or @raw
        if c == '@' {
            i += 1;
            if i + 3 <= chars.len()
                && chars[i] == 'r'
                && chars[i + 1] == 'a'
                && chars[i + 2] == 'w'
                && (i + 3 == chars.len() || !is_ident_continue(chars[i + 3]))
            {
                i += 3;
                tokens.push(Token {
                    kind: TokenKind::RawTag,
                    line,
                });
                continue;
            }
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i == start {
                bail!("line {line}: expected line number or 'raw' after '@'");
            }
            let num: u32 = chars[start..i]
                .iter()
                .collect::<String>()
                .parse()
                .map_err(|e| anyhow::anyhow!("line {line}: invalid @line tag: {e}"))?;
            tokens.push(Token {
                kind: TokenKind::LineTag(num),
                line,
            });
            continue;
        }

        // Integer (including negative)
        if c.is_ascii_digit()
            || (c == '-' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit())
        {
            let start = i;
            if c == '-' {
                i += 1;
            }
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            let val: i64 = text
                .parse()
                .map_err(|e| anyhow::anyhow!("line {line}: invalid integer '{text}': {e}"))?;
            tokens.push(Token {
                kind: TokenKind::Int(val),
                line,
            });
            continue;
        }

        // Two-char operators
        if i + 1 < chars.len() {
            let pair = (c, chars[i + 1]);
            let matched = match pair {
                ('=', '=') => Some(TokenKind::Op("==".into())),
                ('!', '=') => Some(TokenKind::Op("!=".into())),
                ('<', '=') => Some(TokenKind::Op("<=".into())),
                ('>', '=') => Some(TokenKind::Op(">=".into())),
                ('=', '>') => Some(TokenKind::FatArrow),
                _ => None,
            };
            if let Some(kind) = matched {
                i += 2;
                tokens.push(Token { kind, line });
                continue;
            }
        }

        // Single-char punctuation
        let single = match c {
            '#' => Some(TokenKind::Hash),
            '(' => Some(TokenKind::LParen),
            ')' => Some(TokenKind::RParen),
            '{' => Some(TokenKind::LBrace),
            '}' => Some(TokenKind::RBrace),
            '[' => Some(TokenKind::LBracket),
            ']' => Some(TokenKind::RBracket),
            ',' => Some(TokenKind::Comma),
            ':' => Some(TokenKind::Colon),
            ';' => Some(TokenKind::Semicolon),
            '=' => Some(TokenKind::Eq),
            '<' => Some(TokenKind::Op("<".into())),
            '>' => Some(TokenKind::Op(">".into())),
            _ => None,
        };
        if let Some(kind) = single {
            i += 1;
            tokens.push(Token { kind, line });
            continue;
        }

        // Identifier or `_`
        if is_ident_start(c) {
            let start = i;
            i += 1;
            while i < chars.len() && is_ident_continue(chars[i]) {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            let kind = if ident == "_" {
                TokenKind::Underscore
            } else {
                TokenKind::Ident(ident)
            };
            tokens.push(Token { kind, line });
            continue;
        }

        bail!("line {line}: unexpected character '{c}'");
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        line,
    });
    Ok(tokens)
}
