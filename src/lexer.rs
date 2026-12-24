//! Turns the text of a config into tokens.

use crate::color::Color;
use crate::error::{Pos, Result, err};

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Num(f64),
    Str(String),
    Color(Color),
    Ident(String),
    Punct(&'static str),
    End,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub pos: Pos,
    /// Whether it's the first one on its line. Line ends finish entries.
    pub first: bool,
}

const PUNCT: &[(char, &str)] = &[
    ('{', "{"),
    ('}', "}"),
    ('(', "("),
    (')', ")"),
    ('[', "["),
    (']', "]"),
    (',', ","),
    (':', ":"),
    (';', ";"),
    ('=', "="),
    ('-', "-"),
];

pub fn lex(text: &str, file: usize) -> Result<Vec<Token>> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let (mut i, mut line, mut start, mut first) = (0, 1, 0, true);
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');

    while i < chars.len() {
        let c = chars[i];
        let pos = Pos {
            file,
            line,
            col: i - start + 1,
        };
        if c == '\n' {
            i += 1;
            line += 1;
            start = i;
            first = true;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '/' && at(i + 1) == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        let tok = if c.is_ascii_digit() || (c == '.' && at(i + 1).is_ascii_digit()) {
            let from = i;
            while at(i).is_ascii_digit() {
                i += 1;
            }
            if at(i) == '.' && at(i + 1).is_ascii_digit() {
                i += 1;
                while at(i).is_ascii_digit() {
                    i += 1;
                }
            }
            let digits: String = chars[from..i].iter().collect();
            let mut value: f64 = digits.parse().expect("only digits and a dot");
            if at(i) == '%' {
                i += 1;
                value /= 100.0;
            }
            Tok::Num(value)
        } else if c == '"' {
            i += 1;
            let mut s = String::new();
            loop {
                match chars.get(i) {
                    None => return err(pos, "this text is never closed with a `\"`"),
                    Some('"') => break,
                    Some('\\') => {
                        i += 1;
                        s.push(match at(i) {
                            'n' => '\n',
                            other => other,
                        });
                    }
                    Some('\n') => {
                        line += 1;
                        start = i + 1;
                        s.push('\n');
                    }
                    Some(other) => s.push(*other),
                }
                i += 1;
            }
            i += 1;
            Tok::Str(s)
        } else if c == '#' {
            let from = i + 1;
            i += 1;
            while at(i).is_ascii_alphanumeric() {
                i += 1;
            }
            let hex: String = chars[from..i].iter().collect();
            match Color::from_hex(&hex) {
                Some(color) => Tok::Color(color),
                None => {
                    return err(
                        pos,
                        format!("`#{hex}` isn't a color, write #rgb, #rrggbb or #rrggbbaa"),
                    );
                }
            }
        } else if c.is_alphabetic() || c == '_' {
            let from = i;
            while at(i).is_alphanumeric() || at(i) == '_' {
                i += 1;
            }
            Tok::Ident(chars[from..i].iter().collect())
        } else {
            match PUNCT.iter().find(|(p, _)| *p == c) {
                Some((_, p)) => {
                    i += 1;
                    Tok::Punct(p)
                }
                None => return err(pos, format!("`{c}` doesn't mean anything here")),
            }
        };
        tokens.push(Token { tok, pos, first });
        first = false;
    }
    tokens.push(Token {
        tok: Tok::End,
        pos: Pos {
            file,
            line,
            col: chars.len().saturating_sub(start) + 1,
        },
        first: true,
    });
    Ok(tokens)
}
