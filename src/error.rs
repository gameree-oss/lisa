//! Errors that point at the code that caused them.

use std::fmt::Write;

/// A place in one of the source files.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pos {
    pub file: usize,
    pub line: usize,
    pub col: usize,
}

#[derive(Clone, Debug)]
pub struct Error {
    pub pos: Option<Pos>,
    pub message: String,
}

pub type Result<T> = std::result::Result<T, Error>;

pub fn err<T>(pos: Pos, message: impl Into<String>) -> Result<T> {
    Err(Error {
        pos: Some(pos),
        message: message.into(),
    })
}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Error { pos: None, message }
    }
}

/// A file that was read, kept to show its lines in errors.
pub struct Source {
    pub name: String,
    pub text: String,
}

impl Error {
    pub fn show(&self, sources: &[Source]) -> String {
        let mut out = format!("error: {}\n", self.message);
        if let Some((pos, source)) = self.pos.and_then(|p| Some((p, sources.get(p.file)?))) {
            let line = source.text.lines().nth(pos.line - 1).unwrap_or("");
            let gutter = " ".repeat(pos.line.to_string().len());
            let _ = writeln!(out, "{gutter}--> {}:{}:{}", source.name, pos.line, pos.col);
            let _ = writeln!(out, "{} | {line}", pos.line);
            let _ = writeln!(out, "{gutter} | {}^", " ".repeat(pos.col - 1));
        }
        out
    }
}

/// The closest of the known words, for "did you mean".
pub fn suggest<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> String {
    known
        .into_iter()
        .map(|k| (distance(word, k), k))
        .filter(|(d, k)| *d <= 1 + k.len() / 4)
        .min()
        .map(|(_, k)| format!(", did you mean `{k}`?"))
        .unwrap_or_default()
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = diagonal + usize::from(ca != *cb);
            diagonal = row[j + 1];
            row[j + 1] = cost.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[b.len()]
}
